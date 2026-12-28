//! A gamepad or a keyboard in the launcher: the D-pad or the left stick moves a focus between the
//! buttons and boxes of the page shown, A acts on the one focused, B goes back, Start plays; on a
//! keyboard the arrows move it, Return or Space acts and Escape goes back. The focus comes
//! from where things are on the page, so a new button joins it without a list to edit. It shows
//! as a ring (see [`ring`]) from the first press of either until the mouse moves.

use std::time::Instant;

use sdl3::event::Event;
use sdl3::gamepad::{Axis, Button};
use sdl3::keyboard::Keycode;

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
pub(super) const PUSHED: i16 = 20_000;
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

/// Where the focus goes from `from` in direction `dir`: up or down, the nearest place that way,
/// the next row before a far one in the same column; left or right, the next one in the row.
/// Past the last one it wraps to the opposite side. `None` when there is nowhere to go.
pub(super) fn step(spots: &Spots, from: Hit, dir: Dir) -> Option<Hit> {
    let rect = spots.iter().find(|s| s.0 == from)?.1;
    let origin = centre(rect);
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
    // Sideways stays in the row: a place that shares some of its height.
    let sideways = matches!(dir, Dir::Left | Dir::Right);
    let others = || {
        (spots.iter())
            .filter(|s| s.0 != from && (!sideways || (s.1[1] <= rect[3] && rect[1] <= s.1[3])))
    };
    let ahead = others().filter_map(|s| {
        let (along, across) = measure(s.1);
        (along > 0).then_some((3 * along + across, s.0))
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
            (3 * (along + span) + across, s.0)
        })
        .min_by_key(|c| c.0)
        .map(|c| c.1)
}

/// The place the focus starts on, and the page's way back, if it has them.
fn first_of(spots: &Spots, of: &[Hit]) -> Option<Hit> {
    of.iter().copied().find(|h| spots.iter().any(|s| s.0 == *h))
}

/// The page's way back, if it has one.
fn back(spots: &Spots) -> Option<Hit> {
    first_of(spots, &[Hit::Back, Hit::Later, Hit::Decline])
}

/// Where the focus starts on a page: its main button, else its first place.
pub(super) fn start(spots: &Spots) -> Option<Hit> {
    first_of(spots, &[Hit::Play, Hit::Install, Hit::Decline, Hit::Back])
        .or_else(|| spots.first().map(|s| s.0))
}

/// Keeps the focus on a place of the page: it starts again on the new page when its place is gone.
pub(super) fn keep(state: &mut State, spots: &Spots) {
    if state.focus.is_some_and(|f| spots.iter().all(|s| s.0 != f)) {
        state.focus = start(spots);
    }
}

