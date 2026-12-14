//! What the window tells through its events, and whether it is asleep.

use rustyzoo::app::{Command, Mouse};
use rustyzoo::text::to_cp1252;
use rustyzoo::touch::{self, Finger, Gesture, Phase, Touch};
use sdl3::event::{Event, WindowEvent};
use sdl3::mouse::MouseButton;
use sdl3::video::WindowFlags;

use crate::input;

/// Whether the window is hidden or minimised, or full screen without the focus (main loop 3.2),
/// from its flags. The flags are read, not followed
/// through the events: a restore that comes as another event cannot leave the loop asleep.
pub fn asleep(flags: WindowFlags) -> bool {
    flags.intersects(WindowFlags::HIDDEN | WindowFlags::MINIMIZED)
        || (flags.contains(WindowFlags::FULLSCREEN) && !focused(flags))
}

/// Whether the window has the input focus, from its flags (read, like [`asleep`]). A hidden or
/// minimised window has none.
pub fn focused(flags: WindowFlags) -> bool {
    flags.contains(WindowFlags::INPUT_FOCUS)
}

/// Whether the maximise button of the title bar was pressed on a windowed game, from the flags
/// of the window (read, like [`asleep`]): the game then goes to full screen (input 3.4).
pub fn maximised(flags: WindowFlags, fullscreen: bool) -> bool {
    !fullscreen && flags.contains(WindowFlags::MAXIMIZED)
}

/// A mouse message in points of the window, kept until the loop knows where the picture is.
#[derive(Debug, PartialEq)]
pub enum Raw {
    Move(f32, f32),
    Down(f32, f32),
    /// The second press of a double click.
    Double(f32, f32),
    Up(f32, f32),
    /// The right button went up.
    Right(f32, f32),
    Wheel(i32),
}

/// What the window tells through its events.
#[derive(Default)]
pub struct State {
    /// The system asks to draw the window again.
    pub exposed: bool,
    /// Alt+Enter was released.
    pub toggle: bool,
    /// The window went to another display.
    pub display_changed: bool,
    /// The alternate cursors are on (Ctrl+C switches them, input 3.2).
    pub alternate: bool,
    /// The game has an interface: the mouse, the keys it reads and the typed characters become
    /// commands.
    pub interface: bool,
    /// The mouse messages of the left button, the right button's release, the pointer and the wheel, in order.
    pub mouse: Vec<Raw>,
    /// A script drives the run: the real mouse is ignored, as a headless run has none (its
    /// moves and clicks would land between the script's `mouse` and `down`).
    pub scripted: bool,
    /// The gamepads of the enhanced profile, which add to the mouse messages and the commands.
    pub pad: Option<super::pad::Pad>,
    /// The fingers on a touch screen.
    pub touch: Touch,
    /// The size of the window in points, which the finger positions (0 to 1) are scaled by.
    pub points: (f32, f32),
}

/// A finger event as a [`Finger`], its position in points of a window of size `points`. A finger
/// with no window (a trackpad's) is no touch: it gives none.
fn finger(event: &Event, points: (f32, f32)) -> Option<Finger> {
    let (phase, id, x, y, timestamp) = match *event {
        Event::FingerDown {
            finger_id,
            x,
            y,
            timestamp,
            window_id: 1..,
            ..
        } => (Phase::Down, finger_id, x, y, timestamp),
        Event::FingerMotion {
            finger_id,
            x,
            y,
            timestamp,
            window_id: 1..,
            ..
        } => (Phase::Move, finger_id, x, y, timestamp),
        Event::FingerUp {
            finger_id,
            x,
            y,
            timestamp,
            window_id: 1..,
            ..
        } => (Phase::Up, finger_id, x, y, timestamp),
        Event::FingerCanceled {
            finger_id,
            x,
            y,
            timestamp,
            window_id: 1..,
            ..
        } => (Phase::Cancel, finger_id, x, y, timestamp),
        _ => return None,
    };
    let ms = timestamp / 1_000_000;
    Some(Finger {
        phase,
        id,
        at: (x * points.0, y * points.1),
        ms,
    })
}

