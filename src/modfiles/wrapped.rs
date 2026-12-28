//! The ZIP files that wrap a mod: what they hold, and the unpacking of those files, strictly. The
//! ZIP structure is read here (central directory only), with the checks a safe unpacking needs: a
//! path that leaves the folder, a link, a name the system keeps, too many files or bytes.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use flate2::read::DeflateDecoder;

use super::{AddError, Budget};

/// The largest central directory read: a ZIP file with more is not read.
const MAX_DIRECTORY: u64 = 16 << 20;

/// What a ZIP file is to be added as.
pub(super) enum Plan {
    /// Copied as it is.
    Plain,
    /// Unpacked: the files that go directly in the folder of the mod.
    Wrapped(Vec<Item>),
}

/// One file to unpack.
pub(super) struct Item {
    /// The folders below the one of the mod, and the file name last.
    path: Vec<String>,
    entry: Entry,
}

/// One entry of the central directory.
#[derive(Clone)]
struct Entry {
    /// The name as the file gives it, with `/` or `\` between folders.
    name: String,
    flags: u16,
    method: u16,
    compressed: u64,
    size: u64,
    offset: u64,
    /// The Unix mode, when the file was made on a Unix system.
    mode: Option<u32>,
}

fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// The entries of the ZIP file, or `None` when it is not one this reads (not a ZIP file, a damaged
/// directory, a ZIP64 file).
fn read_entries(file: &mut File) -> io::Result<Option<Vec<Entry>>> {
    const END: [u8; 4] = *b"PK\x05\x06";
    let length = file.metadata()?.len();
    let tail = length.min(22 + 65_535);
    let mut end = vec![0; tail as usize];
    file.seek(SeekFrom::Start(length - tail))?;
    file.read_exact(&mut end)?;
    let Some(at) = end.windows(4).rposition(|w| w == END) else {
        return Ok(None);
    };
    if end.len() - at < 22 {
        return Ok(None);
    }
    let end = &end[at..];
    let (count, size, offset) = (le16(end, 10), le32(end, 12), le32(end, 16));
    if count == 0xFFFF || offset == u32::MAX || size == u32::MAX {
        return Ok(None);
    }
    let (size, offset) = (u64::from(size), u64::from(offset));
    if size > MAX_DIRECTORY || offset + size > length {
        return Ok(None);
    }
    let mut directory = vec![0; size as usize];
    file.seek(SeekFrom::Start(offset))?;
    file.read_exact(&mut directory)?;
    let mut entries = Vec::new();
    let mut at = 0;
    for _ in 0..count {
        let Some(record) = directory.get(at..at + 46) else {
            return Ok(None);
        };
        if record[..4] != *b"PK\x01\x02" {
            return Ok(None);
        }
        let (name, extra, comment) = (le16(record, 28), le16(record, 30), le16(record, 32));
        let Some(name_bytes) = directory.get(at + 46..at + 46 + name as usize) else {
            return Ok(None);
        };
        let unix = le16(record, 4) >> 8 == 3;
        entries.push(Entry {
            name: String::from_utf8_lossy(name_bytes).into_owned(),
            flags: le16(record, 8),
            method: le16(record, 10),
            compressed: u64::from(le32(record, 20)),
            size: u64::from(le32(record, 24)),
            offset: u64::from(le32(record, 42)),
            mode: unix.then(|| le32(record, 38) >> 16),
        });
        at += 46 + name as usize + extra as usize + comment as usize;
    }
    Ok(Some(entries))
}

/// The folders and the file name of an entry name, `.` and empty parts left out; the file name is
/// empty for a folder.
fn parts(name: &str) -> (Vec<&str>, &str) {
    let name = name.trim_start_matches(['/', '\\']);
    let mut all: Vec<&str> = name
        .split(['/', '\\'])
        .filter(|p| *p != "." && !p.is_empty())
        .collect();
    if name.ends_with(['/', '\\']) {
        return (all, "");
    }
    let file = all.pop().unwrap_or_default();
    (all, file)
}

/// Whether the file name is one of a wrapped mod: a `.ztd` or a language library.
fn is_wrapped_name(file: &str) -> bool {
    let lower = file.to_ascii_lowercase();
    lower.ends_with(".ztd") || (lower.starts_with("lang") && lower.ends_with(".dll"))
}

/// Whether the entry could write outside the folder, or is a link.
fn leaves(entry: &Entry) -> bool {
    let name = entry.name.as_str();
    let link = entry.mode.is_some_and(|mode| mode & 0o170_000 == 0o120_000);
    link || name.contains('\0')
        || name.starts_with(['/', '\\'])
        || name
            .split(['/', '\\'])
            .any(|p| p == ".." || p.contains(':'))
}

/// Whether a file name is safe to write on any system: plain letters, digits and a few signs, and
/// no name that Windows keeps for devices.
fn safe_name(name: &str) -> bool {
    let plain = |c: char| c.is_alphanumeric() || " ._-()[]+,'&!".contains(c);
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let device = matches!(stem.trim_end(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit()));
    name.chars().all(plain) && !name.ends_with(['.', ' ']) && !name.starts_with('.') && !device
}

/// The folders at the root of the game's files. A ZIP file whose files all lie under one folder that
/// is not one of these has that folder taken off (see [`plan`]).
const GAME_FOLDERS: [&str; 24] = [
    "altsound", "ambient", "animals", "awards", "fences", "food", "freeform", "fringe", "guests",
    "items", "maps", "objects", "paths", "research", "scenario", "scenery", "sounds", "staff",
    "terrain", "ui", "water", "ztatb", "ztats", "ztst",
];

