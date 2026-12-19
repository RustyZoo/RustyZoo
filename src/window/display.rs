//! Which display a window opens on: the one it was on last time (`[user]
//! display` of the settings), else the primary one. The sizes are read from that display, and
//! full screen goes to the display the window is on.
//!
//! Where a client can place its window (Windows, macOS, X11) the window opens centred on that
//! display. A Wayland compositor decides by itself where a window goes, so the choice only
//! reaches it as the display a start in full screen asks for.

use std::path::Path;

use rustyzoo::config::Config;
use rustyzoo::timing::{ini_value, whole};
use rustyzoo::userdir;
use sdl3::VideoSubsystem;
use sdl3::sys::video::SDL_WINDOWPOS_CENTERED_MASK;
use sdl3::video::{Display, WindowBuilder};

/// The key of `[user]` that holds the id of the display of the last run.
pub const KEY: &str = "display";
/// The key that holds its name.
const NAME: &str = "displayname";

/// A display as the choice sees it: its id, its name and its usable area, in points.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub id: u32,
    pub name: String,
    pub usable: (u32, u32),
}

/// The display of the last run: ids come from the enumeration order of a session, so a re-plug
/// can give an id to another monitor; the name tells which one it was.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Saved {
    pub id: Option<u32>,
    pub name: Option<String>,
}

/// The id in a setting: a positive whole number read as the other ini numbers are (`2x` is 2),
/// else none (empty, 0, negative or not a number). The game and the launcher both read it here.
fn id_of(value: &[u8]) -> Option<u32> {
    whole(value).and_then(|n| u32::try_from(n).ok().filter(|&n| n > 0))
}

/// The name in a setting: not empty.
fn name_of(value: &[u8]) -> Option<String> {
    let name = String::from_utf8_lossy(value).trim().to_string();
    (!name.is_empty()).then_some(name)
}

impl Saved {
    /// The display of the last run, from the ini file of the game.
    pub fn from_ini(ini: &Config) -> Saved {
        Saved {
            id: ini_value(ini, "user", KEY).and_then(id_of),
            name: ini_value(ini, "user", NAME).and_then(name_of),
        }
    }

    /// The same from the settings folder `user` (the launcher has no ini file of the game).
    pub fn in_folder(user: Option<&Path>) -> Saved {
        let read = |key| user.and_then(|dir| userdir::setting(dir, "user", key));
        Saved {
            id: read(KEY).and_then(|v| id_of(v.as_bytes())),
            name: read(NAME).and_then(|v| name_of(v.as_bytes())),
        }
    }
}

/// The display to open on: the one with the saved name (the one with the saved id among several
/// of that name), else the one with the saved id, else the primary one, else the first of the
/// list. None when there is no display at all.
pub fn choose(saved: &Saved, all: &[Shown], primary: Option<u32>) -> Option<Shown> {
    let by_id = |id: Option<u32>| all.iter().find(|d| Some(d.id) == id);
    let named = |d: &&Shown| saved.name.as_ref().is_some_and(|n| *n == d.name);
    by_id(saved.id)
        .filter(named)
        .or_else(|| all.iter().find(named))
        .or_else(|| by_id(saved.id))
        .or_else(|| by_id(primary))
        .or(all.first())
        .cloned()
}

/// The position that centres a new window on display `id` (`SDL_WINDOWPOS_CENTERED_DISPLAY`,
/// which keeps 16 bits of the id), or none for an id that does not fit.
pub fn centered(id: u32) -> Option<i32> {
    let id = u16::try_from(id).ok()?;
    i32::try_from(SDL_WINDOWPOS_CENTERED_MASK | u32::from(id)).ok()
}

/// Centres a new window on `display` where a window can be placed; the system decides without
/// one.
pub fn place(builder: &mut WindowBuilder, display: Option<&Display>) {
    landscape_only();
    match display.and_then(|d| centered(d.to_ll().0)) {
        Some(at) => builder.position(at, at),
        None => builder.position_centered(),
    };
}

