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
    /// The texts for the message line that wait for the box to close: the pause it makes takes the
    /// line.
    pub(super) lines: Vec<String>,
}

/// How many copies of one file one day can have.
const COPIES: u32 = 99;
/// How much of the zoo's file name a copy keeps, so that its name still fits.
const STEM: usize = 120;

/// The room of the name in the message of a missing scenario file, in the unit of [`width`]: one
/// name, then how many more.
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

/// `name` with no control character and no space around it.
fn plain(name: &str) -> String {
    let plain = name.replace(char::is_control, " ");
    plain.trim().to_string()
}

/// The first `n` characters of `name`, and `...`.
fn start(name: &str, n: usize) -> String {
    let start: String = name.chars().take(n).collect();
    format!("{}...", start.trim_end())
}

/// `name` for a message, cut when wider than `room`.
fn cut(name: &str, room: usize) -> String {
    let name = plain(name);
    if name.chars().map(width).sum::<usize>() <= room {
        return name;
    }
    let mut used = 3;
    let fits = |c: &char| {
        used += width(*c);
        used <= room
    };
    let n = name.chars().take_while(fits).count();
    start(&name, n)
}

/// `text` of `name`, with as much of the name as `fits` in the box, which holds three lines and
/// never scrolls: a longer one is cut at its end. The text with
/// the whole name as an error when not one letter of it fits.
fn fitted(
    name: &str,
    text: impl Fn(&str) -> String,
    fits: &mut dyn FnMut(&str) -> bool,
) -> Result<String, String> {
    let name = plain(name);
    let whole = text(&name);
    if fits(&whole) {
        return Ok(whole);
    }
    let (mut most, mut over) = (0, name.chars().count());
    while most + 1 < over {
        let n = (most + over) / 2;
        match fits(&text(&start(&name, n))) {
            true => most = n,
            false => over = n,
        }
    }
    match most {
        0 => Err(whole),
        n => Ok(text(&start(&name, n))),
    }
}

/// What the box says of a load that lacks content.
#[derive(Debug, Clone, Copy)]
pub(super) struct Told<'a> {
    /// The count of things, and whether they are kept in the save and come back with their mods
    /// (mods 28.7 point 1) or are lost by it.
    pub n: u32,
    pub kept: bool,
    /// Exhibits opened at this load, so their animals can walk out.
    pub opened: bool,
    /// The missing mods, when the file names them.
    pub names: &'a [String],
    pub fr: bool,
}

/// The sentence for exhibits that opened.
fn escape_text(fr: bool) -> &'static str {
    match fr {
        false => "Animals can escape.",
        true => "Des animaux peuvent s'échapper.",
    }
}

/// The text of the box: the missing mod by name when the file names it, or the first one and how
/// many others, the count of things, what happens to them, and the sentence for exhibits that
/// opened. The detail is in the log file. `fits` tells whether the box shows a text whole; when the
/// sentence leaves no room for the name the box goes without it. Whether it still is to be said.
pub(super) fn box_text(told: Told, fits: &mut dyn FnMut(&str) -> bool) -> (String, bool) {
    let first = told.names.first().map_or("", String::as_str);
    let plain = |name: &str| match told.names {
        [] => nameless_text(told),
        _ => named_text(told, name),
    };
    let escape = |name: &str| format!("{} {}", plain(name), escape_text(told.fr));
    if told.opened
        && let Ok(text) = fitted(first, escape, fits)
    {
        return (text, false);
    }
    // A box too small for all that scrolls, so it has the whole name.
    let text = fitted(first, plain, fits).unwrap_or_else(|whole| whole);
    (text, told.opened)
}

/// The text of the box when the file names no mod.
fn nameless_text(Told { n, kept, fr, .. }: Told) -> String {
    let (text, what) = match (fr, n == 1) {
        (false, true) => (
            "The mod for 1 thing in this zoo is missing.".to_string(),
            [
                "It is kept and will come back with the mod.",
                "If you save without it, that thing will be lost.",
            ],
        ),
        (false, false) => (
            format!("The mods for {n} things in this zoo are missing."),
            [
                "They are kept and will come back with the mods.",
                "If you save without them, those things will be lost.",
            ],
        ),
        (true, true) => (
            "Il manque le mod d'un élément de ce zoo.".to_string(),
            [
                "Il est gardé et reviendra avec le mod.",
                "Si vous sauvegardez sans lui, cet élément sera perdu.",
            ],
        ),
        (true, false) => (
            format!("Il manque les mods de {n} éléments de ce zoo."),
            [
                "Ils sont gardés et reviendront avec les mods.",
                "Si vous sauvegardez sans eux, ces éléments seront perdus.",
            ],
        ),
    };
    format!("{text} {}", what[usize::from(!kept)])
}

