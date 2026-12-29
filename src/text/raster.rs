//! Grid-fitted glyph outlines and their coverage bitmaps.
//!
//! The original draws Arial through GDI, which runs the font's instructions in both directions:
//! stems, heights and side bearings sit on whole pixels and only curves and diagonals are grey
//! (text 6.5). The outline is fitted to the grid by the font's hinting, then the exact
//! coverage of each pixel is computed (16 sub-rows, exact horizontally). The heights are then
//! moved onto the rows Arial has at that size (text 6.6).

use super::{Glyph, bilevel};
use skrifa::GlyphId;
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{
    DrawSettings, Engine, HintingInstance, HintingOptions, OutlineGlyphCollection, OutlinePen,
    Target,
};

/// Sub-rows per pixel row.
const ROWS: usize = 16;
/// Segments per curve.
const STEPS: usize = 8;

/// The hinting of every size: stems, heights and side bearings fitted to whole pixels in both
/// directions. The font's own instructions would leave the horizontal direction alone.
pub(super) fn hinter(outlines: &OutlineGlyphCollection<'_>, ppem: u32) -> Option<HintingInstance> {
    let options = HintingOptions {
        engine: Engine::Auto(None),
        target: Target::Mono,
    };
    HintingInstance::new(
        outlines,
        Size::new(ppem as f32),
        LocationRef::default(),
        options,
    )
    .ok()
}

/// The reference rows of the vertical fit (text 6.6 point 7): Liberation row and Arial row, in
/// pixels above the baseline, from the lowest up. Other sizes are not moved.
fn fit_rows(bold: bool, ppem: u32) -> &'static [(f32, f32)] {
    match (bold, ppem) {
        (_, 12) => &[(-3.0, -2.0), (0.0, 0.0), (7.0, 7.0), (9.0, 9.0)],
        (_, 13) => &[(-3.0, -3.0), (0.0, 0.0), (7.0, 7.0), (9.0, 10.0)],
        (_, 15) => &[
            (-3.0, -3.0),
            (0.0, 0.0),
            (8.0, 8.0),
            (10.0, 11.0),
            (11.0, 11.0),
        ],
        (true, 19) => &[(-4.0, -4.0), (0.0, 0.0), (10.0, 11.0), (13.0, 14.0)],
        (false, 19) => &[(-4.0, -4.0), (0.0, 0.0), (10.0, 10.0), (13.0, 14.0)],
        _ => &[],
    }
}

/// The rows of the fit for one glyph: a row that lands on the same Arial row as the next one up
/// (the capitals' tops and the ascenders' tops at 15 pixels) is left out when the glyph reaches
/// that next row (within half a pixel, as the nearest-row rule counts it), so that a stroke between
/// the two keeps its thickness (the hook of `f`).
fn own_rows(rows: &[(f32, f32)], unfitted: &Path) -> Vec<(f32, f32)> {
    let reaches = |y: f32| unfitted.edges.iter().any(|e| (e[1] - y).abs() <= 0.5);
    let keep = |i: usize| {
        rows.get(i + 1)
            .is_none_or(|n| n.1 != rows[i].1 || !reaches(n.0))
    };
    (0..rows.len())
        .filter(|&i| keep(i))
        .map(|i| rows[i])
        .collect()
}

/// An outline pen that moves every point vertically by the shift of the reference row nearest to
/// it (ties go to the upper row); a point beyond the first or last row takes that row's shift.
struct Fit<'a> {
    rows: &'a [(f32, f32)],
    path: &'a mut Path,
}

impl Fit<'_> {
    fn y(&self, y: f32) -> f32 {
        let mut best: Option<&(f32, f32)> = None;
        for row in self.rows {
            // Rows run from the lowest up, so `<=` leaves the upper one on a tie.
            if best.is_none_or(|b| (row.0 - y).abs() <= (b.0 - y).abs()) {
                best = Some(row);
            }
        }
        best.map_or(y, |r| y + r.1 - r.0)
    }
}

