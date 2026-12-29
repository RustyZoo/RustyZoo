//! The mods folder of a player: which mods there are, which are on and in what order.
//!
//! The folder is `Mods`, next to `Saved Games` ([`userdir::mods`]). A mod is one `.ztd` or `.zip`
//! archive directly in it, or one sub-folder. Names that start with `.` and everything else are
//! ignored. The enabled mods come before every folder of the game's search path, the first of the
//! list winning, and their language libraries join those of the install (see `Vfs::open_with`).
//!
//! The player's choice is one key of the user `zoo.ini`, `[RustyZoo] mods`: the mods in order,
//! each as `+` (on) or `-` (off) and the file or folder name, separated by `|`, which no file name
//! can hold on Windows:
//!
//! ```text
//! [RustyZoo]
//! mods=+Zebras.ztd|-Old Lions|+Tanks.zip
//! ```
//!
//! A name is kept and shown composed (NFC): macOS gives a name with an accent as the letter and
//! the accent apart, which the game's font cannot draw. A mod is found by its composed name,
//! whichever form is on disk and whichever form the list holds (a list written by an earlier
//! version holds the form of the disk).
//!
//! A mod that is in the folder and not in the list is on, after the listed ones, in name order. A
//! listed mod that is gone from the folder is ignored but keeps its place in the list, so that a
//! mod that is put back finds its place and its state. A name that is listed twice counts once.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use unicode_normalization::UnicodeNormalization;

use crate::profile::SECTION;
use crate::userdir;

/// The key of the list in the section [`SECTION`] of the user `zoo.ini`.
pub const KEY: &str = "mods";

/// What separates the entries of the list.
const SEPARATOR: char = '|';

/// One line of the player's list: a file or folder name and whether the mod is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub on: bool,
}

/// The name `name` written composed (NFC), the form the page shows and the list keeps.
pub fn composed(name: &str) -> String {
    name.nfc().collect()
}

/// A mod found in the folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mod {
    /// The file or folder name, composed; the name on disk is the last part of `path`.
    pub name: String,
    pub path: PathBuf,
    /// Whether the mod is a folder (else an archive).
    pub folder: bool,
    pub on: bool,
}

impl Mod {
    /// The name the Mods page shows: an archive without its ending.
    pub fn shown(&self) -> &str {
        display(&self.name, self.folder)
    }
}

/// The name of a mod as the player reads it: an archive without its ending.
pub fn display(name: &str, folder: bool) -> &str {
    let lower = name.to_ascii_lowercase();
    let ending = lower.ends_with(".ztd") || lower.ends_with(".zip");
    if ending && !folder {
        &name[..name.len() - ".ztd".len()]
    } else {
        name
    }
}

/// The list of the user folder `user_dir`, as saved; empty if there is none.
pub fn read(user_dir: &Path) -> Vec<Entry> {
    userdir::setting(user_dir, SECTION, KEY).map_or_else(Vec::new, |text| parse(&text))
}

/// The entries of the text of the key. An entry without a sign is on; empty names are dropped and
/// a name that comes twice keeps its first place.
pub(crate) fn parse(text: &str) -> Vec<Entry> {
    let mut seen = HashSet::new();
    text.split(SEPARATOR)
        .filter_map(|entry| {
            let (on, name) = match entry.split_at_checked(1) {
                Some(("+", name)) => (true, name),
                Some(("-", name)) => (false, name),
                _ => (true, entry),
            };
            (!name.is_empty() && seen.insert(name.to_string())).then(|| Entry {
                name: name.to_string(),
                on,
            })
        })
        .collect()
}

fn format(entries: &[Entry]) -> String {
    let sign = |on| if on { '+' } else { '-' };
    entries
        .iter()
        .map(|e| format!("{}{}", sign(e.on), e.name))
        .collect::<Vec<_>>()
        .join(&SEPARATOR.to_string())
}

