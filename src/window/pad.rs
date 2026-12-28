//! A gamepad in the enhanced profile (SDL's standard layout, so the Steam Deck and Xbox,
//! PlayStation or Switch pads alike): the left stick moves a pointer that sends the mouse
//! messages of the window, the buttons the game's own keys and clicks, the right stick scrolls
//! the map. The faithful profile never opens one. The button map is in docs/usage.md.

use rustyzoo::app::{Command, Key, OPTIONS_BUTTON};
use rustyzoo::config::Config;
use rustyzoo::timing::ini_whole;
use sdl3::event::Event;
use sdl3::gamepad::{Axis, Button, Gamepad};
use sdl3::joystick::JoystickId;

use super::events::Raw;

/// The settings: `[RustyZoo] padSpeed` (the pointer speed in percent) and `padInvertY` (1: up on
/// the right stick scrolls down).
pub const SPEED_KEY: &str = "padSpeed";
pub const INVERT_KEY: &str = "padInvertY";
/// The stick's share of its travel that does nothing.
const DEAD_ZONE: f32 = 0.15;
/// The pointer speed at full travel and speed 100, in points a second, before the ramp.
const POINTS_PER_S: f32 = 700.0;
/// The ramp: after this many milliseconds out of the dead zone the pointer goes twice as fast.
const RAMP_MS: f32 = 600.0;
/// The share of travel past which a trigger zooms and a right stick axis scrolls.
const PRESSED: f32 = 0.35;
/// The time between two scroll steps of the right stick, at the edge of [`PRESSED`] and at full
/// travel, in milliseconds.
const SCROLL_MS: (f32, f32) = (160.0, 40.0);
/// Two presses of A this close in time (ms) and place (points) make a double click.
const DOUBLE: (u64, f32) = (400, 4.0);
/// The longest wait of the loop while a stick is held, in milliseconds.
pub const HELD_WAIT_MS: u64 = 15;

/// The pointer speed and the camera's Y, from the settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Percent of the default speed, 10 to 1000.
    pub speed: u32,
    pub invert_y: bool,
}

impl Settings {
    /// Missing or not a number: 100 and not inverted.
    pub fn read(ini: &Config) -> Settings {
        Settings {
            speed: ini_whole(ini, "RustyZoo", SPEED_KEY).map_or(100, |n| n.clamp(10, 1000) as u32),
            invert_y: ini_whole(ini, "RustyZoo", INVERT_KEY).is_some_and(|n| n != 0),
        }
    }
}

/// A stick position (-32768 to 32767 an axis) as a share of its travel, nothing inside the dead
/// zone and the rest stretched back to 0 to 1.
pub fn deflection(x: i16, y: i16) -> (f32, f32) {
    let (x, y) = (f32::from(x) / 32767.0, f32::from(y) / 32767.0);
    let length = x.hypot(y);
    if length <= DEAD_ZONE {
        return (0.0, 0.0);
    }
    let scaled = ((length - DEAD_ZONE) / (1.0 - DEAD_ZONE)).min(1.0);
    (x / length * scaled, y / length * scaled)
}

/// The pointer's speed in points a second for a stick at `at` (a [`deflection`]), held out of the
/// dead zone for `held` ms: the square of the travel (fine near the centre), up to twice as fast
/// with the ramp.
pub fn velocity(at: (f32, f32), held: u64, speed: u32) -> (f32, f32) {
    let length = at.0.hypot(at.1);
    let ramp = 1.0 + (held as f32 / RAMP_MS).min(1.0);
    let k = POINTS_PER_S * speed as f32 / 100.0 * length * ramp;
    (at.0 * k, at.1 * k)
}

/// The pointer `at` moved by `velocity` for `ms`, kept in a window of `size` points.
pub fn moved(at: (f32, f32), velocity: (f32, f32), ms: u64, size: (f32, f32)) -> (f32, f32) {
    let s = ms as f32 / 1000.0;
    let keep = |v: f32, side: f32| v.clamp(0.0, (side - 1.0).max(0.0));
    (
        keep(at.0 + velocity.0 * s, size.0),
        keep(at.1 + velocity.1 * s, size.1),
    )
}