impl OutlinePen for Fit<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(x, self.y(y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(x, self.y(y));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.path.quad_to(cx, self.y(cy), x, self.y(y));
    }

    fn curve_to(&mut self, c0x: f32, c0y: f32, c1x: f32, c1y: f32, x: f32, y: f32) {
        let (c0y, c1y, y) = (self.y(c0y), self.y(c1y), self.y(y));
        self.path.curve_to(c0x, c0y, c1x, c1y, x, y);
    }

    fn close(&mut self) {
        self.path.close();
    }
}

/// The coverage of a glyph at the hinted size; an empty glyph when it has no outline. A glyph that
/// hangs a whole pixel or more out of its `advance` (the bar of `T`, text 6.5 point 2) takes its
/// horizontal fit from the size one pixel smaller, which keeps it inside its cell.
pub(super) fn glyph(
    outlines: &OutlineGlyphCollection<'_>,
    hinter: Option<&HintingInstance>,
    id: GlyphId,
    (bold, ppem, fit): (bool, u32, bool),
    advance: i32,
) -> Glyph {
    let Some(outline) = outlines.get(id) else {
        return Path::default().fill();
    };
    let draw = |hinter: Option<&HintingInstance>, ppem: u32, rows: &[(f32, f32)]| {
        let settings = match hinter {
            Some(h) => DrawSettings::hinted(h, false),
            None => DrawSettings::unhinted(Size::new(ppem as f32), LocationRef::default()),
        };
        let mut path = Path::default();
        let mut fit = Fit {
            rows: if hinter.is_some() { rows } else { &[] },
            path: &mut path,
        };
        // A glyph that fails to draw stays empty.
        let _ = outline.draw(settings, &mut fit);
        path.close();
        path
    };
    let unfitted = draw(hinter, ppem, &[]);
    let rows = if fit {
        own_rows(fit_rows(bold, ppem), &unfitted)
    } else {
        vec![]
    };
    let mut path = draw(hinter, ppem, &rows);
    if hinter.is_some() && path.right() >= advance as f32 + 1.0 {
        let narrow = draw(self::hinter(outlines, ppem - 1).as_ref(), ppem - 1, &[]);
        if narrow.edges.len() == path.edges.len() {
            for (edge, n) in path.edges.iter_mut().zip(&narrow.edges) {
                edge[0] = n[0];
                edge[2] = n[2];
            }
        }
    }
    if fit && hinter.is_some() {
        let min = if bilevel(bold, ppem) { 128 } else { 64 };
        let raw = draw(None, ppem, &[]);
        keep_parts(&mut path, &unfitted, &raw, min);
    }
    path.fill()
}

/// A separate part of a glyph (a dot, an accent, the bar of `!`): the contours whose heights
/// overlap, and their lowest and highest points.
struct Part {
    contours: Vec<usize>,
    low: f32,
    high: f32,
}

