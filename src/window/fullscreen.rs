//! Full screen (input 3.4, camera 8.3): how the game picture sits on a display, or on a window
//! the player has resized, that is larger than the game.
//!
//! The game keeps its size. The picture is scaled to the largest rectangle of the game's aspect
//! ratio that fits, centred, with black on the two sides (or above and below) that are left: a
//! 1280x1024 game fills the height of a 3440x1440 display. The pixels stay sharp: the picture is
//! first enlarged by the largest whole factor (nearest pixel), and only the rest is smoothed
//! ([`Screen::copy`](super::screen::Screen::copy)). The cursor is mapped back, and a cursor over
//! the black is taken for the nearest edge pixel, so the scroll band is reached at the edge of the
//! display.

/// The largest whole factor by which `game` pixels fit in `out` pixels (0 when they do not fit).
/// It is counted in pixels of the output, not in points, so a high-density or fractional display
/// gets the factor its pixels allow. It is the factor of the sharp enlargement that comes before
/// the smooth one to the rectangle of [`fit`].
pub fn whole(out: (u32, u32), game: (u32, u32)) -> u32 {
    (out.0 / game.0.max(1)).min(out.1 / game.1.max(1))
}

/// Where the picture of `game` pixels goes on an output of `out` pixels: `(x, y, width, height)`.
/// The largest rectangle of the game's aspect ratio that fits, whole pixels, centred: it fills
/// the height or the width of the output (a smaller output scales the picture down). An output
/// within 2 pixels of a whole factor of the game (a window at a fractional display scale) keeps
/// the exact factor, centred, with a thin border: nothing is stretched by a pixel.
pub fn fit(out: (u32, u32), game: (u32, u32)) -> (f32, f32, f32, f32) {
    let (gw, gh) = (u64::from(game.0.max(1)), u64::from(game.1.max(1)));
    let (ow, oh) = (u64::from(out.0), u64::from(out.1));
    let k = u64::from(whole(out, game));
    let (w, h) = if k > 0 && ow <= k * gw + 2 && oh <= k * gh + 2 {
        (k * gw, k * gh)
    } else if ow * gh <= oh * gw {
        (ow, gh * ow / gw)
    } else {
        (gw * oh / gh, oh)
    };
    (
        ((ow - w) / 2) as f32,
        ((oh - h) / 2) as f32,
        w as f32,
        h as f32,
    )
}

/// Where the picture of `game` pixels goes on `out` pixels at the interface scale `scale` (the
/// enhanced profile): `game` times the factor, centred on whole pixels. `None` when it does not
/// fit (the output is smaller than 800x600 times the factor), where [`fit`] scales it down.
pub fn scaled(out: (u32, u32), game: (u32, u32), scale: f32) -> Option<(f32, f32, f32, f32)> {
    let (w, h) = (game.0 as f32 * scale, game.1 as f32 * scale);
    // The factor times the game may come out a rounding above the output.
    let fits = |n: f32, out: u32| n <= out as f32 + 0.01;
    let centre = |n: f32, out: u32| ((out as f32 - n) / 2.0).floor().max(0.0);
    (fits(w, out.0) && fits(h, out.1)).then(|| (centre(w, out.0), centre(h, out.1), w, h))
}

