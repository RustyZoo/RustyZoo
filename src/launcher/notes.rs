//! The changelog pages of the launcher: the notes of the versions newer than the installed one on
//! the update page, and the Changelog page with every version. A [`Page`] holds the text wrapped
//! once to the width of its area; the mouse wheel scrolls it.

use rustyzoo::Framebuffer;
use rustyzoo::changelog::{self, Block, Entry};
use rustyzoo::text::{Font, Justify};

use super::trial::wrap;
use super::{FIELD, Fonts, GREY, Hit, INK, LEAF, SAND, W, bevel, disc, place, write};

/// The indent of the text of a bullet.
const INDENT: i32 = 10;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Version,
    Heading,
    Text,
    /// A bullet; `true` on its first line, which carries the dot.
    Bullet(bool),
}

/// Notes wrapped to a width, and the line shown first.
pub(super) struct Page {
    lines: Vec<(Kind, Vec<u8>)>,
    pub top: usize,
}

impl Page {
    /// The notes of `entries` (in the order given) in French or English, wrapped to `width`
    /// pixels measured by `width_of`.
    pub fn new(
        entries: &[Entry],
        french: bool,
        width: i32,
        width_of: impl Fn(&[u8]) -> i32,
    ) -> Page {
        let mut lines = Vec::new();
        for (i, e) in entries.iter().enumerate() {
            if i > 0 {
                lines.push((Kind::Text, Vec::new()));
            }
            lines.push((Kind::Version, e.version.clone().into_bytes()));
            for block in changelog::parse(e.text(french)) {
                let (kind, text, room) = match block {
                    Block::Heading(t) => (Kind::Heading, t, width),
                    Block::Text(t) => (Kind::Text, t, width),
                    Block::Bullet(t) => (Kind::Bullet(true), t, width - INDENT),
                };
                for (n, line) in wrap(&text, room, &width_of).into_iter().enumerate() {
                    let kind = match kind {
                        Kind::Bullet(_) => Kind::Bullet(n == 0),
                        k => k,
                    };
                    lines.push((kind, line));
                }
            }
        }
        Page { lines, top: 0 }
    }

    /// The `paragraphs` with an empty line between them, wrapped to `width` as in [`Page::new`].
    pub fn of_paragraphs(
        paragraphs: &[String],
        width: i32,
        width_of: impl Fn(&[u8]) -> i32,
    ) -> Page {
        let text = wrap(&paragraphs.join("\n\n"), width, width_of);
        let lines = text.into_iter().map(|line| (Kind::Text, line)).collect();
        Page { lines, top: 0 }
    }

    /// The text of each line.
    #[cfg(test)]
    pub fn texts(&self) -> Vec<Vec<u8>> {
        self.lines.iter().map(|l| l.1.clone()).collect()
    }

    /// Scrolls by `by` lines (negative goes up), keeping `visible` lines in view.
    pub fn scroll(&mut self, by: i32, visible: usize) {
        let last = self.lines.len().saturating_sub(visible) as i32;
        self.top = (self.top as i32).saturating_add(by).clamp(0, last) as usize;
    }
}

/// The rectangle of the notes on the update page: under its two lines, above the box.
pub(super) fn update_area(n: usize, extra: i32) -> [i32; 4] {
    [24, 98, W - 38, place(Hit::Quit, n, extra)[1] - 26]
}

/// The rectangle of the notes on the Changelog page: down to the button row.
pub(super) fn log_area(n: usize, extra: i32) -> [i32; 4] {
    [24, 84, W - 38, place(Hit::Quit, n, extra)[1] - 8]
}

/// The lines that fit in `area`.
pub(super) fn visible(fonts: &Fonts, area: [i32; 4]) -> usize {
    rows(&fonts.body, area)
}

/// The lines of the font `body` that fit in `area`.
pub(super) fn rows(body: &Font, area: [i32; 4]) -> usize {
    ((area[3] - area[1] - 8) / body.line_height().max(1)).max(1) as usize
}