/// The scroll step of the right stick at `at` (a [`deflection`]) and the time to the next one, if
/// it is pressed far enough.
pub fn scroll(at: (f32, f32), invert_y: bool) -> Option<((i32, i32), u64)> {
    let step = |v: f32| i32::from(v > PRESSED) - i32::from(v < -PRESSED);
    let y = if invert_y { -at.1 } else { at.1 };
    let dir = (step(at.0), step(y));
    let far = at.0.abs().max(at.1.abs());
    let ms = SCROLL_MS.0 - (SCROLL_MS.0 - SCROLL_MS.1) * (far - PRESSED) / (1.0 - PRESSED);
    (dir != (0, 0)).then_some((dir, ms.round() as u64))
}

/// What a button does: the left mouse button at the pointer, or commands as its key does, when
/// it goes down.
#[derive(Debug, PartialEq)]
pub enum Press {
    Left,
    Keys(&'static [Command]),
}

/// The button map.
pub fn press(button: Button) -> Option<Press> {
    Some(match button {
        Button::South => Press::Left,
        // Escape backs out one step (windows, lists, questions, tools), but on a bare map does
        // not ask to leave.
        Button::East => Press::Keys(&[Command::Back]),
        Button::West => Press::Keys(&[Command::Pause]),
        // The Z key: the zoo status window.
        Button::North => Press::Keys(&[Command::Char(b'z')]),
        // The game speed key: x1, x4, x8, x16 (a press of the right stick, which also scrolls).
        Button::RightStick => Press::Keys(&[Command::Char(b'x')]),
        Button::Start => Press::Keys(&[Command::Press(OPTIONS_BUTTON)]),
        Button::Back => Press::Keys(&[Command::Key(Key::F8, false, false)]),
        Button::LeftShoulder => Press::Keys(&[Command::Rotate(false)]),
        Button::RightShoulder => Press::Keys(&[Command::Rotate(true)]),
        // As the arrow keys: a step of the map, or a move in a list or a field.
        Button::DPadUp => {
            Press::Keys(&[Command::Scroll(0, -1), Command::Key(Key::Up, false, false)])
        }
        Button::DPadDown => {
            Press::Keys(&[Command::Scroll(0, 1), Command::Key(Key::Down, false, false)])
        }
        Button::DPadLeft => Press::Keys(&[
            Command::Scroll(-1, 0),
            Command::Key(Key::Left, false, false),
        ]),
        Button::DPadRight => Press::Keys(&[
            Command::Scroll(1, 0),
            Command::Key(Key::Right, false, false),
        ]),
        _ => return None,
    })
}

/// The open gamepads and what their sticks and buttons are doing.
pub struct Pad {
    sub: sdl3::GamepadSubsystem,
    open: Vec<Gamepad>,
    settings: Settings,
    /// The sticks (as read at the last tick) and the triggers (as their events said), by
    /// [`Axis`].
    axes: [i16; 6],
    /// The pointer in points of the window.
    pub at: (f32, f32),
    /// The tick of the last [`Pad::tick`], and since when the left stick is out of the dead zone.
    last: Option<u64>,
    held_since: Option<u64>,
    /// When the right stick scrolls next.
    scroll_due: u64,
    /// The tick and the place of the last press of A.
    last_a: Option<(u64, (f32, f32))>,
}

impl Pad {
    /// The gamepads plugged in now; later ones come as events. `None`, with a warning, when the
    /// system has no gamepad support.
    pub fn open(sdl: &sdl3::Sdl, settings: Settings) -> Option<Pad> {
        let sub = (sdl.gamepad())
            .map_err(|e| rustyzoo::logln!("rustyzoo: warning: no gamepad: {e}"))
            .ok()?;
        let mut pad = Pad {
            sub,
            open: Vec::new(),
            settings,
            axes: [0; 6],
            at: (0.0, 0.0),
            last: None,
            held_since: None,
            scroll_due: 0,
            last_a: None,
        };
        for id in pad.sub.gamepads().unwrap_or_default() {
            pad.plug(id);
        }
        Some(pad)
    }

