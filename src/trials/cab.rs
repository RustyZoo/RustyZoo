//! A bounded reader for the standard Cabinet files (CAB 1.3) that the two trial installers carry
//! as a `CABFILE` resource, and their extraction.
//!
//! Only what the installers need is read: one cabinet, stored or LZX folders, no reserved fields,
//! no spanning. Every offset, size and count comes from an untrusted file and is checked against
//! it, and a file name that could leave the target folder is refused, so a malformed or hostile
//! cabinet gives an error. The checksums of the data blocks are not verified: the caller checks
//! the SHA-256 of the whole file.

use std::collections::HashSet;
use std::error::Error;
use std::fmt;
use std::fs;
use std::path::Path;

use lzxd::{Lzxd, WindowSize};

use crate::pe::{self, PeError};
use crate::text::from_cp1252;

/// Why a cabinet could not be read or extracted. The message is a single line.
#[derive(Debug)]
pub struct CabError(String);

impl fmt::Display for CabError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for CabError {}

impl From<PeError> for CabError {
    fn from(e: PeError) -> Self {
        CabError(e.to_string())
    }
}

fn error<T>(message: impl Into<String>) -> Result<T, CabError> {
    Err(CabError(message.into()))
}

/// The cabinet inside an installer: its `CABFILE` resource.
pub fn from_installer(exe: &[u8]) -> Result<&[u8], CabError> {
    let found = pe::resources(exe)?;
    match found
        .iter()
        .find(|r| r.kind.is_name("CABFILE") || r.name.is_name("CABFILE"))
    {
        Some(r) => Ok(r.data),
        None => error("the installer has no CABFILE resource"),
    }
}

/// The header of the cabinet, the folder entries and the file entries are all inside this.
const HEADER: usize = 36;
/// A file name has at most this many bytes in the format; a longer one is not read.
const MAX_NAME: usize = 256;
/// In `iFolder`: the file continues from or into another cabinet.
const SPANNING: u16 = 0xFFFD;
/// In the attributes of a file: the name is UTF-8 (otherwise the Windows-1252 code page).
const NAME_IS_UTF8: u16 = 0x80;
/// A data block holds at most this much uncompressed data (one LZX chunk).
const BLOCK_MAX: usize = 32 * 1024;
/// The files of a cabinet add up to at most this many bytes (the installers hold under 100 MB).
const TOTAL_MAX: u64 = 512 * 1024 * 1024;
/// Windows opens a device, not a file, for these names with any extension.
const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Method {
    Stored,
    Lzx(WindowSize),
}

struct Folder {
    /// The offset in the cabinet of its first data block.
    first: usize,
    blocks: u16,
    method: Method,
}

/// One file of the cabinet.
#[derive(Debug)]
pub struct Entry {
    /// The safe relative path, folders separated by `/`.
    pub path: String,
    pub size: u32,
    folder: usize,
    /// Where it starts in the uncompressed data of its folder.
    offset: u32,
}

/// A parsed cabinet; its data stay in the buffer it was read from.
pub struct Cab<'a> {
    data: &'a [u8],
    folders: Vec<Folder>,
    files: Vec<Entry>,
}

fn bytes(data: &[u8], offset: usize, len: usize) -> Result<&[u8], CabError> {
    match offset
        .checked_add(len)
        .and_then(|end| data.get(offset..end))
    {
        Some(b) => Ok(b),
        None => error("the cabinet is truncated or has an offset outside the file"),
    }
}

fn u16_at(data: &[u8], offset: usize) -> Result<u16, CabError> {
    Ok(u16::from_le_bytes(
        bytes(data, offset, 2)?.try_into().unwrap(),
    ))
}

fn u32_at(data: &[u8], offset: usize) -> Result<u32, CabError> {
    Ok(u32::from_le_bytes(
        bytes(data, offset, 4)?.try_into().unwrap(),
    ))
}

fn window(bits: u16) -> Option<WindowSize> {
    const SIZES: [WindowSize; 7] = [
        WindowSize::KB32,
        WindowSize::KB64,
        WindowSize::KB128,
        WindowSize::KB256,
        WindowSize::KB512,
        WindowSize::MB1,
        WindowSize::MB2,
    ];
    SIZES.get(usize::from(bits.checked_sub(15)?)).copied()
}

/// The relative path of a file name (folders are separated by `\`, `/` is accepted), or an error
/// when it is empty, absolute, has a drive, an empty, `.` or `..` part, or a part that Windows
/// would change or refuse (a device name such as `nul` or `com1`, with or without extension).
fn safe_path(raw: &[u8], utf8: bool) -> Result<String, CabError> {
    let name = if utf8 {
        match std::str::from_utf8(raw) {
            Ok(s) => s.to_string(),
            Err(_) => return error("a file name is not valid UTF-8"),
        }
    } else {
        raw.iter().map(|&b| from_cp1252(b)).collect()
    };
    let parts: Vec<&str> = name.split(['\\', '/']).collect();
    for part in &parts {
        let bad = part.is_empty()
            || *part == "."
            || *part == ".."
            || part.ends_with(['.', ' '])
            || part.contains(|c: char| c.is_control() || ":*?\"<>|".contains(c));
        if bad || is_device(part) {
            return error(format!("unsafe file name {name:?}"));
        }
    }
    Ok(parts.join("/"))
}

