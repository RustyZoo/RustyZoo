//! A zoo opened without some of its mods: the box that tells the player, and the copy of the old
//! file made before the first save over it, so that putting the mods back still brings the zoo back.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use super::*;
use crate::zoo::{Kind, Missing};

/// What a run keeps about a zoo that was read without all its content.
#[derive(Default)]
pub(super) struct Notes {
    /// The clock of a player's window, which gives the local date and time; the game then tells
    /// the player in a box. None in a run with no player: the standard error gets one line.
    clock: Option<fn() -> Option<String>>,
    /// The file the zoo was read from, until its copy is made.
    pub(super) old: Option<PathBuf>,
}

/// How many copies of one file one day can have.
const COPIES: u32 = 99;
/// How much of the zoo's file name a copy keeps, so that its name still fits.
const STEM: usize = 120;

/// The name of each kind, one and many, in English and in French.
const LABELS: [[&str; 4]; 9] = [
    ["animal", "animals", "animal", "animaux"],
    ["building", "buildings", "bâtiment", "bâtiments"],
    [
        "scenery item",
        "scenery items",
        "élément de décor",
        "éléments de décor",
    ],
    ["fence", "fences", "clôture", "clôtures"],
    ["path", "paths", "chemin", "chemins"],
    ["guest", "guests", "visiteur", "visiteurs"],
    ["staff member", "staff members", "employé", "employés"],
    [
        "other thing",
        "other things",
        "autre élément",
        "autres éléments",
    ],
    [
        "ground tile",
        "ground tiles",
        "case de terrain",
        "cases de terrain",
    ],
];

/// The first three kinds that are missing, as "7 animals", and whether more kinds follow.
fn parts(missing: &Missing, fr: bool) -> (Vec<String>, bool) {
    let counts = Kind::ALL
        .iter()
        .map(|k| missing.count(*k))
        .chain([missing.ground_tiles()]);
    let named: Vec<String> = counts
        .zip(LABELS)
        .filter(|(n, _)| *n > 0)
        .map(|(n, l)| {
            let label = l[usize::from(n != 1) + 2 * usize::from(fr)];
            format!("{n} {label}")
        })
        .collect();
    let more = named.len() > 3;
    (named.into_iter().take(3).collect(), more)
}

/// The text of the box: how many things are missing, the first kinds, and what to do. `copy` is
/// whether the old file will be kept.
pub(super) fn box_text(missing: &Missing, fr: bool, copy: bool) -> String {
    let total = missing.total();
    let (list, more) = parts(missing, fr);
    let (last, others) = if fr {
        ("et", "d'autres")
    } else {
        ("and", "more")
    };
    let list = match (list.as_slice(), more) {
        (all, true) => format!("{} {last} {others}", all.join(", ")),
        ([a, b, c], false) => format!("{a}, {b} {last} {c}"),
        ([a, b], false) => format!("{a} {last} {b}"),
        (all, false) => all.join(", "),
    };
    let one = total == 1;
    let mut text = match (fr, one) {
        (false, true) => format!(
            "This zoo uses a mod that is not here. 1 thing is missing: {list}. \
             Put the mod back before you save, or it is lost."
        ),
        (false, false) => format!(
            "This zoo uses mods that are not here. {total} things are missing: {list}. \
             Put the mods back before you save, or they are lost."
        ),
        (true, true) => format!(
            "Ce zoo utilise un mod qui n'est pas là. Il manque 1 élément : {list}. \
             Remettez le mod avant de sauvegarder, sinon il est perdu."
        ),
        (true, false) => format!(
            "Ce zoo utilise des mods qui ne sont pas là. Il manque {total} éléments : {list}. \
             Remettez les mods avant de sauvegarder, sinon ils sont perdus."
        ),
    };
    if copy {
        text += if fr {
            " L'ancien fichier sera gardé en copie."
        } else {
            " The old file will be kept as a copy."
        };
    }
    text
}

/// What the player reads when the old file cannot be copied and the save stops.
const NO_COPY: (&str, &str) = (
    "The old file could not be copied, so the zoo was not saved. Save it under another name.",
    "L'ancien fichier n'a pas pu être copié, alors le zoo n'a pas été sauvegardé. \
     Sauvegardez-le sous un autre nom.",
);

