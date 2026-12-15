//! Touch input: what fingers on a screen ask of the game, as the mouse and the scroll keys would.
//! The window turns each finger event into a [`Finger`] (positions in points of the window) and
//! reads back [`Gesture`]s. No SDL here.
//!
//! - One finger that lifts before [`HOLD_MS`] without leaving [`SLOP`] is a tap: the pointer goes
//!   there and the left button goes down and up. A second tap within [`DOUBLE_MS`] and
//!   [`DOUBLE_SLOP`] of the first is a double click.
//! - One finger that stays [`HOLD_MS`] without leaving [`SLOP`] is a long press: the right button.
//! - One finger that leaves [`SLOP`] first is a drag. Where a [`Target`] says it drags (off the
//!   map, or with a tool held and no Pencil used) the left button goes down where it began and up
//!   where it lifts, the pointer following (a path or a fence is drawn that way). On the map
//!   otherwise it pans the view, as two fingers do.
//! - Two fingers pan the map: the view follows the fingers, one step for each [`STEP`] points of
//!   the middle point's movement on an axis. They also zoom (the distance between them changes by
//!   [`PINCH`]) and rotate (the line between them turns by [`TWIST`]), one step each time. The
//!   fingers that remain after it do nothing until all are up.
//!
//! The Apple Pencil is one more finger of its own [`Touch`] (tap, long press, drag), so that it
//! never pans and never makes a scroll with a palm; a palm that rests while it is down does
//! nothing (the window cancels the fingers when the pencil lands and drops the ones that come
//! after). Once the Pencil has been used, the fingers do not drag a tool any more.
//!
//! A touch screen also makes mouse events (`which` is [`MOUSE_ID`]) for the same fingers: the
//! window drops them ([`is_touch_mouse`]), so that nothing counts twice.

use std::f32::consts::{PI, TAU};

/// The `which` of the mouse events that a touch screen makes (SDL's `SDL_TOUCH_MOUSEID`).
pub const MOUSE_ID: u32 = u32::MAX;
/// How long a finger must stay still for a long press, in milliseconds.
pub const HOLD_MS: u64 = 500;
/// How far a finger may move and still be a tap or a long press, in points.
pub const SLOP: f32 = 10.0;
/// How far the fingers of a scroll move for one step, in points.
pub const STEP: f32 = 64.0;
/// How far a second tap may be from the first for a double click, in points.
pub const DOUBLE_SLOP: f32 = 24.0;
/// How soon a second tap must begin after the first for a double click, in milliseconds.
pub const DOUBLE_MS: u64 = 400;
/// The change of the distance between two fingers that is one zoom step: a spread or a pinch to
/// this ratio of the distance at the last step.
pub const PINCH: f32 = 1.5;
/// The turn of the line between two fingers that is one quarter turn of the view, in degrees.
pub const TWIST: f32 = 45.0;
/// The most steps one event gives, so that a wild position cannot flood the game.
const MAX_STEPS: i32 = 8;

/// Whether a mouse event from the device `which` is made by a touch screen.
pub fn is_touch_mouse(which: u32) -> bool {
    which == MOUSE_ID
}

/// What happened to a finger.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Down,
    Move,
    Up,
    /// The system took the finger away (a call, a swipe from the edge).
    Cancel,
}

/// One finger event: which finger, where (points of the window) and when (milliseconds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finger {
    pub phase: Phase,
    pub id: u64,
    pub at: (f32, f32),
    pub ms: u64,
}

/// What the game is asked to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gesture {
    /// The pointer goes here.
    Move(f32, f32),
    /// The left button goes down here.
    Press(f32, f32),
    /// The left button goes up here.
    Release(f32, f32),
    /// The right button is clicked here.
    Right(f32, f32),
    /// The left button goes down here for the second time of a double click.
    Double(f32, f32),
    /// One step of the map view on each axis, -1, 0 or 1.
    Scroll(i32, i32),
    /// One zoom step, in (spread) or out (pinch).
    Zoom(bool),
    /// One quarter turn of the view, clockwise (as the fingers turn) or not.
    Rotate(bool),
}

/// What a finger that drags is over, which decides whether it drags with the left button or pans
/// the view.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Target {
    /// Off the map (a panel, a menu, a dialog, a scroll bar): a left-button drag.
    #[default]
    Panel,
    /// The map, with no tool held: the finger pans.
    Map,
    /// The map, with a tool held: a left-button drag, unless a Pencil has been used.
    Tool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    /// One finger, still within the slop.
    Waiting,
    /// One finger dragging with the left button down.
    Drag,
    /// One finger panning the view.
    Pan,
    /// Two fingers panning, zooming and turning, or the fingers left after a scroll, a long press
    /// or a cancel.
    Scroll,
    Done,
}

