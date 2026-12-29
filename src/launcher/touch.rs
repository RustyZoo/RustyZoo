//! What a finger does to the launcher: it scrolls the page shown. SDL turns a finger into mouse
//! events of the touch mouse, which are read here.

use std::time::Instant;

use sdl3::event::Event;
use sdl3::mouse::MouseButton;

use super::State;

/// The mouse id SDL gives the mouse events it makes from a finger.
pub(super) const TOUCH_MOUSE: u32 = u32::MAX; // SDL_TOUCH_MOUSEID

/// What a finger (SDL's mouse events of the touch mouse) does to the page shown: the rows to
/// scroll down, and whether the event is the release of a drag, which is no click.
pub(super) fn finger(
    state: &mut State,
    event: Option<&Event>,
    at: impl Fn(f32, f32) -> i32,
    row: i32,
    now: Instant,
) -> (i32, bool) {
    let Some(event) = event else {
        return (0, false);
    };
    match *event {
        Event::MouseButtonDown {
            which: TOUCH_MOUSE,
            mouse_btn: MouseButton::Left,
            x,
            y,
            ..
        } => state.pointer.finger_down(at(x, y)),
        Event::MouseMotion {
            which: TOUCH_MOUSE,
            x,
            y,
            ..
        } => return (state.pointer.finger_moved(at(x, y), row), false),
        Event::MouseButtonUp {
            which: TOUCH_MOUSE,
            mouse_btn: MouseButton::Left,
            ..
        } if state.pointer.finger_up() => {
            state.pointer.tap = None;
            state.pointer.release(None, now);
            return (0, true);
        }
        _ => {}
    }
    (0, false)
}
