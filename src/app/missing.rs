//! A zoo opened without some of its mods: the box that tells the player, and the copy of the old
//! file made before the first save over it, so that putting the mods back still brings the zoo back.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use super::*;
use crate::zoo::Missing;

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

/// How many names the box shows, and how much room they may take together, in the unit of
/// [`width`]: a box holds three lines and never scrolls, so a long name is cut at its end. The room
/// is what three names of the widest letters leave in the French text with a six-digit count.
const SHOWN: usize = 3;
const ROOM: usize = 44;
/// The room of the names in the box of kept things, whose text is longer: with three of the widest
/// names and a six-digit count it fits in both languages at this room and not at [`ROOM`].
const KEPT_ROOM: usize = 32;
/// The room in the message of a missing scenario file, which says more before the names: one name,
/// then how many more.
const SCENARIO_ROOM: usize = 16;

/// How wide `c` is in the font of the box: a thin letter 1, a capital 3, `W`, `M` and `m` 4, most 2.
fn width(c: char) -> usize {
    match c {
        'W' | 'M' | 'm' | 'w' | '@' | '%' => 4,
        'I' | 'i' | 'l' | 'j' | 't' | 'f' | 'r' | '.' | ',' | ':' | ';' | '\'' | '!' | '|'
        | ' ' | '(' | ')' | '[' | ']' | '-' => 1,
        c if c.is_uppercase() => 3,
        _ => 2,
    }
}

/// `name` for a box: no control character, and cut with `...` when wider than `room`.
fn cut(name: &str, room: usize) -> String {
    let plain: String = name
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let plain = plain.trim();
    if plain.chars().map(width).sum::<usize>() <= room {
        return plain.to_string();
    }
    let (mut kept, mut used) = (String::new(), 0);
    for c in plain.chars() {
        used += width(c);
        if used + 3 > room {
            break;
        }
        kept.push(c);
    }
    format!("{}...", kept.trim_end())
}

/// The names of the mods that are missing, as a short list: three at most, then how many more.
/// Whether the list is one name alone, for the verb.
fn name_list(names: &[String], fr: bool, (most, room): (usize, usize)) -> (String, bool) {
    let shown = names.len().min(most);
    let cut: Vec<String> = (names.iter().take(shown))
        .map(|n| cut(n, room / shown))
        .collect();
    let rest = names.len() - shown;
    let (and, more) = match (fr, rest) {
        (true, 1) => ("et", "1 autre".to_string()),
        (true, n) => ("et", format!("{n} autres")),
        (false, 1) => ("and", "1 more".to_string()),
        (false, n) => ("and", format!("{n} more")),
    };
    let list = match cut.split_last() {
        _ if rest > 0 => format!("{} {and} {more}", cut.join(", ")),
        Some((last, [])) => last.clone(),
        Some((last, head)) => format!("{} {and} {last}", head.join(", ")),
        None => String::new(),
    };
    (list, cut.len() == 1 && rest == 0)
}

/// The text of the box: the missing mods by name when the file names them, the count of things,
/// and what happens when the zoo is saved. The detail is in the log file.
pub(super) fn box_text(n: u32, names: &[String], fr: bool) -> String {
    if names.is_empty() {
        return match (fr, n == 1) {
            (false, true) => "The mod for 1 thing in this zoo is missing. \
                 If you save without it, that thing will be lost."
                .to_string(),
            (false, false) => format!(
                "The mods for {n} things in this zoo are missing. \
                 If you save without them, those things will be lost."
            ),
            (true, true) => "Il manque le mod d'un élément de ce zoo. \
                 Si vous sauvegardez sans lui, cet élément sera perdu."
                .to_string(),
            (true, false) => format!(
                "Il manque les mods de {n} éléments de ce zoo. \
                 Si vous sauvegardez sans eux, ces éléments seront perdus."
            ),
        };
    }
    let (list, one) = name_list(names, fr, (SHOWN, ROOM));
    match (fr, n == 1) {
        (false, true) => format!(
            "{list} {} missing: 1 thing in this zoo will be lost if you save.",
            if one { "is" } else { "are" }
        ),
        (false, false) => format!(
            "{list} {} missing: {n} things in this zoo will be lost if you save.",
            if one { "is" } else { "are" }
        ),
        (true, true) => {
            format!("Il manque {list} : 1 élément de ce zoo sera perdu si vous sauvegardez.")
        }
        (true, false) => {
            format!("Il manque {list} : {n} éléments de ce zoo seront perdus si vous sauvegardez.")
        }
    }
}