/// Keeps every part of a glyph that the outline draws apart (`i`, `:`, `!`, accents, cedillas) one
/// row high at least and one empty row from the next part, as the font's own shapes have it.
/// `unfitted` is the same hinted outline before the vertical fit and `raw` the unhinted one, which
/// says which contours belong together. The tallest part never moves; the others go away from it.
fn keep_parts(path: &mut Path, unfitted: &Path, raw: &Path, min: u8) {
    let n = raw.starts.len();
    if n == 0 || path.starts != raw.starts || unfitted.starts != raw.starts {
        return;
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| raw.extent(a).0.total_cmp(&raw.extent(b).0));
    let mut parts: Vec<Part> = vec![];
    for c in order {
        let (low, high) = raw.extent(c);
        match parts.last_mut() {
            Some(p) if low < p.high => {
                p.contours.push(c);
                p.high = p.high.max(high);
            }
            _ => parts.push(Part {
                contours: vec![c],
                low,
                high,
            }),
        }
    }
    let main = (0..parts.len()).fold(0, |m, i| {
        if parts[i].high - parts[i].low > parts[m].high - parts[m].low {
            i
        } else {
            m
        }
    });
    // A part the vertical fit squeezed, or left with no row of ink, keeps the height it has before
    // it: its outer end stays where the fit put it.
    for (i, part) in parts.iter().enumerate() {
        let (fitted, before) = (
            path.extent_of(&part.contours),
            unfitted.extent_of(&part.contours),
        );
        let (lost, squeezed) = (
            ink_rows(path, &part.contours, min).is_none(),
            i != main && fitted.1 - fitted.0 < before.1 - before.0 - 0.001,
        );
        if lost || squeezed {
            let shift = if i >= main {
                fitted.1 - before.1
            } else {
                fitted.0 - before.0
            };
            path.copy_heights(unfitted, &part.contours, shift);
        }
        // A part still not drawn sits across two rows: put its lowest point on a row.
        if ink_rows(path, &part.contours, min).is_none() {
            let low = path.extent_of(&part.contours).0;
            for snap in [low.round() - low, low.ceil() - low, low.floor() - low] {
                path.shift(&part.contours, snap);
                if ink_rows(path, &part.contours, min).is_some() {
                    break;
                }
                path.shift(&part.contours, -snap);
            }
        }
    }
    for i in main + 1..parts.len() {
        let below = ink_rows(path, &parts[i - 1].contours, min).map_or(0, |r| r.1);
        let Some(rows) = ink_rows(path, &parts[i].contours, min) else {
            continue;
        };
        path.shift(&parts[i].contours, (1 + below - rows.0).max(0) as f32);
    }
    for i in (0..main).rev() {
        let above = ink_rows(path, &parts[i + 1].contours, min).map_or(0, |r| r.0);
        let Some(rows) = ink_rows(path, &parts[i].contours, min) else {
            continue;
        };
        path.shift(&parts[i].contours, -(1 + rows.1 - above).max(0) as f32);
    }
}

/// The rows of the bitmap of some contours that show ink (coverage of `min` or more), as the first
/// row and the one after the last, counted up from the baseline; `None` when no row shows any.
fn ink_rows(path: &Path, contours: &[usize], min: u8) -> Option<(i32, i32)> {
    let mut part = Path::default();
    for &c in contours {
        part.starts.push(part.edges.len());
        part.edges.extend_from_slice(&path.edges[path.contour(c)]);
    }
    let g = part.fill();
    let rows: Vec<i32> = (0..g.height)
        .filter(|&r| {
            g.coverage[r * g.width..][..g.width]
                .iter()
                .any(|&c| c >= min)
        })
        .map(|r| g.bottom + (g.height - 1 - r) as i32)
        .collect();
    Some((*rows.iter().min()?, rows.iter().max()? + 1))
}

/// Line segments of a flattened outline, `(x0, y0, x1, y1)` with y up, and where each contour
/// starts in them.
#[derive(Default)]
struct Path {
    edges: Vec<[f32; 4]>,
    starts: Vec<usize>,
    open: bool,
    start: (f32, f32),
    at: (f32, f32),
}

impl Path {
    /// The edges of contour `c`.
    fn contour(&self, c: usize) -> std::ops::Range<usize> {
        self.starts[c]..self.starts.get(c + 1).copied().unwrap_or(self.edges.len())
    }

    /// The lowest and highest y of the contours.
    fn extent_of(&self, contours: &[usize]) -> (f32, f32) {
        contours
            .iter()
            .flat_map(|&c| &self.edges[self.contour(c)])
            .flat_map(|e| [e[1], e[3]])
            .fold((f32::MAX, f32::MIN), |(lo, hi), y| (lo.min(y), hi.max(y)))
    }

    fn extent(&self, c: usize) -> (f32, f32) {
        self.extent_of(&[c])
    }

    /// Moves the contours up by `dy`.
    fn shift(&mut self, contours: &[usize], dy: f32) {
        for &c in contours {
            let range = self.contour(c);
            for e in &mut self.edges[range] {
                e[1] += dy;
                e[3] += dy;
            }
        }
    }

    /// Takes the heights of the contours from `from` (same layout), moved up by `dy`.
    fn copy_heights(&mut self, from: &Path, contours: &[usize], dy: f32) {
        for &c in contours {
            let range = self.contour(c);
            for (e, f) in self.edges[range.clone()].iter_mut().zip(&from.edges[range]) {
                (e[1], e[3]) = (f[1], f[3]);
            }
        }
        self.shift(contours, dy);
    }