/// The orientations SDL may assume for a window, as the iOS app declares them (Info.plist):
/// landscape only. Left to itself SDL guesses them from the shape of the window, and when it
/// guesses portrait too, its on-screen keyboard code takes a landscape window for a portrait one
/// and resizes the view to that. The `SDL_ORIENTATIONS` environment variable still wins.
fn orientations(ios: bool) -> Option<&'static str> {
    ios.then_some("LandscapeLeft LandscapeRight")
}

/// Sets [`orientations`] before a window is made; a refusal only warns.
pub(crate) fn landscape_only() {
    if let Some(list) = orientations(cfg!(target_os = "ios"))
        && !sdl3::hint::set("SDL_ORIENTATIONS", list)
        && std::env::var_os("SDL_ORIENTATIONS").is_none()
    {
        rustyzoo::logln!("rustyzoo: warning: the window orientations are not set");
    }
}

/// The usable area of `display`, or none when the system does not say.
fn usable(display: &Display) -> Option<(u32, u32)> {
    let r = display.get_usable_bounds().ok()?;
    Some((r.width(), r.height()))
}

/// The display to open on, given the saved display, and its usable area. A system that lists no
/// display falls back to the primary one, as before.
pub fn pick(video: &VideoSubsystem, saved: &Saved) -> Result<(Display, (u32, u32)), sdl3::Error> {
    let primary = video.get_primary_display()?;
    let list = video.displays().unwrap_or_default();
    let shown: Vec<Shown> = list
        .iter()
        .filter_map(|d| {
            Some(Shown {
                id: d.to_ll().0,
                name: d.get_name().unwrap_or_default(),
                usable: usable(d)?,
            })
        })
        .collect();
    match choose(saved, &shown, Some(primary.to_ll().0)) {
        Some(c) => Ok((
            list.into_iter()
                .find(|d| d.to_ll().0 == c.id)
                .unwrap_or(primary),
            c.usable,
        )),
        None => {
            let usable = primary.get_usable_bounds()?;
            Ok((primary, (usable.width(), usable.height())))
        }
    }
}

