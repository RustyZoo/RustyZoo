//! A gamepad in the launcher: the D-pad or the left stick moves a focus between the buttons and
//! boxes of the page shown, A acts on the one focused, B goes back, Start plays. The focus comes
//! from where things are on the page, so a new button joins it without a list to edit. It shows
//! as a ring (see [`ring`]) from the first press of a gamepad until the mouse moves.

use std::time::Instant;

use sdl3::event::Event;
use sdl3::gamepad::{Axis, Button};

use super::draw::line;
use super::{CREAM, Hit, LINK, State, press};
use rustyzoo::Framebuffer;

/// What the focus can land on in a page: each place, with its rectangle `[l, t, r, b]`.
pub(super) type Spots = [(Hit, [i32; 4])];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Dir {
    Up,
    Down,
    Left,
    Right,
}

/// A stick past this (of 32767) moves the focus once; it must come back under [`REARM`] to move
/// it again.
const PUSHED: i16 = 20_000;
const REARM: i16 = 8_000;

/// The left stick as steps of the focus: each axis moves once per push.
#[derive(Default)]
pub(super) struct Stick {
    /// Whether an axis (X, Y) came back to rest since its last step.
    spent: [bool; 2],
}

impl Stick {
    fn moved(&mut self, axis: Axis, value: i16) -> Option<Dir> {
        let i = match axis {
            Axis::LeftX => 0,
            Axis::LeftY => 1,
            _ => return None,
        };
        if value.unsigned_abs() < REARM as u16 {
            self.spent[i] = false;
        }
        if value.unsigned_abs() < PUSHED as u16 || self.spent[i] {
            return None;
        }
        self.spent[i] = true;
        Some(match (i, value > 0) {
            (0, false) => Dir::Left,
            (0, true) => Dir::Right,
            (_, false) => Dir::Up,
            (_, true) => Dir::Down,
        })
    }
}

fn centre([l, t, r, b]: [i32; 4]) -> (i32, i32) {
    ((l + r) / 2, (t + b) / 2)
}

/// Where the focus goes from `from` in direction `dir`: the nearest place that way, the lines
/// of the rows and columns kept straight; past the last one, it wraps to the opposite side.
/// `None` when `from` is alone or not on the page.
pub(super) fn step(spots: &Spots, from: Hit, dir: Dir) -> Option<Hit> {
    let origin = centre(spots.iter().find(|s| s.0 == from)?.1);
    // The distance along the direction and the one across it.
    let measure = |at: [i32; 4]| {
        let (x, y) = centre(at);
        let (dx, dy) = (x - origin.0, y - origin.1);
        match dir {
            Dir::Right => (dx, dy.abs()),
            Dir::Left => (-dx, dy.abs()),
            Dir::Down => (dy, dx.abs()),
            Dir::Up => (-dy, dx.abs()),
        }
    };
    let others = || spots.iter().filter(|s| s.0 != from);
    let ahead = others().filter_map(|s| {
        let (along, across) = measure(s.1);
        (along > 0).then_some((along + 2 * across, s.0))
    });
    if let Some((_, hit)) = ahead.min_by_key(|c| c.0) {
        return Some(hit);
    }
    let span = spots
        .iter()
        .map(|s| measure(s.1).0.abs())
        .max()
        .unwrap_or(0)
        + 1;
    others()
        .map(|s| {
            let (along, across) = measure(s.1);
            (along + span + 2 * across, s.0)
        })
        .min_by_key(|c| c.0)
        .map(|c| c.1)
}

/// The place the focus starts on, and the page's way back, if it has them.
fn first_of(spots: &Spots, of: &[Hit]) -> Option<Hit> {
    of.iter().copied().find(|h| spots.iter().any(|s| s.0 == *h))
}

/// Where the focus starts on a page: its main button, else its first place.
pub(super) fn start(spots: &Spots) -> Option<Hit> {
    first_of(spots, &[Hit::Play, Hit::Install, Hit::Decline, Hit::Back])
        .or_else(|| spots.first().map(|s| s.0))
}

/// What a gamepad event does to the focus of `state` over the places `spots` of its page. Acting
/// on the focus returns its hit, as a click does: a button keeps pressed for a moment first, see
/// [`press`].
pub(super) fn pad(
    state: &mut State,
    event: Option<&Event>,
    now: Instant,
    spots: &Spots,
) -> Option<Hit> {
    let dir = match *event? {
        Event::MouseMotion { .. } => {
            state.focus = None;
            return None;
        }
        Event::GamepadAxisMotion { axis, value, .. } => state.stick.moved(axis, value),
        Event::GamepadButtonDown { button, .. } => match button {
            Button::DPadUp => Some(Dir::Up),
            Button::DPadDown => Some(Dir::Down),
            Button::DPadLeft => Some(Dir::Left),
            Button::DPadRight => Some(Dir::Right),
            Button::South => return act(state, now, spots),
            Button::East => {
                return first_of(spots, &[Hit::Back, Hit::Later, Hit::Decline]);
            }
            Button::Start => return first_of(spots, &[Hit::Play, Hit::Install]),
            _ => return None,
        },
        _ => return None,
    }?;
    state.focus = match state.focus.filter(|f| spots.iter().any(|s| s.0 == *f)) {
        Some(from) => step(spots, from, dir).or(Some(from)),
        None => start(spots),
    };
    None
}

/// A: the focused place acts; with no focus yet, it shows where it starts.
fn act(state: &mut State, now: Instant, spots: &Spots) -> Option<Hit> {
    let Some(hit) = state.focus.filter(|f| spots.iter().any(|s| s.0 == *f)) else {
        state.focus = start(spots);
        return None;
    };
    if press::is_button(hit) {
        state.pointer.press(hit, now);
        state.pointer.release(Some(hit), now);
        return None;
    }
    Some(hit)
}

/// The focus ring around the rectangle `at`: a ring of the link colour, then a light one that
/// shows on the wood and the sand alike.
pub(super) fn ring(fb: &mut Framebuffer, at: [i32; 4]) {
    for (gap, colour) in [(2, LINK), (3, LINK), (4, CREAM), (5, CREAM)] {
        let [l, t, r, b] = [at[0] - gap, at[1] - gap, at[2] + gap, at[3] + gap];
        line(fb, (l, t), (r, t), colour);
        line(fb, (l, b), (r, b), colour);
        line(fb, (l, t), (l, b), colour);
        line(fb, (r, t), (r, b), colour);
    }
}
