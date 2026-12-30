//! The sections kept as read, written in the form of version 106 (save games 6 and 11.2): the
//! fields a version lacks take the value the original writes for them.

use std::borrow::Cow;

/// The date the original puts in a date field that has none: 1 January 2000.
pub(crate) const NEVER: u64 = 125_911_584_000_000_000;

/// The research section of a file before version 40, which has none: no record.
pub(super) const NO_RESEARCH: [u8; 8] = [0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff];

/// The scenario block `kept`: before version 51 it is a size and the name alone, which becomes a
/// block with no goal state. A block in the form of 106 stays as it is.
pub(super) fn scenario(kept: &[u8]) -> Cow<'_, [u8]> {
    let word = |at: usize| {
        let b = kept.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes(b.try_into().unwrap()) as usize)
    };
    let size = word(0).unwrap_or(0);
    let goals = word(4).and_then(|name| Some((name, word(name.checked_add(8)?)?)));
    if size == 0 || goals.is_some_and(|(n, g)| n.checked_add(g).map(|n| n + 8) == Some(size)) {
        return Cow::Borrowed(kept);
    }
    let name = &kept[4..];
    let head = [name.len() as u32 + 8, name.len() as u32].map(u32::to_le_bytes);
    Cow::Owned([&head.concat()[..], name, &[0; 4]].concat())
}
