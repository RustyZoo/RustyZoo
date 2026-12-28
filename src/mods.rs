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
//! A mod that is in the folder and not in the list is on, after the listed ones, in name order. A
//! listed mod that is gone from the folder is ignored but keeps its place in the list, so that a
//! mod that is put back finds its place and its state. A name that is listed twice counts once.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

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

/// A mod found in the folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mod {
    /// The file or folder name.
    pub name: String,
    pub path: PathBuf,
    /// Whether the mod is a folder (else an archive).
    pub folder: bool,
    pub on: bool,
}

/// The list of the user folder `user_dir`, as saved; empty if there is none.
pub fn read(user_dir: &Path) -> Vec<Entry> {
    userdir::setting(user_dir, SECTION, KEY).map_or_else(Vec::new, |text| parse(&text))
}

/// The entries of the text of the key. An entry without a sign is on; empty names are dropped and
/// a name that comes twice keeps its first place.
fn parse(text: &str) -> Vec<Entry> {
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
    let mut gone: HashMap<Option<&str>, Vec<&Entry>> = HashMap::new();
    let mut before = None;
    for entry in &saved {
        if names.contains(entry.name.as_str()) {
            before = Some(entry.name.as_str());
        } else {
            gone.entry(before).or_default().push(entry);
        }
    }
    let mut out: Vec<Entry> = gone.remove(&None).into_iter().flatten().cloned().collect();
    for m in shown {
        out.push(Entry {
            name: m.name.clone(),
            on: m.on,
        });
        out.extend(gone.remove(&Some(m.name.as_str())).into_iter().flatten().cloned());
    }
    userdir::save(user_dir, SECTION, KEY, &format(&out))
}

/// Whether a file name can be kept in the list: no separator or control character, no space at
/// either end (the settings file would not give it back as written).
fn listable(name: &str) -> bool {
    !name.contains(SEPARATOR)
        && !name.contains(char::is_control)
        && name == name.trim_matches(char::is_whitespace)
}

/// The mods in `dir`, ordered and switched by `saved`. A folder that does not exist has none. What
/// cannot be used is left out with a line in `warnings`.
pub fn list(dir: &Path, saved: &[Entry], warnings: &mut Vec<String>) -> Vec<Mod> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            warnings.push(format!("cannot read the mods folder {}: {e}", dir.display()));
            return Vec::new();
        }
    };
    let mut found: HashMap<String, Mod> = HashMap::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(name) = entry.file_name().into_string() else {
            // A name that is not text cannot be kept in the settings file.
            continue;
        };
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
            warnings.push(format!("mod {name} is left out: its name cannot be kept in the list"));
            continue;
        }
        found.insert(
            name.clone(),
            Mod {
                name,
                path,
                folder,
                on: true,
            },
        );
    }
    let mut mods = Vec::new();
    for entry in saved {
        if let Some(mut m) = found.remove(&entry.name) {
            m.on = entry.on;
            mods.push(m);
        }
    }
    let mut rest: Vec<Mod> = found.into_values().collect();
    rest.sort_by(|a, b| a.name.cmp(&b.name));
    mods.extend(rest);
    mods
}

/// The paths of the mods that are on, in order: what `Vfs::open_with` takes.
pub fn enabled(mods: &[Mod]) -> Vec<PathBuf> {
    mods.iter().filter(|m| m.on).map(|m| m.path.clone()).collect()
}