/// Whether the event is a mouse event that a touch screen makes for a finger, which the finger
/// events already told.
fn from_touch(event: &Event) -> bool {
    match *event {
        Event::MouseMotion { which, .. }
        | Event::MouseButtonDown { which, .. }
        | Event::MouseButtonUp { which, .. }
        | Event::MouseWheel { which, .. } => touch::is_touch_mouse(which),
        _ => false,
    }
}

impl State {
    /// Turns an event into a command or a change of state.
    pub fn note(&mut self, event: Event, commands: &mut Vec<Command>) {
        if let Some(command) = input::command(&event) {
            commands.push(command);
        }
        if let Some(on) = input::shift(&event).filter(|_| self.interface) {
            commands.push(Command::Shift(on));
        }
        self.toggle |= input::alt_enter(&event);
        self.alternate ^= input::ctrl_c(&event);
        if self.interface {
            if let Some(pad) = &mut self.pad {
                pad.note(&event, sdl3::timer::ticks(), &mut self.mouse, commands);
            }
            commands.extend(input::interface_command(&event));
            if let Some(finger) = finger(&event, self.points) {
                let mut gestures = Vec::new();
                self.touch.note(finger, &mut gestures);
                self.gestures(gestures, commands);
            }
            match event {
                _ if from_touch(&event) => {}
                Event::MouseMotion { x, y, .. } => self.mouse.push(Raw::Move(x, y)),
                Event::MouseButtonDown {
                    mouse_btn: MouseButton::Left,
                    clicks,
                    x,
                    y,
                    ..
                } => self.mouse.push(match clicks {
                    2 => Raw::Double(x, y),
                    _ => Raw::Down(x, y),
                }),
                Event::MouseButtonUp {
                    mouse_btn: MouseButton::Left,
                    x,
                    y,
                    ..
                } => self.mouse.push(Raw::Up(x, y)),
                Event::MouseButtonUp {
                    mouse_btn: MouseButton::Right,
                    x,
                    y,
                    ..
                } => self.mouse.push(Raw::Right(x, y)),
                Event::MouseWheel { integer_y, .. } if integer_y != 0 => {
                    self.mouse.push(Raw::Wheel(integer_y))
                }
                Event::TextInput { ref text, .. } => {
                    commands.extend(to_cp1252(text).into_iter().map(Command::Char))
                }
                _ => {}
            }
        }
        match event {
            Event::Quit { .. }
            | Event::Window {
                win_event: WindowEvent::CloseRequested,
                ..
            } => commands.push(Command::Close),
            // A resize changes where the picture goes: draw it again, even if the game paints
            // nothing.
            Event::Window {
                win_event:
                    WindowEvent::Exposed | WindowEvent::Resized(..) | WindowEvent::PixelSizeChanged(..),
                ..
            } => self.exposed = true,
            Event::Window {
                win_event: WindowEvent::DisplayChanged(..),
                ..
            } => self.display_changed = true,
            // The release of a Shift key may go to another window: let go of it.
            Event::Window {
                win_event: WindowEvent::FocusLost,
                ..
            } if self.interface => commands.push(Command::Shift(false)),
            _ => {}
        }
    }
}

impl State {
    /// Time `ms` has come: a finger held still makes its long press.
    pub fn touch_tick(&mut self, ms: u64, commands: &mut Vec<Command>) {
        if self.interface {
            let mut gestures = Vec::new();
            self.touch.tick(ms, &mut gestures);
            self.gestures(gestures, commands);
        }
    }

    /// What the fingers ask: the mouse messages, and the scroll keys' commands.
    fn gestures(&mut self, gestures: Vec<Gesture>, commands: &mut Vec<Command>) {
        for gesture in gestures {
            match gesture {
                Gesture::Move(x, y) => self.mouse.push(Raw::Move(x, y)),
                Gesture::Press(x, y) => self.mouse.push(Raw::Down(x, y)),
                Gesture::Release(x, y) => self.mouse.push(Raw::Up(x, y)),
                Gesture::Right(x, y) => self.mouse.push(Raw::Right(x, y)),
                Gesture::Scroll(x, y) => commands.push(Command::Scroll(x, y)),
            }
        }
    }