/// Saves `shown`, the mods in the order the player chose, into the list of `user_dir`. The listed
/// mods that are not in `shown` (gone from the folder) stay after the same mod as before.
pub fn write(user_dir: &Path, shown: &[Mod]) -> Result<(), String> {
    let saved = read(user_dir);
    let names: HashSet<&str> = shown.iter().map(|m| m.name.as_str()).collect();
    // The gone entries by the mod that comes before them in the saved list (none: at the start).
    let mut gone: HashMap<Option<String>, Vec<&Entry>> = HashMap::new();
    let mut before = None;
    for entry in &saved {
        let key = composed(&entry.name);
        if names.contains(key.as_str()) {
            before = Some(key);
        } else {
            gone.entry(before.clone()).or_default().push(entry);
        }
    }
    let mut out: Vec<Entry> = gone.remove(&None).into_iter().flatten().cloned().collect();
    for m in shown {
        out.push(Entry {
            name: m.name.clone(),
            on: m.on,
        });
        out.extend(
            gone.remove(&Some(m.name.clone()))
                .into_iter()
                .flatten()
                .cloned(),
        );
    }
    userdir::save(user_dir, SECTION, KEY, &format(&out))
}

/// Whether a file name can be kept in the list: no separator or control character, no space at
/// either end (the settings file would not give it back as written).
pub fn listable(name: &str) -> bool {
    !name.contains(SEPARATOR)
        && !name.contains(char::is_control)
        && name == name.trim_matches(char::is_whitespace)
}

/// Takes `name` out of the saved list of `user_dir`, for a mod that was removed from the folder: a
/// mod added again later starts as a new one. A name that is not listed changes nothing.
pub fn forget(user_dir: &Path, name: &str) -> Result<(), String> {
    let mut entries = read(user_dir);
    let before = entries.len();
    let name = composed(name);
    entries.retain(|entry| composed(&entry.name) != name);
    if entries.len() == before {
        return Ok(());
    }
    userdir::save(user_dir, SECTION, KEY, &format(&entries))
}

/// The mods in `dir`, ordered and switched by `saved`. A folder that does not exist has none. What
/// cannot be used is left out with a line in `warnings`.
pub fn list(dir: &Path, saved: &[Entry], warnings: &mut Vec<String>) -> Vec<Mod> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            warnings.push(format!(
                "cannot read the mods folder {}: {e}",
                dir.display()
            ));
            return Vec::new();
        }
    };
    let mut found: BTreeMap<String, Mod> = BTreeMap::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(disk) = entry.file_name().into_string() else {
            // A name that is not text cannot be kept in the settings file.
            continue;
        };
        let name = composed(&disk);
        if name.starts_with('.') {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        // The type of the target: a link to a folder of mods is a mod.
        let (folder, archive) = match std::fs::metadata(&path) {
            Ok(m) => (
                m.is_dir(),
                m.is_file() && (lower.ends_with(".ztd") || lower.ends_with(".zip")),
            ),
            Err(_) => continue,
        };
        if !folder && !archive {
            continue;
        }
        if !listable(&name) {
            warnings.push(format!(
                "mod {name} is left out: its name cannot be kept in the list"
            ));
            continue;
        }
        // Two names that compose to the same one (a system that tells them apart): the first
        // by name on disk is the mod, whatever order the system lists them in.
        let taken = found
            .get(&name)
            .is_some_and(|m| file_name_of(&m.path) <= disk.as_str());
        if !taken {
            let key = name.clone();
            let m = Mod {
                name,
                path,
                folder,
                on: true,
            };
            found.insert(key, m);
        }
    }
    let mut mods = Vec::new();
    for entry in saved {
        if let Some(mut m) = found.remove(&composed(&entry.name)) {
            m.on = entry.on;
            mods.push(m);
        }
    }
    mods.extend(found.into_values());
    mods
}

/// The last part of `path` as text.
fn file_name_of(path: &Path) -> &str {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
}