/// Whether Windows takes a path part for a device: `con`, `prn`, `aux`, `nul`, `com1` to `com9`,
/// `lpt1` to `lpt9`, in any case, followed by nothing or by an extension.
fn is_device(part: &str) -> bool {
    let stem = part
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_lowercase();
    DEVICES.contains(&stem.as_str())
        || (stem.len() == 4
            && (stem.starts_with("com") || stem.starts_with("lpt"))
            && matches!(stem.as_bytes()[3], b'1'..=b'9'))
}

/// Checks that the data blocks of the folders are disjoint, by walking the block headers of each
/// folder up to the start of the next one.
fn check_disjoint(data: &[u8], folders: &[Folder]) -> Result<(), CabError> {
    let mut order: Vec<&Folder> = folders.iter().filter(|f| f.blocks > 0).collect();
    order.sort_by_key(|f| f.first);
    for (i, f) in order.iter().enumerate() {
        let limit = order.get(i + 1).map_or(data.len(), |n| n.first);
        let mut at = f.first;
        for _ in 0..f.blocks {
            let packed = usize::from(u16_at(data, at + 4)?);
            at += 8 + packed;
            if at > limit {
                return error("two folders share or overlap their data blocks");
            }
        }
    }
    Ok(())
}

impl<'a> Cab<'a> {
    /// Reads the header, the folders and the file list of a cabinet.
    pub fn new(data: &'a [u8]) -> Result<Cab<'a>, CabError> {
        if bytes(data, 0, 4)? != b"MSCF" {
            return error("not a cabinet: no MSCF signature");
        }
        bytes(data, 0, HEADER)?;
        let size = u32_at(data, 8)? as usize;
        let data = bytes(data, 0, size.max(HEADER))?;
        let first_file = u32_at(data, 16)? as usize;
        if (data[25], data[24]) != (1, 3) {
            return error("only cabinet version 1.3 is supported");
        }
        let (folder_count, file_count) = (
            usize::from(u16_at(data, 26)?),
            usize::from(u16_at(data, 28)?),
        );
        let flags = u16_at(data, 30)?;
        if flags & 3 != 0 {
            return error("a cabinet that spans several files is not supported");
        }
        if flags & 4 != 0 {
            return error("a cabinet with reserved fields is not supported");
        }
        let mut folders = Vec::new();
        for i in 0..folder_count {
            let at = HEADER + i * 8;
            let method = match u16_at(data, at + 6)? {
                0 => Method::Stored,
                t if t & 0xF == 3 => match window(t >> 8) {
                    Some(w) if t & 0xE0 == 0 => Method::Lzx(w),
                    _ => {
                        return error(format!("unsupported LZX window in compression type {t:#x}"));
                    }
                },
                t => return error(format!("unsupported compression type {t:#x}")),
            };
            let first = u32_at(data, at)? as usize;
            let blocks = u16_at(data, at + 4)?;
            bytes(data, first, 0)?;
            folders.push(Folder {
                first,
                blocks,
                method,
            });
        }
        check_disjoint(data, &folders)?;
        let mut files = Vec::new();
        let (mut names, mut total) = (HashSet::new(), 0u64);
        let mut at = first_file;
        for _ in 0..file_count {
            let (size, offset) = (u32_at(data, at)?, u32_at(data, at + 4)?);
            let folder = u16_at(data, at + 8)?;
            if folder >= SPANNING {
                return error("a file that continues in another cabinet is not supported");
            }
            let folder = usize::from(folder);
            if folder >= folders.len() {
                return error("a file names a folder that does not exist");
            }
            let attributes = u16_at(data, at + 14)?;
            let rest = bytes(data, at + 16, 0).map(|_| &data[at + 16..])?;
            let end = match rest.iter().take(MAX_NAME).position(|&b| b == 0) {
                Some(end) => end,
                None => return error("a file name is too long or not terminated"),
            };
            let path = safe_path(&rest[..end], attributes & NAME_IS_UTF8 != 0)?;
            if !names.insert(path.to_lowercase()) {
                return error(format!("two files have the name {path:?} (ignoring case)"));
            }
            total += u64::from(size);
            if total > TOTAL_MAX {
                return error("the files of the cabinet are too large");
            }
            files.push(Entry {
                path,
                size,
                folder,
                offset,
            });
            at += 16 + end + 1;
        }
        Ok(Cab {
            data,
            folders,
            files,
        })
    }

    /// The files, in the order of the cabinet.
    pub fn entries(&self) -> &[Entry] {
        &self.files
    }

    /// Every file with its path and contents.
    pub fn extract(&self) -> Result<Vec<(String, Vec<u8>)>, CabError> {
        let mut out = Vec::new();
        self.walk(None, &mut |e, bytes| {
            out.push((e.path.clone(), bytes));
            Ok(())
        })?;
        Ok(out)
    }

    /// Writes every file under `dir`, with its subfolders, and returns how many. A file that
    /// already exists is replaced. It stops with an error before a file once `stop` is true.
    pub fn extract_to(&self, dir: &Path, stop: &dyn Fn() -> bool) -> Result<usize, CabError> {
        let mut count = 0;
        self.walk(None, &mut |e, bytes| {
            if stop() {
                return error("cancelled");
            }
            let target = dir.join(&e.path);
            let io = |what: &str, err: std::io::Error| {
                CabError(format!("{what} {}: {err}", target.display()))
            };
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|err| io("cannot create the folder of", err))?;
            }
            fs::write(&target, bytes).map_err(|err| io("cannot write", err))?;
            count += 1;
            Ok(())
        })?;
        Ok(count)
    }

    /// The contents of one file (the name is compared without regard to case, `\` or `/`),
    /// decoding its folder only up to the end of that file.
    pub fn file(&self, name: &str) -> Result<Vec<u8>, CabError> {
        let wanted = name.replace('\\', "/");
        let Some(index) = self
            .files
            .iter()
            .position(|e| e.path.eq_ignore_ascii_case(&wanted))
        else {
            return error(format!("no file {name:?} in the cabinet"));
        };
        let mut found = Vec::new();
        self.walk(Some(index), &mut |_, bytes| {
            found = bytes;
            Ok(())
        })?;
        Ok(found)
    }

    /// Calls `sink` for each file with its bytes, folder by folder. With `only`, just that file
    /// (and nothing is decoded after its end).
    fn walk(&self, only: Option<usize>, sink: &mut Sink) -> Result<(), CabError> {
        let mut lists: Vec<Vec<&Entry>> = vec![Vec::new(); self.folders.len()];
        for e in &self.files {
            lists[e.folder].push(e);
        }
        for (fi, mut list) in lists.into_iter().enumerate() {
            if let Some(target) = only {
                let Some(at) = list
                    .iter()
                    .position(|e| std::ptr::eq(*e, &self.files[target]))
                else {
                    continue;
                };
                list.truncate(at + 1);
            }
            let mut expected = 0u64;
            for e in &list {
                if u64::from(e.offset) != expected {
                    return error("the files of a folder are not in order or not adjacent");
                }
                expected += u64::from(e.size);
            }
            if !list.is_empty() {
                self.walk_folder(fi, &list, sink)?;
            }
        }
        Ok(())
    }

    fn walk_folder(&self, fi: usize, list: &[&Entry], sink: &mut Sink) -> Result<(), CabError> {
        let mut blocks = Blocks::new(self.data, &self.folders[fi]);
        let mut chunk: &[u8] = &[];
        let mut buf = Vec::new();
        let mut index = 0;
        while index < list.len() {
            let entry = list[index];
            let need = entry.size as usize - buf.len();
            if need == 0 {
                sink(entry, std::mem::take(&mut buf))?;
                index += 1;
            } else if chunk.is_empty() {
                chunk = match blocks.next()? {
                    Some(c) => c,
                    None => {
                        return error(format!(
                            "the data end before the file {:?} does",
                            entry.path
                        ));
                    }
                };
            } else {
                let n = need.min(chunk.len());
                buf.extend_from_slice(&chunk[..n]);
                chunk = &chunk[n..];
            }
        }
        Ok(())
    }
}

