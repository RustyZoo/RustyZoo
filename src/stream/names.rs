//! The one filter of the names that come from outside: what the game's name fields can hold, the
//! texts of the name cheats, the words nobody may use and the accounts of chat bots.

use std::io;
use std::path::Path;

use crate::app::NAME_LIMIT;
use crate::cheat::{self, Cheats};
use crate::text::{from_cp1252, in_cp1252, to_cp1252, visible};
use crate::userdir::write_atomic;

/// The player's own words, in the user folder: one a line, `#` starts a comment line.
pub const BLOCKLIST_FILE: &str = "viewer-blocklist.txt";
/// What some editors write at the start of a file.
const BOM: char = '\u{feff}';
/// The FNV-1a hashes of a few words refused in every name, as [`fold`] writes them, and the
/// lengths they have.
const BLOCKED: [u64; 6] = [
    0x6000_24f2_d4f9_dd79,
    0x4f88_a541_4b3a_dd1d,
    0x67ea_3cbd_93f2_f225,
    0x8e94_9f60_aa60_11c1,
    0x848f_685a_d1c0_4405,
    0x8834_4221_7fbc_98d0,
];
const LENGTHS: std::ops::RangeInclusive<usize> = 5..=7;
/// Accounts that are bots of the chat, not viewers.
const BOTS: [&str; 7] = [
    "Nightbot",
    "StreamElements",
    "Streamlabs",
    "Moobot",
    "Fossabot",
    "WizeBot",
    "SoundAlerts",
];

/// The name the game may give for the outside `text`, or none: without its control characters,
/// what Windows-1252 lacks and the spaces around it, it must have at most [`NAME_LIMIT`]
/// characters, a visible one, no text of `cheats` and no blocked word. `dir` is the user folder; a
/// blocklist that is there but cannot be read lets no name in.
pub(super) fn fit(text: &str, dir: &Path, cheats: &Cheats) -> Option<String> {
    short(text).filter(|name| allowed(name, dir, cheats))
}

/// The name in `text` as [`fit`] would give it, but for what is not allowed, which takes the time
/// to read a file.
pub(super) fn short(text: &str) -> Option<String> {
    let name = clean(text);
    (1..=NAME_LIMIT)
        .contains(&name.chars().count())
        .then_some(name)
}

/// As [`fit`] for the name of a viewer, which is not of a bot either: a longer name is cut, and
/// both the whole and what is left must be allowed.
pub(super) fn fit_viewer(text: &str, dir: &Path, cheats: &Cheats) -> Option<String> {
    let whole = clean(text);
    let cut = cut(&whole);
    let fits = |name: &str| !is_bot(name) && allowed(name, dir, cheats);
    (fits(&whole) && fits(&cut)).then_some(cut)
}

/// The name a viewer called `text` has in the game.
pub(super) fn cut(text: &str) -> String {
    clean(&clean(text).chars().take(NAME_LIMIT).collect::<String>())
}

/// Whether the game can write the whole of `name`.
pub(super) fn writable(name: &str) -> bool {
    !clean(name).is_empty() && name.chars().all(in_cp1252)
}

/// `text` without its control characters, what Windows-1252 lacks and the spaces around it.
fn clean(text: &str) -> String {
    let kept = text.chars().filter(|&c| !c.is_control() && in_cp1252(c));
    kept.collect::<String>().trim().into()
}

/// Whether the game may show `name`, whatever its length.
fn allowed(name: &str, dir: &Path, cheats: &Cheats) -> bool {
    if !visible(1033, &to_cp1252(name)) || cheats.has_text(name) {
        return false;
    }
    let words = words(dir).inspect_err(|e| {
        crate::logln!("rustyzoo: warning: {BLOCKLIST_FILE}: {e}, no outside name is taken");
    });
    words.is_ok_and(|words| !blocked(name, &words))
}

/// Whether `name` is the account of a chat bot.
pub(super) fn is_bot(name: &str) -> bool {
    BOTS.iter().any(|bot| bot.eq_ignore_ascii_case(name))
}

/// The words of the player's file, folded; none without the file. It is read at each name, so a
/// change counts at once.
fn words(dir: &Path) -> io::Result<Vec<String>> {
    Ok(entries(dir)?.iter().map(|word| fold(word)).collect())
}