/// The fingers on the screen and what they are doing.
#[derive(Debug)]
pub struct Touch {
    /// The fingers down, in the order they came, with their position.
    down: Vec<(u64, (f32, f32))>,
    mode: Mode,
    /// Where the first finger came down, and when.
    start: ((f32, f32), u64),
    /// The middle point of the two fingers at the last step, and the movement not yet a step.
    middle: (f32, f32),
    carry: (f32, f32),
    /// The distance and the angle (radians) of the first two fingers at the last zoom step and
    /// at the last move, and the turn since the last quarter turn.
    pair: (f32, f32),
    twist: f32,
    /// The last tap: where and when it began. A second one near it and soon is a double click.
    tapped: Option<((f32, f32), u64)>,
    /// What a finger that drags is over; the window sets it before each event.
    pub target: Target,
    /// The Pencil has been used: the fingers only navigate.
    pub pencil_used: bool,
}

impl Default for Touch {
    fn default() -> Self {
        Touch {
            down: Vec::new(),
            mode: Mode::Done,
            start: ((0.0, 0.0), 0),
            middle: (0.0, 0.0),
            carry: (0.0, 0.0),
            pair: (0.0, 0.0),
            twist: 0.0,
            tapped: None,
            target: Target::Panel,
            pencil_used: false,
        }
    }
}

/// A position that is a number, else the origin: a NaN or an infinity never reaches the game.
fn clean(at: (f32, f32)) -> (f32, f32) {
    let fix = |n: f32| if n.is_finite() { n } else { 0.0 };
    (fix(at.0), fix(at.1))
}

fn beyond(a: (f32, f32), b: (f32, f32), limit: f32) -> bool {
    (a.0 - b.0).hypot(a.1 - b.1) > limit
}

fn far(a: (f32, f32), b: (f32, f32)) -> bool {
    beyond(a, b, SLOP)
}

impl Touch {
    /// Takes a finger event; the gestures it makes are added to `out`.
    pub fn note(&mut self, finger: Finger, out: &mut Vec<Gesture>) {
        let known = self.down.iter().position(|d| d.0 == finger.id);
        // A cancel carries no position worth trusting (a pen going out of range gives the
        // origin): the finger lets go where it was last seen.
        let at = match (finger.phase, known) {
            (Phase::Cancel, Some(i)) => self.down[i].1,
            _ => clean(finger.at),
        };
        match (finger.phase, known) {
            (Phase::Down, None) => self.begin(finger.id, at, finger.ms, out),
            (Phase::Move, Some(i)) => {
                self.down[i].1 = at;
                self.moved(out);
            }
            (Phase::Up | Phase::Cancel, Some(i)) => {
                self.down.remove(i);
                // The pair of the scroll changed: its middle is new, not a move.
                if i < 2 && self.down.len() >= 2 {
                    self.middle = self.middle_of();
                    self.pair = self.pair_of();
                }
                self.lift(at, finger.phase == Phase::Up, out);
            }
            // A finger the touch does not know (a second Down, a Move or Up with no Down).
            _ => {}
        }
    }

    /// Whether a finger is down.
    pub fn busy(&self) -> bool {
        !self.down.is_empty()
    }

    /// Every finger down is cancelled: a drag lets go of the left button, nothing else clicks.
    pub fn cancel(&mut self, out: &mut Vec<Gesture>) {
        for (id, at) in self.down.clone() {
            self.note(
                Finger {
                    phase: Phase::Cancel,
                    id,
                    at,
                    ms: 0,
                },
                out,
            );
        }
    }

    /// Time passes: a finger that has stayed still long enough makes a long press.
    pub fn tick(&mut self, ms: u64, out: &mut Vec<Gesture>) {
        if self.mode == Mode::Waiting && ms.saturating_sub(self.start.1) >= HOLD_MS {
            let (x, y) = self.start.0;
            out.extend([Gesture::Move(x, y), Gesture::Right(x, y)]);
            self.mode = Mode::Scroll;
        }
    }

    fn begin(&mut self, id: u64, at: (f32, f32), ms: u64, out: &mut Vec<Gesture>) {
        self.down.push((id, at));
        match self.down.len() {
            1 => {
                self.mode = Mode::Waiting;
                self.start = (at, ms);
                out.push(Gesture::Move(at.0, at.1));
            }
            2 => {
                if self.mode == Mode::Drag {
                    let (x, y) = self.down[0].1;
                    out.push(Gesture::Release(x, y));
                }
                self.mode = Mode::Scroll;
                self.middle = self.middle_of();
                self.carry = (0.0, 0.0);
                self.pair = self.pair_of();
                self.twist = 0.0;
                self.tapped = None;
            }
            _ => {}
        }
    }

    /// The middle of the first two fingers, or the only finger.
    fn middle_of(&self) -> (f32, f32) {
        let a = self.down[0].1;
        let b = self.down.get(1).map_or(a, |d| d.1);
        ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
    }