/// The edges of the game picture that the display hides, in game pixels: `(left, top, right,
/// bottom)`. `safe` is the safe area of the window, `(x, y, width, height)` in points (the part
/// of the window that a notch or a round corner leaves free), `points` the window in points,
/// `out` its output in pixels, `rect` where the picture of `game` pixels goes on it (from
/// [`fit`] or [`scaled`]). Each edge is the distance, in game pixels rounded up, from the edge of
/// the picture to the safe area; a safe area that is empty or outside the picture, or a window
/// with no points, gives 0 everywhere.
pub fn insets(
    safe: (i32, i32, i32, i32),
    points: (u32, u32),
    out: (u32, u32),
    rect: (f32, f32, f32, f32),
    game: (u32, u32),
) -> (i32, i32, i32, i32) {
    let (x, y, w, h) = safe;
    if points.0 == 0 || points.1 == 0 || w <= 0 || h <= 0 || rect.2 < 1.0 || rect.3 < 1.0 {
        return (0, 0, 0, 0);
    }
    // The safe area in pixels of the output, then its distance to each edge of the picture.
    let (kx, ky) = (
        out.0 as f32 / points.0 as f32,
        out.1 as f32 / points.1 as f32,
    );
    let (left, top) = (x as f32 * kx - rect.0, y as f32 * ky - rect.1);
    let (right, bottom) = (
        rect.0 + rect.2 - (x as f32 + w as f32) * kx,
        rect.1 + rect.3 - (y as f32 + h as f32) * ky,
    );
    let in_game = |pixels: f32, factor: f32, side: u32| {
        // A rounding of the product must not add a pixel: 0.01 of a pixel is nothing.
        let n = ((pixels / factor) - 0.01).ceil().max(0.0);
        n.min(side as f32) as i32
    };
    let (fx, fy) = (rect.2 / game.0.max(1) as f32, rect.3 / game.1.max(1) as f32);
    (
        in_game(left, fx, game.0),
        in_game(top, fy, game.1),
        in_game(right, fx, game.0),
        in_game(bottom, fy, game.1),
    )
}

