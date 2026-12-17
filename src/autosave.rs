//! The enhanced profile's autosaves and crash recovery. While a zoo is played, it is saved at a
//! month end every `[RustyZoo] autosaveMonths` months of the game (1 when missing, never when 0 or
//! less) into `Autosave` in the saved games folder, as `<zoo name> YYYY-MM-DD HH.MM.zoo` in local
//! time; only the newest [`KEEP`] of a zoo name stay, and those files are the only ones this
//! removes. A marker file in the settings folder says a game is being played: it is written when
//! one starts and removed at a return to the menu or a clean exit, so one found at the start means
//! the last run ended badly, and the main menu then offers the newest autosave. The iCloud sync
//! mirrors only the files at the top of the saved games folder: neither is synced.

use std::path::{Path, PathBuf};

use crate::config::Config;
use crate::timing::ini_whole;

/// The setting of the interval, in the section of the profile.
pub const KEY: &str = "autosaveMonths";
/// The folder of the autosaves, in the saved games folder.
pub const FOLDER: &str = "Autosave";
/// The marker of a game being played, in the settings folder.
const MARKER: &str = "playing";
/// How many autosaves of a zoo name are kept.
pub const KEEP: usize = 3;
/// The length of the date and time of a file name, `YYYY-MM-DD HH.MM`.
const STAMP: usize = 16;

/// The autosaves of a run and its marker.
pub(crate) struct Autosave {
    /// Months between two autosaves; 0: none.
    every: u32,
    /// Month ends since the last autosave or the start of the game.
    months: u32,
    pub(crate) folder: PathBuf,
    marker: PathBuf,
    playing: bool,
    /// The newest autosave, when the marker of the last run was found, until a game starts.
    pub(crate) recover: Option<PathBuf>,
}

impl Autosave {
    /// The autosaves of the settings `ini`, with the marker in the settings folder `user` and the
    /// autosaves in the saved games folder `saved`. A marker left by the last run offers the
    /// newest autosave.
    pub(crate) fn new(ini: &Config, user: &Path, saved: &Path) -> Autosave {
        let marker = user.join(MARKER);
        let folder = saved.join(FOLDER);
        let recover = marker.is_file().then(|| newest(&folder)).flatten();
        Autosave {
            every: months(ini),
            months: 0,
            folder,
            marker,
            playing: false,
            recover,
        }
    }

    /// A month of the game ended: whether this one saves.
    pub(crate) fn month_ended(&mut self) -> bool {
        if self.every == 0 {
            return false;
        }
        self.months += 1;
        let due = self.months >= self.every;
        if due {
            self.months = 0;
        }
        due
    }

    /// Whether a game is played now. When that changes, the months count again from 0 and the
    /// marker is written (a game started: the recovery is no longer offered) or removed. Whether
    /// it changed. A marker that cannot be written or removed is a warning.
    pub(crate) fn playing(&mut self, on: bool) -> bool {
        if on == self.playing {
            return false;
        }
        (self.playing, self.months) = (on, 0);
        let done = if on {
            self.recover = None;
            let dir = self.marker.parent().unwrap_or(Path::new("."));
            std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&self.marker, b""))
        } else {
            match std::fs::remove_file(&self.marker) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                done => done,
            }
        };
        if let Err(e) = done {
            crate::logln!("rustyzoo: warning: {}: {e}", self.marker.display());
        }
        true
    }
}

/// `[RustyZoo] autosaveMonths` of `ini`: 1 when missing or not a number, 0 (never) for 0 or less.
pub(crate) fn months(ini: &Config) -> u32 {
    ini_whole(ini, crate::profile::SECTION, KEY).map_or(1, |n| n.max(0) as u32)
}

/// The zoo name as part of a file name: the characters no system takes are `_`, spaces and dots
/// at the ends go, an empty name is `Zoo`, and the name is at most 64 characters.
fn clean(zoo: &str) -> String {
    let bad = |c: char| c.is_control() || r#"/\:*?"<>|"#.contains(c);
    let name: String = zoo.chars().take(64).map(|c| if bad(c) { '_' } else { c }).collect();
    let name = name.trim_matches([' ', '.']);
    if name.is_empty() { "Zoo" } else { name }.to_string()
}

/// The file name of the autosave of the zoo `zoo` at `stamp` (`YYYY-MM-DD HH.MM`).
pub(crate) fn file_name(zoo: &str, stamp: &str) -> String {
    format!("{} {stamp}.zoo", clean(zoo))
}

/// The zoo name and the stamp of the file name `file` of an autosave; `None` for any other name.
fn slot(file: &str) -> Option<(&str, &str)> {
    let base = file.strip_suffix(".zoo")?;
    let split = base.len().checked_sub(STAMP + 1)?;
    let (zoo, stamp) = (base.get(..split)?, base.get(split + 1..)?);
    let shape = stamp.bytes().enumerate().all(|(i, b)| match i {
        4 | 7 => b == b'-',
        10 => b == b' ',
        13 => b == b'.',
        _ => b.is_ascii_digit(),
    });
    (base.as_bytes()[split] == b' ' && shape && !zoo.is_empty()).then_some((zoo, stamp))
}

/// The autosaves of `folder`: (zoo name, stamp, file name), files only.
fn slots(folder: &Path) -> Vec<(String, String, String)> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let files = entries.filter(|e| e.file_type().is_ok_and(|t| t.is_file()));
    let names = files.filter_map(|e| e.file_name().into_string().ok());
    let found = names.filter_map(|n| slot(&n).map(|(z, s)| (z.to_string(), s.to_string(), n.clone())));
    found.collect()
}

/// The newest autosave of `folder`, of any zoo, by its stamp.
fn newest(folder: &Path) -> Option<PathBuf> {
    let newest = slots(folder).into_iter().max_by(|a, b| a.1.cmp(&b.1));
    newest.map(|(_, _, file)| folder.join(file))
}

/// Removes the autosaves of the zoo `zoo` in `folder` but the newest [`KEEP`]; no other file. A
/// file that cannot be removed is a warning.
pub(crate) fn prune(folder: &Path, zoo: &str) {
    let zoo = clean(zoo);
    let mut own: Vec<_> = slots(folder).into_iter().filter(|s| s.0 == zoo).collect();
    own.sort_by(|a, b| b.1.cmp(&a.1));
    for (_, _, file) in own.into_iter().skip(KEEP) {
        let path = folder.join(file);
        if let Err(e) = std::fs::remove_file(&path) {
            crate::logln!("rustyzoo: warning: {}: {e}", path.display());
        }
    }
}

/// The local date and time as `YYYY-MM-DD HH.MM`, or `None` when the system does not say.
pub(crate) fn stamp() -> Option<String> {
    use sdl3::sys::time::{SDL_DateTime, SDL_GetCurrentTime, SDL_TimeToDateTime};
    let mut ticks = 0;
    let mut dt = SDL_DateTime::default();
    // SAFETY: both calls only write the values they are given.
    let read = unsafe { SDL_GetCurrentTime(&mut ticks) && SDL_TimeToDateTime(ticks, &mut dt, true) };
    read.then(|| {
        let (y, mo, d, h, mi) = (dt.year, dt.month, dt.day, dt.hour, dt.minute);
        format!("{y:04}-{mo:02}-{d:02} {h:02}.{mi:02}")
    })
}

#[cfg(test)]
mod tests;