    /// Turns the mouse messages noted so far into commands. `place` gives the pixel of the game
    /// under a point of the window. A button message first moves the pointer to its position. A
    /// scripted run drops them.
    pub fn mouse_commands<E>(
        &mut self,
        mut place: impl FnMut((f32, f32)) -> Result<(i32, i32), E>,
        commands: &mut Vec<Command>,
    ) -> Result<(), E> {
        for raw in std::mem::take(&mut self.mouse) {
            if self.scripted {
                continue;
            }
            match raw {
                Raw::Move(x, y) => {
                    let (px, py) = place((x, y))?;
                    commands.push(Command::Mouse(Mouse::Move(px, py)));
                }
                Raw::Down(x, y) | Raw::Double(x, y) | Raw::Up(x, y) | Raw::Right(x, y) => {
                    let (px, py) = place((x, y))?;
                    commands.push(Command::Mouse(Mouse::Move(px, py)));
                    commands.push(Command::Mouse(match raw {
                        Raw::Down(..) => Mouse::Down,
                        Raw::Double(..) => Mouse::Double,
                        Raw::Right(..) => Mouse::Right,
                        _ => Mouse::Up,
                    }));
                }
                Raw::Wheel(n) => commands.push(Command::Mouse(Mouse::Wheel(n))),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_flags_decide_whether_the_loop_blocks() {
        let window = |win_event| Event::Window {
            timestamp: 0,
            window_id: 1,
            win_event,
        };
        let (mut state, mut commands) = (State::default(), Vec::new());
        assert!(asleep(WindowFlags::MINIMIZED));
        assert!(asleep(WindowFlags::HIDDEN | WindowFlags::INPUT_FOCUS));
        assert!(
            !asleep(WindowFlags::MAXIMIZED),
            "a restore may come as Maximized"
        );
        assert!(
            !asleep(WindowFlags::empty()),
            "inactive but visible keeps running"
        );
        assert!(maximised(
            WindowFlags::MAXIMIZED | WindowFlags::RESIZABLE,
            false
        ));
        assert!(!maximised(WindowFlags::RESIZABLE, false), "just resized");
        assert!(
            !maximised(WindowFlags::MAXIMIZED, true),
            "already full screen"
        );
        let full = WindowFlags::FULLSCREEN;
        assert!(
            asleep(full),
            "inactive in full screen blocks like minimised"
        );
        assert!(!asleep(full | WindowFlags::INPUT_FOCUS));
        assert!(focused(WindowFlags::INPUT_FOCUS | WindowFlags::MAXIMIZED));
        assert!(!focused(WindowFlags::empty()) && !focused(WindowFlags::MINIMIZED));
        state.note(window(WindowEvent::FocusLost), &mut commands);
        assert!(!state.exposed && commands.is_empty());
        state.note(window(WindowEvent::Exposed), &mut commands);
        assert!(state.exposed);
        assert!(!state.display_changed);
        state.note(window(WindowEvent::DisplayChanged(2)), &mut commands);
        assert!(state.display_changed);
        for resize in [
            WindowEvent::Resized(5, 5),
            WindowEvent::PixelSizeChanged(0, -1),
        ] {
            state.exposed = false;
            state.note(window(resize), &mut commands);
            assert!(state.exposed, "a resize draws the picture again");
        }
        state.note(window(WindowEvent::CloseRequested), &mut commands);
        state.note(Event::Quit { timestamp: 0 }, &mut commands);
        assert_eq!(commands, [Command::Close, Command::Close]);
    }

    #[test]
    fn a_shift_key_becomes_a_command_only_with_an_interface() {
        let shift = Event::KeyDown {
            timestamp: 0,
            window_id: 1,
            keycode: None,
            scancode: Some(sdl3::keyboard::Scancode::LShift),
            keymod: sdl3::keyboard::Mod::LSHIFTMOD,
            repeat: false,
            which: 0,
            raw: 0,
        };
        let mut state = State::default();
        let mut commands = Vec::new();
        state.note(shift.clone(), &mut commands);
        assert!(commands.is_empty());
        state.interface = true;
        state.note(shift, &mut commands);
        assert_eq!(commands, [Command::Shift(true)]);
        commands.clear();
        let lost = Event::Window {
            timestamp: 0,
            window_id: 1,
            win_event: WindowEvent::FocusLost,
        };
        state.note(lost.clone(), &mut commands);
        assert_eq!(
            commands,
            [Command::Shift(false)],
            "focus lost lets go of Shift"
        );
        commands.clear();
        state.interface = false;
        state.note(lost, &mut commands);
        assert!(commands.is_empty());
    }

    #[test]
    fn with_an_interface_the_mouse_the_keys_and_the_text_become_commands() {
        let press = |mouse_btn, clicks, x, y| Event::MouseButtonDown {
            timestamp: 0,
            window_id: 1,
            which: 0,
            mouse_btn,
            clicks,
            x,
            y,
        };
        let button = |mouse_btn, x, y| press(mouse_btn, 1, x, y);
        let mut state = State::default();
        let mut commands = Vec::new();
        state.note(button(MouseButton::Left, 3.0, 4.0), &mut commands);
        assert!(
            state.mouse.is_empty() && commands.is_empty(),
            "no interface"
        );
        state.interface = true;
        state.note(button(MouseButton::Left, 3.0, 4.0), &mut commands);
        state.note(press(MouseButton::Left, 2, 5.0, 6.0), &mut commands);
        // The right button does nothing when it goes down, and tells where it went up.
        state.note(button(MouseButton::Right, 9.0, 9.0), &mut commands);
        state.note(
            Event::MouseButtonUp {
                timestamp: 0,
                window_id: 1,
                which: 0,
                mouse_btn: MouseButton::Right,
                clicks: 1,
                x: 7.0,
                y: 8.0,
            },
            &mut commands,
        );
        state.note(
            Event::MouseWheel {
                timestamp: 0,
                window_id: 1,
                which: 0,
                x: 0.0,
                y: 1.0,
                direction: sdl3::mouse::MouseWheelDirection::Normal,
                mouse_x: 0.0,
                mouse_y: 0.0,
                integer_x: 0,
                integer_y: -1,
            },
            &mut commands,
        );
        state.note(
            Event::TextInput {
                timestamp: 0,
                window_id: 1,
                text: "A\u{e9}\u{4e2d}".into(),
            },
            &mut commands,
        );
        assert_eq!(
            commands,
            [Command::Char(65), Command::Char(233), Command::Char(63)]
        );
        // The points of the window become pixels of the game when the loop knows where it is.
        let mut commands = Vec::new();
        let place = |(x, y): (f32, f32)| Ok::<_, ()>((x as i32 * 2, y as i32 * 2));
        state.mouse_commands(place, &mut commands).unwrap();
        assert_eq!(
            commands,
            [
                Command::Mouse(Mouse::Move(6, 8)),
                Command::Mouse(Mouse::Down),
                Command::Mouse(Mouse::Move(10, 12)),
                Command::Mouse(Mouse::Double),
                Command::Mouse(Mouse::Move(14, 16)),
                Command::Mouse(Mouse::Right),
                Command::Mouse(Mouse::Wheel(-1)),
            ]
        );
        assert!(state.mouse.is_empty());
    }

    #[test]
    fn fingers_click_and_scroll_and_the_mouse_they_make_is_dropped() {
        let finger = |down: bool, id, x, y, ns| {
            let (timestamp, touch_id, dx, dy, pressure, window_id) = (ns, 1, 0.0, 0.0, 1.0, 1);
            if down {
                Event::FingerDown {
                    timestamp,
                    touch_id,
                    finger_id: id,
                    x,
                    y,
                    dx,
                    dy,
                    pressure,
                    window_id,
                }
            } else {
                Event::FingerUp {
                    timestamp,
                    touch_id,
                    finger_id: id,
                    x,
                    y,
                    dx,
                    dy,
                    pressure,
                    window_id,
                }
            }
        };
        let synthetic = |which| Event::MouseButtonDown {
            timestamp: 0,
            window_id: 1,
            which,
            mouse_btn: MouseButton::Left,
            clicks: 1,
            x: 9.0,
            y: 9.0,
        };
        let mut state = State {
            interface: true,
            points: (200.0, 100.0),
            ..State::default()
        };
        let mut commands = Vec::new();
        // A tap, whose own mouse event comes too, and the mouse of a real device.
        state.note(finger(true, 7, 0.5, 0.5, 1_000_000), &mut commands);
        state.note(synthetic(touch::MOUSE_ID), &mut commands);
        state.note(finger(false, 7, 0.5, 0.5, 50_000_000), &mut commands);
        assert_eq!(
            state.mouse,
            [
                Raw::Move(100.0, 50.0),
                Raw::Move(100.0, 50.0),
                Raw::Down(100.0, 50.0),
                Raw::Up(100.0, 50.0)
            ]
        );
        state.mouse.clear();
        state.note(synthetic(3), &mut commands);
        assert_eq!(state.mouse, [Raw::Down(9.0, 9.0)]);
        state.mouse.clear();
        // A held finger gives the right click when the time comes.
        state.note(finger(true, 8, 0.1, 0.2, 2_000_000_000), &mut commands);
        state.touch_tick(2_400, &mut commands);
        assert_eq!(state.mouse.len(), 1);
        state.touch_tick(2_500, &mut commands);
        assert_eq!(
            state.mouse[1..],
            [Raw::Move(20.0, 20.0), Raw::Right(20.0, 20.0)]
        );
        // Two fingers going 128 points to the right scroll two steps to the left.
        state.mouse.clear();
        state.note(finger(false, 8, 0.1, 0.2, 2_600_000_000), &mut commands);
        state.note(finger(true, 1, 0.0, 0.0, 3_000_000_000), &mut commands);
        state.note(finger(true, 2, 0.0, 0.0, 3_000_000_000), &mut commands);
        let moved = |id, x| Event::FingerMotion {
            timestamp: 3_100_000_000,
            touch_id: 1,
            finger_id: id,
            x,
            y: 0.0,
            dx: 0.0,
            dy: 0.0,
            pressure: 1.0,
            window_id: 1,
        };
        state.note(moved(1, 0.64), &mut commands);
        state.note(moved(2, 0.64), &mut commands);
        assert_eq!(commands, [Command::Scroll(-1, 0), Command::Scroll(-1, 0)]);
        // Without an interface fingers do nothing.
        let mut idle = State {
            points: (200.0, 100.0),
            ..State::default()
        };
        idle.note(finger(true, 1, 0.5, 0.5, 0), &mut Vec::new());
        idle.touch_tick(10_000, &mut Vec::new());
        assert!(idle.mouse.is_empty());
    }

    #[test]
    fn a_finger_with_no_window_makes_no_mouse_message_or_command() {
        let mut state = State {
            interface: true,
            points: (200.0, 100.0),
            ..State::default()
        };
        let mut commands = Vec::new();
        for (phase, x, ms) in [(0, 0.1, 1u64), (1, 0.9, 20), (2, 0.9, 40)] {
            let (timestamp, touch_id, finger_id, y, dx, dy, pressure, window_id) =
                (ms * 1_000_000, 5, 1, 0.5, 0.0, 0.0, 1.0, 0);
            state.note(
                match phase {
                    0 => Event::FingerDown {
                        timestamp,
                        touch_id,
                        finger_id,
                        x,
                        y,
                        dx,
                        dy,
                        pressure,
                        window_id,
                    },
                    1 => Event::FingerMotion {
                        timestamp,
                        touch_id,
                        finger_id,
                        x,
                        y,
                        dx,
                        dy,
                        pressure,
                        window_id,
                    },
                    _ => Event::FingerUp {
                        timestamp,
                        touch_id,
                        finger_id,
                        x,
                        y,
                        dx,
                        dy,
                        pressure,
                        window_id,
                    },
                },
                &mut commands,
            );
        }
        state.touch_tick(10_000, &mut commands);
        assert!(state.mouse.is_empty() && commands.is_empty());
    }

    #[test]
    fn a_scripted_run_ignores_the_real_mouse() {
        let mut state = State {
            interface: true,
            scripted: true,
            ..State::default()
        };
        let mut commands = Vec::new();
        state.mouse.push(Raw::Move(1.0, 2.0));
        state.mouse.push(Raw::Down(1.0, 2.0));
        state
            .mouse_commands(|(x, y)| Ok::<_, ()>((x as i32, y as i32)), &mut commands)
            .unwrap();
        assert!(commands.is_empty() && state.mouse.is_empty());
    }
}
