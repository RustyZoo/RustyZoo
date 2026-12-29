//! The exhibit records `KEEP` holds for the fences and tank walls that wait (mods 28.2): the
//! locale of the file the record comes from, then the habitat layout of version 106 with no show
//! info, so a tank that is gone comes back with an empty schedule.

use crate::zoo::habitat::{Habitat, habitat, write};
use crate::zoo::{HabitatInfo, MAX_VERSION, Reader, Tank};

/// The bytes of a record from the first habitat values: `locale`, then the record written in its
/// code page. `None` when a character of the name is not in it.
pub(crate) fn make(
    place: ((i32, i32), ((i32, i32), i32)),
    info: &HabitatInfo,
    tank: Option<&Tank>,
    locale: u32,
) -> Option<Vec<u8>> {
    let mut out = crate::zoo::write::Out(locale.to_le_bytes().to_vec(), locale);
    write(&mut out, place, info, tank, None).ok()?;
    Some(out.0)
}

/// The record at the start of `data`, read in the code page of its own locale, with that locale
/// and how many bytes it takes. A record that holds a show info is not one of ours.
pub(crate) fn read(data: &[u8]) -> Option<(Habitat, u32, usize)> {
    let (head, body) = data.split_first_chunk::<4>()?;
    let locale = u32::from_le_bytes(*head);
    let mut r = Reader::new(body, MAX_VERSION);
    r.lang = locale;
    let record = habitat(&mut r).ok().filter(|h| h.4.is_none())?;
    Some((record, locale, data.len() - r.data.len()))
}

/// How many bytes the record at the start of `data` takes.
pub(super) fn length(data: &[u8]) -> Option<usize> {
    read(data).map(|(_, _, n)| n)
}
