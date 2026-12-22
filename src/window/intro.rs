//! The intro movies of a windowed run (main menu 3.2): before the start-up picture, in the
//! window, with their sound; a key press or a left or right button press stops the movie that
//! plays and the next one follows (so does A, B or Start of a gamepad in the enhanced profile);
//! closing the window ends the program. In full
//! screen the pointer is hidden meanwhile.

use std::io::Write;

use rustyzoo::Framebuffer;
use rustyzoo::app::{Command, Mouse, frame_hash};
use rustyzoo::config::Config;
use rustyzoo::intro::{self, Player};
use rustyzoo::vfs::Vfs;
use sdl3::EventPump;
use sdl3::event::{Event, WindowEvent};
use sdl3::gamepad::Button;
use sdl3::mouse::MouseButton;
use sdl3::render::Texture;
use sdl3::video::WindowFlags;

use super::events::{debug_life, focused, moves_picture};
use super::screen::Screen;
use super::sound::Sound;
use crate::CliError;
use crate::audio::Voice;

/// What an event does to a movie that plays.
#[derive(Debug, PartialEq)]
enum Reaction {
    Nothing,
    /// Stop the movie: a key press, a left or right button press, or A, B or Start of a gamepad.
    Skip,
    /// The window was asked to close.
    Quit,
    /// The window must be drawn again.
    Redraw,
}

fn react(event: &Event) -> Reaction {
    match event {
        Event::KeyDown { .. }
        | Event::GamepadButtonDown {
            button: Button::South | Button::East | Button::Start,
            ..
        }
        | Event::MouseButtonDown {
            mouse_btn: MouseButton::Left | MouseButton::Right,
            ..
        } => Reaction::Skip,
        Event::Quit { .. }
        | Event::Window {
            win_event: WindowEvent::CloseRequested,
            ..
        } => Reaction::Quit,
        _ if moves_picture(event) => Reaction::Redraw,
        _ => Reaction::Nothing,
    }
}

/// What the intro needs of the window.
pub struct Stage<'a, 'b> {
    pub sdl: &'a sdl3::Sdl,
    pub screen: &'a mut Screen,
    pub texture: &'a mut Texture<'b>,
    pub pump: &'a mut EventPump,
    pub sound: &'a mut Sound,
    /// The gamepads of the enhanced profile, opened to hear their buttons.
    pub pad: Option<&'a mut super::pad::Pad>,
}

/// Presents `frame` in the window.
pub fn show(
    screen: &mut Screen,
    texture: &mut Texture,
    frame: &Framebuffer,
) -> Result<(), CliError> {
    texture.update(None, &frame.pixels, frame.width as usize * 4)?;
    screen.copy(texture)?;
    match screen.canvas.present() {
        true => Ok(()),
        false => Err(sdl3::get_error().into()),
    }
}

/// The movies the settings ask for, played one turn of the loop at a time. Writes to the log the
/// lines a headless run prints (`startup movie ...`, then `pass N t=T ...` for what happens), and
/// counts `pass` up for each pass of the loop.
pub struct Movies {
    // The player reads the movie of `intros`: it goes first, so that it is dropped first.
    current: Option<Current>,
    intros: Box<[intro::Intro]>,
    /// The next of `intros` to play.
    next: usize,
    window: Framebuffer,
    origin: u64,
    /// The pointer was hidden for a full screen game.
    hide: bool,
}

/// The movie that plays.
struct Current {
    player: Player<'static>,
    /// Its sound, until it is dropped.
    _voice: Option<Voice>,
    index: usize,
    start: u64,
    redraw: bool,
    /// The event that the wait ended with, taken first by the next turn.
    waited: Option<Event>,
}

/// What a turn of the movies leaves to do.
#[derive(Debug, PartialEq)]
pub enum Step {
    /// Another turn, now.
    Again,
    /// Another turn, in this many milliseconds or when an event comes.
    Wait(u64),
    /// The movies are over; whether the run is (the window was closed or the passes ran out).
    Over(bool),
}

fn say(log: &mut Option<impl Write>, line: String) -> Result<(), CliError> {
    if let Some(log) = log {
        writeln!(log, "{line}")?;
    }
    Ok(())
}

impl Movies {
    /// Shows the black window and hides the pointer of a full screen game; none when the settings
    /// ask for no movie.
    pub fn new(stage: &mut Stage, vfs: &Vfs, ini: &Config) -> Result<Option<Movies>, CliError> {
        let (intros, skipped) = intro::list(vfs, ini);
        for why in skipped {
            rustyzoo::logln!("rustyzoo: warning: {why}");
        }
        if intros.is_empty() {
            return Ok(None);
        }
        let size = stage.screen.size;
        let mut window = Framebuffer::new(size.0, size.1);
        window.fill([0, 0, 0, 255]);
        show(stage.screen, stage.texture, &window)?;
        let hide = stage.screen.fullscreen;
        if hide {
            stage.sdl.mouse().show_cursor(false);
        }
        Ok(Some(Movies {
            current: None,
            intros: intros.into_boxed_slice(),
            next: 0,
            window,
            origin: sdl3::timer::ticks(),
            hide,
        }))
    }