/// What the player reads when a scenario file the zoo needs is not there.
pub(super) fn scenario_text(file: &str, fr: bool) -> String {
    match fr {
        true => format!(
            "Ce zoo a besoin du fichier {file}, qui n'est pas là. Il manque probablement un mod."
        ),
        false => {
            format!("This zoo needs the file {file}, which is not here. A mod is probably missing.")
        }
    }
}

/// Copies the file `old` beside itself, as `<name> (before <date>).zoo` (`word` is the English or
/// French "before"; `.zoo` is the file's own extension), and gives the copy's path. A name that is
/// taken by another file gets ` 2`, ` 3`... after the date; one taken by a file with the same
/// bytes is that copy already. No file is ever written over. None when `old` is gone.
fn keep_copy(old: &Path, word: &str, date: &str) -> Result<Option<PathBuf>, String> {
    let bytes = match fs::read(old) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let dir = old.parent().unwrap_or(Path::new(""));
    let stem = old
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let stem: String = stem.chars().take(STEM).collect();
    for n in 1..=COPIES {
        let tag = if n == 1 {
            format!("{word} {date}")
        } else {
            format!("{word} {date} {n}")
        };
        let to = dir.join(format!("{stem} ({tag}).zoo"));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&to)
        {
            Ok(mut file) => {
                let done = file.write_all(&bytes).and_then(|()| file.sync_all());
                drop(file);
                if let Err(e) = done {
                    let _ = fs::remove_file(&to);
                    return Err(e.to_string());
                }
                return Ok(Some(to));
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                if fs::read(&to).is_ok_and(|have| have == bytes) {
                    return Ok(Some(to));
                }
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    Err(format!("{COPIES} copies of this day exist already"))
}

/// Whether two paths name one file (a path that does not exist is only itself).
fn same_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// The date of today in UTC, `YYYY-MM-DD`, for a run with no local clock.
fn utc_date() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (y, m, d) = crate::savesync::civil(secs / 86400);
    format!("{y:04}-{m:02}-{d:02}")
}

impl App<'_> {
    /// The window of a player: a zoo read without all its content is told in a box, and the date of
    /// the copy of its old file is the local one `clock` gives (`YYYY-MM-DD HH.MM`).
    pub fn tell_missing(&mut self, clock: fn() -> Option<String>) {
        self.notes.clock = Some(clock);
    }

    /// The saved game of `path` was read: when it lacks content, the player is told (the standard
    /// error gets a line in a run with no player), and the file is kept for the copy.
    pub(super) fn read_without(&mut self, path: &Path, lost: Missing) {
        if lost.is_empty() {
            return;
        }
        let what = path.display().to_string();
        self.notes.old = Some(path.to_path_buf());
        if self.notes.clock.is_none() {
            return lost.line(&what).iter().for_each(|l| crate::sayln!("{l}"));
        }
        lost.say(&what);
        let fr = crate::bugreport::french(self.renderer.vfs().root());
        self.say(&box_text(&lost, fr, true));
    }

    /// Before the file the zoo was read from is written over: its copy is made, once. An error
    /// is what the player reads; the save must not go on.
    pub(super) fn keep_old(&mut self, path: &Path) -> Result<(), String> {
        let Some(old) = self.notes.old.as_deref().filter(|old| same_file(old, path)) else {
            return Ok(());
        };
        let fr = crate::bugreport::french(self.renderer.vfs().root());
        let date = self
            .notes
            .clock
            .and_then(|c| c())
            .and_then(|t| t.get(..10).map(str::to_string));
        let date = date.unwrap_or_else(utc_date);
        match keep_copy(old, if fr { "avant" } else { "before" }, &date) {
            Ok(copy) => {
                if let Some(copy) = copy {
                    crate::sayln!("rustyzoo: the old file is kept as {}", copy.display());
                }
                self.notes.old = None;
                Ok(())
            }
            Err(why) => {
                crate::logln!("rustyzoo: warning: copy of {}: {why}", old.display());
                Err((if fr { NO_COPY.1 } else { NO_COPY.0 }).to_string())
            }
        }
    }
}

#[cfg(test)]
mod tests;