/// Writes the id and the name of the display into the settings of the user folder, which the
/// next start reads. A failure only warns.
pub fn remember(display: &Display) {
    let Some(dir) = userdir::dir() else {
        return;
    };
    // A name is one line.
    let name: String = (display.get_name().unwrap_or_default().chars())
        .filter(|c| !c.is_control())
        .collect();
    let id = display.to_ll().0.to_string();
    for (key, value) in [(KEY, id.as_str()), (NAME, name.as_str())] {
        if let Err(e) = userdir::save(&dir, "user", key, value) {
            rustyzoo::logln!("rustyzoo: warning: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ios_window_is_landscape_only_and_other_systems_are_left_alone() {
        let ios = orientations(true).unwrap_or_default();
        assert!(ios.contains("LandscapeLeft") && ios.contains("LandscapeRight"));
        assert!(!ios.contains("Portrait"));
        assert_eq!(orientations(false), None);
    }

    fn shown(ids: &[u32]) -> Vec<Shown> {
        ids.iter()
            .map(|&id| Shown {
                id,
                name: format!("monitor {id}"),
                usable: (1000 * id, 100 * id),
            })
            .collect()
    }

    fn saved(id: Option<u32>, name: Option<&str>) -> Saved {
        Saved {
            id,
            name: name.map(str::to_string),
        }
    }

    #[test]
    fn the_saved_display_wins_then_the_primary_one_then_the_first() {
        let all = shown(&[3, 7, 9]);
        let pick = |s: Saved, primary| choose(&s, &all, primary).map(|d| d.id);
        // The saved one is kept, with its own size, even when it is not the primary.
        let chosen = choose(&saved(Some(9), None), &all, Some(3)).unwrap();
        assert_eq!((chosen.id, chosen.usable), (9, (9000, 900)));
        // Not saved, or gone (a display that was unplugged): the primary one.
        assert_eq!(pick(saved(None, None), Some(7)), Some(7));
        assert_eq!(pick(saved(Some(4), None), Some(7)), Some(7));
        // A primary that is not listed: the first. No display at all: none.
        assert_eq!(pick(saved(Some(4), None), Some(5)), Some(3));
        assert_eq!(pick(saved(None, None), None), Some(3));
        assert_eq!(choose(&saved(Some(1), None), &[], Some(1)), None);
        assert_eq!(pick(saved(Some(0), None), Some(9)), Some(9));
        assert_eq!(pick(saved(Some(u32::MAX), None), Some(9)), Some(9));
    }

    #[test]
    fn the_saved_name_wins_over_an_id_that_names_another_monitor() {
        let all = shown(&[3, 7, 9]);
        let pick = |s: Saved| choose(&s, &all, Some(3)).map(|d| d.id);
        // After a re-plug id 3 is another monitor: the name finds the one of the last run.
        assert_eq!(pick(saved(Some(3), Some("monitor 9"))), Some(9));
        // The name and the id agree, or no name was saved: the id.
        assert_eq!(pick(saved(Some(7), Some("monitor 7"))), Some(7));
        assert_eq!(pick(saved(Some(7), None)), Some(7));
        // The name is gone (another monitor now): the id, then the primary one.
        assert_eq!(pick(saved(Some(7), Some("unplugged"))), Some(7));
        assert_eq!(pick(saved(Some(4), Some("unplugged"))), Some(3));
        assert_eq!(pick(saved(None, Some("monitor 9"))), Some(9));
        // Two monitors of one name: the one with the saved id.
        let mut twins = shown(&[3, 7]);
        twins[0].name = "twin".into();
        twins[1].name = "twin".into();
        let id = |s: Saved| choose(&s, &twins, Some(3)).map(|d| d.id);
        assert_eq!(id(saved(Some(7), Some("twin"))), Some(7));
        assert_eq!(id(saved(Some(5), Some("twin"))), Some(3));
    }

    #[test]
    fn the_saved_id_is_a_positive_number_or_nothing() {
        let id = |text: &str| Saved::from_ini(&Config::parse(text.as_bytes()).unwrap()).id;
        assert_eq!(id("[user]\ndisplay=2\n"), Some(2));
        assert_eq!(id("[user]\ndisplay=65536\n"), Some(65536));
        assert_eq!(id("[user]\ndisplay=0\n"), None);
        assert_eq!(id("[user]\ndisplay=-3\n"), None);
        assert_eq!(id("[user]\ndisplay=\n"), None);
        assert_eq!(id("[user]\ndisplay=left\n"), None);
        assert_eq!(id("[user]\nscreenwidth=800\n"), None);
        assert_eq!(id("[other]\ndisplay=2\n"), None);
    }

    #[test]
    fn the_saved_name_is_the_text_or_nothing() {
        let name = |text: &str| Saved::from_ini(&Config::parse(text.as_bytes()).unwrap()).name;
        assert_eq!(
            name("[user]\ndisplayname=DELL U2720Q\n").as_deref(),
            Some("DELL U2720Q")
        );
        assert_eq!(name("[user]\ndisplayname=\n"), None);
        assert_eq!(name("[user]\ndisplay=2\n"), None);
    }

    #[test]
    fn the_launcher_and_the_game_read_the_saved_display_alike() {
        let dir = std::env::temp_dir().join(format!("display-alike-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut seen = Vec::new();
        for text in [
            "2",
            "2x",
            "+2",
            " 2 ",
            "0",
            "-3",
            "",
            "x",
            "99999999999",
            "0x1F",
        ] {
            let ini = format!("[user]\ndisplay={text}\ndisplayname=Left {text}\n");
            std::fs::write(dir.join("zoo.ini"), &ini).unwrap();
            let game = Saved::from_ini(&Config::parse(ini.as_bytes()).unwrap());
            seen.push(Saved::in_folder(Some(dir.as_path())) == game);
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(seen.iter().all(|&same| same), "{seen:?}");
        assert_eq!(Saved::in_folder(None), Saved::default());
    }

    #[test]
    fn a_window_is_centred_on_a_display_whose_id_fits() {
        assert_eq!(centered(1), Some(0x2FFF_0001));
        assert_eq!(centered(0xFFFF), Some(0x2FFF_FFFF));
        assert_eq!(centered(0x1_0000), None);
        assert_eq!(centered(u32::MAX), None);
    }
}
