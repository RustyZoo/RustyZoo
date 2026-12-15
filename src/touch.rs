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
mod tests {
    use super::*;

    fn at(phase: Phase, id: u64, x: f32, y: f32, ms: u64) -> Finger {
        Finger {
            phase,
            id,
            at: (x, y),
            ms,
        }
    }

    fn run(touch: &mut Touch, events: &[Finger]) -> Vec<Gesture> {
        let mut out = Vec::new();
        for e in events {
            touch.note(*e, &mut out);
        }
        out
    }

    use Gesture::*;
    const DOWN: Phase = Phase::Down;
    const MOVE: Phase = Phase::Move;
    const UP: Phase = Phase::Up;
    const CANCEL: Phase = Phase::Cancel;

    #[test]
    fn a_short_still_touch_is_a_tap() {
        let mut t = Touch::default();
        let out = run(
            &mut t,
            &[
                at(DOWN, 1, 100.0, 50.0, 0),
                at(MOVE, 1, 104.0, 53.0, 20),
                at(UP, 1, 104.0, 53.0, 90),
            ],
        );
        assert_eq!(
            out,
            [
                Move(100.0, 50.0),
                Move(100.0, 50.0),
                Press(100.0, 50.0),
                Release(100.0, 50.0)
            ]
        );
        // The finger that came down is forgotten: the next touch is a tap again.
        let out = run(
            &mut t,
            &[at(DOWN, 2, 5.0, 6.0, 1000), at(UP, 2, 5.0, 6.0, 1050)],
        );
        assert_eq!(out.len(), 4);
    }

    #[test]
    fn a_long_still_touch_is_a_right_click_and_nothing_after() {
        let mut t = Touch::default();
        let mut out = run(&mut t, &[at(DOWN, 1, 30.0, 40.0, 100)]);
        t.tick(100 + HOLD_MS - 1, &mut out);
        assert_eq!(out, [Move(30.0, 40.0)], "not yet");
        t.tick(100 + HOLD_MS, &mut out);
        t.tick(100 + HOLD_MS + 50, &mut out);
        assert_eq!(out[1..], [Move(30.0, 40.0), Right(30.0, 40.0)], "once");
        let out = run(
            &mut t,
            &[at(MOVE, 1, 200.0, 200.0, 900), at(UP, 1, 200.0, 200.0, 950)],
        );
        assert!(out.is_empty(), "the lift does not click");
    }

    #[test]
    fn a_finger_that_leaves_the_slop_drags_with_the_left_button() {
        let mut t = Touch::default();
        let out = run(
            &mut t,
            &[
                at(DOWN, 1, 0.0, 0.0, 0),
                at(MOVE, 1, 6.0, 8.0, 10),
                at(MOVE, 1, 6.0, 8.0, 20),
            ],
        );
        assert_eq!(
            out,
            [Move(0.0, 0.0)],
            "10 points exactly is still within the slop"
        );
        let out = run(
            &mut t,
            &[at(MOVE, 1, 30.0, 0.0, 30), at(UP, 1, 40.0, 5.0, 40)],
        );
        assert_eq!(
            out,
            [
                Move(0.0, 0.0),
                Press(0.0, 0.0),
                Move(30.0, 0.0),
                Release(40.0, 5.0)
            ]
        );
        // Held still afterwards, a drag is never a long press.
        let mut out = run(
            &mut t,
            &[at(DOWN, 2, 0.0, 0.0, 100), at(MOVE, 2, 50.0, 0.0, 110)],
        );
        t.tick(5000, &mut out);
        assert!(!out.contains(&Right(0.0, 0.0)));
    }