/// What a gamepad or keyboard event does to the focus of `state` over the places `spots` of its
/// page. Acting on the focus returns its hit, as a click does: a button keeps pressed for a moment
/// first, see [`press`].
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
            Button::East => return back(spots),
            Button::Start => return first_of(spots, &[Hit::Play, Hit::Install]),
            _ => return None,
        },
        Event::KeyDown {
            keycode, repeat, ..
        } => match keycode? {
            Keycode::Up => Some(Dir::Up),
            Keycode::Down => Some(Dir::Down),
            Keycode::Left => Some(Dir::Left),
            Keycode::Right => Some(Dir::Right),
            Keycode::Return | Keycode::KpEnter | Keycode::Space if !repeat => {
                return act(state, now, spots);
            }
            Keycode::Escape if !repeat => return back(spots),
            _ => return None,
        },
        _ => return None,
    }?;
    let from = state.focus;
    let words = state.settings.as_mut().zip(from);
    let rolled = words.and_then(|(page, from)| page.roll(from, dir, spots));
    let mods = state.mods.as_mut().zip(from);
    let rolled = rolled.or_else(|| mods.and_then(|(page, from)| page.roll(from, dir, spots)));
    if let Some(to) = rolled {
        state.focus = Some(to);
        return None;
    }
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::launcher::{spots as page_spots, tests_state};

    const FORWARD: [Dir; 4] = [Dir::Up, Dir::Down, Dir::Left, Dir::Right];

    fn spots_of(state: &State) -> Vec<(Hit, [i32; 4])> {
        page_spots(state, &state.asked(), state.extra())
    }

    fn go(spots: &Spots, from: Hit, dirs: &[Dir]) -> Hit {
        dirs.iter()
            .fold(from, |at, &d| step(spots, at, d).expect("a place"))
    }

    /// Every place can be reached from every other by the four ways: no dead end.
    fn every_place_is_reachable(spots: &Spots) {
        for from in spots.iter().map(|s| s.0) {
            let mut seen = vec![from];
            let mut todo = vec![from];
            while let Some(at) = todo.pop() {
                for d in FORWARD {
                    let to = step(spots, at, d).unwrap_or(at);
                    if !seen.contains(&to) {
                        seen.push(to);
                        todo.push(to);
                    }
                }
            }
            assert_eq!(seen.len(), spots.len(), "from {from:?}");
        }
    }

    fn button(button: Button) -> Event {
        Event::GamepadButtonDown {
            timestamp: 0,
            which: 0u32.into(),
            button,
        }
    }

    fn axis(axis: Axis, value: i16) -> Event {
        Event::GamepadAxisMotion {
            timestamp: 0,
            which: 0u32.into(),
            axis,
            value,
        }
    }

    #[test]
    fn the_focus_follows_the_rows_and_columns_and_wraps_at_the_edges() {
        // Playable, no question asked: Changelog, Browse, the two editions, Quit, the box, Play.
        let state = tests_state(true, [false, false]);
        let spots = spots_of(&state);
        let edition = |p| Hit::Edition(p);
        let (faithful, enhanced) = (
            edition(rustyzoo::profile::Profile::Faithful),
            edition(rustyzoo::profile::Profile::Enhanced),
        );
        assert_eq!(start(&spots), Some(Hit::Play));
        // Down the page, top to bottom, each row once.
        assert_eq!(step(&spots, Hit::Changelog, Dir::Down), Some(Hit::Browse));
        let below = step(&spots, Hit::Browse, Dir::Down).unwrap();
        assert_eq!(below, Hit::Mods);
        assert_eq!(step(&spots, below, Dir::Left), Some(enhanced));
        let bottom = step(&spots, below, Dir::Down).unwrap();
        assert!(
            [Hit::Quit, Hit::Show, Hit::Play].contains(&bottom),
            "{bottom:?}"
        );
        // Along a row, and round it.
        assert_eq!(step(&spots, faithful, Dir::Right), Some(enhanced));
        assert_eq!(step(&spots, enhanced, Dir::Right), Some(Hit::Mods));
        assert_eq!(step(&spots, Hit::Mods, Dir::Right), Some(faithful));
        assert_eq!(step(&spots, faithful, Dir::Left), Some(Hit::Mods));
        assert_eq!(go(&spots, Hit::Quit, &[Dir::Right, Dir::Right]), Hit::Play);
        assert_eq!(step(&spots, Hit::Play, Dir::Right), Some(Hit::Quit));
        assert_eq!(
            step(&spots, Hit::Browse, Dir::Right),
            None,
            "alone in its row"
        );
        assert_eq!(step(&spots, Hit::Quit, Dir::Left), Some(Hit::Play));
        // Off the bottom to the top, off the top to the bottom.
        assert_eq!(step(&spots, Hit::Play, Dir::Down), Some(Hit::Changelog));
        let last = step(&spots, Hit::Changelog, Dir::Up).unwrap();
        assert!(
            [Hit::Quit, Hit::Show, Hit::Play].contains(&last),
            "{last:?}"
        );
        every_place_is_reachable(&spots);
        // Alone, or not on the page: nowhere to go.
        assert_eq!(step(&spots[..1], spots[0].0, Dir::Down), None);
        assert_eq!(step(&spots, Hit::Privacy, Dir::Down), None);
    }

    #[test]
    fn a_new_button_joins_the_focus_where_it_is_drawn() {
        let mut spots = vec![
            (Hit::Quit, [24, 300, 124, 326]),
            (Hit::Play, [335, 300, 455, 330]),
        ];
        assert_eq!(step(&spots, Hit::Quit, Dir::Right), Some(Hit::Play));
        // A button between them, in the same row.
        spots.push((Hit::Skip, [150, 300, 250, 326]));
        assert_eq!(step(&spots, Hit::Quit, Dir::Right), Some(Hit::Skip));
        assert_eq!(step(&spots, Hit::Skip, Dir::Right), Some(Hit::Play));
        assert_eq!(go(&spots, Hit::Play, &[Dir::Right]), Hit::Quit);
    }

    #[test]
    fn the_stick_moves_the_focus_once_per_push() {
        let mut stick = Stick::default();
        assert_eq!(stick.moved(Axis::LeftX, 0), None);
        assert_eq!(stick.moved(Axis::LeftX, 12_000), None, "not far enough");
        assert_eq!(stick.moved(Axis::LeftX, 25_000), Some(Dir::Right));
        assert_eq!(stick.moved(Axis::LeftX, 32_767), None, "held");
        assert_eq!(stick.moved(Axis::LeftX, 10_000), None, "not at rest yet");
        assert_eq!(
            stick.moved(Axis::LeftX, 25_000),
            None,
            "still the same push"
        );
        assert_eq!(stick.moved(Axis::LeftX, 3_000), None);
        assert_eq!(stick.moved(Axis::LeftX, -25_000), Some(Dir::Left));
        assert_eq!(stick.moved(Axis::LeftY, i16::MIN), Some(Dir::Up));
        assert_eq!(stick.moved(Axis::LeftY, 0), None);
        assert_eq!(stick.moved(Axis::LeftY, i16::MAX), Some(Dir::Down));
        assert_eq!(
            stick.moved(Axis::RightX, i16::MAX),
            None,
            "the right stick is not read"
        );
        assert_eq!(stick.moved(Axis::TriggerLeft, i16::MAX), None);
    }

    #[test]
    fn a_shows_the_focus_then_acts_on_it_and_b_and_start_go_back_and_play() {
        let mut state = tests_state(true, [false, false]);
        let now = Instant::now();
        let spots = spots_of(&state);
        let pad = |state: &mut State, e: Event| pad(state, Some(&e), now, &spots);
        assert_eq!(state.focus, None);
        // The first press shows where the focus is, and does nothing.
        assert_eq!(pad(&mut state, button(Button::South)), None);
        assert_eq!(state.focus, Some(Hit::Play));
        // A box acts at once.
        assert_eq!(pad(&mut state, button(Button::DPadUp)), None);
        assert_eq!(state.focus, Some(Hit::Streamer));
        assert_eq!(pad(&mut state, button(Button::South)), Some(Hit::Streamer));
        assert_eq!(pad(&mut state, button(Button::DPadUp)), None);
        assert_eq!(state.focus, Some(Hit::Show));
        // A button is pressed for a moment, then acts.
        state.focus = Some(Hit::Quit);
        assert_eq!(pad(&mut state, button(Button::South)), None);
        assert_eq!(state.pointer.look(Hit::Quit), super::super::Look::Pressed);
        assert_eq!(state.pointer.take_due(now), None);
        let later = now + press::HOLD + Duration::from_millis(1);
        assert_eq!(state.pointer.take_due(later), Some(Hit::Quit));
        // Start plays from anywhere; B has nowhere to go back to on the main page.
        assert_eq!(pad(&mut state, button(Button::Start)), Some(Hit::Play));
        assert_eq!(pad(&mut state, button(Button::East)), None);
        assert_eq!(pad(&mut state, button(Button::LeftShoulder)), None);
        // The stick moves it like the D-pad.
        state.focus = Some(Hit::Quit);
        assert_eq!(pad(&mut state, axis(Axis::LeftX, 30_000)), None);
        assert_ne!(state.focus, Some(Hit::Quit));
        // The mouse takes over.
        let motion = Event::MouseMotion {
            timestamp: 0,
            window_id: 0,
            which: 0,
            mousestate: sdl3::mouse::MouseState::from_sdl_state(0),
            x: 1.0,
            y: 1.0,
            xrel: 1.0,
            yrel: 1.0,
        };
        assert_eq!(pad(&mut state, motion), None);
        assert_eq!(state.focus, None);
    }

    #[test]
    fn a_keyboard_moves_the_focus_acts_and_goes_back() {
        let mut state = tests_state(true, [false, false]);
        let now = Instant::now();
        let press = |state: &mut State, keycode, repeat| {
            let event = Event::KeyDown {
                timestamp: 0,
                window_id: 0,
                keycode: Some(keycode),
                scancode: None,
                keymod: sdl3::keyboard::Mod::NOMOD,
                repeat,
                which: 0,
                raw: 0,
            };
            let spots = spots_of(state);
            pad(state, Some(&event), now, &spots)
        };
        // The first press shows the focus, then the arrows move it and Return acts, once.
        assert_eq!(press(&mut state, Keycode::Return, false), None);
        assert_eq!(state.focus, Some(Hit::Play));
        assert_eq!(press(&mut state, Keycode::Up, false), None);
        assert_eq!(state.focus, Some(Hit::Streamer));
        let hit = press(&mut state, Keycode::Space, false);
        assert_eq!(hit, Some(Hit::Streamer));
        assert_eq!(press(&mut state, Keycode::Space, true), None, "held");
        assert_eq!(press(&mut state, Keycode::Escape, false), None);
        assert_eq!(press(&mut state, Keycode::A, false), None);
        state.settings = Some(crate::launcher::settings::Page::open(None));
        let hit = press(&mut state, Keycode::Escape, false);
        assert_eq!(hit, Some(Hit::Back));
    }

    #[test]
    fn the_pages_have_their_own_places_and_their_way_back() {
        let mut state = tests_state(false, [true, true]);
        let now = Instant::now();
        // Not playable: no Play, nor Start; the trial row is there, and the questions.
        let spots = spots_of(&state);
        assert!(spots.iter().all(|s| s.0 != Hit::Play));
        for hit in [
            Hit::Trial(0),
            Hit::Trial(1),
            Hit::Answer(0, true),
            Hit::Answer(1, false),
            Hit::Privacy,
        ] {
            assert!(spots.iter().any(|s| s.0 == hit), "{hit:?}");
        }
        assert_eq!(
            pad(&mut state, Some(&button(Button::Start)), now, &spots),
            None
        );
        assert_eq!(start(&spots), Some(spots[0].0));
        every_place_is_reachable(&spots);
        // The Changelog page: Back, and B goes there.
        state.log = Some(crate::launcher::notes::Page::new(&[], false, 0, |_| 0));
        let spots = spots_of(&state);
        assert_eq!(spots.iter().map(|s| s.0).collect::<Vec<_>>(), [Hit::Back]);
        assert_eq!(
            pad(&mut state, Some(&button(Button::East)), now, &spots),
            Some(Hit::Back)
        );
        // The focus left on a place that is gone starts again on the new page.
        state.focus = Some(Hit::Browse);
        keep(&mut state, &spots);
        assert_eq!(state.focus, Some(Hit::Back));
        state.focus = None;
        keep(&mut state, &spots);
        assert_eq!(state.focus, None, "no gamepad used: no focus");
    }

    #[test]
    fn the_ring_is_drawn_only_around_the_focus() {
        let mut state = tests_state(true, [false, false]);
        let mut fonts = crate::launcher::Fonts::new();
        let (mut plain, mut ringed) = (Framebuffer::new(960, 1000), Framebuffer::new(960, 1000));
        crate::launcher::paint(&mut plain, &mut fonts, &state);
        state.focus = Some(Hit::Quit);
        crate::launcher::paint(&mut ringed, &mut fonts, &state);
        let at = spots_of(&state)
            .iter()
            .find(|s| s.0 == Hit::Quit)
            .unwrap()
            .1;
        let pixel = |fb: &Framebuffer, x: i32, y: i32| {
            let i = (crate::launcher::draw::px(fb, y) as usize * fb.width as usize
                + crate::launcher::draw::px(fb, x) as usize)
                * 4;
            fb.pixels[i..i + 3].to_vec()
        };
        // Just outside the button's own outline: ringed, and the button itself unchanged.
        assert_eq!(pixel(&ringed, at[0] - 2, at[1] + 10), LINK);
        assert_ne!(pixel(&plain, at[0] - 2, at[1] + 10), LINK);
        assert_eq!(
            pixel(&plain, at[0] + 10, at[1] + 10),
            pixel(&ringed, at[0] + 10, at[1] + 10)
        );
    }
}
