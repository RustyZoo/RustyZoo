//! Where the launcher's picture goes in its window: one uniform scale, centred in the part of the
//! output that the system leaves usable (the safe area of an iPad; the whole output elsewhere).
//! The picture keeps the shape of the drawing, and the rest of the output is the frame's colour.

use sdl3::pixels::Color;
use sdl3::render::{Canvas, FRect, Texture};
use sdl3::video::Window;

use super::{W, WOOD, draw::picture_size};

/// The picture of the launcher and where it is drawn, in output pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Layout {
    /// The size of the picture drawn.
    pub(crate) picture: (u32, u32),
    /// Where it goes: left, top, width and height. The same size as the picture, unless the safe
    /// area is narrower than the drawing.
    pub(crate) to: (u32, u32, u32, u32),
}

/// The layout of a drawing `h` launcher pixels high in `area` (left, top, width, height, in output
/// pixels). The picture is the widest of the shape that fits, so it never needs more than the area.
pub(crate) fn layout(area: (u32, u32, u32, u32), h: i32) -> Layout {
    let (x, y, aw, ah) = area;
    let h = h.max(1) as u64;
    // The widest picture whose height `ceil(h * w / W)` stays within `ah`.
    let wide = (u64::from(ah) * W as u64 / h).min(u64::from(aw)) as u32;
    let picture = picture_size(wide, h as i32);
    let (w, high) = if picture.0 <= aw && picture.1 <= ah {
        picture
    } else {
        // An area narrower than the drawing: scaled down, as a window of that size always was.
        let w = wide.max(1);
        let high = (h * u64::from(w) / W as u64).clamp(1, u64::from(ah.max(1)));
        (w, high as u32)
    };
    let centre = |from: u32, room: u32, size: u32| from + room.saturating_sub(size) / 2;
    Layout {
        picture,
        to: (centre(x, aw, w), centre(y, ah, high), w, high),
    }
}

/// Draws `texture` where `layout` puts it on a canvas that is cleared first, in the colour of the
/// frame: every pixel of the window is painted each frame, the margins of the picture included.
pub(crate) fn present(
    canvas: &mut Canvas<Window>,
    texture: &Texture,
    layout: &Layout,
) -> Result<(), Box<dyn std::error::Error>> {
    let [r, g, b] = WOOD[0];
    canvas.set_draw_color(Color::RGB(r, g, b));
    canvas.clear();
    let (x, y, w, h) = layout.to;
    canvas.copy(
        texture,
        None,
        FRect::new(x as f32, y as f32, w as f32, h as f32),
    )?;
    canvas.present();
    Ok(())
}

impl Layout {
    /// The launcher pixel under the point `(x, y)` of a window of `points` points (where the mouse
    /// and the fingers are told) whose output is `out` pixels, for a drawing `h` pixels high. A
    /// point in a margin is outside `0..W` or `0..h`.
    pub(crate) fn point(
        &self,
        (x, y): (f32, f32),
        (points, out): ((u32, u32), (u32, u32)),
        h: i32,
    ) -> (i32, i32) {
        let (left, top, w, high) = self.to;
        let axis = |p: f32, points: u32, out: u32, from: u32, len: u32, logical: i32| {
            let pixel = p * out as f32 / points.max(1) as f32;
            ((pixel - from as f32) * logical as f32 / len.max(1) as f32).floor() as i32
        };
        (
            axis(x, points.0, out.0, left, w, W),
            axis(y, points.1, out.1, top, high, h),
        )
    }

