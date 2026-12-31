//! Writing an animation set: the reverse of reading one (`render-ani`). From pictures it makes
//! the `.ani` file, one sprite file per screen direction the set needs and one palette, in the
//! layout the format comment of the parent module describes.
//!
//! A picture is named `all` (one picture for every direction) or `dir<K>-<NAME>` (`dir0-N`,
//! `dir1-NE`, ... as `render-ani` writes them), with `-1`, `-2` ... for the next frames. The
//! directions given decide the set: `all` alone makes one sprite file, N NE E SE S the usual five
//! and NE SE SW NW the four of a placed object. Every picture has the same size and the same
//! anchor, and is cut to the box of its opaque pixels.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::{MAX_COLORS, MAX_DIMENSION, SpriteError, error};
use crate::Framebuffer;

/// The names of the eight screen directions, in the order of the numbers 0 to 7.
pub const DIRECTIONS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

/// The longest path of an animation set the original takes (entity types 9.2, hard limit 2).
pub const MAX_PATH: usize = 63;

/// The alpha from which a pixel is opaque; less is transparent.
const OPAQUE: u8 = 128;

/// The most runs a row holds: the count is one byte.
const MAX_RUNS: usize = 255;

/// The five views of a usual set, the four of a placed object, and the one of a plain picture.
const FIVE: [u8; 5] = [0, 1, 2, 3, 4];
const FOUR: [u8; 4] = [1, 3, 5, 7];

/// A picture that the maker names: its file name without `.png`, and its pixels.
pub type Picture = (String, Framebuffer);

/// The default anchor of a picture of `width` x `height`: the middle column, half a tile
/// diamond (16 rows) above the bottom row, so an object drawn on the 64 x 32 diamond of a tile
/// whose lowest corner is the bottom row stands in the middle of the tile.
pub fn default_anchor(width: u32, height: u32) -> (i32, i32) {
    ((width / 2) as i32, height as i32 - 16)
}

/// The files of an animation set made from `pictures`, as (path inside the mod, bytes):
/// `<name>/<last>.ani`, the sprite files `<name>/<direction>` and `<name>/<last>.pal`, where
/// `<last>` is the last part of `name`. `anchor` is the pixel of the pictures that sits on the
/// object (see [`default_anchor`]); `delay_ms` is the time of each frame.
///
/// Fails, with a message that names the cause, if the name has fewer than 2 or more than 4 parts,
/// a part with a character other than letters, digits, `_` and `-`, or the path of the `.ani`
/// file is over [`MAX_PATH`]; if a picture is named wrongly, the pictures do not make a set, have
/// frames missing or a different size; if there are more than 255 colours (palette entry 0 is
/// the marker of transparent pixels); or if a row needs more than 255 runs.
pub fn make_ani(
    name: &str,
    pictures: &[Picture],
    delay_ms: u32,
    anchor: Option<(i32, i32)>,
) -> Result<Vec<(String, Vec<u8>)>, SpriteError> {
    let parts: Vec<&str> = name.split('/').collect();
    let ok = |part: &&str| {
        !part.is_empty() && (part.bytes()).all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    };
    if !(2..=4).contains(&parts.len()) || !parts.iter().all(ok) {
        return error(format!(
            "name {name:?}: give 2 to 4 parts joined by /, made of letters, digits, _ and -"
        ));
    }
    let last = parts[parts.len() - 1];
    let ani = format!("{name}/{last}.ani");
    if ani.len() > MAX_PATH {
        return error(format!(
            "{ani} has {} characters: the original takes {MAX_PATH} at most",
            ani.len()
        ));
    }
    let views = views(pictures)?;
    let (width, height) = (pictures[0].1.width, pictures[0].1.height);
    for (stem, picture) in pictures {
        if (picture.width, picture.height) != (width, height) {
            return error(format!(
                "{stem}.png is {}x{}, not {width}x{height} like {}.png",
                picture.width, picture.height, pictures[0].0
            ));
        }
        if picture.width.max(picture.height) > u32::from(MAX_DIMENSION) {
            return error(format!("{stem}.png is larger than {MAX_DIMENSION} pixels"));
        }
    }
    let anchor = anchor.unwrap_or_else(|| default_anchor(width, height));
    let order = palette(pictures.iter().map(|p| &p.1))?;
    let colors: HashMap<[u8; 3], u8> = (order.iter().zip(1..=u8::MAX))
        .map(|(&c, i)| (c, i))
        .collect();

    let pal = format!("{name}/{last}.pal");
    let mut files = Vec::new();
    let mut extents: Option<[i32; 4]> = None;
    for (entry, frames) in &views {
        let mut data = Vec::new();
        data.extend(delay_ms.to_le_bytes());
        data.extend((pal.len() as u32 + 1).to_le_bytes());
        data.extend(pal.as_bytes());
        data.push(0);
        data.extend((frames.len() as u32).to_le_bytes());
        for picture in frames {
            let (frame, area) = encode_frame(picture, &colors, anchor)?;
            data.extend((frame.len() as u32).to_le_bytes());
            data.extend(frame);
            extents = Some(extents.map_or(area, |e| {
                [
                    e[0].min(area[0]),
                    e[1].min(area[1]),
                    e[2].max(area[2]),
                    e[3].max(area[3]),
                ]
            }));
        }
        files.push((format!("{name}/{entry}"), data));
    }
    let [x0, y0, x1, y1] = extents.unwrap_or_default();
    let mut text = String::from("[animation]\r\n");
    for (at, part) in parts.iter().enumerate() {
        text += &format!("dir{at} = {part}\r\n");
    }
    for (entry, _) in &views {
        text += &format!("animation = {entry}\r\n");
    }
    text += &format!("x0 = {x0}\r\ny0 = {y0}\r\nx1 = {x1}\r\ny1 = {y1}\r\n");
    files.insert(0, (ani, text.into_bytes()));
    let mut palette_file = (order.len() as u32 + 1).to_le_bytes().to_vec();
    palette_file.extend([255, 0, 255, 0]);
    for [r, g, b] in order {
        palette_file.extend([r, g, b, 255]);
    }
    files.push((pal, palette_file));
    Ok(files)
}

