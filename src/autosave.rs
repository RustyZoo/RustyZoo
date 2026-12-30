//! The enhanced profile's autosaves and crash recovery. While a zoo is played, it is saved at a
//! month end every `[RustyZoo] autosaveMonths` months of the game (1 when missing, never when 0 or
//! less) into `Autosave` in the saved games folder, as `<zoo name> YYYY-MM-DD HH.MM.zoo` in local
//! time; only the newest [`KEEP`] of a zoo name stay, the one just written always among them, and
//! those files are the only ones this removes. A marker file of each process in the settings
//! folder says a game is being played: it is written, and locked, when one starts and removed at a
//! return to the menu or a clean exit. The system frees the lock when a process ends, so a marker
//! that nobody holds means that run ended badly, and the main menu then offers the newest
//! autosave; one held by another running game is not stale. The iCloud sync mirrors only the
//! files at the top of the saved games folder: neither is synced.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::config::Config;
use crate::timing::ini_whole;

/// The setting of the interval, in the section of the profile.
pub const KEY: &str = "autosaveMonths";
/// The folder of the autosaves, in the saved games folder.
pub const FOLDER: &str = "Autosave";
/// The start of the name of the marker of a game being played, in the settings folder.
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
    /// The settings folder, where the markers are.
    user: PathBuf,
    /// The marker of this run and its open file, which holds the lock, while a game is played.
    marker: Option<(PathBuf, File)>,
    playing: bool,
    /// The local date and time as `YYYY-MM-DD HH.MM`, or `None` when the system does not say.
    pub(crate) clock: fn() -> Option<String>,
    /// The newest autosave, when the marker of the last run was found, until a game starts.
    pub(crate) recover: Option<PathBuf>,
}

impl Autosave {
    /// The autosaves of the settings `ini`, with the marker in the settings folder `user` and the
    /// autosaves in the saved games folder `saved`, named by the time `clock` gives. A marker left
    /// by the last run offers the newest autosave.
    pub(crate) fn new(
        ini: &Config,
        user: &Path,
        saved: &Path,
        clock: fn() -> Option<String>,
    ) -> Autosave {
        let folder = saved.join(FOLDER);
        let recover = if stale(user).is_empty() {
            None
        } else {
            newest(&folder)
        };
        Autosave {
            every: months(ini),
            months: 0,
            folder,
            user: user.to_path_buf(),
            marker: None,
            playing: false,
            clock,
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
            self.mark()
        } else {
            // Removed before the lock is released, so no start sees it stale in between.
            self.marker
                .take()
                .map_or(Ok(()), |(path, _file)| match std::fs::remove_file(&path) {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                    done => done,
                })
        };
        if let Err(e) = done {
            crate::logln!("rustyzoo: warning: {}: {e}", self.user.display());
        }
        true
    }
}

impl Autosave {
    /// Removes the stale markers, then writes and locks the marker of this run.
    fn mark(&mut self) -> std::io::Result<()> {
        static RUNS: AtomicU32 = AtomicU32::new(0);
        std::fs::create_dir_all(&self.user)?;
        for old in stale(&self.user) {
            let _ = std::fs::remove_file(old);
        }
        let id = format!(
            "{}-{}",
            std::process::id(),
            RUNS.fetch_add(1, Ordering::Relaxed)
        );
        let path = self.user.join(format!("{MARKER}-{id}"));
        // Locked under a name no start looks at, then renamed: the marker is never seen unlocked.
        let temp = self.user.join(format!(".{MARKER}-{id}.tmp"));
        let file = File::create(&temp)?;
        let done = file
            .try_lock()
            .map_err(std::io::Error::other)
            .and_then(|()| std::fs::rename(&temp, &path));
        if let Err(e) = done {
            let _ = std::fs::remove_file(&temp);
            return Err(e);
        }
        self.marker = Some((path, file));
        Ok(())
    }
}

/// The markers in `user` that no running game holds: the runs that ended badly.
fn stale(user: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(user).into_iter().flatten().flatten();
    let marks = entries.filter(|e| e.file_name().to_string_lossy().starts_with(MARKER));
    let marks = marks.map(|e| e.path()).filter(|p| p.is_file());
    marks
        .filter(|p| File::open(p).is_ok_and(|f| f.try_lock_shared().is_ok()))
        .collect()
}

/// `[RustyZoo] autosaveMonths` of `ini`: 1 when missing or not a number, 0 (never) for 0 or less.
pub fn months(ini: &Config) -> u32 {
    ini_whole(ini, crate::profile::SECTION, KEY).map_or(1, |n| n.max(0) as u32)
}

/// `name` as a file name every system takes: the other characters are `_`.
pub(crate) fn plain(name: &str) -> String {
    let bad = |c: char| c.is_control() || r#"/\:*?"<>|"#.contains(c);
    name.replace(bad, "_")
}

/// The zoo name as part of a file name: the characters no system takes are `_`, spaces and dots
/// at the ends go, an empty name is `Zoo`, and the name is at most 64 characters.
fn clean(zoo: &str) -> String {
    let name = plain(&zoo.chars().take(64).collect::<String>());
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
    let found =
        names.filter_map(|n| slot(&n).map(|(z, s)| (z.to_string(), s.to_string(), n.clone())));
    found.collect()
}

/// The autosave of `folder`, of any zoo, written last (the stamp breaks a tie): the clock may
/// have gone back, so the stamp alone can name an older file.
fn newest(folder: &Path) -> Option<PathBuf> {
    let written = |file: &str| {
        let meta = std::fs::metadata(folder.join(file));
        meta.and_then(|m| m.modified())
            .unwrap_or(std::time::UNIX_EPOCH)
    };
    let newest = slots(folder)
        .into_iter()
        .max_by_key(|(_, stamp, file)| (written(file), stamp.clone()));
    newest.map(|(_, _, file)| folder.join(file))
}

/// Removes the autosaves of the zoo `zoo` in `folder` but the file `written`, just written, and the
/// newest [`KEEP`] - 1 others; no other file. A file that cannot be removed is a warning.
pub(crate) fn prune(folder: &Path, zoo: &str, written: &str) {
    let zoo = clean(zoo);
    let mut own: Vec<_> = slots(folder)
        .into_iter()
        .filter(|s| s.0 == zoo && s.2 != written)
        .collect();
    own.sort_by(|a, b| b.1.cmp(&a.1));
    for (_, _, file) in own.into_iter().skip(KEEP - 1) {
        let path = folder.join(file);
        if let Err(e) = std::fs::remove_file(&path) {
            crate::logln!("rustyzoo: warning: {}: {e}", path.display());
        }
    }
}

#[cfg(test)]
mod tests;