/// The words of the player's file as they are written there; none without the file.
pub fn entries(dir: &Path) -> io::Result<Vec<String>> {
    let text = read(dir)?;
    let lines = text.trim_start_matches(BOM).lines();
    let words = lines.filter(|l| is_entry(l)).map(|l| l.trim().into());
    Ok(words.collect())
}

/// The line that blocks what a player `typed`; none when it would block nothing.
pub fn entry(typed: &str) -> Option<String> {
    let word = clean(typed);
    let word = word.trim_start_matches(|c: char| c == '#' || c.is_whitespace());
    is_entry(word).then(|| word.into())
}

/// Adds the line `word` (from [`entry`]) at the end of the player's file, which is made if it is
/// missing; false, and nothing is written, when a line there blocks the same already.
pub fn add(dir: &Path, word: &str) -> io::Result<bool> {
    if words(dir)?.contains(&fold(word)) {
        return Ok(false);
    }
    let mut text = read(dir)?;
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    if !text.is_empty() && !text.ends_with('\n') {
        text.push_str(end);
    }
    std::fs::create_dir_all(dir)?;
    write_atomic(&dir.join(BLOCKLIST_FILE), (text + word + end).as_bytes())?;
    Ok(true)
}

/// Removes the first line `word` (one of [`entries`]) of the player's file and keeps the others.
pub fn remove(dir: &Path, word: &str) -> io::Result<()> {
    let text = read(dir)?;
    let start = text.len() - text.trim_start_matches(BOM).len();
    let mut lines = text[start..].split_inclusive('\n');
    let mut kept = text[..start].to_string();
    kept.extend(
        lines
            .by_ref()
            .take_while(|l| !is_entry(l) || l.trim() != word),
    );
    kept.extend(lines);
    if kept.len() == text.len() {
        return Ok(());
    }
    write_atomic(&dir.join(BLOCKLIST_FILE), kept.as_bytes())
}

/// Whether the `line` of the player's file blocks something: no comment, and a letter or a digit.
fn is_entry(line: &str) -> bool {
    !line.trim_start().starts_with('#')
        && line.contains(char::is_alphanumeric)
        && !fold(line).is_empty()
}

/// The text of the player's file; empty without the file.
fn read(dir: &Path) -> io::Result<String> {
    let bytes = match std::fs::read(dir.join(BLOCKLIST_FILE)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(String::new()),
        read => read?,
    };
    // An old editor writes Windows-1252.
    Ok(String::from_utf8(bytes)
        .unwrap_or_else(|e| e.as_bytes().iter().map(|&b| from_cp1252(b)).collect()))
}

/// Whether `name` holds one of `words` or of the built-in ones, however it is written.
fn blocked(name: &str, words: &[String]) -> bool {
    let name = fold(name);
    let built_in = |n: usize| {
        // The folded text is ASCII, so every cut is between characters.
        (n..=name.len()).any(|end| BLOCKED.contains(&cheat::hash(&name[end - n..end])))
    };
    words.iter().any(|w| name.contains(w)) || LENGTHS.into_iter().any(built_in)
}

/// The letters and digits of `text`, small, without accents, and with the letters that common
/// signs and digits stand for: what two spellings of a word have in common. ASCII only.
fn fold(text: &str) -> String {
    let letter = |c| match c {
        'à'..='å' | 'ª' | '@' | '4' => Some('a'),
        'ç' | '¢' => Some('c'),
        'è'..='ë' | '€' | '3' => Some('e'),
        'ƒ' => Some('f'),
        'ì'..='ï' | '¡' | '!' | '|' | '1' => Some('i'),
        'ñ' => Some('n'),
        'ò'..='ö' | 'ø' | 'º' | '0' => Some('o'),
        'š' | '§' | '$' | '5' => Some('s'),
        '†' | '7' => Some('t'),
        'ù'..='ü' | 'µ' => Some('u'),
        'ý' | 'ÿ' | '¥' => Some('y'),
        'ž' => Some('z'),
        c => c.is_ascii_alphanumeric().then_some(c),
    };
    text.chars()
        .flat_map(char::to_lowercase)
        .filter_map(letter)
        .collect()
}

#[cfg(test)]
mod tests;
