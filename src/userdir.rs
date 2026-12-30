//! The per-user folder: the settings RustyZoo changes and, from M7, the saved games. The game's
//! folder is never written. `zoo.ini` in the user folder holds only the keys RustyZoo changed;
//! [`apply`] reads it on top of the game's `zoo.ini`.
//!
//! The folder of the settings is `$XDG_CONFIG_HOME/RustyZoo` (else `~/.config/RustyZoo`) on
//! Linux, `%APPDATA%\RustyZoo` on Windows and `~/Library/Application Support/RustyZoo` on macOS.
//! The saved games go in `Saved Games` in `$XDG_DATA_HOME/RustyZoo` (else
//! `~/.local/share/RustyZoo`) on Linux, and in the folder of the settings elsewhere; the
//! snapshots go in a folder next to it, and so do the mods (`Mods`, see `mods`). The environment
//! variable `RUSTYZOO_USER_DIR` replaces both folders, for tests and CI. On iOS the settings go in the app's `Library/Application Support`
//! and the saved games in its `Documents`, which the Files app shows.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

use crate::config::Config;
use crate::vfs::{Vfs, read_ini};

/// The folder of the settings on this system, or `None` if the system does not say where.
pub fn dir() -> Option<PathBuf> {
    dir_of(std::env::consts::OS, |name| std::env::var_os(name))
}

/// [`dir`] for the operating system `os` and the environment `env`.
pub(crate) fn dir_of(os: &str, env: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    folder(os, env, "XDG_CONFIG_HOME", ".config")
}

/// The folder where the saved games go, `Saved Games` in the user folder, or `None` if the system
/// does not say where.
pub fn saved_games() -> Option<PathBuf> {
    saved_of(std::env::consts::OS, |name| std::env::var_os(name))
}

/// [`saved_games`] for the operating system `os` and the environment `env`.
fn saved_of(os: &str, env: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let base = folder(os, env, "XDG_DATA_HOME", ".local/share")?;
    Some(base.join("Saved Games"))
}

/// The folder of the mods, `Mods` next to the saved games, or `None` if the system does not say
/// where. It is not created here: the Mods page of the launcher makes it when it adds a mod (the
/// Files app of iOS shows it beside `Saved Games`).
pub fn mods() -> Option<PathBuf> {
    saved_games().map(|saved| beside(&saved, "Mods"))
}

/// The folder where the snapshots go, named `name` (string 22006) next to the saved games, or
/// `None` if the system does not say where. A name that is empty or holds a path separator, `:`
/// or `.` at its start is replaced by `Screenshots`.
pub(crate) fn screenshots(name: &str) -> Option<PathBuf> {
    saved_games().map(|saved| beside(&saved, name))
}

/// The folder `name` next to the saved games folder `saved`.
fn beside(saved: &Path, name: &str) -> PathBuf {
    let bad = name.is_empty() || name.starts_with('.') || name.contains(['/', '\\', ':']);
    saved.with_file_name(if bad { "Screenshots" } else { name })
}