    fn plug(&mut self, id: JoystickId) {
        if self.open.iter().any(|g| g.id().ok() == Some(id)) {
            return;
        }
        match self.sub.open(id) {
            Ok(gamepad) => self.open.push(gamepad),
            Err(e) => rustyzoo::logln!("rustyzoo: warning: gamepad not opened: {e}"),
        }
    }

    /// Whether a stick or a trigger is away from rest: the loop then does not wait long.
    pub fn held(&self) -> bool {
        (self.axes.iter()).any(|&v| f32::from(v).abs() / 32767.0 > DEAD_ZONE)
    }

    fn stick(&self, x: Axis, y: Axis) -> (f32, f32) {
        deflection(self.axes[x as usize], self.axes[y as usize])
    }

    /// Opens a gamepad that is plugged in and forgets one that is unplugged, which is all a
    /// loop that reads the events itself (the launcher, the intro) asks of it.
    pub fn watch(&mut self, event: &Event) {
        match *event {
            Event::GamepadAdded { which, .. } => self.plug(which),
            Event::GamepadRemoved { which, .. } => {
                self.open.retain(|g| g.id().ok() != Some(which));
                self.axes = [0; 6];
            }
            _ => {}
        }
    }

    /// Takes one event at tick `now`: a gamepad plugged or unplugged, a stick, a trigger or a
    /// button, and a mouse move, which the pointer follows when the stick is at rest.
    pub fn note(&mut self, event: &Event, now: u64, mouse: &mut Vec<Raw>, out: &mut Vec<Command>) {
        self.watch(event);
        match *event {
            // While the stick drives, a move is the late echo of an older move of the cursor.
            Event::MouseMotion { x, y, .. } if self.held_since.is_none() => self.at = (x, y),
            Event::GamepadAxisMotion { axis, value, .. } => {
                let trigger = matches!(axis, Axis::TriggerLeft | Axis::TriggerRight);
                let at = |v: i16| f32::from(v) / 32767.0 > PRESSED;
                if trigger && !at(self.axes[axis as usize]) && at(value) {
                    out.push(Command::Zoom(axis == Axis::TriggerRight));
                }
                self.axes[axis as usize] = value;
            }
            Event::GamepadButtonDown { button, .. } => match press(button) {
                Some(Press::Left) => {
                    let double = self.last_a.is_some_and(|(t, (x, y))| {
                        now.saturating_sub(t) <= DOUBLE.0
                            && (x - self.at.0).hypot(y - self.at.1) <= DOUBLE.1
                    });
                    self.last_a = (!double).then_some((now, self.at));
                    let (x, y) = self.at;
                    mouse.push(if double {
                        Raw::Double(x, y)
                    } else {
                        Raw::Down(x, y)
                    });
                }
                Some(Press::Keys(keys)) => out.extend_from_slice(keys),
                _ => {}
            },
            Event::GamepadButtonUp { button, .. } if press(button) == Some(Press::Left) => {
                mouse.push(Raw::Up(self.at.0, self.at.1));
            }
            _ => {}
        }
    }

