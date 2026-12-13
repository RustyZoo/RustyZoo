//! The picture of a follow button: a unit's animation at the icon zoom of its type.

use crate::Framebuffer;
use crate::anim::{Animation, View};
use crate::zoom::Zoom;

/// Draws frame `frame` of sprite file `file` of `animation` as a follow button shows a unit
/// (information panels 4.3.1.1), its anchor at `centre` moved down by half the y offset of the
/// first frame played (the background frame when there is one), divided by the zoom when that
/// is -2 or less, multiplied by it when it is 2 or more. `zoom`: 0 and 1 full size, -1 and -2 the
/// far routine, 2 and more the close one, -3 and less thinned by that many
/// ([`crate::sprite::Frame::draw_thin`]). Never mirrored, never clipped to the button.
pub(super) fn draw(
    animation: &Animation,
    file: usize,
    frame: usize,
    target: &mut Framebuffer,
    (cx, cy): (i32, i32),
    zoom: i32,
) {
    let Some((sprite, palette)) = animation.sprites.get(file).map(|s| &**s) else {
        return;
    };
    let frame = if frame < sprite.frames.len() {
        frame
    } else {
        0
    };
    let first = sprite.extra.iter().chain(sprite.frames.first()).next();
    let shift = first.map_or(0, |f| i32::from(f.y_offset) / 2);
    let shift = match zoom {
        ..=-2 => shift / zoom.saturating_neg(),
        2.. => shift.saturating_mul(zoom),
        _ => shift,
    };
    let at = (cx, cy.saturating_add(shift));
    if zoom <= -3 {
        let n = zoom.saturating_neg();
        for f in sprite.extra.iter().chain(sprite.frames.get(frame)) {
            f.draw_thin(palette, target, at, n);
        }
        return;
    }
    let level = match zoom {
        ..=-1 => Zoom::Out,
        0..=1 => Zoom::Normal,
        2.. => Zoom::In,
    };
    let view = View {
        file,
        mirror: false,
    };
    animation.draw_zoomed(view, frame, target, at, None, None, level);
}