/// The text of the box when the records skipped are kept in the save and come back with their
/// mods (mods 28.7 point 1): the missing mods by name when the file names them.
pub(super) fn kept_box_text(n: u32, names: &[String], fr: bool) -> String {
    if names.is_empty() {
        return match (fr, n == 1) {
            (false, true) => "The mod for 1 thing in this zoo is missing. \
                 It is kept and will come back with the mod."
                .to_string(),
            (false, false) => format!(
                "The mods for {n} things in this zoo are missing. \
                 They are kept and will come back with the mods."
            ),
            (true, true) => "Il manque le mod d'un élément de ce zoo. \
                 Il est gardé et reviendra avec le mod."
                .to_string(),
            (true, false) => format!(
                "Il manque les mods de {n} éléments de ce zoo. \
                 Ils sont gardés et reviendront avec les mods."
            ),
        };
    }
    let (list, one) = name_list(names, fr, (SHOWN, KEPT_ROOM));
    let (is, mod_) = (
        if one { "is" } else { "are" },
        if one { "mod" } else { "mods" },
    );
    let with = if one { "le mod" } else { "les mods" };
    match (fr, n == 1) {
        (false, true) => format!(
            "{list} {is} missing: 1 thing in this zoo is kept and will come back with the {mod_}."
        ),
        (false, false) => format!(
            "{list} {is} missing: {n} things in this zoo are kept and will come back with the {mod_}."
        ),
        (true, true) => {
            format!("Il manque {list} : 1 élément de ce zoo est gardé et reviendra avec {with}.")
        }
        (true, false) => format!(
            "Il manque {list} : {n} éléments de ce zoo sont gardés et reviendront avec {with}."
        ),
    }
}

/// The message line when nothing was skipped now and some kept records still wait for a mod
/// (mods 28.7 point 3).
pub(super) fn waiting_text(n: u32, fr: bool) -> String {
    match (fr, n == 1) {
        (false, true) => "1 thing is waiting for a missing mod.".to_string(),
        (false, false) => format!("{n} things are waiting for a missing mod."),
        (true, true) => "1 élément attend un mod manquant.".to_string(),
        (true, false) => format!("{n} éléments attendent un mod manquant."),
    }
}

/// The message line when records came back, and some of them found no room (mods 28.7 point 4).
pub(super) fn back_text(back: u32, no_room: u32, fr: bool) -> String {
    let first = match (fr, back) {
        (_, 0) => String::new(),
        (false, 1) => "1 thing came back with its mod.".to_string(),
        (false, n) => format!("{n} things came back with their mods."),
        (true, 1) => "1 élément est revenu avec son mod.".to_string(),
        (true, n) => format!("{n} éléments sont revenus avec leurs mods."),
    };
    let plain = back == 0;
    let second = match (fr, no_room) {
        (_, 0) => String::new(),
        (false, 1) if plain => "1 thing had no room left.".to_string(),
        (false, n) if plain => format!("{n} things had no room left."),
        (false, n) => format!(" {n} more had no room left."),
        (true, 1) if plain => "1 élément n'avait plus de place.".to_string(),
        (true, n) if plain => format!("{n} éléments n'avaient plus de place."),
        (true, 1) => " 1 autre n'avait plus de place.".to_string(),
        (true, n) => format!(" {n} autres n'avaient plus de place."),
    };
    first + &second
}

/// The message line when the kept records of the file cannot be read (mods 28.7 point 5).
pub(super) fn damaged_text(fr: bool) -> &'static str {
    match fr {
        false => "The things kept from missing mods are damaged and lost.",
        true => "Les éléments gardés des mods manquants sont abîmés et perdus.",
    }
}

/// What the message line says once the old file is copied: the copy's name without `.zoo`.
fn kept_text(copy: &str, fr: bool) -> String {
    match fr {
        true => format!("L'ancien zoo est gardé sous le nom {copy}."),
        false => format!("The old zoo is kept as {copy}."),
    }
}