    /// The distance and the angle (clockwise on the screen, in radians) from the first of two
    /// fingers to the second.
    fn pair_of(&self) -> (f32, f32) {
        let (a, b) = (self.down[0].1, self.down[1].1);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        (dx.hypot(dy), dy.atan2(dx))
    }

    /// Whether a finger that leaves the slop drags with the left button, else pans.
    fn drags(&self) -> bool {
        match self.target {
            Target::Panel => true,
            Target::Map => false,
            Target::Tool => !self.pencil_used,
        }
    }

    /// The pair of fingers zooms or turns the view when it has changed enough since the last time.
    fn pinch(&mut self, out: &mut Vec<Gesture>) {
        let made = out.len();
        let (dist, angle) = self.pair_of();
        let (last, before) = self.pair;
        self.twist += (angle - before + PI).rem_euclid(TAU) - PI;
        self.pair.1 = angle;
        // Fingers on one point have no angle: wait for them to part.
        if dist < 1.0 || last < 1.0 {
            self.pair.0 = dist;
            return;
        }
        let zoom = if dist >= last * PINCH {
            Some(true)
        } else if dist * PINCH <= last {
            Some(false)
        } else {
            None
        };
        if let Some(zoom_in) = zoom {
            out.push(Gesture::Zoom(zoom_in));
            self.pair.0 = dist;
        }
        let turn = TWIST.to_radians();
        if self.twist.abs() >= turn {
            out.push(Gesture::Rotate(self.twist > 0.0));
            self.twist = 0.0;
        }
        // The middle of the fingers moves while they turn or spread: that is no pan.
        if out.len() > made {
            self.carry = (0.0, 0.0);
        }
    }

    fn moved(&mut self, out: &mut Vec<Gesture>) {
        match (self.mode, self.down.len()) {
            (Mode::Waiting, 1) => {
                let at = self.down[0].1;
                if far(at, self.start.0) {
                    self.tapped = None;
                    if self.drags() {
                        let (x, y) = self.start.0;
                        out.extend([Gesture::Move(x, y), Gesture::Press(x, y)]);
                        out.push(Gesture::Move(at.0, at.1));
                        self.mode = Mode::Drag;
                    } else {
                        // The pan counts from where the finger came down.
                        self.mode = Mode::Pan;
                        self.middle = self.start.0;
                        self.carry = (0.0, 0.0);
                        self.pan(out);
                    }
                }
            }
            (Mode::Drag, 1) => out.push(Gesture::Move(self.down[0].1.0, self.down[0].1.1)),
            (Mode::Pan, 1) => self.pan(out),
            (Mode::Scroll, n) if n >= 2 => {
                self.pan(out);
                self.pinch(out);
            }
            _ => {}
        }
    }

    /// The view follows the middle of the fingers: it goes the other way, a step for each [`STEP`].
    fn pan(&mut self, out: &mut Vec<Gesture>) {
        let now = self.middle_of();
        self.carry.0 += now.0 - self.middle.0;
        self.carry.1 += now.1 - self.middle.1;
        self.middle = now;
        let (dx, dy) = (steps(&mut self.carry.0), steps(&mut self.carry.1));
        for i in 0..dx.abs().max(dy.abs()) {
            let on = |n: i32| if i < n.abs() { -n.signum() } else { 0 };
            out.push(Gesture::Scroll(on(dx), on(dy)));
        }
    }

    fn lift(&mut self, at: (f32, f32), up: bool, out: &mut Vec<Gesture>) {
        match self.mode {
            Mode::Waiting if up => {
                let (at, ms) = self.start;
                let double = self.tapped.is_some_and(|(then, when)| {
                    ms.saturating_sub(when) <= DOUBLE_MS && !beyond(at, then, DOUBLE_SLOP)
                });
                self.tapped = if double { None } else { Some(self.start) };
                let (x, y) = at;
                out.extend([
                    Gesture::Move(x, y),
                    if double {
                        Gesture::Double(x, y)
                    } else {
                        Gesture::Press(x, y)
                    },
                    Gesture::Release(x, y),
                ]);
            }
            Mode::Drag => out.push(Gesture::Release(at.0, at.1)),
            _ => {}
        }
        if self.mode != Mode::Waiting || !up {
            self.tapped = None;
        }
        // The finger left after two does nothing more.
        self.mode = if self.down.is_empty() {
            Mode::Done
        } else {
            Mode::Scroll
        };
    }
}

/// The whole steps in `carry`, which keeps the rest; at most [`MAX_STEPS`] in either direction.
fn steps(carry: &mut f32) -> i32 {
    let n = ((*carry / STEP).trunc() as i32).clamp(-MAX_STEPS, MAX_STEPS);
    *carry = (*carry - n as f32 * STEP).clamp(-STEP, STEP);
    n
}

#[cfg(test)]
mod tests;