    /// Moves the pointer by the left stick since the last call and scrolls by the right one, at
    /// tick `now` in a window of `size` points. Gives the new pointer when it moved, for the
    /// system cursor to follow.
    pub fn tick(
        &mut self,
        now: u64,
        size: (f32, f32),
        mouse: &mut Vec<Raw>,
        out: &mut Vec<Command>,
    ) -> Option<(f32, f32)> {
        let last = self.last.replace(now).unwrap_or(now);
        // Another loop (the bug report form) may have taken the added and removed events.
        let present = self.sub.gamepads().unwrap_or_default();
        self.open
            .retain(|g| g.id().is_ok_and(|id| present.contains(&id)));
        for id in present {
            self.plug(id);
        }
        // The sticks are read, not followed: another loop (the bug report form) may have taken
        // their events.
        for axis in [Axis::LeftX, Axis::LeftY, Axis::RightX, Axis::RightY] {
            let values = self.open.iter().map(|g| g.axis(axis));
            self.axes[axis as usize] = values.max_by_key(|v| v.unsigned_abs()).unwrap_or(0);
        }
        if let Some((dir, next)) = scroll(
            self.stick(Axis::RightX, Axis::RightY),
            self.settings.invert_y,
        ) {
            if now >= self.scroll_due {
                out.push(Command::Scroll(dir.0, dir.1));
                self.scroll_due = now + next;
            }
        } else {
            self.scroll_due = 0;
        }
        let stick = self.stick(Axis::LeftX, Axis::LeftY);
        if stick == (0.0, 0.0) {
            self.held_since = None;
            return None;
        }
        // The first pass out of the dead zone only starts the clock: the loop may have slept.
        let since = *self.held_since.get_or_insert(now);
        let ms = if since == now {
            0
        } else {
            now.saturating_sub(last)
        };
        let to = moved(
            self.at,
            velocity(stick, now - since, self.settings.speed),
            ms,
            size,
        );
        if to == self.at {
            return None;
        }
        self.at = to;
        mouse.push(Raw::Move(to.0, to.1));
        Some(to)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn the_dead_zone_stops_the_pointer_and_the_rest_of_the_travel_is_stretched() {
        assert_eq!(deflection(0, 0), (0.0, 0.0));
        assert_eq!(deflection(4000, -2000), (0.0, 0.0), "a worn stick at rest");
        let (x, y) = deflection(i16::MAX, 0);
        assert!((x - 1.0).abs() < 1e-6 && y == 0.0);
        let (x, _) = deflection(i16::MIN, 0);
        assert!((x + 1.0).abs() < 1e-3, "{x}");
        // A diagonal at full travel is no faster than a straight push.
        let (x, y) = deflection(i16::MAX, i16::MAX);
        assert!((x.hypot(y) - 1.0).abs() < 1e-6);
        let (x, _) = deflection(6000, 0);
        assert!(x > 0.0 && x < 0.05, "just past the dead zone: {x}");
    }

    #[test]
    fn the_pointer_accelerates_with_travel_and_time_and_stays_in_the_window() {
        let (half, _) = velocity((0.5, 0.0), 0, 100);
        let (full, _) = velocity((1.0, 0.0), 0, 100);
        assert!(full > 3.9 * half, "square of the travel: {half} {full}");
        let (late, _) = velocity((1.0, 0.0), 600, 100);
        assert_eq!(late, 2.0 * full, "the ramp doubles it");
        assert_eq!(velocity((1.0, 0.0), 60_000, 100), (late, 0.0), "no more");
        assert_eq!(velocity((1.0, 0.0), 0, 200).0, 2.0 * full, "the setting");
        assert_eq!(velocity((0.0, 0.0), 600, 100), (0.0, 0.0));
        let size = (1280.0, 800.0);
        assert_eq!(moved((10.0, 10.0), (100.0, -50.0), 100, size), (20.0, 5.0));
        assert_eq!(moved((10.0, 10.0), (-1e6, 1e6), 100, size), (0.0, 799.0));
        assert_eq!(
            moved((10.0, 10.0), (1e6, -1e6), u64::MAX, size),
            (1279.0, 0.0)
        );
        assert_eq!(moved((10.0, 10.0), (5.0, 5.0), 0, size), (10.0, 10.0));
        assert_eq!(moved((10.0, 10.0), (5.0, 5.0), 9, (0.0, 0.0)), (0.0, 0.0));
    }

    #[test]
    fn the_right_stick_scrolls_faster_the_further_it_goes_and_can_invert_y() {
        assert_eq!(scroll((0.0, 0.0), false), None);
        assert_eq!(scroll((0.3, -0.3), false), None);
        assert_eq!(scroll((1.0, 0.0), false), Some(((1, 0), 40)));
        assert_eq!(scroll((0.0, -1.0), false), Some(((0, -1), 40)));
        assert_eq!(scroll((0.0, -1.0), true), Some(((0, 1), 40)));
        let (dir, slow) = scroll((-0.4, 0.0), false).unwrap();
        assert!(dir == (-1, 0) && slow > 140, "{slow}");
        assert_eq!(scroll((0.7, 0.7), false).unwrap().0, (1, 1));
    }

    #[test]
    fn the_pad_settings_are_clamped_and_default_when_missing() {
        let read = |text: &str| Settings::read(&Config::parse(text.as_bytes()).unwrap());
        let default = Settings {
            speed: 100,
            invert_y: false,
        };
        assert_eq!(read(""), default);
        assert_eq!(read("[RustyZoo]\npadSpeed=abc\npadInvertY=x\n"), default);
        assert_eq!(read("[RustyZoo]\npadSpeed=0\n").speed, 10);
        assert_eq!(read("[RustyZoo]\npadSpeed=-50\n").speed, 10);
        assert_eq!(read("[RustyZoo]\npadSpeed=99999999999\n").speed, 1000);
        assert_eq!(read("[RustyZoo]\npadSpeed=150\n").speed, 150);
        assert!(read("[RustyZoo]\npadInvertY=1\n").invert_y);
        assert!(!read("[RustyZoo]\npadInvertY=0\n").invert_y);
    }

    #[test]
    fn the_buttons_click_and_press_the_keys_of_the_game() {
        assert_eq!(press(Button::South), Some(Press::Left));
        assert_eq!(press(Button::East), Some(Press::Keys(&[Command::Back])));
        assert_eq!(press(Button::West), Some(Press::Keys(&[Command::Pause])));
        assert_eq!(
            press(Button::North),
            Some(Press::Keys(&[Command::Char(b'z')]))
        );
        assert_eq!(
            press(Button::Start),
            Some(Press::Keys(&[Command::Press(OPTIONS_BUTTON)]))
        );
        assert_eq!(
            press(Button::Back),
            Some(Press::Keys(&[Command::Key(Key::F8, false, false)]))
        );
        assert_eq!(
            press(Button::RightShoulder),
            Some(Press::Keys(&[Command::Rotate(true)]))
        );
        assert_eq!(
            press(Button::DPadLeft),
            Some(Press::Keys(&[
                Command::Scroll(-1, 0),
                Command::Key(Key::Left, false, false)
            ]))
        );
        assert_eq!(
            press(Button::RightStick),
            Some(Press::Keys(&[Command::Char(b'x')])),
            "the game speed key"
        );
        assert_eq!(press(Button::Guide), None, "the system's own");
        assert_eq!(press(Button::Touchpad), None);
    }

    /// The tests that plug a virtual gamepad take this: SDL's events are shared by the process.
    #[cfg(not(target_os = "macos"))]
    pub(crate) static SDL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// The gamepad events of `ours` SDL has, taken from its queue without pumping it (only the
    /// thread that started SDL's video may pump, and the tests run in threads).
    #[cfg(not(target_os = "macos"))]
    pub(in crate::window) fn events_of(ours: JoystickId) -> Vec<Event> {
        use sdl3::sys::events::{
            SDL_EVENT_GAMEPAD_AXIS_MOTION, SDL_EVENT_GAMEPAD_REMAPPED, SDL_Event, SDL_GETEVENT,
            SDL_PeepEvents,
        };
        // SAFETY: SDL is started; the buffer holds as many events as it is told.
        let mut raw: Vec<SDL_Event> = Vec::with_capacity(64);
        unsafe {
            sdl3::sys::joystick::SDL_UpdateJoysticks();
            let n = SDL_PeepEvents(
                raw.as_mut_ptr(),
                64,
                SDL_GETEVENT,
                SDL_EVENT_GAMEPAD_AXIS_MOTION.into(),
                SDL_EVENT_GAMEPAD_REMAPPED.into(),
            );
            raw.set_len(n.max(0) as usize);
        }
        (raw.into_iter().map(Event::from_ll))
            .filter(|event| match *event {
                Event::GamepadAdded { which, .. }
                | Event::GamepadRemoved { which, .. }
                | Event::GamepadAxisMotion { which, .. }
                | Event::GamepadButtonDown { which, .. }
                | Event::GamepadButtonUp { which, .. } => which == ours,
                _ => false,
            })
            .collect()
    }

    /// A virtual gamepad through SDL's own events: it points, clicks a button, double clicks,
    /// drags (a fence or a path is built so), cancels with B and zooms with a trigger.
    // macOS reads its gamepads on the main thread only.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn a_virtual_gamepad_points_clicks_and_drags_like_the_mouse() {
        let _one = SDL.lock().unwrap_or_else(|e| e.into_inner());
        use sdl3::joystick::{JoystickType, VirtualJoystickDescription};
        let sdl = sdl3::init().unwrap();
        let joysticks = sdl.joystick().unwrap();
        let mut pad = Pad::open(
            &sdl,
            Settings {
                speed: 100,
                invert_y: false,
            },
        )
        .unwrap();
        let desc = VirtualJoystickDescription::new()
            .name("test pad")
            .joystick_type(JoystickType::Gamepad)
            .with_axes([
                Axis::LeftX,
                Axis::LeftY,
                Axis::RightX,
                Axis::RightY,
                Axis::TriggerLeft,
                Axis::TriggerRight,
            ])
            .with_buttons([Button::South, Button::East]);
        let plugged = joysticks.attach_virtual_joystick(desc).unwrap();
        let ours = plugged.id();
        let stick = joysticks.open(ours).unwrap();
        let (mut mouse, mut out) = (Vec::new(), Vec::new());
        let take = |pad: &mut Pad, now, mouse: &mut Vec<Raw>, out: &mut Vec<Command>| {
            for event in events_of(ours) {
                pad.note(&event, now, mouse, out);
            }
        };
        let size = (800.0, 600.0);
        take(&mut pad, 0, &mut mouse, &mut out);
        assert!(pad.open.iter().any(|g| g.id().ok() == Some(ours)));
        pad.at = (100.0, 100.0);
        // Full right for a second (in passes of 20 ms), then let go.
        stick
            .set_virtual_axis(Axis::LeftX as u32, i16::MAX)
            .unwrap();
        take(&mut pad, 0, &mut mouse, &mut out);
        assert!(pad.held());
        for now in (0..=1000).step_by(20) {
            pad.tick(now, size, &mut mouse, &mut out);
        }
        let Some(&Raw::Move(x, y)) = mouse.last() else {
            panic!("no move: {mouse:?}")
        };
        assert!(x > 700.0 && y == 100.0, "{x}");
        stick.set_virtual_axis(Axis::LeftX as u32, 0).unwrap();
        take(&mut pad, 1000, &mut mouse, &mut out);
        assert_eq!(pad.tick(1020, size, &mut mouse, &mut out), None);
        // A click, a second one soon after (a double click), and B.
        mouse.clear();
        for (button, down, now) in [
            (Button::South, true, 1100),
            (Button::South, false, 1150),
            (Button::South, true, 1300),
            (Button::South, false, 1350),
            (Button::East, true, 1400),
            (Button::East, false, 1450),
        ] {
            stick.set_virtual_button(button as u32, down).unwrap();
            take(&mut pad, now, &mut mouse, &mut out);
        }
        assert_eq!(
            mouse,
            [
                Raw::Down(x, y),
                Raw::Up(x, y),
                Raw::Double(x, y),
                Raw::Up(x, y)
            ]
        );
        assert_eq!(out, [Command::Back]);
        out.clear();
        // A held while the stick moves left: a drag.
        mouse.clear();
        stick
            .set_virtual_button(Button::South as u32, true)
            .unwrap();
        stick
            .set_virtual_axis(Axis::LeftX as u32, i16::MIN)
            .unwrap();
        take(&mut pad, 2000, &mut mouse, &mut out);
        pad.tick(2000, size, &mut mouse, &mut out);
        pad.tick(2100, size, &mut mouse, &mut out);
        stick
            .set_virtual_button(Button::South as u32, false)
            .unwrap();
        take(&mut pad, 2100, &mut mouse, &mut out);
        let to = pad.at;
        // The late echo of a warp of the cursor does not pull the pointer back.
        let motion = |x, y| Event::MouseMotion {
            timestamp: 0,
            window_id: 0,
            which: 0,
            mousestate: sdl3::mouse::MouseState::from_sdl_state(0),
            x,
            y,
            xrel: 0.0,
            yrel: 0.0,
        };
        pad.note(&motion(1.0, 1.0), 2100, &mut Vec::new(), &mut out);
        assert_eq!(pad.at, to);
        assert!(to.0 < x);
        assert_eq!(
            mouse,
            [Raw::Down(x, y), Raw::Move(to.0, y), Raw::Up(to.0, y)]
        );
        // The right trigger zooms in once as it goes down, not again while held.
        assert!(out.is_empty(), "{out:?}");
        stick
            .set_virtual_axis(Axis::TriggerRight as u32, i16::MAX)
            .unwrap();
        take(&mut pad, 2200, &mut mouse, &mut out);
        stick
            .set_virtual_axis(Axis::TriggerRight as u32, 32000)
            .unwrap();
        take(&mut pad, 2300, &mut mouse, &mut out);
        assert_eq!(out, [Command::Zoom(true)]);
        // Another loop (the bug report form) took the events of the stick let go: it is read.
        stick.set_virtual_axis(Axis::LeftX as u32, 0).unwrap();
        assert!(!events_of(ours).is_empty());
        assert_eq!(pad.tick(2350, size, &mut mouse, &mut out), None);
        // Unplugged: forgotten, and its sticks at rest.
        drop(stick);
        drop(plugged);
        take(&mut pad, 2400, &mut mouse, &mut out);
        assert!(pad.open.iter().all(|g| g.id().ok() != Some(ours)));
        assert!(!pad.held());
        // At rest, the real mouse moves it.
        assert_eq!(pad.tick(2500, size, &mut mouse, &mut out), None);
        pad.note(&motion(1.0, 1.0), 2500, &mut mouse, &mut out);
        assert_eq!(pad.at, (1.0, 1.0));
    }