/// What the player reads when the old file cannot be copied and the save stops.
const NO_COPY: (&str, &str) = (
    "The old file could not be copied, so the zoo was not saved. Save it under another name.",
    "L'ancien fichier n'a pas pu être copié, alors le zoo n'a pas été sauvegardé. \
     Sauvegardez-le sous un autre nom.",
);

/// What the player reads when a scenario file the zoo needs is not there, and the mods the zoo
/// names that are not on, when there are any.
pub(super) fn scenario_text(file: &str, names: &[String], fr: bool) -> String {
    if names.is_empty() {
        return match fr {
            true => format!(
                "Ce zoo a besoin du fichier {file}, qui n'est pas là. \
                 Il manque probablement un mod."
            ),
            false => format!(
                "This zoo needs the file {file}, which is not here. A mod is probably missing."
            ),
        };
    }
    let (list, _) = name_list(names, fr, (1, SCENARIO_ROOM));
    match fr {
        true => format!("Ce zoo a besoin du fichier {file}, qui n'est pas là. Il manque : {list}."),
        false => format!("This zoo needs the file {file}, which is not here. Missing: {list}."),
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

    /// Brings back what missing mods left in the zoo just read (mods 28.4); Original brings
    /// nothing back.
    pub(super) fn bring_back(&self, zoo: &mut Zoo) {
        let enhanced = self.options.profile == crate::profile::Profile::Enhanced;
        zoo.bring_back(self.renderer.catalogue(), enhanced);
    }

    /// Puts `text` on the message line, and in the log of a run that has no interface.
    fn tell_line(&mut self, text: &str) {
        self.menu_events.push(format!("line {text}"));
        if let Some(ui) = &mut self.ui {
            ui.message_after_pause(&to_cp1252(text), kinds::PLAIN);
        }
    }

    /// The file of `path` was read and lacks content (`lost`). A saved game of the player's is
    /// told in a box, or by one line on the standard error in a run with no player, and its file
    /// is kept for the copy. A map or scenario of the game's own files (`shipped`) only gets the
    /// lines of the log: nobody saved it, so there is nothing to keep. The Enhanced version keeps
    /// what a missing mod left: the box then says it is kept, unless something would really be lost.
    pub(super) fn read_without(&mut self, path: &Path, lost: Missing, shipped: bool) {
        if lost.is_empty() {
            return;
        }
        let what = path.display().to_string();
        let enhanced = self.options.profile == crate::profile::Profile::Enhanced;
        // Only records are lost by a save: the number of an unknown ground is kept in it. A
        // later layout would lose what a later game wrote.
        let saved = (lost.records() > 0 || lost.later() || lost.damaged()) && !shipped;
        if saved {
            self.notes.old = Some(path.to_path_buf());
        }
        if self.notes.clock.is_none() {
            let lines = lost
                .line(&what)
                .into_iter()
                .chain(lost.keep_line(&what))
                .chain(Missing::mod_lines(lost.mods()));
            return lines.for_each(|l| crate::sayln!("{l}"));
        }
        lost.say(&what);
        if let Some(line) = lost.keep_line(&what) {
            crate::sayln!("{line}");
        }
        let fr = crate::bugreport::french(self.renderer.vfs().root());
        let real = if enhanced {
            lost.lost()
        } else {
            lost.records()
        };
        if saved && real > 0 {
            self.say(&box_text(real, lost.mods(), fr));
        } else if saved && lost.kept() > 0 {
            self.say(&kept_box_text(lost.kept(), lost.mods(), fr));
        }
        if !enhanced || shipped {
            return;
        }
        let (back, no_room) = lost.back();
        if back > 0 || no_room > 0 {
            self.tell_line(&back_text(back, no_room, fr));
        } else if lost.waiting() > 0 && lost.kept() == 0 && real == 0 {
            self.tell_line(&waiting_text(lost.waiting(), fr));
        }
        if lost.damaged() {
            self.tell_line(damaged_text(fr));
        }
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
                    let stem = copy.file_stem().map(|s| s.to_string_lossy().into_owned());
                    let text = kept_text(&stem.unwrap_or_default(), fr);
                    if let Some(ui) = &mut self.ui {
                        ui.message_after_pause(&to_cp1252(&text), kinds::PLAIN);
                    }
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
mod keep_tests;
#[cfg(test)]
mod names_tests;
#[cfg(test)]
mod tests;