/// The sprite files of the set: the entry name of each and its frames in order, from the names
/// of the pictures.
fn views(pictures: &[Picture]) -> Result<Vec<(&'static str, Vec<&Framebuffer>)>, SpriteError> {
    let mut found: BTreeMap<(Option<u8>, usize), &Framebuffer> = BTreeMap::new();
    for (stem, picture) in pictures {
        let Some(key) = parse_stem(stem) else {
            return error(format!(
                "{stem}.png: not a picture name; use all.png or dir<0-7>-<{}>.png, \
                 then -1, -2 ... before .png for the next frames",
                DIRECTIONS.join("|")
            ));
        };
        if found.insert(key, picture).is_some() {
            return error(format!("{stem}.png: the same picture is there twice"));
        }
    }
    let directions: Vec<u8> = found
        .keys()
        .filter_map(|&(d, _)| d)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let entries: Vec<(Option<u8>, &'static str)> = match &directions[..] {
        [] if !found.is_empty() => vec![(None, "N")],
        d if d == FIVE => FIVE.map(|d| (Some(d), DIRECTIONS[usize::from(d)])).to_vec(),
        d if d == FOUR => FOUR.map(|d| (Some(d), DIRECTIONS[usize::from(d)])).to_vec(),
        [] => return error("no picture"),
        d => {
            let list: Vec<&str> = d.iter().map(|&d| DIRECTIONS[usize::from(d)]).collect();
            return error(format!(
                "the pictures of {} do not make a set: give all.png alone, or the five \
                 N NE E SE S (dir0 to dir4), or the four NE SE SW NW (dir1, dir3, dir5, dir7); \
                 SW, W and NW of five are the game's mirror images",
                list.join(" ")
            ));
        }
    };
    if found.keys().any(|&(d, _)| d.is_none()) && !directions.is_empty() {
        return error("all.png cannot go with pictures of single directions");
    }
    let mut views = Vec::new();
    for (direction, entry) in entries {
        let frames: Vec<&Framebuffer> = found
            .range((direction, 0)..=(direction, usize::MAX))
            .map(|(_, &p)| p)
            .collect();
        // The keys of one direction are its frame numbers: they must run from 0 without a gap.
        if found
            .range((direction, frames.len())..=(direction, usize::MAX))
            .count()
            != 0
        {
            return error(format!("{entry}: a frame is missing before the last"));
        }
        views.push((entry, frames));
    }
    let count = views[0].1.len();
    if let Some((entry, frames)) = views.iter().find(|v| v.1.len() != count) {
        return error(format!(
            "{entry} has {} frames, {} has {count}",
            frames.len(),
            views[0].0
        ));
    }
    Ok(views)
}

