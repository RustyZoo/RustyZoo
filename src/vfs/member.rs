//! Reading one member of an archive by its local header.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};

use flate2::read::DeflateDecoder;

use super::{Failure, LOCAL_SIGNATURE, Member, buffer, check_size, io_failure, le16, le32};

/// The most that deflate can expand its input: 1032 to 1, plus a little for the framing.
pub(super) fn deflate_limit(compressed: u64) -> u64 {
    compressed * 1032 + 64
}

/// Reads a member by its local header, like the game: the sizes, method and flags there decide,
/// not those of the central directory.
///
/// With `streaming` (an archive of a mod) a member whose local header has flag bit 3, written in
/// streaming mode, which the game cannot read, is read with the sizes of the central directory. They
/// are as untrusted as the others: the same limits apply, and a member that is shorter or longer
/// than they say is damaged.
pub(super) fn read_member(
    file: &mut File,
    member: &Member,
    streaming: bool,
) -> Result<Vec<u8>, Failure> {
    let length = file.metadata().map_err(io_failure)?.len();
    file.seek(SeekFrom::Start(member.offset))
        .map_err(io_failure)?;
    let mut header = [0u8; 30];
    file.read_exact(&mut header).map_err(io_failure)?;
    if header[..4] != LOCAL_SIGNATURE {
        return Err(Failure::Damaged("bad local header".to_string()));
    }
    let (flags, method) = (le16(&header, 6), le16(&header, 8));
    let (mut compressed, mut size) = (le32(&header, 18) as u64, le32(&header, 22) as u64);
    let skip = le16(&header, 26) as u64 + le16(&header, 28) as u64;
    if flags & 1 != 0 {
        return Err(Failure::Stop("the member is encrypted".to_string()));
    }
    if method != 0 && method != 8 {
        return Err(Failure::Stop(format!("unsupported method {method}")));
    }
    let streamed = streaming && flags & 8 != 0;
    if streamed {
        (compressed, size) = (member.compressed, member.size);
        if compressed == 0 || (method == 0 && compressed != size) {
            return Err(Failure::Damaged(
                "its sizes in the central directory do not fit".to_string(),
            ));
        }
    } else if compressed == 0 || size == 0 {
        let streamed = if flags & 8 != 0 {
            " (written in streaming mode: the sizes follow the data, and the original cannot read it)"
        } else {
            ""
        };
        return Err(Failure::Stop(format!(
            "its local header declares size 0{streamed}"
        )));
    }
    check_size(size)?;
    if member.offset + 30 + skip + compressed > length {
        return Err(Failure::Damaged(
            "its data runs past the end of the file".to_string(),
        ));
    }
    if method == 8 && size > deflate_limit(compressed) {
        return Err(Failure::Damaged(
            "it declares more bytes than its data can inflate to".to_string(),
        ));
    }
    file.seek(SeekFrom::Current(skip as i64))
        .map_err(io_failure)?;
    let raw = file.take(compressed);
    let mut data = buffer(size)?;
    // `take` keeps a lying header from producing more than the declared size.
    if method == 0 {
        raw.take(size).read_to_end(&mut data)
    } else {
        let mut inflated = DeflateDecoder::new(raw);
        (&mut inflated)
            .take(size)
            .read_to_end(&mut data)
            .and_then(|n| {
                // A size of the central directory that is too small would cut the member short.
                let more = if streamed {
                    inflated.read(&mut [0u8])?
                } else {
                    0
                };
                if more != 0 {
                    return Err(io::Error::from(io::ErrorKind::InvalidData));
                }
                Ok(n)
            })
    }
    .map_err(io_failure)?;
    if data.len() as u64 != size {
        return Err(Failure::Damaged(
            "it is shorter than its declared size".to_string(),
        ));
    }
    Ok(data)
}
