//! What a saved zoo of ours carries after its last section: a mark, a layout number and
//! sections with a tag, a length and a check word (mods 24). The original reads a zoo up to its
//! last section and ignores the rest, so the addition costs it nothing and a save by the original
//! drops it. Reading never fails: a part that cannot be used is left out and said in [`Addition::notes`].
//!
//! [`add`] is the one function that puts the addition behind the bytes of the zoo writer; every way
//! of saving goes through [`Zoo::save`](super::Zoo::save). It holds the version of the game, the
//! mods the zoo uses, the goals by name and, from the Enhanced version, what missing mods left
//! ([`Keep`]). The reader walks at most
//! [`MAX_SECTIONS`] sections and says at most one line for each, so its time and its notes do not
//! grow with a hostile file.

use super::{Keep, MAX_SIZE};
use crate::profile::{Profile, SWITCHES};
use crate::sim::hash::Fnv;

/// The first bytes of the addition.
const MARK: &[u8; 8] = b"RustyZoo";
/// The layout of the frame; it changes only when the frame does.
const LAYOUT: u32 = 1;
/// The tag, the length and the check word that start a section.
const HEAD: usize = 16;
/// The most a `VERS`, `MODS` or `GOAL` section holds.
const MAX_SMALL: usize = 256 * 1024;
const VERS: &[u8; 4] = b"VERS";
const MODS: &[u8; 4] = b"MODS";
const GOAL: &[u8; 4] = b"GOAL";
const KEEP: &[u8; 4] = b"KEEP";
/// The longest text of a section (the `str` of the zoo format).
const MAX_TEXT: usize = 4096;
/// The most sections the reader walks; the rest is left out with one note, so that a hostile file
/// of tiny sections costs a fixed time and a few log lines.
const MAX_SECTIONS: usize = 64;

/// The game that wrote the file: the profile and the switches that were on, in the order of the
/// switch table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Vers {
    pub profile: String,
    pub switches: Vec<String>,
}

impl Vers {
    /// The version of a running game of `profile`.
    pub(crate) fn of(profile: Profile) -> Vers {
        let on = |s: &&crate::profile::Switch| profile.on(s.name) == Some(true);
        Vers {
            profile: profile.to_string(),
            switches: SWITCHES
                .iter()
                .filter(on)
                .map(|s| s.name.to_string())
                .collect(),
        }
    }

    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        text(&mut out, &self.profile);
        out.extend((self.switches.len() as u32).to_le_bytes());
        self.switches.iter().for_each(|s| text(&mut out, s));
        out
    }

    /// The section's content, or `None` when it is not exactly a version.
    fn decode(mut data: &[u8]) -> Option<Vers> {
        let profile = read_text(&mut data)?;
        let count = u32::from_le_bytes(take(&mut data, 4)?.try_into().ok()?) as usize;
        // A count past the bytes ends at the first string that is missing: nothing is reserved for it.
        let switches = (0..count)
            .map(|_| read_text(&mut data))
            .collect::<Option<_>>()?;
        data.is_empty().then_some(Vers { profile, switches })
    }
}

fn text(out: &mut Vec<u8>, s: &str) {
    out.extend((s.len() as u32).to_le_bytes());
    out.extend(s.as_bytes());
}

fn take<'a>(data: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    let (head, tail) = data.split_at_checked(n)?;
    *data = tail;
    Some(head)
}

fn read_text(data: &mut &[u8]) -> Option<String> {
    let len = u32::from_le_bytes(take(data, 4)?.try_into().ok()?) as usize;
    let bytes = take(data, len).filter(|_| len < MAX_TEXT)?;
    String::from_utf8(bytes.to_vec()).ok()
}

/// The goals of a scenario by name (mods 27): the goal files, then one entry per state word of the
/// scenario block, in the order of the words.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Goals {
    /// The goal files, normalised, each once; the scenario file first.
    pub files: Vec<String>,
    /// For each state word: the index of its file in `files`, and the name of its section.
    pub words: Vec<(u32, String)>,
    /// The goals a missing mod parked: file, section and a state other than 0 (mods 27 point 6).
    /// Written by the Enhanced version only.
    pub parked: Vec<(u32, String, u32)>,
}

