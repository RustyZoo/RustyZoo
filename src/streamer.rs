//! Streamer mode: a setting (`[RustyZoo] streamerMode`, a box of the launcher) that keeps the game
//! folder, the user name and the paths of the player's files off the screen: the launcher, the
//! message line of a snapshot, the questions of the game and the error boxes show a neutral text
//! in their place. Off by default, and then nothing changes. The setting is read once per run
//! ([`load`]), before the first window.

use std::borrow::Cow;
use std::cell::Cell;
use std::path::Path;

use crate::{crash, userdir};

/// The settings key of the box.
pub const KEY: &str = "streamerMode";

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
}

/// Whether the settings folder `user` keeps streamer mode on.
pub fn enabled(user: Option<&Path>) -> bool {
    user.and_then(|dir| crash::consent(dir, KEY))
        .unwrap_or(false)
}

/// Keeps the choice in the settings folder `user`.
pub fn keep(user: &Path, on: bool) -> Result<(), String> {
    crash::keep(user, KEY, on)
}

/// Switches the mode for this run.
pub fn set(on: bool) {
    ON.set(on);
}

/// Reads the setting of the user folder and applies it.
pub fn load() {
    set(enabled(userdir::dir().as_deref()));
}

/// Whether the mode is on for this run.
pub fn on() -> bool {
    ON.get()
}

/// What stands in the place of a path that is kept off the screen.
pub fn hidden(french: bool) -> &'static str {
    if french { "(masqué)" } else { "(hidden)" }
}

/// `text` without any path (`<path>`) when `on`, else as it is. `install` is the game folder.
pub fn hide_if<'a>(on: bool, text: &'a str, install: &Path) -> Cow<'a, str> {
    if on {
        Cow::Owned(crash::strip_paths(text, &crash::private_roots(install)))
    } else {
        Cow::Borrowed(text)
    }
}

/// The game folder of a run with `args`: the one after `--data`, else `ZT_DATA_DIR`, else the one
/// found; empty when there is none.
pub fn install_of(args: &[std::ffi::OsString]) -> std::path::PathBuf {
    let given = args
        .windows(2)
        .find(|w| w[0] == "--data")
        .map(|w| w[1].clone());
    let env = std::env::var_os("ZT_DATA_DIR").filter(|d| !d.is_empty());
    given
        .or(env)
        .map(Into::into)
        .or_else(crate::install::find)
        .unwrap_or_default()
}

/// [`hide_if`] with the mode of this run.
pub fn hide<'a>(text: &'a str, install: &Path) -> Cow<'a, str> {
    hide_if(on(), text, install)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mode_is_off_without_a_setting_and_follows_the_setting() {
        let dir = std::env::temp_dir().join(format!("rustyzoo-streamer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!enabled(None));
        assert!(!enabled(Some(&dir)));
        keep(&dir, true).unwrap();
        assert!(enabled(Some(&dir)));
        keep(&dir, false).unwrap();
        assert!(!enabled(Some(&dir)));
        // A number is a flag; anything else is no answer, so off.
        for (value, on) in [
            ("0", false),
            ("-3", true),
            ("99999999999999999999", true),
            ("huge", false),
            ("", false),
        ] {
            userdir::save(&dir, "RustyZoo", KEY, value).unwrap();
            assert_eq!(enabled(Some(&dir)), on, "{value:?}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_game_folder_of_a_run_is_hidden_even_outside_the_home() {
        // A folder of another drive, not under the home: one in the temporary folder.
        let game = std::env::temp_dir().join("other drive").join("Zoo Tycoon");
        let args: Vec<std::ffi::OsString> = vec![
            "run".into(),
            "--data".into(),
            game.clone().into(),
            "a.zoo".into(),
        ];
        let install = install_of(&args);
        assert_eq!(install, game);
        let text = format!("cannot use {}", game.join("x.ztd").display());
        let shown = hide_if(true, &text, &install);
        assert!(
            !shown.contains("other drive") && !shown.contains("x.ztd"),
            "{shown}"
        );
        // `--data` last, without a folder: not a folder.
        let bare: Vec<std::ffi::OsString> = vec!["--data".into()];
        assert_ne!(install_of(&bare), Path::new("--data"));
    }

    #[test]
    fn a_path_is_left_out_only_while_the_mode_is_on() {
        let base = std::env::temp_dir();
        let game = base.join("games").join("Zoo Tycoon");
        let save = base.join("someone").join("zoo").join("a.zoo");
        let text = format!(
            "cannot open {}: gone, nor {}",
            save.display(),
            game.join("zoo.ini").display()
        );
        set(false);
        assert_eq!(hide(&text, &game), text);
        set(true);
        let shown = hide(&text, &game);
        for secret in ["someone", "games", "zoo.ini", "Tycoon"] {
            assert!(!shown.contains(secret), "{shown}");
        }
        assert!(shown.contains("gone"), "{shown}");
        assert_eq!(hide("", &game), "");
        set(false);
    }
}
