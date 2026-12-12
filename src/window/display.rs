//! Which display a window opens on: the one it was on at the end of the last run (`[user]
//! display` of the settings), else the primary one. The sizes are read from that display, and
//! full screen goes to the display the window is on.
//!
//! Where a client can place its window (Windows, macOS, X11) the window opens centred on that
//! display. A Wayland compositor decides by itself where a window goes, so the choice only
//! reaches it as the display a start in full screen asks for.

use std::path::Path;

use rustyzoo::config::Config;
use rustyzoo::timing::user_whole;
use rustyzoo::userdir;
use sdl3::VideoSubsystem;
use sdl3::sys::video::SDL_WINDOWPOS_CENTERED_MASK;
use sdl3::video::{Display, WindowBuilder};

/// The key of `[user]` that holds the id of the display of the last run.
pub const KEY: &str = "display";

/// A display as the choice sees it: its id and its usable area, in points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub id: u32,
    pub usable: (u32, u32),
}

/// The saved id of a display: a positive whole number, else none (missing, empty, 0, negative or
/// not a number).
pub fn saved(ini: &Config) -> Option<u32> {
    user_whole(ini, KEY).and_then(|n| u32::try_from(n).ok().filter(|&n| n > 0))
}

/// The saved id in the settings folder `user` (the launcher has no ini file of the game), else
/// none.
pub fn saved_in(user: Option<&Path>) -> Option<u32> {
    let text = userdir::setting(user?, "user", KEY)?;
    text.trim().parse().ok().filter(|&n| n > 0)
}

/// The display to open on: the saved one if it is still connected, else the primary one, else
/// the first of the list. None when there is no display at all.
pub fn choose(saved: Option<u32>, all: &[Shown], primary: Option<u32>) -> Option<Shown> {
    let find = |id: Option<u32>| all.iter().find(|d| Some(d.id) == id);
    find(saved)
        .or_else(|| find(primary))
        .or(all.first())
        .copied()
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
    match display.and_then(|d| centered(d.to_ll().0)) {
        Some(at) => builder.position(at, at),
        None => builder.position_centered(),
    };
}

/// The usable area of `display`, or none when the system does not say.
fn usable(display: &Display) -> Option<(u32, u32)> {
    let r = display.get_usable_bounds().ok()?;
    Some((r.width(), r.height()))
}

/// The display to open on, given the saved id, and its usable area. A system that lists no
/// display falls back to the primary one, as before.
pub fn pick(
    video: &VideoSubsystem,
    saved: Option<u32>,
) -> Result<(Display, (u32, u32)), sdl3::Error> {
    let primary = video.get_primary_display()?;
    let list = video.displays().unwrap_or_default();
    let shown: Vec<Shown> = list
        .iter()
        .filter_map(|d| {
            Some(Shown {
                id: d.to_ll().0,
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

/// Writes the id of the display into the settings of the user folder, which the next start reads.
/// A failure only warns.
pub fn remember(id: u32) {
    let Some(dir) = userdir::dir() else {
        return;
    };
    if let Err(e) = userdir::save(&dir, "user", KEY, &id.to_string()) {
        rustyzoo::logln!("rustyzoo: warning: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(ids: &[u32]) -> Vec<Shown> {
        ids.iter()
            .map(|&id| Shown {
                id,
                usable: (1000 * id, 100 * id),
            })
            .collect()
    }

    #[test]
    fn the_saved_display_wins_then_the_primary_one_then_the_first() {
        let all = shown(&[3, 7, 9]);
        let id = |s: Option<Shown>| s.map(|d| d.id);
        // The saved one is kept, with its own size, even when it is not the primary.
        let chosen = choose(Some(9), &all, Some(3)).unwrap();
        assert_eq!((chosen.id, chosen.usable), (9, (9000, 900)));
        // Not saved, or gone (a display that was unplugged): the primary one.
        assert_eq!(id(choose(None, &all, Some(7))), Some(7));
        assert_eq!(id(choose(Some(4), &all, Some(7))), Some(7));
        // A primary that is not listed: the first. No display at all: none.
        assert_eq!(id(choose(Some(4), &all, Some(5))), Some(3));
        assert_eq!(id(choose(None, &all, None)), Some(3));
        assert_eq!(choose(Some(1), &[], Some(1)), None);
        assert_eq!(id(choose(Some(0), &all, Some(9))), Some(9));
        assert_eq!(id(choose(Some(u32::MAX), &all, Some(9))), Some(9));
    }

    #[test]
    fn the_saved_id_is_a_positive_number_or_nothing() {
        let id = |text: &str| saved(&Config::parse(text.as_bytes()).unwrap());
        assert_eq!(id("[user]\ndisplay=2\n"), Some(2));
        assert_eq!(id("[user]\ndisplay=65536\n"), Some(65536));
        assert_eq!(id("[user]\ndisplay=0\n"), None);
        assert_eq!(id("[user]\ndisplay=-3\n"), None);
        assert_eq!(id("[user]\ndisplay=99999999999\n"), None);
        assert_eq!(id("[user]\ndisplay=\n"), None);
        assert_eq!(id("[user]\ndisplay=left\n"), None);
        assert_eq!(id("[user]\nscreenwidth=800\n"), None);
        assert_eq!(id("[other]\ndisplay=2\n"), None);
    }

    #[test]
    fn a_window_is_centred_on_a_display_whose_id_fits() {
        assert_eq!(centered(1), Some(0x2FFF_0001));
        assert_eq!(centered(0xFFFF), Some(0x2FFF_FFFF));
        assert_eq!(centered(0x1_0000), None);
        assert_eq!(centered(u32::MAX), None);
    }
}