/// The user folder of `os`: the override, else the base of the system (on Linux `$xdg`, else
/// `~/<under_home>`) and `RustyZoo`.
fn folder(
    os: &str,
    env: impl Fn(&str) -> Option<OsString>,
    xdg: &str,
    under_home: &str,
) -> Option<PathBuf> {
    let var = |name| {
        env(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    if let Some(dir) = var("RUSTYZOO_USER_DIR") {
        return Some(dir);
    }
    let base = match os {
        "windows" => var("APPDATA")?,
        "macos" => var("HOME")?.join("Library/Application Support"),
        "ios" if xdg == "XDG_DATA_HOME" => var("HOME")?.join("Documents"),
        "ios" => var("HOME")?.join("Library/Application Support"),
        // The base directory specification ignores a relative path.
        _ => var(xdg)
            .filter(|dir| dir.is_absolute())
            .or_else(|| var("HOME").map(|home| home.join(under_home)))?,
    };
    Some(base.join("RustyZoo"))
}

/// Puts the `zoo.ini` of the folder `dir`, if there is one, on top of the ini file of `vfs`. A
/// folder without that file changes nothing; a file that cannot be read gives an error.
pub fn apply(vfs: &mut Vfs, dir: &Path) -> Result<(), String> {
    let over = read(dir)?;
    vfs.overlay_ini(&over).map_err(|e| e.to_string())
}

/// The value of `key` in `section` of the settings file of the folder `dir`, if it has one.
pub fn setting(dir: &Path, section: &str, key: &str) -> Option<String> {
    let config = read(dir).ok()?;
    let value = config.section(section)?.get(key)?;
    Some(String::from_utf8_lossy(value).into_owned())
}

/// The settings file of the folder `dir`; empty if it does not exist.
pub fn read(dir: &Path) -> Result<Config, String> {
    let path = dir.join("zoo.ini");
    match read_ini(&path) {
        Ok(bytes) => Config::parse(&bytes).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

/// Writes `bytes` to `path` through `path.tmp` in the same folder: the file is flushed and synced,
/// then renamed over `path` (which replaces an existing file on Windows too), so a crash or a
/// power cut leaves the old file or the new one, never half of it. A failure removes the
/// temporary file and keeps the old one. A symlink is followed, so the link stays a link, and a
/// target that is not a regular file (a special file such as the null device) is written through.
/// When `path.tmp` cannot be made (something else has that name, or it is too long for the
/// system), another name is used.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let real = std::fs::canonicalize(path);
    let path = real.as_deref().unwrap_or(path);
    if std::fs::metadata(path).is_ok_and(|m| !m.is_file()) {
        let mut file = std::fs::OpenOptions::new().write(true).open(path)?;
        return file.write_all(bytes);
    }
    let mut aside = path.as_os_str().to_owned();
    aside.push(".tmp");
    let mut aside = PathBuf::from(aside);
    let file = std::fs::File::create(&aside).or_else(|_| {
        aside = path.with_file_name(format!("saving-{}.tmp", std::process::id()));
        std::fs::File::create(&aside)
    });
    let mut file = file?;
    let done = (|| {
        file.write_all(bytes)?;
        file.flush()?;
        sync(&file)?;
        drop(file);
        std::fs::rename(&aside, path)
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(&aside);
    }
    done
}

/// Waits until `file` is on its disk. Some volumes (network and external ones on macOS) have no such
/// call: the bytes are written all the same, so only a disk that is full or fails is an error.
pub(crate) fn sync(file: &std::fs::File) -> io::Result<()> {
    file.sync_all().or_else(|e| match lost(&e) {
        true => Err(e),
        false => {
            crate::logln!("rustyzoo: warning: a file is written but not synced: {e}");
            Ok(())
        }
    })
}

/// Whether the error of a sync says that bytes were lost.
fn lost(e: &io::Error) -> bool {
    use io::ErrorKind::{FileTooLarge, QuotaExceeded, StorageFull};
    const EIO: i32 = 5;
    matches!(e.kind(), StorageFull | QuotaExceeded | FileTooLarge)
        || cfg!(unix) && e.raw_os_error() == Some(EIO)
}

/// Writes `key = value` of `section` into the settings file of the folder `dir`, keeping the
/// other keys, and creates the folder and the file if needed. The value must fit on one line.
/// Saves of one process (the game and the update check of the macOS menu run on two threads)
/// never overlap: each reads, changes and renames the file alone.
pub fn save(dir: &Path, section: &str, key: &str, value: &str) -> Result<(), String> {
    static SAVING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _alone = SAVING.lock().unwrap_or_else(|e| e.into_inner());
    let mut config = read(dir)?;
    config.set(section, key, value);
    let path = dir.join("zoo.ini");
    let write = || {
        std::fs::create_dir_all(dir)?;
        // Written aside and renamed, so a failure never leaves half a file.
        let aside = dir.join("zoo.ini.new");
        std::fs::write(&aside, config.to_bytes())?;
        std::fs::rename(aside, &path)
    };
    write().map_err(|e| format!("cannot write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::TempDir;

    #[test]
    fn atomic_write_replaces_the_file_and_leaves_no_temporary() {
        let dir = TempDir::new("atomic-ok");
        let file = dir.0.join("a.zoo");
        write_atomic(&file, b"old").unwrap();
        write_atomic(&file, b"new").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"new");
        assert!(!dir.0.join("a.zoo.tmp").exists());
    }

    #[cfg(unix)]
    #[test]
    fn atomic_write_through_a_symlink_keeps_the_link() {
        let dir = TempDir::new("atomic-link");
        let real = dir.0.join("real.zoo");
        let link = dir.0.join("link.zoo");
        write_atomic(&real, b"old").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        write_atomic(&link, b"new").unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(std::fs::read(&real).unwrap(), b"new");
        assert!(!dir.0.join("real.zoo.tmp").exists());
    }

    #[cfg(unix)]
    #[test]
    fn atomic_write_to_a_special_file_writes_through() {
        write_atomic(Path::new("/dev/null"), b"new").unwrap();
        assert!(!Path::new("/dev/null.tmp").exists());
        assert!(!std::fs::metadata("/dev/null").unwrap().is_file());
    }

    #[test]
    fn failed_atomic_write_keeps_the_old_file_and_removes_the_temporary() {
        let dir = TempDir::new("atomic-fail");
        // A folder in the way of the target makes the rename fail after the file is written.
        let file = dir.0.join("d.zoo");
        std::fs::create_dir(&file).unwrap();
        std::fs::write(file.join("keep"), b"old").unwrap();
        assert!(write_atomic(&file, b"new").is_err());
        assert_eq!(std::fs::read(file.join("keep")).unwrap(), b"old");
        assert!(!dir.0.join("d.zoo.tmp").exists());
        // No folder to write in: the error is reported, nothing is left.
        assert!(write_atomic(&dir.0.join("none/x.zoo"), b"new").is_err());
    }

    #[test]
    fn atomic_write_takes_another_name_when_the_one_beside_cannot_be_made() {
        let dir = TempDir::new("atomic-aside");
        std::fs::create_dir(dir.0.join("a.zoo.tmp")).unwrap();
        // 251 characters and `.tmp` is over the 255 a system takes in a name.
        for name in ["a.zoo".to_string(), "n".repeat(251)] {
            for bytes in [b"old", b"new"] {
                write_atomic(&dir.0.join(&name), bytes).unwrap();
            }
            assert_eq!(std::fs::read(dir.0.join(&name)).unwrap(), b"new");
        }
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 3, "no leftover");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_volume_that_cannot_sync_is_no_failure_but_a_full_or_broken_one_is() {
        // The null device refuses the call, as some network volumes do.
        let null = std::fs::File::open("/dev/null").unwrap();
        assert!(null.sync_all().is_err());
        sync(&null).unwrap();
        // ENOTSUP of macOS, EINVAL, ENOTTY; then EIO and ENOSPC.
        for (code, bad) in [(45, false), (22, false), (25, false), (5, true), (28, true)] {
            assert_eq!(lost(&io::Error::from_raw_os_error(code)), bad, "{code}");
        }
    }

    #[test]
    fn saves_from_two_threads_lose_nothing() {
        let dir = TempDir::absent("save-race");
        let one = |section: &'static str, key: &'static str| {
            let d = dir.0.clone();
            std::thread::spawn(move || {
                (0..300)
                    .filter(|i| save(&d, section, key, &i.to_string()).is_err())
                    .count()
            })
        };
        let (a, b) = (one("user", "fullscreen"), one("RustyZoo", "skipVersion"));
        assert_eq!(a.join().unwrap() + b.join().unwrap(), 0);
        assert_eq!(
            setting(&dir.0, "user", "fullscreen").as_deref(),
            Some("299")
        );
        assert_eq!(
            setting(&dir.0, "RustyZoo", "skipVersion").as_deref(),
            Some("299")
        );
    }

    fn paths(os: &str, vars: &[(&str, &str)]) -> Option<PathBuf> {
        dir_of(os, |name| {
            vars.iter()
                .find(|(n, _)| *n == name)
                .map(|(_, value)| OsString::from(value))
        })
    }

    #[test]
    fn the_folder_depends_on_the_system() {
        let home = [("HOME", "/h")];
        let path = |text: &str| Some(PathBuf::from(text));
        assert_eq!(paths("linux", &home), path("/h/.config/RustyZoo"));
        // Absolute on the host that runs the test, whatever its rules for paths.
        let absolute = std::env::temp_dir();
        let xdg = absolute.to_str().unwrap();
        let set = [("HOME", "/h"), ("XDG_CONFIG_HOME", xdg)];
        assert_eq!(paths("linux", &set), Some(absolute.join("RustyZoo")));
        let relative = [("HOME", "/h"), ("XDG_CONFIG_HOME", "x")];
        assert_eq!(paths("linux", &relative), path("/h/.config/RustyZoo"));
        let empty = [("HOME", "/h"), ("XDG_CONFIG_HOME", "")];
        assert_eq!(paths("linux", &empty), path("/h/.config/RustyZoo"));
        assert_eq!(
            paths("macos", &home),
            path("/h/Library/Application Support/RustyZoo")
        );
        assert_eq!(
            paths("ios", &home),
            path("/h/Library/Application Support/RustyZoo")
        );
        assert_eq!(
            paths("windows", &[("APPDATA", "C:/a")]),
            path("C:/a/RustyZoo")
        );
    }

    #[test]
    fn the_snapshot_folder_is_next_to_the_saved_games_and_never_leaves_the_user_folder() {
        let saved = Path::new("/u/RustyZoo/Saved Games");
        assert_eq!(
            beside(saved, "screenshots"),
            Path::new("/u/RustyZoo/screenshots")
        );
        for bad in ["", ".", "..", "a/b", "a\\b", "c:", "../x"] {
            assert_eq!(
                beside(saved, bad),
                Path::new("/u/RustyZoo/Screenshots"),
                "{bad}"
            );
        }
    }

    #[test]
    fn the_saved_games_are_in_the_data_folder_on_linux_and_with_the_settings_elsewhere() {
        let saved = |os: &str, vars: &[(&str, &str)]| {
            saved_of(os, |name| {
                vars.iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, value)| OsString::from(value))
            })
        };
        let path = |text: &str| Some(PathBuf::from(text));
        let home = [("HOME", "/h")];
        assert_eq!(
            saved("linux", &home),
            path("/h/.local/share/RustyZoo/Saved Games")
        );
        let relative = [("HOME", "/h"), ("XDG_DATA_HOME", "x")];
        assert_eq!(
            saved("linux", &relative),
            path("/h/.local/share/RustyZoo/Saved Games")
        );
        assert_eq!(
            saved("macos", &home),
            path("/h/Library/Application Support/RustyZoo/Saved Games")
        );
        assert_eq!(
            saved("windows", &[("APPDATA", "C:/a")]),
            path("C:/a/RustyZoo/Saved Games")
        );
        assert_eq!(
            saved("ios", &home),
            path("/h/Documents/RustyZoo/Saved Games")
        );
        assert_eq!(saved("ios", &[]), None);
        let both = [("HOME", "/h"), ("RUSTYZOO_USER_DIR", "/t")];
        assert_eq!(saved("linux", &both), path("/t/Saved Games"));
        assert_eq!(saved("linux", &[]), None);
    }

    #[test]
    fn a_missing_variable_gives_no_folder_and_the_override_wins() {
        assert_eq!(paths("linux", &[]), None);
        assert_eq!(paths("linux", &[("HOME", "")]), None);
        assert_eq!(paths("windows", &[("HOME", "/h")]), None);
        assert_eq!(paths("macos", &[]), None);
        let both = [("HOME", "/h"), ("RUSTYZOO_USER_DIR", "/t")];
        assert_eq!(paths("linux", &both), Some(PathBuf::from("/t")));
        assert_eq!(paths("windows", &both), Some(PathBuf::from("/t")));
        assert_eq!(paths("linux", &[("RUSTYZOO_USER_DIR", "")]), None);
    }

    fn game(text: &str) -> (TempDir, Vfs) {
        let install = TempDir::absent(&format!("game-{}", text.len()));
        std::fs::create_dir_all(&install.0).unwrap();
        std::fs::write(install.0.join("zoo.ini"), text).unwrap();
        let vfs = Vfs::open(&install.0).unwrap();
        (install, vfs)
    }

    #[test]
    fn saved_settings_come_back_over_the_game_ini_and_the_game_is_not_written() {
        let text = "[resource]\npath=.\n[User]\nFullScreen=0\nscreenwidth=800\n";
        let (install, mut vfs) = game(text);
        let user = TempDir::absent("save");
        let dir = user.0.join("nested/RustyZoo");
        // No folder yet: nothing changes.
        apply(&mut vfs, &dir).unwrap();
        assert_eq!(
            Config::parse(vfs.ini()).unwrap(),
            Config::parse(text.as_bytes()).unwrap()
        );

        for value in ["1", "0", "-1", "99999999999"] {
            save(&dir, "user", "fullscreen", value).unwrap();
        }
        save(&dir, "user", "other", "5").unwrap();
        let file = std::fs::read_to_string(dir.join("zoo.ini")).unwrap();
        assert_eq!(
            file, "[user]\nfullscreen=99999999999\nother=5\n",
            "only changed keys"
        );

        apply(&mut vfs, &dir).unwrap();
        let ini = Config::parse(vfs.ini()).unwrap();
        let user_section = ini.section("User").unwrap();
        assert_eq!(user_section.get("FullScreen"), Some(&b"99999999999"[..]));
        assert_eq!(user_section.get("screenwidth"), Some(&b"800"[..]), "kept");
        assert_eq!(user_section.get("other"), Some(&b"5"[..]));
        assert!(ini.section("resource").is_some());
        assert_eq!(
            std::fs::read_to_string(install.0.join("zoo.ini")).unwrap(),
            text
        );
        assert!(!dir.join("zoo.ini.new").exists());
    }

    #[test]
    fn a_damaged_settings_file_is_an_error_not_a_panic() {
        let (_install, mut vfs) = game("[resource]\npath=.\n");
        let user = TempDir::absent("bad");
        std::fs::create_dir_all(user.0.join("zoo.ini")).unwrap();
        assert!(
            apply(&mut vfs, &user.0)
                .unwrap_err()
                .contains("cannot read")
        );
        assert!(save(&user.0, "user", "k", "1").is_err());
        std::fs::remove_dir(user.0.join("zoo.ini")).unwrap();
        std::fs::write(user.0.join("zoo.ini"), vec![b'a'; 2 * 1024 * 1024]).unwrap();
        assert!(apply(&mut vfs, &user.0).is_err());
        std::fs::write(user.0.join("zoo.ini"), b"garbage \x00\xff\n[x\n").unwrap();
        apply(&mut vfs, &user.0).unwrap();
    }
}