/// Whether an entry is what a system adds to a ZIP file by itself: left out, never unpacked.
fn junk(folders: &[&str], file: &str) -> bool {
    folders
        .first()
        .is_some_and(|f| f.eq_ignore_ascii_case("__MACOSX"))
        || file.starts_with('.')
        || file.eq_ignore_ascii_case("Thumbs.db")
        || file.eq_ignore_ascii_case("desktop.ini")
}

/// An item for the files of `entry` below the folders `path`, or why not.
fn item(path: Vec<String>, entry: Entry) -> Result<Item, AddError> {
    if path.len() > super::MAX_DEPTH || !path.iter().all(|p| safe_name(p)) {
        return Err(AddError::Unsafe);
    }
    if entry.flags & 1 != 0 || !matches!(entry.method, 0 | 8) {
        return Err(AddError::Io(
            "this ZIP file is encrypted or packed in a way the game cannot read".into(),
        ));
    }
    Ok(Item { path, entry })
}

/// Checks the items together: no name twice, and the limits.
fn checked(items: Vec<Item>) -> Result<Plan, AddError> {
    let mut seen = std::collections::HashSet::new();
    let mut budget = Budget::default();
    for it in &items {
        if !seen.insert(it.path.join("/").to_ascii_lowercase()) {
            return Err(AddError::Io(
                "this ZIP file holds one file name twice".into(),
            ));
        }
        budget.take(it.entry.size)?;
    }
    Ok(if items.is_empty() {
        Plan::Plain
    } else {
        Plan::Wrapped(items)
    })
}

/// How `path` is to be added: unpacked when it wraps a mod, else copied. It wraps a mod when it
/// holds `.ztd` or `lang*.dll` files in the places the game looks (the unpacked folder holds just
/// those), or when all its files lie under one same outer folder that the game does not use at its
/// root (`MyMod/animals/...`), which is taken off. A file that is not a ZIP file is copied (the
/// mods list says it cannot be used).
pub(super) fn plan(path: &Path) -> Result<Plan, AddError> {
    let Some(entries) = read_entries(&mut File::open(path)?)? else {
        return Ok(Plan::Plain);
    };
    let file_of = |e: &Entry| parts(&e.name).1.to_string();
    if entries.iter().any(|e| is_wrapped_name(&file_of(e))) {
        if entries.iter().any(leaves) {
            return Err(AddError::Unsafe);
        }
        let update =
            |f: &str| f.eq_ignore_ascii_case("dlupdate") || f.eq_ignore_ascii_case("updates");
        let mut made = Vec::new();
        for entry in &entries {
            let (folders, file) = parts(&entry.name);
            // At the root, in one folder, and under dlupdate or updates, at the root or in that folder.
            let placed = match folders.as_slice() {
                [] | [_] => true,
                [_, last] => update(last),
                _ => false,
            };
            if is_wrapped_name(file) && placed {
                made.push(item(vec![file.to_string()], entry.clone())?);
            }
        }
        if !made.is_empty() {
            return checked(made);
        }
    }
    outer_folder(entries)
}

/// The plan for a ZIP file whose files all lie under one outer folder of no use to the game.
fn outer_folder(entries: Vec<Entry>) -> Result<Plan, AddError> {
    let mut outer: Option<String> = None;
    let mut files = Vec::new();
    for entry in entries {
        let (folders, file) = parts(&entry.name);
        if file.is_empty() || junk(&folders, file) {
            continue;
        }
        let Some(first) = folders.first() else {
            return Ok(Plan::Plain);
        };
        if outer
            .as_ref()
            .is_some_and(|o| !o.eq_ignore_ascii_case(first))
        {
            return Ok(Plan::Plain);
        }
        outer = Some((*first).to_string());
        let inside: Vec<String> = folders[1..]
            .iter()
            .chain([&file])
            .map(|p| p.to_string())
            .collect();
        files.push((inside, entry));
    }
    let Some(outer) = outer else {
        return Ok(Plan::Plain);
    };
    if GAME_FOLDERS.iter().any(|g| g.eq_ignore_ascii_case(&outer)) {
        return Ok(Plan::Plain);
    }
    if files.iter().any(|(_, e)| leaves(e)) {
        return Err(AddError::Unsafe);
    }
    let made: Result<Vec<Item>, AddError> = files.into_iter().map(|(p, e)| item(p, e)).collect();
    checked(made?)
}

/// Unpacks the files of `items` from the ZIP file `from` into the new folder `to`.
pub(super) fn extract(from: &Path, items: &[Item], to: &Path) -> Result<(), AddError> {
    let mut file = File::open(from)?;
    let length = file.metadata()?.len();
    std::fs::create_dir(to)?;
    let damaged = || AddError::Io("this ZIP file is damaged".into());
    for Item { path, entry } in items {
        file.seek(SeekFrom::Start(entry.offset))?;
        let mut header = [0; 30];
        file.read_exact(&mut header).map_err(|_| damaged())?;
        if header[..4] != *b"PK\x03\x04" {
            return Err(damaged());
        }
        let skip = u64::from(le16(&header, 26)) + u64::from(le16(&header, 28));
        if entry.offset + 30 + skip + entry.compressed > length {
            return Err(damaged());
        }
        file.seek(SeekFrom::Current(skip as i64))?;
        let raw = (&mut file).take(entry.compressed);
        let at = path.iter().fold(to.to_path_buf(), |dir, p| dir.join(p));
        if let Some(parent) = at.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = File::create(at)?;
        let written = if entry.method == 0 {
            io::copy(&mut raw.take(entry.size), &mut out)
        } else {
            io::copy(&mut DeflateDecoder::new(raw).take(entry.size), &mut out)
        };
        if written.map_err(|_| damaged())? != entry.size {
            return Err(damaged());
        }
    }
    Ok(())
}