    fn line(&mut self, x: f32, y: f32) {
        self.edges.push([self.at.0, self.at.1, x, y]);
        self.at = (x, y);
    }

    /// The rightmost x of the outline.
    fn right(&self) -> f32 {
        self.edges
            .iter()
            .flat_map(|e| [e[0], e[2]])
            .fold(f32::MIN, f32::max)
    }

    /// Coverage of the pixels the edges cross, with non-zero winding.
    fn fill(&self) -> Glyph {
        let bound = |i: usize, pick: fn(f32, f32) -> f32, init: f32| {
            self.edges
                .iter()
                .flat_map(|e| [e[i], e[i + 2]])
                .fold(init, pick)
        };
        let (x0, x1) = (
            bound(0, f32::min, f32::MAX).floor(),
            bound(0, f32::max, f32::MIN).ceil(),
        );
        let (y0, y1) = (
            bound(1, f32::min, f32::MAX).floor(),
            bound(1, f32::max, f32::MIN).ceil(),
        );
        if self.edges.is_empty() || x1 <= x0 || y1 <= y0 {
            return Glyph {
                width: 0,
                height: 0,
                left: 0,
                bottom: 0,
                coverage: vec![],
            };
        }
        let (width, height) = ((x1 - x0) as usize, (y1 - y0) as usize);
        let mut coverage = vec![0f32; width * height];
        let mut cuts: Vec<(f32, i32)> = vec![];
        for sub in 0..height * ROWS {
            // From the top row down; the sample is the middle of the sub-row.
            let y = y1 - (sub as f32 + 0.5) / ROWS as f32;
            cuts.clear();
            for &[ax, ay, bx, by] in &self.edges {
                if (ay <= y) != (by <= y) {
                    let x = ax + (y - ay) / (by - ay) * (bx - ax);
                    cuts.push((x - x0, if by > ay { 1 } else { -1 }));
                }
            }
            cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
            let row = &mut coverage[sub / ROWS * width..][..width];
            let mut winding = 0;
            for pair in cuts.windows(2) {
                winding += pair[0].1;
                if winding != 0 {
                    let (a, b) = (pair[0].0.max(0.0), pair[1].0.min(width as f32));
                    for (col, c) in row.iter_mut().enumerate().take(b.ceil() as usize) {
                        *c += (b.min(col as f32 + 1.0) - a.max(col as f32)).max(0.0);
                    }
                }
            }
        }
        Glyph {
            width,
            height,
            left: x0 as i32,
            bottom: y0 as i32,
            coverage: coverage
                .iter()
                .map(|c| (c / ROWS as f32 * 255.0).round().min(255.0) as u8)
                .collect(),
        }
    }
}

impl OutlinePen for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.starts.push(self.edges.len());
        self.open = true;
        self.start = (x, y);
        self.at = (x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.line(x, y);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (px, py) = self.at;
        for i in 1..=STEPS {
            let t = i as f32 / STEPS as f32;
            let (u, a, b) = (1.0 - t, (1.0 - t) * (1.0 - t), t * t);
            self.line(
                a * px + 2.0 * u * t * cx + b * x,
                a * py + 2.0 * u * t * cy + b * y,
            );
        }
    }

    fn curve_to(&mut self, c0x: f32, c0y: f32, c1x: f32, c1y: f32, x: f32, y: f32) {
        let (px, py) = self.at;
        for i in 1..=STEPS {
            let t = i as f32 / STEPS as f32;
            let u = 1.0 - t;
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            self.line(
                a * px + b * c0x + c * c1x + d * x,
                a * py + b * c0y + c * c1y + d * y,
            );
        }
    }

    /// Closes the contour in progress, always with a last edge: the vertical fit can bring the
    /// last point onto the first, and every contour has the same edges at every fit.
    fn close(&mut self) {
        if self.open {
            self.open = false;
            self.line(self.start.0, self.start.1);
        }
    }
}
