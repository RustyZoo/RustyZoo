//! What a saved zoo of ours carries after its last section: a mark, a layout number and
//! sections with a tag, a length and a check word (mods 24). The original reads a zoo up to its
//! last section and ignores the rest, so the addition costs it nothing and a save by the original
//! drops it. Reading never fails: a part that cannot be used is left out and said in [`Addition::notes`].
//!
//! [`add`] is the one function that puts the addition behind the bytes of the zoo writer; every way
//! of saving goes through [`Zoo::save`](super::Zoo::save). The reader walks at most
//! [`MAX_SECTIONS`] sections and says at most one line for each, so its time and its notes do not
//! grow with a hostile file.

use super::MAX_SIZE;
use crate::profile::{Profile, SWITCHES};
use crate::sim::hash::Fnv;

/// The first bytes of the addition.
const MARK: &[u8; 8] = b"RustyZoo";
/// The layout of the frame; it changes only when the frame does.
const LAYOUT: u32 = 1;
/// The tag, the length and the check word that start a section.
const HEAD: usize = 16;
/// The most a `VERS` section holds.
const MAX_VERS: usize = 256 * 1024;
const VERS: &[u8; 4] = b"VERS";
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

/// The sections of the layout that were read.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Addition {
    pub vers: Option<Vers>,
    /// What was left out and why, one line each, for the log.
    pub notes: Vec<String>,
}

/// The bytes of `file`, a zoo as the writer made it, followed by the addition of a game `vers`. A
/// failure to build the addition is a log line and the file stays as it is; so it does when the
/// file and the addition would pass the size the reader accepts.
pub(crate) fn add(mut file: Vec<u8>, vers: &Vers) -> Vec<u8> {
    let content = vers.encode();
    let mut extra = [&MARK[..], &LAYOUT.to_le_bytes()].concat();
    if content.len() > MAX_VERS {
        crate::logln!("rustyzoo: warning: save: the version section is too long and is left out");
    } else {
        let mut check = Fnv::default();
        check.put(&content);
        extra.extend(VERS);
        extra.extend((content.len() as u32).to_le_bytes());
        extra.extend(check.finish().to_le_bytes());
        extra.extend(content);
    }
    if file.len() + extra.len() > MAX_SIZE {
        crate::logln!("rustyzoo: warning: save: the file is too big for a version section");
        return file;
    }
    file.extend(extra);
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
        match (&tag, good) {
            (VERS, true) => match Vers::decode(content) {
                Some(v) => found.vers = Some(v),
                None => found
                    .notes
                    .push("a VERS section does not decode and is left out".into()),
            },
            (VERS, false) => found
                .notes
                .push("a VERS section fails its check and is left out".into()),
            _ => found.notes.push(format!(
                "a section {} is not known and is skipped",
                tag.escape_ascii()
            )),
        }
    }
    found
}

#[cfg(test)]
mod tests;