/// The pixel of the game under the cursor at `at` (points of the window, whose size is `points`)
/// when the picture is placed by `rect` (from [`fit`] or [`scaled`]) on `out` pixels: always
/// inside the game.
pub fn pointer(
    at: (f32, f32),
    points: (u32, u32),
    out: (u32, u32),
    rect: (f32, f32, f32, f32),
    game: (u32, u32),
) -> (i32, i32) {
    let (x, y, w, h) = rect;
    let axis = |p: f32, points: u32, out: u32, from: f32, len: f32, game: u32| {
        let pixel = p * out as f32 / points.max(1) as f32;
        let g = ((pixel - from) * game as f32 / len.max(1.0)).floor();
        g.clamp(0.0, game.saturating_sub(1) as f32) as i32
    };
    (
        axis(at.0, points.0, out.0, x, w, game.0),
        axis(at.1, points.1, out.1, y, h, game.1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notch_strip_is_an_inset_in_game_pixels() {
        // A 1728x1117 point display at 2 pixels a point, the game 1728x1117 at factor 2: a safe
        // area 32 points below the top is 32 game pixels.
        let (out, game) = ((3456, 2234), (1728, 1117));
        let rect = (0.0, 0.0, 3456.0, 2234.0);
        let safe = (0, 32, 1728, 1085);
        assert_eq!(insets(safe, (1728, 1117), out, rect, game), (0, 32, 0, 0));
        // The whole window safe: no inset. Nothing known: no inset.
        assert_eq!(
            insets((0, 0, 1728, 1117), (1728, 1117), out, rect, game),
            (0, 0, 0, 0)
        );
        assert_eq!(
            insets((0, 0, 0, 0), (1728, 1117), out, rect, game),
            (0, 0, 0, 0)
        );
        assert_eq!(
            insets((0, -5, -1, 4), (1728, 1117), out, rect, game),
            (0, 0, 0, 0)
        );
        assert_eq!(insets(safe, (0, 0), out, rect, game), (0, 0, 0, 0));
        // All four sides, and a picture that is not at the factor 2 (a game of 1152x744 at 3):
        // 63 pixels below the picture top are 21 game pixels, 20 at the left 6.67, rounded up.
        let rect = (0.0, 1.0, 3456.0, 2232.0);
        assert_eq!(
            insets((10, 32, 1700, 1000), (1728, 1117), out, rect, (1152, 744)),
            (7, 21, 12, 57)
        );
    }

    #[test]
    fn an_inset_stays_in_the_picture_whatever_the_numbers() {
        let out = (3456, 2234);
        let rect = (0.0, 0.0, 3456.0, 2234.0);
        let game = (1728, 1117);
        // A safe area beyond the window, huge or negative: cut to the picture, never negative.
        assert_eq!(
            insets((5000, 5000, 10, 10), (1728, 1117), out, rect, game),
            (1728, 1117, 0, 0)
        );
        assert_eq!(
            insets((i32::MAX, 0, 1, 1), (1728, 1117), out, rect, game),
            (1728, 0, 0, 1116)
        );
        assert_eq!(
            insets((-100, -100, 10, 10), (1728, 1117), out, rect, game),
            (0, 0, 1728, 1117)
        );
        // A letterboxed picture: the black bars hide nothing of the game.
        let rect = (200.0, 0.0, 800.0, 600.0);
        assert_eq!(
            insets((0, 0, 500, 300), (1000, 600), (1000, 600), rect, (800, 600)),
            (0, 0, 500, 300)
        );
        // No picture: no inset.
        assert_eq!(
            insets((0, 0, 1, 1), (1, 1), (1, 1), (0.0, 0.0, 0.0, 0.0), (1, 1)),
            (0, 0, 0, 0)
        );
    }

    #[test]
    fn the_picture_fills_the_height_or_the_width_and_is_centred() {
        assert_eq!(fit((1920, 1080), (800, 600)), (240.0, 0.0, 1440.0, 1080.0));
        assert_eq!(fit((3840, 2160), (800, 600)), (480.0, 0.0, 2880.0, 2160.0));
        assert_eq!(fit((800, 600), (800, 600)), (0.0, 0.0, 800.0, 600.0));
        assert_eq!(fit((1600, 1200), (800, 600)), (0.0, 0.0, 1600.0, 1200.0));
        // A 1280x1024 game on an ultra-wide display: bars at the sides only.
        assert_eq!(
            fit((3440, 1440), (1280, 1024)),
            (820.0, 0.0, 1800.0, 1440.0)
        );
        // A tall output: bars above and below.
        assert_eq!(fit((800, 1000), (800, 600)), (0.0, 200.0, 800.0, 600.0));
        // A display smaller than the game: scaled down to fit, never to 0.
        assert_eq!(fit((640, 480), (1280, 960)), (0.0, 0.0, 640.0, 480.0));
        assert_eq!(fit((0, 0), (800, 600)).2, 0.0);
        assert_eq!(fit((100, 100), (0, 0)).2, 100.0, "no division by 0");
        let max = fit((u32::MAX, u32::MAX), (1, 1));
        assert_eq!((max.2, max.3), (u32::MAX as f32, u32::MAX as f32));
    }

    #[test]
    fn a_window_within_two_pixels_of_a_whole_factor_keeps_the_factor() {
        // A fractional display scale: the window has an odd pixel or two more than k times.
        assert_eq!(fit((1601, 1201), (800, 600)), (0.0, 0.0, 1600.0, 1200.0));
        assert_eq!(fit((1602, 1202), (800, 600)), (1.0, 1.0, 1600.0, 1200.0));
        assert_eq!(fit((801, 600), (800, 600)), (0.0, 0.0, 800.0, 600.0));
        // Three pixels more: the picture fills the height, enlarged by smoothing.
        assert_eq!(fit((1603, 1203), (800, 600)), (0.0, 0.0, 1603.0, 1202.0));
        // Only one axis close: not a whole factor.
        assert_eq!(fit((1601, 1300), (800, 600)).2, 1601.0);
    }

    #[test]
    fn full_screen_counts_the_factor_in_pixels_of_the_display() {
        // A 3456x2234 Retina panel is 1728x1117 points: a 1152x744 game fits once in points but
        // three times in pixels, and fills the width with a row of black above and below.
        assert_eq!(whole((3456, 2234), (1152, 744)), 3);
        assert_eq!(fit((3456, 2234), (1152, 744)), (0.0, 1.0, 3456.0, 2232.0));
        // Not a whole factor: the height is filled, the factor 2 is enlarged to it.
        assert_eq!(whole((3456, 2234), (1024, 768)), 2);
        assert_eq!(fit((3456, 2234), (1024, 768)), (239.0, 0.0, 2978.0, 2234.0));
        assert_eq!(whole((1920, 1080), (640, 360)), 3);
        assert_eq!(whole((2560, 1600), (1280, 800)), 2);
        assert_eq!(whole((0, 0), (800, 600)), 0);
        assert_eq!(whole((800, 600), (0, 0)), 600);
        assert_eq!(whole((u32::MAX, u32::MAX), (1, 1)), u32::MAX);
    }

    #[test]
    fn the_cursor_is_mapped_into_the_game_and_the_black_counts_as_the_edge() {
        let (out, game) = ((1920, 1080), (800, 600));
        let at = |x, y| pointer((x, y), (1920, 1080), out, fit(out, game), game);
        assert_eq!(at(240.0, 0.0), (0, 0));
        assert_eq!(at(960.0, 540.0), (400, 300));
        assert_eq!(at(1679.0, 1079.0), (799, 599));
        assert_eq!(at(0.0, 0.0), (0, 0), "the corner of the display");
        assert_eq!(at(1919.0, 1079.0), (799, 599));
        assert_eq!(at(100.0, 540.0), (0, 300), "the left bar");
        assert_eq!(at(1800.0, 540.0), (799, 300), "the right bar");
        // Points of the window are not pixels of the output (a high-density display).
        assert_eq!(
            pointer(
                (480.0, 270.0),
                (960, 540),
                (1920, 1080),
                fit((1920, 1080), game),
                game
            ),
            (400, 300)
        );
        // Nonsense never panics.
        assert_eq!(
            pointer((f32::NAN, 5.0), (0, 0), (0, 0), fit((0, 0), (0, 0)), (0, 0)).1,
            0
        );
    }

    /// At a fractional interface scale the picture is the game times the factor, and the cursor
    /// is mapped back through the same factor and offset.
    #[test]
    fn the_cursor_is_mapped_back_through_the_interface_scale() {
        // 3440x1440 at 1.75: the game is 1965x822, the picture 3438.75x1438.5 from the corner.
        let (out, game) = ((3440, 1440), (1965, 822));
        let rect = scaled(out, game, 1.75).unwrap();
        assert_eq!(rect, (0.0, 0.0, 3438.75, 1438.5));
        let at = |x: f32, y: f32| pointer((x, y), out, out, rect, game);
        assert_eq!(at(0.0, 0.0), (0, 0));
        assert_eq!(at(1.74, 1.74), (0, 0));
        assert_eq!(at(1.75, 3.5), (1, 2));
        assert_eq!(at(1750.0, 700.0), (1000, 400));
        assert_eq!(at(3438.0, 1438.0), (1964, 821));
        assert_eq!(
            at(3439.0, 1439.0),
            (1964, 821),
            "the border counts as the edge"
        );
        // Every game pixel is hit by the pixel at its own factor, and no other.
        for g in [0, 1, 7, 500, 1964] {
            let p = g as f32 * 1.75 + 0.5;
            assert_eq!(at(p, 0.0).0, g);
        }
        // A whole factor with an offset (2405x1805 at 3: 801x601, 1 pixel each side).
        let (out, game) = ((2405, 1805), (801, 601));
        let rect = scaled(out, game, 3.0).unwrap();
        assert_eq!(rect, (1.0, 1.0, 2403.0, 1803.0));
        assert_eq!(pointer((1.0, 1.0), out, out, rect, game), (0, 0));
        assert_eq!(pointer((0.0, 0.0), out, out, rect, game), (0, 0));
        assert_eq!(pointer((3.99, 6.0), out, out, rect, game), (0, 1));
        assert_eq!(pointer((4.0, 4.0), out, out, rect, game), (1, 1));
        // A fractional factor with an offset, and window points that are not pixels.
        let (out, game) = ((2213, 1651), (804, 600));
        let rect = scaled(out, game, 2.75).unwrap();
        assert_eq!(rect, (1.0, 0.0, 2211.0, 1650.0));
        assert_eq!(
            pointer((1.0 + 2.75 * 10.0, 2.75 * 5.0), out, out, rect, game),
            (10, 5)
        );
        let half = (1106, 825);
        assert_eq!(
            pointer((0.5 + 1.375 * 10.0, 1.375 * 5.0), half, out, rect, game),
            (10, 5)
        );
        // An output too small for the factor, or nonsense: no rectangle.
        assert_eq!(scaled((799, 599), (800, 600), 1.0), None);
        assert_eq!(scaled((0, 0), (800, 600), 1.75), None);
        assert!(scaled((1600, 1200), (800, 600), 2.0).is_some());
    }
}
