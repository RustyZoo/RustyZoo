//! Touch input: what fingers on a screen ask of the game, as the mouse and the scroll keys would.
//! The window turns each finger event into a [`Finger`] (positions in points of the window) and
//! reads back [`Gesture`]s. No SDL here.
//!
//! - One finger that lifts before [`HOLD_MS`] without leaving [`SLOP`] is a tap: the pointer goes
//!   there and the left button goes down and up.
//! - One finger that stays [`HOLD_MS`] without leaving [`SLOP`] is a long press: the right button.
//! - One finger that leaves [`SLOP`] first is a drag: the left button goes down where it began and
//!   up where it lifts, the pointer following (a path or a fence is drawn that way).
//! - Two fingers scroll the map: the view follows the fingers, one step for each [`STEP`] points of
//!   the middle point's movement on an axis. The fingers that remain after it do nothing until all
//!   are up.
//!
//! The Apple Pencil is one more finger of its own [`Touch`] (tap, long press, drag), so that it
//! never makes a scroll with a palm; a palm that rests while it is down does nothing (the window
//! cancels the fingers when the pencil lands and drops the ones that come after).
//!
//! A touch screen also makes mouse events (`which` is [`MOUSE_ID`]) for the same fingers: the
//! window drops them ([`is_touch_mouse`]), so that nothing counts twice.

/// The `which` of the mouse events that a touch screen makes (SDL's `SDL_TOUCH_MOUSEID`).
pub const MOUSE_ID: u32 = u32::MAX;
/// How long a finger must stay still for a long press, in milliseconds.
pub const HOLD_MS: u64 = 500;
/// How far a finger may move and still be a tap or a long press, in points.
pub const SLOP: f32 = 10.0;
/// How far the fingers of a scroll move for one step, in points.
pub const STEP: f32 = 64.0;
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
    /// One step of the map view on each axis, -1, 0 or 1.
    Scroll(i32, i32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    /// One finger, still within the slop.
    Waiting,
    /// One finger dragging with the left button down.
    Drag,
    /// Two fingers scrolling, or the fingers left after a scroll, a long press or a cancel.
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
}

impl Default for Touch {
    fn default() -> Self {
        Touch {
            down: Vec::new(),
            mode: Mode::Done,
            start: ((0.0, 0.0), 0),
            middle: (0.0, 0.0),
            carry: (0.0, 0.0),
        }
    }
}

/// A position that is a number, else the origin: a NaN or an infinity never reaches the game.
fn clean(at: (f32, f32)) -> (f32, f32) {
    let fix = |n: f32| if n.is_finite() { n } else { 0.0 };
    (fix(at.0), fix(at.1))
}

fn far(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).hypot(a.1 - b.1) > SLOP
}

impl Touch {
    /// Takes a finger event; the gestures it makes are added to `out`.
    pub fn note(&mut self, finger: Finger, out: &mut Vec<Gesture>) {
        let at = clean(finger.at);
        let known = self.down.iter().position(|d| d.0 == finger.id);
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
            }
            _ => {}
        }
    }

    fn middle_of(&self) -> (f32, f32) {
        let (a, b) = (self.down[0].1, self.down[1].1);
        ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
    }

    fn moved(&mut self, out: &mut Vec<Gesture>) {
        match (self.mode, self.down.len()) {
            (Mode::Waiting, 1) => {
                let at = self.down[0].1;
                if far(at, self.start.0) {
                    let (x, y) = self.start.0;
                    out.extend([Gesture::Move(x, y), Gesture::Press(x, y)]);
                    out.push(Gesture::Move(at.0, at.1));
                    self.mode = Mode::Drag;
                }
            }
            (Mode::Drag, 1) => out.push(Gesture::Move(self.down[0].1.0, self.down[0].1.1)),
            (Mode::Scroll, n) if n >= 2 => {
                let now = self.middle_of();
                self.carry.0 += now.0 - self.middle.0;
                self.carry.1 += now.1 - self.middle.1;
                self.middle = now;
                // The view follows the fingers: it goes the other way.
                let (dx, dy) = (steps(&mut self.carry.0), steps(&mut self.carry.1));
                for i in 0..dx.abs().max(dy.abs()) {
                    let on = |n: i32| if i < n.abs() { -n.signum() } else { 0 };
                    out.push(Gesture::Scroll(on(dx), on(dy)));
                }
            }
            _ => {}
        }
    }

    fn lift(&mut self, at: (f32, f32), up: bool, out: &mut Vec<Gesture>) {
        match self.mode {
            Mode::Waiting if up => {
                let (x, y) = self.start.0;
                out.extend([
                    Gesture::Move(x, y),
                    Gesture::Press(x, y),
                    Gesture::Release(x, y),
                ]);
            }
            Mode::Drag => out.push(Gesture::Release(at.0, at.1)),
            _ => {}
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
            &[at(DOWN, 1, 100.0, 100.0, 0), at(DOWN, 2, 140.0, 100.0, 5)],
        );
        // Each finger moves 100 points to the right: the middle moves 50, then 100.
        let out = run(&mut t, &[at(MOVE, 1, 200.0, 100.0, 10)]);
        assert!(out.is_empty(), "50 points are not a step");
        let out = run(&mut t, &[at(MOVE, 2, 240.0, 100.0, 10)]);
        assert_eq!(out, [Scroll(-1, 0)], "100 points: one step, 36 left over");
        // Down by 80 each: the middle moves 40, then 80.
        let out = run(
            &mut t,
            &[at(MOVE, 1, 200.0, 180.0, 20), at(MOVE, 2, 240.0, 180.0, 20)],
        );
        assert_eq!(out, [Scroll(0, -1)]);
        // The first finger 200 points to the left: the middle 100, the 36 left over make -64.
        let out = run(&mut t, &[at(MOVE, 1, 0.0, 180.0, 30)]);
        assert_eq!(out, [Scroll(1, 0)]);
        assert!(
            !out.iter()
                .any(|g| matches!(g, Move(..) | Press(..) | Right(..))),
            "no click while scrolling"
        );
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

    #[test]
    fn only_the_mouse_of_the_touch_screen_is_dropped() {
        assert!(is_touch_mouse(u32::MAX));
        assert!(!is_touch_mouse(0));
        assert!(!is_touch_mouse(1));
    }
}