impl Goals {
    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend((self.files.len() as u32).to_le_bytes());
        self.files.iter().for_each(|f| text(&mut out, f));
        out.extend((self.words.len() as u32).to_le_bytes());
        for (file, name) in &self.words {
            out.extend(file.to_le_bytes());
            text(&mut out, name);
        }
        out.extend((self.parked.len() as u32).to_le_bytes());
        for (file, name, state) in &self.parked {
            out.extend(file.to_le_bytes());
            text(&mut out, name);
            out.extend(state.to_le_bytes());
        }
        out
    }

    /// The section's content, or `None` when it is not exactly goals.
    fn decode(mut data: &[u8]) -> Option<Goals> {
        let data = &mut data;
        let count = |data: &mut &[u8]| -> Option<usize> {
            Some(u32::from_le_bytes(take(data, 4)?.try_into().ok()?) as usize)
        };
        // Each count is checked by the strings it promises: the first one missing ends the read,
        // so nothing is reserved for a count the bytes do not back.
        let files = (0..count(data)?)
            .map(|_| read_text(data))
            .collect::<Option<Vec<_>>>()?;
        let words = (0..count(data)?)
            .map(|_| Some((count(data)? as u32, read_text(data)?)))
            .collect::<Option<Vec<_>>>()?;
        let parked = (0..count(data)?)
            .map(|_| Some((count(data)? as u32, read_text(data)?, count(data)? as u32)))
            .collect::<Option<Vec<_>>>()?;
        data.is_empty().then_some(Goals {
            files,
            words,
            parked,
        })
    }
}

/// The names of `MODS`.
fn encode_mods(names: &[String]) -> Vec<u8> {
    let mut out = (names.len() as u32).to_le_bytes().to_vec();
    names.iter().for_each(|n| text(&mut out, n));
    out
}

fn decode_mods(mut data: &[u8]) -> Option<Vec<String>> {
    let data = &mut data;
    let count = u32::from_le_bytes(take(data, 4)?.try_into().ok()?) as usize;
    let names = (0..count)
        .map(|_| read_text(data))
        .collect::<Option<Vec<_>>>()?;
    data.is_empty().then_some(names)
}

/// What the addition of the file a zoo was read from said of its mods and goals (mods 26, 27). It
/// is not part of the zoo that is compared: two equal zoos can come from files that differ there.
#[derive(Debug, Clone, Default)]
pub(crate) struct Carried {
    pub mods: Vec<String>,
    pub goals: Option<Goals>,
    /// What missing mods left, as the file held it and as this load skipped more (mods 28).
    pub keep: Keep,
    /// The `KEEP` section was there and could not be used (mods 24.4).
    pub lost: bool,
    /// The addition has a later layout number than this game knows (mods 24.2 point 3).
    pub later: bool,
    /// What the last [`Zoo::bring_back`](super::Zoo::bring_back) did.
    pub back: Back,
    /// The ids of the records the last bring-back put in the list.
    pub came: Vec<u32>,
    /// How many exhibit records of the file this load keeps: these exhibits opened now.
    pub opened: u32,
    /// How many piles (litter, dung, food) the last bring-back took out for the records it put back.
    pub gave_way: u32,
}

/// What a load did with the records missing mods left.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Back {
    /// Records put back in the list.
    pub back: u32,
    /// Records that found their place taken, or a body that no longer fits their type.
    pub no_room: u32,
}

impl PartialEq for Carried {
    fn eq(&self, _: &Carried) -> bool {
        true
    }
}

/// What a zoo adds after its last section, besides the version.
#[derive(Debug, Clone, Default)]
pub(crate) struct Extra {
    /// The mods the zoo uses (mods 26), in the order of the Mods page, then the carried names.
    pub mods: Vec<String>,
    /// The goals by name, when the zoo has a scenario.
    pub goals: Option<Goals>,
    /// What missing mods left, written by the Enhanced version only (mods 28, 29).
    pub keep: Keep,
}

/// The sections of the layout that were read.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Addition {
    pub vers: Option<Vers>,
    pub mods: Option<Vec<String>>,
    pub goals: Option<Goals>,
    pub keep: Option<Keep>,
    /// The `KEEP` section was there and cannot be used (cut, failing its check, not records).
    pub keep_lost: bool,
    /// The layout number is a later game's: nothing of the addition is read (mods 24.2 point 3).
    pub later: bool,
    /// What was left out and why, one line each, for the log.
    pub notes: Vec<String>,
}

/// Puts the section `tag` of `content` after `extra`. A section over `bound` is not written,
/// with one log line.
fn put(extra: &mut Vec<u8>, tag: &[u8; 4], content: Vec<u8>, bound: usize) {
    if content.len() > bound {
        crate::logln!(
            "rustyzoo: warning: save: the {} section is too long and is left out",
            tag.escape_ascii()
        );
        return;
    }
    let mut check = Fnv::default();
    check.put(&content);
    extra.extend(tag);
    extra.extend((content.len() as u32).to_le_bytes());
    extra.extend(check.finish().to_le_bytes());
    extra.extend(content);
}

