//! The drawing helpers of the launcher: its fonts, the bevelled panels, buttons and boxes.

use rustyzoo::Framebuffer;
use rustyzoo::text::{Font, Justify, Rect, Style, draw, to_cp1252};

use super::{FIELD, INK, LEAF, Rgb, SAND, W, WOOD};

/// The fonts of the launcher, Liberation Sans at pixel sizes 22, 16, 13, 12 and 11.
pub(crate) struct Fonts {
    pub(crate) title: Font,
    pub(crate) play: Font,
    pub(crate) bold: Font,
    pub(crate) body: Font,
    pub(crate) note: Font,
}

impl Fonts {
    pub(crate) fn new() -> Fonts {
        Fonts {
            title: Font::request("Arial Bold", "16"),
            play: Font::request("Arial Bold", "12"),
            bold: Font::request("Arial Bold", "10"),
            body: Font::request("Arial", "9"),
            note: Font::request("Arial", "8"),
        }
    }
}

/// `text` cut at the start to `width` pixels of `font`, with "..." in front when cut.
pub(crate) fn fit(font: &Font, text: &str, width: i32) -> Vec<u8> {
    let bytes = to_cp1252(text);
    if font.width(&bytes) <= width {
        return bytes;
    }
    (1..bytes.len())
        .map(|cut| [b"...".as_slice(), &bytes[cut..]].concat())
        .find(|short| font.width(short) <= width)
        .unwrap_or_default()
}

/// A box with its `label`, ticked or not, in the rectangle `[l, t, r, b]`.
pub(crate) fn checkbox(
    fb: &mut Framebuffer,
    fonts: &mut Fonts,
    [l, t, _, b]: [i32; 4],
    (label, on, ink): (&[u8], bool, Rgb),
) {
    let top = (t + b) / 2 - 6;
    bevel(fb, [l, top, l + 12, top + 12], [FIELD, SAND[2], SAND[1]], 1);
    if on {
        line(fb, (l + 3, top + 6), (l + 5, top + 9), INK);
        line(fb, (l + 5, top + 9), (l + 9, top + 3), INK);
        line(fb, (l + 4, top + 6), (l + 6, top + 9), INK);
        line(fb, (l + 6, top + 9), (l + 10, top + 3), INK);
    }
    let label_at = (&mut fonts.body, l + 20, W, top + 6);
    write(fb, label_at, label, ink, Justify::Left);
}

pub(crate) fn set(fb: &mut Framebuffer, x: i32, y: i32, [r, g, b]: Rgb) {
    let at = (y * W + x) as usize * 4;
    if (0..W).contains(&x) && y >= 0 && at + 4 <= fb.pixels.len() {
        fb.pixels[at..at + 4].copy_from_slice(&[r, g, b, 255]);
    }
}

pub(crate) fn line(fb: &mut Framebuffer, (x0, y0): (i32, i32), (x1, y1): (i32, i32), colour: Rgb) {
    let steps = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
    for i in 0..=steps {
        let at = |a: i32, b: i32| a + ((b - a) * i * 2 + steps) / (steps * 2);
        set(fb, at(x0, x1), at(y0, y1), colour);
    }
}

/// A filled rectangle with `width` pixels of light top and left edges and dark bottom and right
/// ones; `[face, light, dark]`.
pub(crate) fn bevel(
    fb: &mut Framebuffer,
    [l, t, r, b]: [i32; 4],
    [face, light, dark]: [Rgb; 3],
    width: i32,
) {
    for y in t..=b {
        for x in l..=r {
            set(fb, x, y, face);
        }
    }
    for i in 0..width {
        line(fb, (l + i, t + i), (r - i, t + i), light);
        line(fb, (l + i, t + i), (l + i, b - i), light);
        line(fb, (l + i, b - i), (r - i, b - i), dark);
        line(fb, (r - i, t + i), (r - i, b - i), dark);
    }
}

pub(crate) fn button(
    fb: &mut Framebuffer,
    font: &mut Font,
    [l, t, r, b]: [i32; 4],
    text: &[u8],
    colours: [Rgb; 3],
    ink: Rgb,
) {
    let [l0, t0, r0, b0] = [l - 1, t - 1, r + 1, b + 1];
    for (from, to) in [
        ((l0, t0), (r0, t0)),
        ((l0, b0), (r0, b0)),
        ((l0, t0), (l0, b0)),
        ((r0, t0), (r0, b0)),
    ] {
        line(fb, from, to, WOOD[2]);
    }
    bevel(fb, [l, t, r, b], colours, 2);
    write(
        fb,
        (font, l, r + 1, (t + b) / 2),
        text,
        ink,
        Justify::Center,
    );
}

/// A disc of diameter `d` in the square at `(x, y)`, its edge in `edge`.
pub(crate) fn disc(fb: &mut Framebuffer, x: i32, y: i32, d: i32, fill: Rgb, edge: Rgb) {
    let r2 = d * d; // radius squared, in halves of a pixel squared times 4
    for py in 0..d {
        for px in 0..d {
            let (dx, dy) = (2 * px + 1 - d, 2 * py + 1 - d);
            let dist = dx * dx + dy * dy;
            if dist <= r2 {
                let rim = dist > (d - 2) * (d - 2);
                set(fb, x + px, y + py, if rim { edge } else { fill });
            }
        }
    }
}

pub(super) fn radio(fb: &mut Framebuffer, x: i32, y: i32, on: bool) {
    disc(fb, x, y, 13, FIELD, SAND[2]);
    // The upper half of the rim is darker, as if sunk.
    for py in 0..6 {
        for px in 0..13 {
            let (dx, dy) = (2 * px - 12, 2 * py - 12);
            let dist = dx * dx + dy * dy;
            if dist <= 169 && dist > 121 {
                set(fb, x + px, y + py, WOOD[2]);
            }
        }
    }
    if on {
        disc(fb, x + 3, y + 3, 7, LEAF[2], LEAF[2]);
    }
}

/// The application icon with its top left corner at `(x, y)`, its transparent pixels left out.
pub(crate) fn icon(fb: &mut Framebuffer, x: i32, y: i32) {
    let Ok((side, rgba)) = crate::window::icon_pixels() else {
        return;
    };
    for (n, p) in rgba.as_chunks::<4>().0.iter().enumerate() {
        let (px, py) = ((n as u32 % side) as i32, (n as u32 / side) as i32);
        if p[3] >= 128 {
            set(fb, x + px, y + py, [p[0], p[1], p[2]]);
        }
    }
}

/// One line of `text` with `font`, between `left` and `right`, centred on the row `mid`.
pub(crate) fn write(
    fb: &mut Framebuffer,
    (font, left, right, mid): (&mut Font, i32, i32, i32),
    text: &[u8],
    color: Rgb,
    justify: Justify,
) {
    let top = mid - font.line_height() / 2;
    let rect = Rect {
        left,
        top,
        right,
        bottom: top + font.line_height(),
    };
    let style = Style {
        color,
        justify,
        shadow: false,
    };
    draw(fb, font, rect, text, &style);
}
