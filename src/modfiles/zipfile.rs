//! The structure of a ZIP file, read with the checks a safe unpacking needs: the central directory
//! only, and one member at a time. Anything that is not a ZIP file this reads gives `None`.

use std::io::{self, Read, Seek, SeekFrom, Write};

use flate2::read::DeflateDecoder;

use super::AddError;

/// The largest central directory read: a ZIP file with more is not read.
const MAX_DIRECTORY: u64 = 16 << 20;

/// One entry of the central directory.
#[derive(Clone)]
pub(super) struct Entry {
    /// The name as the file gives it, with `/` or `\` between folders.
    pub(super) name: String,
    pub(super) flags: u16,
    pub(super) method: u16,
    compressed: u64,
    pub(super) size: u64,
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
pub(super) fn read_entries<R: Read + Seek>(file: &mut R) -> io::Result<Option<Vec<Entry>>> {
    const END: [u8; 4] = *b"PK\x05\x06";
    let length = file.seek(SeekFrom::End(0))?;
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

/// Writes the content of `entry`, read from the ZIP file `file`, to `out`.
pub(super) fn read_member<R: Read + Seek>(
    file: &mut R,
    entry: &Entry,
    out: &mut impl Write,
) -> Result<(), AddError> {
    let damaged = || AddError::Io("this ZIP file is damaged".into());
    let length = file.seek(SeekFrom::End(0))?;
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
    let raw = file.take(entry.compressed);
    let written = if entry.method == 0 {
        io::copy(&mut raw.take(entry.size), out)
    } else {
        io::copy(&mut DeflateDecoder::new(raw).take(entry.size), out)
    };
    if written.map_err(|_| damaged())? != entry.size {
        return Err(damaged());
    }
    Ok(())
}

/// The folders and the file name of an entry name, `.` and empty parts left out; the file name is
/// empty for a folder.
pub(super) fn parts(name: &str) -> (Vec<&str>, &str) {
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

/// Whether the entry could write outside the folder, or is a link.
pub(super) fn leaves(entry: &Entry) -> bool {
    let name = entry.name.as_str();
    let link = entry.mode.is_some_and(|mode| mode & 0o170_000 == 0o120_000);
    link || name.contains('\0')
        || name.starts_with(['/', '\\'])
        || name
            .split(['/', '\\'])
            .any(|p| p == ".." || p.contains(':'))
}