    /// Ends the movies: the sound stops and the pointer comes back.
    pub fn end(&mut self, stage: &mut Stage) {
        self.current = None;
        if self.hide {
            stage.sdl.mouse().show_cursor(true);
        }
    }

    /// Starts the next movie: false when there is none.
    fn begin(&mut self, stage: &mut Stage, log: &mut Option<impl Write>) -> Result<bool, CliError> {
        let Some(intro) = self.intros.get(self.next) else {
            return Ok(false);
        };
        let movie = &intro.movie;
        let (w, h) = movie.size();
        say(
            log,
            format!(
                "startup movie {} {} frames {} ms {w}x{h}",
                intro.file,
                movie.frame_count(),
                movie.duration_ms()
            ),
        )?;
        let voice = stage.sound.movie(intro);
        // SAFETY: the movie is in `intros`, which is not changed while the player lives, and the
        // heap of the box does not move with `Movies`; `current` is dropped before `intros`.
        let player =
            unsafe { std::mem::transmute::<Player<'_>, Player<'static>>(Player::new(movie)) };
        self.current = Some(Current {
            player,
            _voice: voice,
            index: self.next,
            start: sdl3::timer::ticks(),
            redraw: false,
            waited: None,
        });
        self.next += 1;
        Ok(true)
    }