/// The direction (`None` for `all`) and frame number of a picture name.
fn parse_stem(stem: &str) -> Option<(Option<u8>, usize)> {
    let lower = stem.to_ascii_lowercase();
    let (base, frame) = match lower.rsplit_once('-') {
        Some((base, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => {
            (base, n.parse::<usize>().ok().filter(|&n| n >= 1)?)
        }
        _ => (&lower[..], 0),
    };
    if base == "all" {
        return Some((None, frame));
    }
    let (digit, name) = base.strip_prefix("dir")?.split_once('-')?;
    let direction: u8 = digit.parse().ok().filter(|d| *d < 8)?;
    (digit.len() == 1 && DIRECTIONS[usize::from(direction)].eq_ignore_ascii_case(name))
        .then_some((Some(direction), frame))
}

fn opaque(picture: &Framebuffer, x: u32, y: u32) -> bool {
    picture.pixels[((y * picture.width + x) * 4 + 3) as usize] >= OPAQUE
}

fn rgb(picture: &Framebuffer, x: u32, y: u32) -> [u8; 3] {
    let at = ((y * picture.width + x) * 4) as usize;
    picture.pixels[at..at + 3].try_into().unwrap()
}

/// The colours of the opaque pixels in the order they first appear; entry `i` of the palette
/// file is `i + 1` of them, the entry 0 being the marker of transparent pixels.
fn palette<'a>(
    pictures: impl Iterator<Item = &'a Framebuffer>,
) -> Result<Vec<[u8; 3]>, SpriteError> {
    let (mut order, mut seen) = (Vec::new(), HashSet::new());
    for picture in pictures {
        for (y, x) in (0..picture.height).flat_map(|y| (0..picture.width).map(move |x| (y, x))) {
            if opaque(picture, x, y) && seen.insert(rgb(picture, x, y)) {
                order.push(rgb(picture, x, y));
            }
        }
    }
    if order.len() >= MAX_COLORS {
        return error(format!(
            "the pictures have {} colours, the palette keeps {} (its entry 0 is the marker of              transparent pixels): reduce the colours in your paint program",
            order.len(),
            MAX_COLORS - 1
        ));
    }
    Ok(order)
}

/// The data of one frame (without its size field) cut to the opaque pixels of `picture`, and
/// its box around the anchor: left, top, right, bottom.
fn encode_frame(
    picture: &Framebuffer,
    colors: &HashMap<[u8; 3], u8>,
    (ax, ay): (i32, i32),
) -> Result<(Vec<u8>, [i32; 4]), SpriteError> {
    let mut bounds: Option<[u32; 4]> = None;
    for y in 0..picture.height {
        for x in 0..picture.width {
            if opaque(picture, x, y) {
                bounds = Some(bounds.map_or([x, y, x, y], |b| {
                    [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]
                }));
            }
        }
    }
    let mut data = Vec::new();
    let Some([left, top, right, bottom]) = bounds else {
        // Nothing opaque: the frame has no size and no row.
        data.extend([0u8; 10]);
        return Ok((data, [0; 4]));
    };
    let (width, height) = (right - left + 1, bottom - top + 1);
    let offset = |anchor: i32, edge: u32, what: &str| {
        i16::try_from(i64::from(anchor) - i64::from(edge))
            .map_err(|_| SpriteError(format!("the anchor is too far from the picture ({what})")))
    };
    let (x_offset, y_offset) = (offset(ax, left, "x")?, offset(ay, top, "y")?);
    for field in [
        height as u16,
        width as u16,
        y_offset as u16,
        x_offset as u16,
        0,
    ] {
        data.extend(field.to_le_bytes());
    }
    for y in top..=bottom {
        let mut runs: Vec<(u8, Vec<u8>)> = Vec::new();
        let (mut x, mut skip) = (left, 0usize);
        while x <= right {
            if !opaque(picture, x, y) {
                (x, skip) = (x + 1, skip + 1);
                continue;
            }
            let mut indexes = Vec::new();
            while x <= right && opaque(picture, x, y) && indexes.len() < 255 {
                indexes.push(colors[&rgb(picture, x, y)]);
                x += 1;
            }
            // A skip over 255 goes in runs that draw nothing.
            for _ in 0..skip / 255 {
                runs.push((255, Vec::new()));
            }
            runs.push(((skip % 255) as u8, indexes));
            skip = 0;
        }
        if runs.len() > MAX_RUNS {
            return error(format!(
                "row {y} of a picture needs {} runs of pixels, at most {MAX_RUNS}: \
                 fewer gaps in that row",
                runs.len()
            ));
        }
        data.push(runs.len() as u8);
        for (skip, indexes) in runs {
            data.extend([skip, indexes.len() as u8]);
            data.extend(indexes);
        }
    }
    let (x, y) = (-i32::from(x_offset), -i32::from(y_offset));
    Ok((data, [x, y, x + width as i32, y + height as i32]))
}

#[cfg(test)]
mod tests;