/// The paths of the mods that are on, in order: what `Vfs::open_with` takes.
pub fn enabled(mods: &[Mod]) -> Vec<PathBuf> {
    mods.iter()
        .filter(|m| m.on)
        .map(|m| m.path.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::TempDir;

    fn entry(text: &str) -> Entry {
        parse(text).remove(0)
    }

    fn names(mods: &[Mod]) -> Vec<(&str, bool)> {
        mods.iter().map(|m| (m.name.as_str(), m.on)).collect()
    }

    /// A folder with a few archives and folders, and things that are no mods.
    fn folder() -> TempDir {
        let dir = TempDir::new("mods-list");
        for file in [
            "b.ztd",
            "A.ZIP",
            "c.ztd",
            ".hidden.ztd",
            "notes.txt",
            "d.rar",
        ] {
            dir.write(file, b"x");
        }
        dir.write("Folder/animals/x.ai", b"x");
        dir.write(".cache/animals/x.ai", b"x");
        dir
    }

    #[test]
    fn the_list_is_read_and_written_as_signs_and_names() {
        assert_eq!(
            parse("+a.ztd|-Old Lions|c|+a.ztd||+|-"),
            vec![
                Entry {
                    name: "a.ztd".into(),
                    on: true
                },
                Entry {
                    name: "Old Lions".into(),
                    on: false
                },
                Entry {
                    name: "c".into(),
                    on: true
                },
            ]
        );
        assert!(parse("").is_empty());
        assert!(!entry("-x").on && entry("+x").on && entry("x").on);
        let both = [entry("+a"), entry("-b c")];
        assert_eq!(format(&both), "+a|-b c");
    }

    #[test]
    fn mods_are_archives_and_folders_in_the_order_of_the_list() {
        let dir = folder();
        let mut warnings = Vec::new();
        // Nothing listed: all on, in name order; hidden names and other files are no mods.
        let all = list(&dir.0, &[], &mut warnings);
        assert_eq!(
            names(&all),
            [
                ("A.ZIP", true),
                ("Folder", true),
                ("b.ztd", true),
                ("c.ztd", true)
            ]
        );
        assert!(all[1].folder && !all[0].folder);
        // Listed ones first in the player's order and state, a gone one is ignored, the others
        // follow in name order and are on.
        let saved = parse("-c.ztd|+gone.ztd|+Folder");
        let got = list(&dir.0, &saved, &mut warnings);
        assert_eq!(
            names(&got),
            [
                ("c.ztd", false),
                ("Folder", true),
                ("A.ZIP", true),
                ("b.ztd", true)
            ]
        );
        assert!(warnings.is_empty());
        let on: Vec<_> = enabled(&got)
            .iter()
            .map(|p| p.file_name().unwrap().to_owned())
            .collect();
        assert_eq!(on, ["Folder", "A.ZIP", "b.ztd"]);
        // No folder, no mods and no warning.
        assert!(list(&dir.0.join("none"), &saved, &mut warnings).is_empty());
        assert!(warnings.is_empty());
    }

    #[test]
    fn the_mods_page_shows_an_archive_without_its_ending_and_a_folder_as_it_is() {
        assert_eq!(display("Zebras.ztd", false), "Zebras");
        assert_eq!(display("Tanks.ZIP", false), "Tanks");
        assert_eq!(display("Old Lions", true), "Old Lions");
        assert_eq!(display("Folder.ztd", true), "Folder.ztd");
        assert_eq!(display("x", false), "x");
    }

    #[test]
    fn only_a_name_the_settings_file_gives_back_as_written_can_be_listed() {
        assert!(listable("Old Lions.ztd") && listable("a b"));
        for bad in ["a|b.ztd", "a\tb", "a\nb", " a", "a ", "\u{a0}a"] {
            assert!(!listable(bad), "{bad:?}");
        }
    }

    // Windows cannot make a file named with `|`.
    #[cfg(unix)]
    #[test]
    fn a_name_that_the_list_cannot_hold_is_left_out_with_a_warning() {
        let dir = TempDir::new("mods-names");
        dir.write("a|b.ztd", b"x");
        dir.write("ok.ztd", b"x");
        let mut warnings = Vec::new();
        let got = list(&dir.0, &[], &mut warnings);
        assert_eq!(names(&got), [("ok.ztd", true)]);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("a|b.ztd"), "{warnings:?}");
    }

    #[test]
    fn the_saved_list_keeps_the_place_of_a_mod_that_is_gone() {
        let user = TempDir::new("mods-user");
        let dir = folder();
        userdir::save(&user.0, SECTION, KEY, "-gone1|+c.ztd|-gone2|+b.ztd|-gone3").unwrap();
        let mut warnings = Vec::new();
        let mut shown = list(&dir.0, &read(&user.0), &mut warnings);
        assert_eq!(
            names(&shown),
            [
                ("c.ztd", true),
                ("b.ztd", true),
                ("A.ZIP", true),
                ("Folder", true)
            ]
        );
        // The player puts b.ztd first and switches it off.
        shown.swap(0, 1);
        shown[0].on = false;
        write(&user.0, &shown).unwrap();
        assert_eq!(
            userdir::setting(&user.0, SECTION, KEY).unwrap(),
            "-gone1|-b.ztd|-gone3|+c.ztd|-gone2|+A.ZIP|+Folder"
        );
        // Written and read again, the same mods in the same order; the gone ones are still there.
        assert_eq!(
            names(&list(&dir.0, &read(&user.0), &mut warnings)),
            names(&shown)
        );
        assert_eq!(read(&user.0).len(), 7);
    }

    // "tres" with its accent: apart (as macOS gives it) and composed.
    const APART: &str = "tre\u{301}s.ztd";
    const TOGETHER: &str = "tr\u{e9}s.ztd";

    #[test]
    fn a_name_is_composed_and_found_whichever_form_the_disk_and_the_list_hold() {
        // Written as an earlier version did: the form of the disk. Composed on disk too.
        for (on_disk, saved) in [
            (APART, APART),
            (APART, TOGETHER),
            (TOGETHER, APART),
            (TOGETHER, TOGETHER),
        ] {
            let (dir, user) = (TempDir::new("mods-nfc"), TempDir::new("mods-nfc-user"));
            let saved = format!("-{saved}|+b.ztd");
            userdir::save(&user.0, SECTION, KEY, &saved).unwrap();
            dir.write(on_disk, b"x");
            dir.write("b.ztd", b"x");
            let mut warnings = Vec::new();
            let mut got = list(&dir.0, &read(&user.0), &mut warnings);
            assert_eq!(
                names(&got),
                [(TOGETHER, false), ("b.ztd", true)],
                "{on_disk:?}"
            );
            assert_eq!(got[0].shown(), "tr\u{e9}s");
            // The path is the file as it is on disk.
            assert_eq!(got[0].path.file_name().unwrap(), on_disk);
            assert!(warnings.is_empty());
            // Written back, the list holds the composed name once and still matches.
            got[0].on = true;
            write(&user.0, &got).unwrap();
            assert_eq!(
                userdir::setting(&user.0, SECTION, KEY).unwrap(),
                format!("+{TOGETHER}|+b.ztd")
            );
            assert_eq!(
                names(&list(&dir.0, &read(&user.0), &mut warnings)),
                names(&got)
            );
            // A gone entry in the form of the old version keeps its place; forgetting takes it
            // out by either form.
            userdir::save(&user.0, SECTION, KEY, &format!("+{APART}|-gone|+b.ztd")).unwrap();
            std::fs::remove_file(dir.0.join(on_disk)).unwrap();
            write(&user.0, &list(&dir.0, &read(&user.0), &mut warnings)).unwrap();
            assert_eq!(
                userdir::setting(&user.0, SECTION, KEY).unwrap(),
                format!("+{APART}|-gone|+b.ztd")
            );
            forget(&user.0, TOGETHER).unwrap();
            assert_eq!(
                userdir::setting(&user.0, SECTION, KEY).unwrap(),
                "-gone|+b.ztd"
            );
        }
    }

    #[test]
    fn a_missing_empty_or_damaged_setting_lists_nothing() {
        let user = TempDir::new("mods-none");
        assert!(read(&user.0).is_empty());
        assert!(read(&user.0.join("no such folder")).is_empty());
        userdir::save(&user.0, SECTION, KEY, "").unwrap();
        assert!(read(&user.0).is_empty());
        userdir::save(&user.0, SECTION, KEY, "|||").unwrap();
        assert!(read(&user.0).is_empty());
    }
}