/// The text of the box when the file names the missing mods, `name` being the first one.
fn named_text(told: Told, name: &str) -> String {
    let Told { n, kept, fr, .. } = told;
    let others = told.names.len() - 1;
    let missing = match (fr, others) {
        (false, 0) => format!("{name} is missing"),
        (false, 1) => format!("{name} and 1 other mod are missing"),
        (false, _) => format!("{name} and {others} other mods are missing"),
        (true, 0) => format!("Il manque {name} "),
        (true, 1) => format!("Il manque {name} et 1 autre mod "),
        (true, _) => format!("Il manque {name} et {others} autres mods "),
    };
    // Several mods take more words, so what is kept is said in fewer.
    let what = match (fr, kept, others == 0, n == 1) {
        (false, true, true, true) => "in this zoo is kept and will come back with the mod.",
        (false, true, true, false) => "in this zoo are kept and will come back with the mod.",
        (false, true, false, true) => "is kept and will come back with them.",
        (false, true, false, false) => "are kept and will come back with them.",
        (false, false, ..) => "in this zoo will be lost if you save.",
        (true, true, true, true) => "de ce zoo est gardé et reviendra avec le mod.",
        (true, true, true, false) => "de ce zoo sont gardés et reviendront avec le mod.",
        (true, true, false, true) => "est gardé et reviendra avec eux.",
        (true, true, false, false) => "sont gardés et reviendront avec eux.",
        (true, false, _, true) => "de ce zoo sera perdu si vous sauvegardez.",
        (true, false, _, false) => "de ce zoo seront perdus si vous sauvegardez.",
    };
    let things = match (fr, n) {
        (false, 1) => "thing",
        (false, _) => "things",
        (true, 1) => "élément",
        (true, _) => "éléments",
    };
    format!("{missing}: {n} {things} {what}")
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

/// The message line when records came back, and some of them found no room or some still `wait` for
/// another mod (mods 28.7 points 3 and 7.1).
pub(super) fn back_text(back: u32, no_room: u32, wait: u32, fr: bool) -> String {
    let first = match (fr, back, wait) {
        (_, 0, _) => None,
        (false, 1, 0) => Some("1 thing came back with its mod.".to_string()),
        (false, n, 0) => Some(format!("{n} things came back with their mods.")),
        (false, 1, _) => Some("1 thing came back.".to_string()),
        (false, n, _) => Some(format!("{n} things came back.")),
        (true, 1, 0) => Some("1 élément est revenu avec son mod.".to_string()),
        (true, n, 0) => Some(format!("{n} éléments sont revenus avec leurs mods.")),
        (true, 1, _) => Some("1 élément est revenu.".to_string()),
        (true, n, _) => Some(format!("{n} éléments sont revenus.")),
    };
    let plain = back == 0;
    let second = match (fr, no_room) {
        (_, 0) => None,
        (false, 1) if plain => Some("1 thing had no room left.".to_string()),
        (false, n) if plain => Some(format!("{n} things had no room left.")),
        (false, n) => Some(format!("{n} more had no room left.")),
        (true, 1) if plain => Some("1 élément n'avait plus de place.".to_string()),
        (true, n) if plain => Some(format!("{n} éléments n'avaient plus de place.")),
        (true, 1) => Some("1 autre n'avait plus de place.".to_string()),
        (true, n) => Some(format!("{n} autres n'avaient plus de place.")),
    };
    let third = match (fr, wait) {
        (_, 0) => None,
        (false, 1) => Some("1 is still waiting for a missing mod.".to_string()),
        (false, n) => Some(format!("{n} are still waiting for a missing mod.")),
        (true, 1) => Some("1 attend encore un mod manquant.".to_string()),
        (true, n) => Some(format!("{n} attendent encore un mod manquant.")),
    };
    let all: Vec<String> = [first, second, third].into_iter().flatten().collect();
    all.join(" ")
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
    let first = cut(&names[0], SCENARIO_ROOM);
    let list = match (fr, names.len() - 1) {
        (_, 0) => first,
        (true, 1) => format!("{first} et 1 autre"),
        (true, more) => format!("{first} et {more} autres"),
        (false, more) => format!("{first} and {more} more"),
    };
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

    /// Puts `text` on the message line once no box is open, and in the log of a run that has no
    /// interface.
    fn tell_line(&mut self, text: &str) {
        self.menu_events.push(format!("line {text}"));
        self.notes.lines.push(text.to_string());
        self.held_lines();
    }

    /// The texts for the message line that waited for the box, once it is closed.
    pub(super) fn held_lines(&mut self) {
        if self.notes.lines.is_empty() {
            return;
        }
        if let Some(ui) = self.ui.as_mut().filter(|ui| !ui.modal_open()) {
            // In one message: a second one would take the place of the first at once.
            let text = std::mem::take(&mut self.notes.lines).join(" ");
            ui.message_after_pause(&to_cp1252(&text), kinds::PLAIN);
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
        let kept = real == 0;
        let n = if kept { lost.kept() } else { real };
        if saved && n > 0 {
            let told = Told {
                n,
                kept,
                opened: lost.opened() > 0,
                names: lost.mods(),
                fr,
            };
            let ui = &mut self.ui;
            let mut fits = |text: &str| {
                let ui = ui.as_mut();
                ui.is_none_or(|ui| ui.text_fits(QUESTION + 6, &to_cp1252(text)))
            };
            let (text, escape) = box_text(told, &mut fits);
            self.say(&text);
            if escape {
                self.tell_line(escape_text(fr));
            }
        }
        if !enhanced || shipped {
            return;
        }
        let (back, no_room) = lost.back();
        if back > 0 || no_room > 0 {
            let wait = lost.waiting().saturating_sub(lost.kept());
            self.tell_line(&back_text(back, no_room, wait, fr));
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