    /// [`Layout::point`] the other way: the rectangle `[l, t, r, b]` of the drawing in points of
    /// the window, as left, top, width and height.
    pub(super) fn area(
        &self,
        [l, t, r, b]: [i32; 4],
        (points, out): ((u32, u32), (u32, u32)),
        h: i32,
    ) -> (i32, i32, i32, i32) {
        let (left, top, w, high) = self.to;
        let axis = |v: i32, points: u32, out: u32, from: u32, len: u32, logical: i32| {
            let pixel = from as f32 + v as f32 * len as f32 / logical.max(1) as f32;
            (pixel * points as f32 / out.max(1) as f32) as i32
        };
        let x = |v| axis(v, points.0, out.0, left, w, W);
        let y = |v| axis(v, points.1, out.1, top, high, h);
        (x(l), y(t), x(r + 1) - x(l), y(b + 1) - y(t))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{height, trial};
    use super::*;

    /// The outputs of iPads, landscape, with a safe area (the home bar at the bottom, the rounded
    /// corners): the 11 and 13 inch, the 4:3 ones, and a wide one.
    type Ipad = ((u32, u32), (u32, u32, u32, u32));
    const IPADS: [Ipad; 4] = [
        ((2388, 1668), (0, 48, 2388, 1572)),
        ((2732, 2048), (0, 48, 2732, 1952)),
        ((2048, 1536), (0, 40, 2048, 1456)),
        ((2420, 1668), (0, 0, 2420, 1668)),
    ];

    /// Every height the drawing takes: with no, one or two questions, with or without the trials.
    fn heights() -> Vec<i32> {
        let rows = [0, trial::ROW];
        (0..=2)
            .flat_map(|n| rows.map(|extra| height(n, extra)))
            .collect()
    }

    #[test]
    fn the_picture_keeps_its_shape_inside_the_safe_area_on_an_ipad() {
        for (out, area) in IPADS {
            for h in heights() {
                let l = layout(area, h);
                let (x, y, w, high) = l.to;
                let at = format!("{out:?} h {h}: {:?}", l.to);
                // Inside the safe area, which is inside the output.
                assert!(x >= area.0 && y >= area.1, "{at}");
                assert!(
                    x + w <= area.0 + area.2 && y + high <= area.1 + area.3,
                    "{at}"
                );
                assert!(area.0 + area.2 <= out.0 && area.1 + area.3 <= out.1, "{at}");
                // Drawn as it is made, with the shape of the drawing: one scale across and down.
                assert_eq!((w, high), l.picture, "{at}");
                let k = f64::from(w) / f64::from(W);
                assert!((f64::from(high) - f64::from(h) * k).abs() < 1.0, "{at}");
                // As large as the area allows on one side, and centred on the other.
                let (free_x, free_y) = (area.2 - w, area.3 - high);
                assert!(free_x <= 1 || free_y <= 1, "{at}");
                assert!((x - area.0).abs_diff(free_x - (x - area.0)) <= 1, "{at}");
                assert!((y - area.1).abs_diff(free_y - (y - area.1)) <= 1, "{at}");
            }
        }
    }

    #[test]
    fn the_margins_are_at_the_sides_of_a_wide_area_and_above_and_below_a_tall_one() {
        let wide = layout((0, 0, 2420, 1668), height(2, trial::ROW));
        assert!(wide.to.0 > 100 && wide.to.1 <= 1, "{:?}", wide.to);
        let tall = layout((0, 0, 1000, 3000), height(0, 0));
        assert!(tall.to.1 > 100 && tall.to.0 <= 1);
    }

    #[test]
    fn a_window_of_the_launcher_shape_is_drawn_whole() {
        // The desktop window: twice the drawing, and the sizes of other densities and scales.
        for (k, density) in [(2.0, 1.0), (2.0, 1.5), (2.0, 1.25), (4.0, 1.0), (3.0, 1.0)] {
            for h in heights() {
                let f = |n: f32| (n * k * density) as u32;
                let out = (f(W as f32), f(h as f32));
                let l = layout((0, 0, out.0, out.1), h);
                // At most a pixel or two of frame colour around it.
                assert!(l.to.0 <= 3 && l.to.1 <= 1, "{out:?} h {h}: {:?}", l.to);
                assert!(l.to.2 + 2 * l.to.0 + 3 >= out.0 && l.to.3 + 2 * l.to.1 + 1 >= out.1);
            }
        }
        let l = layout((0, 0, 960, 680), 340);
        assert_eq!((l.picture, l.to), ((960, 680), (0, 0, 960, 680)));
    }

    #[test]
    fn an_area_smaller_than_the_drawing_scales_it_down_inside() {
        for area in [(0, 0, 300, 200), (10, 20, 1, 1), (0, 0, 480, 100)] {
            let (x, y, w, high) = layout(area, height(0, 0)).to;
            let at = format!("{area:?}");
            assert!(w >= 1 && high >= 1, "{at}");
            assert!(x >= area.0 && y >= area.1, "{at}");
            assert!(
                x + w <= area.0 + area.2 && y + high <= area.1 + area.3,
                "{at}"
            );
        }
        // No area at all still gives a place to draw.
        let l = layout((0, 0, 0, 0), 0);
        assert!(l.to.2 >= 1 && l.to.3 >= 1);
        assert!(layout((0, 0, 100, 100), -5).to.3 >= 1);
    }

    #[test]
    fn a_huge_area_keeps_the_picture_at_most_eight_times_the_drawing() {
        let l = layout((0, 0, u32::MAX / 2, u32::MAX / 2), height(0, 0));
        assert_eq!(l.picture.0, W as u32 * 8);
        assert_eq!(l.to.2, l.picture.0);
    }

    #[test]
    fn a_point_of_the_window_is_a_pixel_of_the_drawing() {
        // An iPad: 1194x834 points, 2388x1668 pixels, the home bar below; then a wider drawing.
        let sizes = ((1194, 834), (2388, 1668));
        for h in [height(0, 0), height(2, trial::ROW)] {
            let l = layout((0, 48, 2388, 1572), h);
            let (x, y, w, high) = (l.to.0 as f32, l.to.1 as f32, l.to.2 as f32, l.to.3 as f32);
            let at = |px: f32, py: f32| l.point((px / 2.0, py / 2.0), sizes, h);
            // The corners of the picture are the corners of the drawing, whatever the margins.
            assert_eq!(at(x, y), (0, 0), "h {h}");
            assert_eq!(at(x + w - 1.0, y + high - 1.0), (W - 1, h - 1), "h {h}");
            // And back: a place of the drawing is found under the corners of its area.
            let (ax, ay, aw, ah) = l.area([100, 50, 199, 69], sizes, h);
            let near = |(px, py): (i32, i32), (wx, wy): (i32, i32)| {
                (px - wx).abs() <= 1 && (py - wy).abs() <= 1
            };
            assert!(near(l.point((ax as f32, ay as f32), sizes, h), (100, 50)));
            let end = ((ax + aw) as f32, (ay + ah) as f32);
            assert!(near(l.point(end, sizes, h), (200, 70)), "h {h}");
            // A margin is outside the drawing, the home bar included.
            assert!(at(x - 1.0, y).0 < 0 && at(x + w, y).0 >= W, "h {h}");
            assert!(at(x, y - 1.0).1 < 0 && at(x, 1667.0).1 >= h, "h {h}");
        }
    }
}