/// The bytes of `file`, a zoo as the writer made it, followed by the addition of a game `vers`
/// with what the zoo `more` says; `keeping` is whether the game writes `KEEP`. A section with
/// nothing to say is not written. A failure to build the addition is a log line and the file stays
/// as it is; when the file and the addition would pass the size the reader accepts, `KEEP` is left
/// out first, then the whole addition.
pub(crate) fn add(mut file: Vec<u8>, vers: &Vers, more: &Extra, keeping: bool) -> Vec<u8> {
    let keeping = keeping && !more.keep.is_empty();
    for with_keep in [keeping, false] {
        let mut extra = [&MARK[..], &LAYOUT.to_le_bytes()].concat();
        put(&mut extra, VERS, vers.encode(), MAX_SMALL);
        if !more.mods.is_empty() {
            put(&mut extra, MODS, encode_mods(&more.mods), MAX_SMALL);
        }
        if let Some(goals) = &more.goals {
            put(&mut extra, GOAL, goals.encode(), MAX_SMALL);
        }
        if with_keep {
            put(&mut extra, KEEP, more.keep.encode(), super::keep::BOUND);
        }
        if file.len() + extra.len() <= MAX_SIZE {
            file.extend(extra);
            return file;
        }
        if with_keep {
            crate::logln!(
                "rustyzoo: warning: save: the file is too big for what missing mods left"
            );
        }
    }
    crate::logln!("rustyzoo: warning: save: the file is too big for its addition");
    file
}

/// The addition in `rest`, the bytes of a file from the end of its last section. Never fails.
pub(crate) fn read(rest: &[u8]) -> Addition {
    let mut found = Addition::default();
    if rest.is_empty() {
        return found;
    }
    let Some(mut rest) = rest.strip_prefix(&MARK[..]) else {
        found
            .notes
            .push("bytes after the zoo are not ours and are ignored".into());
        return found;
    };
    match take(&mut rest, 4).map(|b| u32::from_le_bytes(b.try_into().unwrap())) {
        Some(LAYOUT) => {}
        Some(other) => {
            found
                .notes
                .push(format!("the addition has layout {other}, which is ignored"));
            found.later = true;
            return found;
        }
        None => {
            found
                .notes
                .push("the addition is cut before its layout number".into());
            return found;
        }
    }
    let mut seen: Vec<[u8; 4]> = Vec::new();
    while !rest.is_empty() {
        if seen.len() == MAX_SECTIONS {
            found.notes.push(format!(
                "the addition has over {MAX_SECTIONS} sections and the rest is left out"
            ));
            break;
        }
        let (head, body) = rest.split_at_checked(HEAD).unwrap_or((&[], &[]));
        let len = head
            .get(4..8)
            .map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
        if head.is_empty() || len > body.len() {
            found
                .notes
                .push("the addition is cut and the rest is left out".into());
            // A cut inside the section that holds the kept records loses them.
            found.keep_lost |= head.starts_with(KEEP);
            break;
        }
        let tag: [u8; 4] = head[..4].try_into().unwrap();
        let check = u64::from_le_bytes(head[8..16].try_into().unwrap());
        let content = &body[..len];
        rest = &body[len..];
        // Every section counts, a repeated tag too.
        let again = seen.contains(&tag);
        seen.push(tag);
        if again {
            continue;
        }
        let mut sum = Fnv::default();
        sum.put(content);
        let good = sum.finish() == check;
        let known = [VERS, MODS, GOAL, KEEP].contains(&&tag);
        if !known {
            found.notes.push(format!(
                "a section {} is not known and is skipped",
                tag.escape_ascii()
            ));
        } else if !good {
            found.notes.push(format!(
                "a {} section fails its check and is left out",
                tag.escape_ascii()
            ));
            found.keep_lost |= &tag == KEEP;
        } else {
            let ok = match &tag {
                VERS => Vers::decode(content).map(|v| found.vers = Some(v)),
                MODS => decode_mods(content).map(|m| found.mods = Some(m)),
                KEEP => Keep::decode(content).map(|(k, out)| {
                    if out > 0 {
                        found.notes.push(format!(
                            "{out} kept records cannot be used and are left out"
                        ));
                    }
                    found.keep = Some(k);
                }),
                _ => Goals::decode(content).map(|g| found.goals = Some(g)),
            };
            if ok.is_none() {
                found.notes.push(format!(
                    "a {} section does not decode and is left out",
                    tag.escape_ascii()
                ));
                found.keep_lost |= &tag == KEEP;
            }
        }
    }
    found
}

#[cfg(test)]
mod tests;