    /// One turn: the commands of the script and the events, the picture that is due, then the
    /// wait for the next frame, or for something that happens to the window, which `block` makes
    /// here (else it is the step's to say).
    pub fn step(
        &mut self,
        stage: &mut Stage,
        (log, script): (&mut Option<impl Write>, &mut super::Script),
        (pass, limit): (&mut u64, Option<u64>),
        block: bool,
    ) -> Result<Step, CliError> {
        if self.current.is_none() && !self.begin(stage, log)? {
            return Ok(Step::Over(false));
        }
        if limit.is_some_and(|n| *pass >= n) {
            return Ok(Step::Over(true));
        }
        let Some(cur) = &mut self.current else {
            return Ok(Step::Again);
        };
        let intro = &self.intros[cur.index];
        let (ms, now) = (
            sdl3::timer::ticks() - cur.start,
            sdl3::timer::ticks() - self.origin,
        );
        let lead = format!("pass {pass} t={now}");
        *pass += 1;
        let flags: WindowFlags = stage.screen.canvas.window().window_flags().into();
        stage.sound.focus(focused(flags));
        let this = *pass - 1;
        let mut reaction = Reaction::Nothing;
        // The commands of a script come as the keys and buttons would: any key or button
        // skips, the others are dropped (the game is not there yet).
        while let Some((_, command)) = script.next_if(|&(at, _)| at <= this) {
            say(log, format!("{lead} {command}"))?;
            match command {
                Command::Quit | Command::Close => reaction = Reaction::Quit,
                Command::Skip | Command::Key(..) | Command::Mouse(Mouse::Down)
                    if reaction == Reaction::Nothing =>
                {
                    reaction = Reaction::Skip
                }
                _ => {}
            }
        }
        let scripted = reaction != Reaction::Nothing;
        while let Some(event) = cur.waited.take().or_else(|| stage.pump.poll_event()) {
            if let Some(pad) = &mut stage.pad {
                pad.watch(&event);
            }
            debug_life(&event);
            let _ = crate::opened::note(&event);
            match react(&event) {
                Reaction::Nothing => {}
                Reaction::Redraw => cur.redraw = true,
                first if reaction == Reaction::Nothing => reaction = first,
                _ => {}
            }
        }
        match reaction {
            Reaction::Quit => {
                if !scripted {
                    say(log, format!("{lead} quit"))?;
                }
                return Ok(Step::Over(true));
            }
            Reaction::Skip => {
                if !scripted {
                    say(log, format!("{lead} skip"))?;
                }
                say(log, format!("{lead} movie {} skipped", intro.file))?;
                self.current = None;
                return Ok(Step::Again);
            }
            _ => {}
        }
        if let Some((n, picture)) = cur.player.at(ms) {
            intro::compose(&mut self.window, &picture);
            show(stage.screen, stage.texture, &self.window)?;
            cur.redraw = false;
            say(
                log,
                format!(
                    "{lead} movie {} frame {n} {:016x}",
                    intro.file,
                    frame_hash(&self.window)
                ),
            )?;
        } else if std::mem::take(&mut cur.redraw) {
            show(stage.screen, stage.texture, &self.window)?;
        }
        if cur.player.done(ms) {
            say(log, format!("{lead} movie {} end", intro.file))?;
            self.current = None;
            return Ok(Step::Again);
        }
        // Wait until the next frame, or until something happens to the window.
        let wait = cur.player.wait(ms).min(u64::from(u32::MAX));
        if block {
            cur.waited = stage.pump.wait_event_timeout_ms(wait as u32);
            return Ok(Step::Again);
        }
        Ok(Step::Wait(wait))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A virtual gamepad through SDL's own events: A, B and Start skip the movie that plays, the
    /// other buttons do not.
    // macOS reads its gamepads on the main thread only.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn a_and_b_and_start_of_a_virtual_gamepad_skip() {
        use super::super::pad::tests::{SDL, events_of};
        use super::super::pad::{Pad, Settings};
        use sdl3::gamepad::Axis;
        use sdl3::joystick::{JoystickType, VirtualJoystickDescription};
        let _one = SDL.lock().unwrap_or_else(|e| e.into_inner());
        let sdl = sdl3::init().unwrap();
        let joysticks = sdl.joystick().unwrap();
        let settings = Settings {
            speed: 100,
            invert_y: false,
        };
        let mut pad = Pad::open(&sdl, settings).unwrap();
        // SDL maps a virtual gamepad's buttons in order: the ones before Start are there too.
        let buttons = [
            Button::South,
            Button::East,
            Button::West,
            Button::North,
            Button::Back,
            Button::Guide,
            Button::Start,
        ];
        let desc = VirtualJoystickDescription::new()
            .name("intro pad")
            .joystick_type(JoystickType::Gamepad)
            .with_axes([Axis::LeftX, Axis::LeftY])
            .with_buttons(buttons);
        let plugged = joysticks.attach_virtual_joystick(desc).unwrap();
        let ours = plugged.id();
        let stick = joysticks.open(ours).unwrap();
        // The intro opens the gamepad as it is plugged, and hears its buttons: wait for SDL to
        // announce it.
        let mut added = false;
        for _ in 0..200 {
            for event in events_of(ours) {
                added |= matches!(event, Event::GamepadAdded { .. });
                pad.watch(&event);
            }
            if added {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(added, "the virtual gamepad is announced");
        let skips = |button: Button, on: bool| {
            stick.set_virtual_button(button as u32, on).unwrap();
            let events = events_of(ours);
            events.iter().any(|e| react(e) == Reaction::Skip)
        };
        for button in [Button::South, Button::East, Button::Start] {
            assert!(skips(button, true), "{button:?} down");
            assert!(!skips(button, false), "{button:?} up does not skip again");
        }
        assert!(!skips(Button::North, true), "Y is not a skip");
    }

    #[test]
    fn keys_and_the_left_and_right_buttons_skip_and_a_close_quits() {
        let key = Event::KeyDown {
            timestamp: 0,
            window_id: 1,
            keycode: None,
            scancode: None,
            keymod: sdl3::keyboard::Mod::NOMOD,
            repeat: false,
            which: 0,
            raw: 0,
        };
        assert_eq!(react(&key), Reaction::Skip);
        let button = |mouse_btn| Event::MouseButtonDown {
            timestamp: 0,
            window_id: 1,
            which: 0,
            mouse_btn,
            clicks: 1,
            x: 0.0,
            y: 0.0,
        };
        assert_eq!(react(&button(MouseButton::Left)), Reaction::Skip);
        assert_eq!(react(&button(MouseButton::Right)), Reaction::Skip);
        assert_eq!(react(&button(MouseButton::Middle)), Reaction::Nothing);
        assert_eq!(react(&Event::Quit { timestamp: 0 }), Reaction::Quit);
        let window = |win_event| Event::Window {
            timestamp: 0,
            window_id: 1,
            win_event,
        };
        assert_eq!(react(&window(WindowEvent::CloseRequested)), Reaction::Quit);
        assert_eq!(react(&window(WindowEvent::Exposed)), Reaction::Redraw);
        assert_eq!(react(&window(WindowEvent::Hidden)), Reaction::Nothing);
        // A new safe area, which the binding does not name.
        let safe = sdl3::sys::events::SDL_EVENT_WINDOW_SAFE_AREA_CHANGED;
        let safe = Event::Unknown {
            timestamp: 0,
            type_: safe.into(),
        };
        assert_eq!(react(&safe), Reaction::Redraw);
    }
}