    #[test]
    fn two_fingers_scroll_a_step_for_each_64_points_and_the_view_follows_them() {
        let mut t = Touch::default();
        run(
            &mut t,
            &[at(DOWN, 1, 100.0, 100.0, 0), at(DOWN, 2, 400.0, 100.0, 5)],
        );
        // Both fingers 50 points to the right: the middle moves 50.
        let out = run(
            &mut t,
            &[at(MOVE, 1, 150.0, 100.0, 10), at(MOVE, 2, 450.0, 100.0, 10)],
        );
        assert!(out.is_empty(), "50 points are not a step");
        // 50 more: 100 in all, one step, 36 left over.
        let out = run(
            &mut t,
            &[at(MOVE, 1, 200.0, 100.0, 15), at(MOVE, 2, 500.0, 100.0, 15)],
        );
        assert_eq!(out, [Scroll(-1, 0)]);
        // Down by 80 each.
        let out = run(
            &mut t,
            &[at(MOVE, 1, 200.0, 180.0, 20), at(MOVE, 2, 500.0, 180.0, 20)],
        );
        assert_eq!(out, [Scroll(0, -1)]);
        // To the left by 100 each: the 36 left over make -64.
        let out = run(
            &mut t,
            &[at(MOVE, 1, 150.0, 180.0, 30), at(MOVE, 2, 450.0, 180.0, 30)],
        );
        assert!(out.is_empty());
        let out = run(
            &mut t,
            &[at(MOVE, 1, 100.0, 180.0, 31), at(MOVE, 2, 400.0, 180.0, 31)],
        );
        assert_eq!(out, [Scroll(1, 0)]);
    }

    #[test]
    fn a_diagonal_scroll_goes_on_both_axes() {
        let mut t = Touch::default();
        run(
            &mut t,
            &[at(DOWN, 1, 0.0, 0.0, 0), at(DOWN, 2, 0.0, 0.0, 0)],
        );
        let out = run(
            &mut t,
            &[at(MOVE, 1, 128.0, 64.0, 5), at(MOVE, 2, 128.0, 64.0, 5)],
        );
        assert_eq!(out, [Scroll(-1, 0), Scroll(-1, -1)]);
    }

    #[test]
    fn a_second_finger_ends_a_drag_and_the_fingers_left_do_nothing() {
        let mut t = Touch::default();
        let out = run(
            &mut t,
            &[
                at(DOWN, 1, 0.0, 0.0, 0),
                at(MOVE, 1, 40.0, 0.0, 10),
                at(DOWN, 2, 90.0, 0.0, 20),
            ],
        );
        assert_eq!(out.last(), Some(&Release(40.0, 0.0)));
        let out = run(
            &mut t,
            &[
                at(UP, 2, 90.0, 0.0, 30),
                at(MOVE, 1, 300.0, 0.0, 40),
                at(UP, 1, 300.0, 0.0, 50),
            ],
        );
        assert!(out.is_empty());
        let out = run(
            &mut t,
            &[at(DOWN, 3, 1.0, 1.0, 60), at(UP, 3, 1.0, 1.0, 70)],
        );
        assert!(
            out.contains(&Press(1.0, 1.0)),
            "all fingers up: taps work again"
        );
    }

    #[test]
    fn lifting_one_of_three_fingers_gives_no_stray_scroll() {
        let mut t = Touch::default();
        run(
            &mut t,
            &[
                at(DOWN, 1, 0.0, 0.0, 0),
                at(DOWN, 2, 0.0, 0.0, 0),
                at(DOWN, 3, 400.0, 0.0, 0),
            ],
        );
        // Finger 1 goes, finger 3 takes its place in the pair: the middle jumps, no step.
        run(&mut t, &[at(UP, 1, 0.0, 0.0, 5)]);
        let out = run(&mut t, &[at(MOVE, 2, 0.0, 0.0, 10)]);
        assert!(out.is_empty(), "{out:?}");
        let out = run(&mut t, &[at(MOVE, 3, 528.0, 0.0, 15)]);
        assert_eq!(out, [Scroll(-1, 0)], "64 points of the new pair's middle");
    }

    #[test]
    fn a_cancel_does_not_click() {
        let mut t = Touch::default();
        let out = run(
            &mut t,
            &[at(DOWN, 1, 1.0, 2.0, 0), at(CANCEL, 1, 1.0, 2.0, 10)],
        );
        assert_eq!(out, [Move(1.0, 2.0)]);
        let mut out = Vec::new();
        t.tick(10_000, &mut out);
        assert!(out.is_empty(), "no long press for a finger that is gone");
    }

    #[test]
    fn odd_events_change_nothing() {
        let mut t = Touch::default();
        // A move or a lift with no touch, a finger that comes down twice, a third finger.
        let out = run(
            &mut t,
            &[
                at(MOVE, 9, 1.0, 1.0, 0),
                at(UP, 9, 1.0, 1.0, 1),
                at(DOWN, 1, 0.0, 0.0, 2),
                at(DOWN, 1, 5.0, 5.0, 3),
            ],
        );
        assert_eq!(out, [Move(0.0, 0.0)]);
        run(
            &mut t,
            &[at(DOWN, 2, 0.0, 0.0, 4), at(DOWN, 3, 0.0, 0.0, 5)],
        );
        let out = run(&mut t, &[at(MOVE, 3, 64.0, 0.0, 6)]);
        assert!(
            out.len() <= 1,
            "a third finger moves the middle of the first two only"
        );
    }