    /// A tick finds a pad plugged, or unplugged, without its event (another loop, the bug report
    /// form, may have taken it).
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn a_pad_plugged_while_another_loop_took_the_events_is_found() {
        use sdl3::joystick::{JoystickType, VirtualJoystickDescription};
        let _one = SDL.lock().unwrap_or_else(|e| e.into_inner());
        let sdl = sdl3::init().unwrap();
        let mut pad = Pad::open(
            &sdl,
            Settings {
                speed: 100,
                invert_y: false,
            },
        )
        .unwrap();
        let joysticks = sdl.joystick().unwrap();
        let desc = VirtualJoystickDescription::new()
            .name("late pad")
            .joystick_type(JoystickType::Gamepad)
            .with_axes([
                Axis::LeftX,
                Axis::LeftY,
                Axis::RightX,
                Axis::RightY,
                Axis::TriggerLeft,
                Axis::TriggerRight,
            ])
            .with_buttons([Button::South, Button::East]);
        let plugged = joysticks.attach_virtual_joystick(desc).unwrap();
        let ours = plugged.id();
        let (mut mouse, mut out) = (Vec::new(), Vec::new());
        pad.tick(100, (800.0, 600.0), &mut mouse, &mut out);
        assert!(pad.open.iter().any(|g| g.id().ok() == Some(ours)));
        drop(plugged);
        pad.tick(200, (800.0, 600.0), &mut mouse, &mut out);
        assert!(pad.open.iter().all(|g| g.id().ok() != Some(ours)));
    }

    #[test]
    fn b_sends_back_and_not_a_right_click() {
        #[cfg(not(target_os = "macos"))]
        let _one = SDL.lock().unwrap_or_else(|e| e.into_inner());
        let mut pad = Pad {
            sub: sdl3::init().unwrap().gamepad().unwrap(),
            open: Vec::new(),
            settings: Settings {
                speed: 100,
                invert_y: false,
            },
            axes: [0; 6],
            at: (0.0, 0.0),
            last: None,
            held_since: None,
            scroll_due: 0,
            last_a: None,
        };
        let (mut mouse, mut out) = (Vec::new(), Vec::new());
        let which: JoystickId = 1.into();
        let button = Button::East;
        for (down, now) in [(true, 10), (false, 60)] {
            let event = if down {
                Event::GamepadButtonDown {
                    timestamp: 0,
                    which,
                    button,
                }
            } else {
                Event::GamepadButtonUp {
                    timestamp: 0,
                    which,
                    button,
                }
            };
            pad.note(&event, now, &mut mouse, &mut out);
        }
        assert_eq!(out, [Command::Back]);
        assert!(mouse.is_empty(), "{mouse:?}");
    }
}