/// The page in `area`, with its bar on the right edge.
pub(super) fn paint(fb: &mut Framebuffer, fonts: &mut Fonts, page: &Page, [l, t, r, b]: [i32; 4]) {
    bevel(fb, [l, t, r, b], [FIELD, SAND[2], SAND[1]], 1);
    let height = fonts.body.line_height().max(1);
    let shown = visible(fonts, [l, t, r, b]);
    for (row, (kind, text)) in page.lines.iter().skip(page.top).take(shown).enumerate() {
        let mid = t + 3 + height * row as i32 + height / 2;
        let (face, colour, x) = match kind {
            Kind::Version => (&mut fonts.bold, INK, l + 4),
            Kind::Heading => (&mut fonts.bold, LEAF[2], l + 4),
            Kind::Text => (&mut fonts.body, INK, l + 4),
            Kind::Bullet(first) => {
                if *first {
                    disc(fb, l + 6, mid - 2, 4, INK, INK);
                }
                (&mut fonts.body, INK, l + 4 + INDENT)
            }
        };
        write(fb, (face, x, r - 10, mid), text, colour, Justify::Left);
    }
    bar(fb, [l, t, r, b], (page.top, shown, page.lines.len()));
}

/// The bar on the right edge of an area that shows `shown` of its `total` lines from the line
/// `top`; none when they all show.
pub(super) fn bar(
    fb: &mut Framebuffer,
    [_, t, r, b]: [i32; 4],
    (top, shown, total): (usize, usize, usize),
) {
    if total > shown {
        let track = b - t - 2;
        let thumb = track * shown as i32 / total as i32;
        let at = t + 1 + (track - thumb) * top as i32 / (total - shown) as i32;
        bevel(fb, [r - 8, at, r - 2, at + thumb], GREY, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(version: &str, en: &str) -> Entry {
        Entry {
            version: version.into(),
            en: en.into(),
            fr: "## Corrigé\n- un\n".into(),
        }
    }

    /// One pixel per byte.
    fn page(entries: &[Entry], french: bool, width: i32) -> Page {
        Page::new(entries, french, width, |t| t.len() as i32)
    }

    #[test]
    fn a_page_lists_each_version_with_its_wrapped_notes_in_the_language_asked() {
        let all = [
            entry("2.0", "Intro\n## New\n- aaa bbb ccc ddd\n"),
            entry("1.0", "## Fixed\n- x\n"),
        ];
        let kinds = |p: &Page| p.lines.iter().map(|l| l.0).collect::<Vec<_>>();
        let en = page(&all, false, 100);
        assert_eq!(
            kinds(&en),
            [
                Kind::Version,
                Kind::Text,
                Kind::Heading,
                Kind::Bullet(true),
                Kind::Text,
                Kind::Version,
                Kind::Heading,
                Kind::Bullet(true)
            ]
        );
        // The bullet wraps in the width left by its indent: the second line is a continuation.
        let narrow = page(&all[..1], false, 20);
        let bullets: Vec<_> = narrow
            .lines
            .iter()
            .filter(|l| matches!(l.0, Kind::Bullet(_)))
            .collect();
        assert!(bullets.len() > 1 && bullets[0].0 == Kind::Bullet(true));
        assert!(bullets[1..].iter().all(|l| l.0 == Kind::Bullet(false)));
        assert!(bullets.iter().all(|l| l.1.len() as i32 <= 20 - INDENT));
        let fr = page(&all, true, 100);
        assert!(fr.lines.iter().any(|l| l.1 == b"Corrig\xe9"));
        assert!(page(&[], false, 100).lines.is_empty());
    }

    #[test]
    fn scrolling_stays_inside_the_page() {
        let all = [entry("1.0", "## New\n- a\n- b\n- c\n- d\n")];
        let mut p = page(&all, false, 100);
        assert_eq!(p.lines.len(), 6);
        p.scroll(-5, 4);
        assert_eq!(p.top, 0);
        p.scroll(1, 4);
        assert_eq!(p.top, 1);
        p.scroll(i32::MAX, 4);
        assert_eq!(p.top, 2);
        p.scroll(i32::MIN, 4);
        assert_eq!(p.top, 0);
        // Everything fits, or nothing is visible: no move.
        p.scroll(3, 99);
        assert_eq!(p.top, 0);
        p.scroll(3, 0);
        assert_eq!(p.top, 3);
    }
}