/// What `walk` calls for each file: the entry and its bytes.
type Sink<'s> = dyn FnMut(&Entry, Vec<u8>) -> Result<(), CabError> + 's;

/// The data blocks of one folder, decoded one after the other.
struct Blocks<'a> {
    data: &'a [u8],
    at: usize,
    left: u16,
    lzx: Option<Lzxd>,
}

impl<'a> Blocks<'a> {
    fn new(data: &'a [u8], folder: &Folder) -> Self {
        let lzx = match folder.method {
            Method::Lzx(w) => Some(Lzxd::new(w)),
            Method::Stored => None,
        };
        Blocks {
            data,
            at: folder.first,
            left: folder.blocks,
            lzx,
        }
    }

    /// The uncompressed data of the next block, `None` after the last one.
    fn next(&mut self) -> Result<Option<&[u8]>, CabError> {
        if self.left == 0 {
            return Ok(None);
        }
        self.left -= 1;
        let packed = usize::from(u16_at(self.data, self.at + 4)?);
        let size = usize::from(u16_at(self.data, self.at + 6)?);
        let body = bytes(self.data, self.at + 8, packed)?;
        self.at += 8 + packed;
        if size > BLOCK_MAX {
            return error("a data block is larger than 32 KiB");
        }
        match self.lzx.as_mut() {
            None if packed == size => Ok(Some(body)),
            None => error("a stored data block has two different sizes"),
            Some(lzx) => match lzx.decompress_next(body, size) {
                Ok(out) => Ok(Some(out)),
                Err(e) => error(format!("LZX decoding failed: {e}")),
            },
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