    #[test]
    fn a_position_that_is_not_a_number_or_is_huge_stays_in_bounds() {
        let mut t = Touch::default();
        let out = run(
            &mut t,
            &[
                at(DOWN, 1, f32::NAN, f32::INFINITY, 0),
                at(UP, 1, f32::NEG_INFINITY, 0.0, 1),
            ],
        );
        assert_eq!(out[0], Move(0.0, 0.0));
        let mut t = Touch::default();
        run(
            &mut t,
            &[at(DOWN, 1, 0.0, 0.0, 0), at(DOWN, 2, 0.0, 0.0, 0)],
        );
        let out = run(
            &mut t,
            &[at(MOVE, 1, 1e30, -1e30, 1), at(MOVE, 2, 1e30, -1e30, 1)],
        );
        assert!(out.len() <= 2 * MAX_STEPS as usize);
        assert!(out.iter().all(|g| matches!(g, Scroll(..))));
        // Time that goes backwards, or a zero time, makes no long press early.
        let mut t = Touch::default();
        let mut out = run(&mut t, &[at(DOWN, 1, 0.0, 0.0, 1000)]);
        t.tick(0, &mut out);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn cancel_lets_go_of_a_drag_and_clicks_nothing() {
        let mut t = Touch::default();
        let mut out = run(
            &mut t,
            &[at(DOWN, 1, 0.0, 0.0, 0), at(DOWN, 2, 5.0, 5.0, 1)],
        );
        t.cancel(&mut out);
        assert!(!t.busy());
        let mut t = Touch::default();
        let mut out = run(
            &mut t,
            &[at(DOWN, 1, 0.0, 0.0, 0), at(MOVE, 1, 50.0, 0.0, 5)],
        );
        out.clear();
        t.cancel(&mut out);
        assert_eq!(out, [Release(50.0, 0.0)]);
        let mut t = Touch::default();
        let out = run(&mut t, &[at(DOWN, 1, 0.0, 0.0, 0)]);
        let mut out = out;
        out.clear();
        t.cancel(&mut out);
        assert!(
            out.is_empty() && !t.busy(),
            "a waiting finger does not click"
        );
    }

    fn on(target: Target, pencil_used: bool) -> Touch {
        Touch {
            target,
            pencil_used,
            ..Touch::default()
        }
    }

    #[test]
    fn a_finger_pans_the_map_when_no_tool_is_held() {
        let mut t = on(Target::Map, false);
        let out = run(
            &mut t,
            &[at(DOWN, 1, 100.0, 100.0, 0), at(MOVE, 1, 150.0, 100.0, 10)],
        );
        assert_eq!(out, [Move(100.0, 100.0)], "50 points are not a step");
        // The first 50 count: 50 more make 100, one step, the view going the other way.
        let out = run(&mut t, &[at(MOVE, 1, 200.0, 100.0, 20)]);
        assert_eq!(out, [Scroll(-1, 0)]);
        let out = run(
            &mut t,
            &[at(MOVE, 1, 200.0, 164.0, 30), at(UP, 1, 200.0, 164.0, 40)],
        );
        assert_eq!(out, [Scroll(0, -1)], "no button, no click");
        // Held still afterwards, a pan is never a long press.
        let mut out = run(
            &mut t,
            &[at(DOWN, 2, 0.0, 0.0, 100), at(MOVE, 2, 50.0, 0.0, 110)],
        );
        t.tick(5000, &mut out);
        assert!(!out.contains(&Right(0.0, 0.0)));
        // A tap on the map still clicks.
        let mut t = on(Target::Map, false);
        let out = run(&mut t, &[at(DOWN, 1, 7.0, 8.0, 0), at(UP, 1, 7.0, 8.0, 50)]);
        assert_eq!(
            out,
            [
                Move(7.0, 8.0),
                Move(7.0, 8.0),
                Press(7.0, 8.0),
                Release(7.0, 8.0)
            ]
        );
    }

    #[test]
    fn a_finger_drags_the_held_tool_until_the_pencil_has_been_used() {
        let drag = |t: &mut Touch| {
            run(
                t,
                &[
                    at(DOWN, 1, 0.0, 0.0, 0),
                    at(MOVE, 1, 100.0, 0.0, 10),
                    at(UP, 1, 100.0, 0.0, 20),
                ],
            )
        };
        let out = drag(&mut on(Target::Tool, false));
        assert!(out.contains(&Press(0.0, 0.0)) && out.contains(&Release(100.0, 0.0)));
        assert!(!out.iter().any(|g| matches!(g, Scroll(..))));
        // Once the Pencil has been used the finger pans.
        let out = drag(&mut on(Target::Tool, true));
        assert_eq!(out, [Move(0.0, 0.0), Scroll(-1, 0)]);
        // Off the map a finger always drags with the left button: a scroll bar still works.
        for used in [false, true] {
            let out = drag(&mut on(Target::Panel, used));
            assert!(out.contains(&Press(0.0, 0.0)), "pencil used: {used}");
        }
        // The Pencil's own touch never pans, whatever was used.
        let out = drag(&mut Touch::default());
        assert!(out.contains(&Press(0.0, 0.0)));
    }

    /// Two fingers `gap` points apart at `degrees` (clockwise on the screen) round (500, 500).
    fn pair(t: &mut Touch, gap: f32, degrees: f32, ms: u64) -> Vec<Gesture> {
        let (s, c) = degrees.to_radians().sin_cos();
        let (dx, dy) = (c * gap / 2.0, s * gap / 2.0);
        // The pan that the middle of the fingers makes on the way is not what is looked at.
        run(
            t,
            &[
                at(MOVE, 1, 500.0 - dx, 500.0 - dy, ms),
                at(MOVE, 2, 500.0 + dx, 500.0 + dy, ms),
            ],
        )
        .into_iter()
        .filter(|g| !matches!(g, Scroll(..)))
        .collect()
    }

    fn two(t: &mut Touch, gap: f32) {
        run(
            t,
            &[
                at(DOWN, 1, 500.0 - gap / 2.0, 500.0, 0),
                at(DOWN, 2, 500.0 + gap / 2.0, 500.0, 0),
            ],
        );
    }

    #[test]
    fn a_pinch_zooms_one_step_past_the_threshold_and_a_small_one_does_nothing() {
        let mut t = Touch::default();
        two(&mut t, 200.0);
        // Small moves in and out, 20 percent: nothing.
        for gap in [240.0, 170.0, 200.0, 290.0, 140.0] {
            assert!(pair(&mut t, gap, 0.0, 1).is_empty(), "gap {gap}");
        }
        // 1.5 times the first distance: one step in, then the reference is the new distance.
        assert_eq!(pair(&mut t, 300.0, 0.0, 2), [Zoom(true)]);
        assert!(pair(&mut t, 400.0, 0.0, 3).is_empty());
        assert_eq!(pair(&mut t, 450.0, 0.0, 4), [Zoom(true)]);
        // Pinching in, to two thirds.
        assert!(pair(&mut t, 310.0, 0.0, 5).is_empty());
        assert_eq!(pair(&mut t, 300.0, 0.0, 6), [Zoom(false)]);
        // A wild jump is one step, not many.
        let out = run(&mut t, &[at(MOVE, 2, 1e9, 500.0, 7)]);
        assert_eq!(out.iter().filter(|g| matches!(g, Zoom(_))).count(), 1);
        // Fingers that sit on one point zoom and turn nothing.
        let mut t = Touch::default();
        two(&mut t, 0.0);
        assert!(pair(&mut t, 0.0, 0.0, 1).is_empty());
        assert!(pair(&mut t, 0.0, 90.0, 2).is_empty());
    }

    #[test]
    fn a_twist_turns_the_view_a_quarter_turn_past_45_degrees() {
        let mut t = Touch::default();
        two(&mut t, 200.0);
        assert!(pair(&mut t, 200.0, 40.0, 1).is_empty(), "40 degrees");
        assert_eq!(
            pair(&mut t, 200.0, 46.0, 2),
            [Rotate(true)],
            "46 degrees, clockwise"
        );
        // Another 45 turn it again; going back is the other way.
        assert!(pair(&mut t, 200.0, 80.0, 3).is_empty());
        assert_eq!(pair(&mut t, 200.0, 92.0, 4), [Rotate(true)]);
        assert_eq!(pair(&mut t, 200.0, 20.0, 5), [Rotate(false)]);
        // Round the half turn, the angle goes from 180 to -180: a small step, no quarter turn.
        let mut t = Touch::default();
        two(&mut t, 200.0);
        pair(&mut t, 200.0, 170.0, 1);
        assert!(pair(&mut t, 200.0, 190.0, 2).is_empty());
        assert!(pair(&mut t, 200.0, 175.0, 3).is_empty());
        // A pinch that stays straight does not turn the view.
        let mut t = Touch::default();
        two(&mut t, 200.0);
        assert_eq!(pair(&mut t, 300.0, 5.0, 1), [Zoom(true)]);
    }

    #[test]
    fn a_second_tap_close_and_soon_is_a_double_click() {
        let tap = |t: &mut Touch, id, x, y, ms| {
            run(t, &[at(DOWN, id, x, y, ms), at(UP, id, x, y, ms + 60)])
        };
        let mut t = Touch::default();
        assert!(tap(&mut t, 1, 100.0, 100.0, 0).contains(&Press(100.0, 100.0)));
        // 300 points of time, 12 points away: a double click, at the second tap.
        let out = tap(&mut t, 2, 110.0, 105.0, 300);
        assert_eq!(
            out,
            [
                Move(110.0, 105.0),
                Move(110.0, 105.0),
                Double(110.0, 105.0),
                Release(110.0, 105.0)
            ]
        );
        // A third tap begins again.
        assert!(tap(&mut t, 3, 110.0, 105.0, 500).contains(&Press(110.0, 105.0)));
        // Too late (400 ms is the limit), too far, with a drag or a long press between.
        let mut t = Touch::default();
        tap(&mut t, 1, 0.0, 0.0, 0);
        assert!(tap(&mut t, 2, 0.0, 0.0, DOUBLE_MS + 1).contains(&Press(0.0, 0.0)));
        let mut t = Touch::default();
        tap(&mut t, 1, 0.0, 0.0, 0);
        assert!(tap(&mut t, 2, 25.0, 0.0, 100).contains(&Press(25.0, 0.0)));
        let mut t = Touch::default();
        tap(&mut t, 1, 0.0, 0.0, 0);
        run(
            &mut t,
            &[
                at(DOWN, 2, 0.0, 0.0, 100),
                at(MOVE, 2, 90.0, 0.0, 110),
                at(UP, 2, 90.0, 0.0, 120),
            ],
        );
        assert!(
            tap(&mut t, 3, 0.0, 0.0, 130).contains(&Press(0.0, 0.0)),
            "a drag between"
        );
        let mut t = Touch::default();
        tap(&mut t, 1, 0.0, 0.0, 0);
        let mut out = run(&mut t, &[at(DOWN, 2, 0.0, 0.0, 100)]);
        t.tick(100 + HOLD_MS, &mut out);
        run(&mut t, &[at(UP, 2, 0.0, 0.0, 700)]);
        assert!(
            tap(&mut t, 3, 0.0, 0.0, 710).contains(&Press(0.0, 0.0)),
            "a long press between"
        );
        // Time that goes backwards is no double click beyond the limit.
        let mut t = Touch::default();
        tap(&mut t, 1, 0.0, 0.0, 1000);
        assert!(tap(&mut t, 2, 0.0, 0.0, 0).contains(&Double(0.0, 0.0)));
    }

    #[test]
    fn a_pen_that_goes_out_of_range_lets_go_where_it_was() {
        let mut t = Touch::default();
        let out = run(
            &mut t,
            &[
                at(DOWN, 1, 10.0, 10.0, 0),
                at(MOVE, 1, 90.0, 40.0, 10),
                at(CANCEL, 1, 0.0, 0.0, 20),
            ],
        );
        assert_eq!(out.last(), Some(&Release(90.0, 40.0)), "not the corner");
        assert!(!t.busy());
    }

    #[test]
    fn only_the_mouse_of_the_touch_screen_is_dropped() {
        assert!(is_touch_mouse(u32::MAX));
        assert!(!is_touch_mouse(0));
        assert!(!is_touch_mouse(1));
    }
}
