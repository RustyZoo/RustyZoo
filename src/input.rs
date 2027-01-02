//! The keyboard and the mouse of the map view (input 4): what an SDL event asks of the game, as
//! a [`Command`]. Keys are read by position (scancode), so the named keys do not depend on the
//! layout, as the virtual keys of the original. The rest, the edge scroll band and its timing,
//! is the core's: the pointer only tells where it is.

use rustyzoo::app::{Command, Key};
use sdl3::event::Event;
use sdl3::keyboard::{Mod, Scancode};

/// The command of one event, if it asks for one. Every key-down acts, a repeat included (7).
pub fn command(event: &Event) -> Option<Command> {
    match *event {
        Event::KeyDown {
            scancode: Some(key),
            keymod,
            ..
        } => key_command(key, keymod),
        _ => None,
    }
}

/// The direction that the scroll keys among `held` ask for with `keymod`, -1, 0 or 1 on each axis:
/// opposite keys cancel out.
pub fn scroll_held(held: impl Iterator<Item = Scancode>, keymod: Mod) -> (i32, i32) {
    let (x, y) = held.fold((0, 0), |at, key| match key_command(key, keymod) {
        Some(Command::Scroll(x, y)) => (at.0 + x, at.1 + y),
        _ => at,
    });
    (x.signum(), y.signum())
}

/// The command for the interface of one key-down: the keys its widgets read. Alt makes system
/// keys (4.1). The map view's own keys are [`command`]'s.
pub fn interface_command(event: &Event) -> Option<Command> {
    let Event::KeyDown {
        scancode: Some(key),
        keymod,
        ..
    } = *event
    else {
        return None;
    };
    if keymod.intersects(Mod::LALTMOD | Mod::RALTMOD) {
        return None;
    }
    let ctrl = keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD);
    let key = match key {
        Scancode::Return | Scancode::KpEnter => Key::Enter,
        Scancode::Escape => Key::Escape,
        Scancode::Tab => Key::Tab,
        Scancode::Backspace => Key::Backspace,
        Scancode::Delete => Key::Delete,
        Scancode::Left => Key::Left,
        Scancode::Right => Key::Right,
        Scancode::Up => Key::Up,
        Scancode::Down => Key::Down,
        Scancode::Home => Key::Home,
        Scancode::End => Key::End,
        Scancode::PageUp => Key::PageUp,
        Scancode::PageDown => Key::PageDown,
        Scancode::Y => Key::Y,
        Scancode::N => Key::N,
        // Only Ctrl+S and Ctrl+L act (input 10); typed letters come as characters.
        Scancode::S => Key::S,
        Scancode::L => Key::L,
        Scancode::F1 => Key::F1,
        Scancode::F8 => Key::F8,
        // The buttons of the main bar (input 10); typed, these letters come as characters.
        Scancode::B if ctrl => Key::B,
        Scancode::F if ctrl => Key::F,
        Scancode::V if ctrl => Key::V,
        Scancode::P if ctrl => Key::P,
        _ => return None,
    };
    let shift = keymod.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD);
    Some(Command::Key(key, ctrl, shift))
}

/// Whether a Shift key went down (`true`) or up and no other is held (`false`) with this event;
/// `None` for any other event. The snapshot button reads the state (map drawing 15.2).
pub fn shift(event: &Event) -> Option<bool> {
    let both = Mod::LSHIFTMOD | Mod::RSHIFTMOD;
    match *event {
        Event::KeyDown {
            scancode: Some(Scancode::LShift | Scancode::RShift),
            ..
        } => Some(true),
        Event::KeyUp {
            scancode: Some(key @ (Scancode::LShift | Scancode::RShift)),
            keymod,
            ..
        } => {
            let this = if key == Scancode::LShift {
                Mod::LSHIFTMOD
            } else {
                Mod::RSHIFTMOD
            };
            Some(!(keymod & both).difference(this).is_empty())
        }
        _ => None,
    }
}

/// Whether the event is the release of Enter with Alt held: the switch between window and full
/// screen (3.4). The key-down of Alt+Enter is a system key and does nothing else (4.1).
pub fn alt_enter(event: &Event) -> bool {
    matches!(
        *event,
        Event::KeyUp { scancode: Some(Scancode::Return | Scancode::KpEnter), keymod, .. }
            if keymod.intersects(Mod::LALTMOD | Mod::RALTMOD)
    )
}

/// Whether the event is a key-down of Ctrl+C, without Alt (a system key): the alternate cursors
/// on or off, wherever the player is (input 3.2).
pub fn ctrl_c(event: &Event) -> bool {
    matches!(
        *event,
        Event::KeyDown { scancode: Some(Scancode::C), keymod, .. }
            if keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD)
                && !keymod.intersects(Mod::LALTMOD | Mod::RALTMOD)
    )
}

/// Whether the event is a key-down of Ctrl+T, which starts a vote of the viewers, and of Ctrl+U,
/// which suspends them or lets them back (not in the original, where both are free). A repeat of a
/// held key is none, nor is a key with Alt (a system key).
pub fn viewer_keys(event: &Event) -> (bool, bool) {
    match *event {
        Event::KeyDown {
            scancode: Some(key),
            keymod,
            repeat: false,
            ..
        } if keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD)
            && !keymod.intersects(Mod::LALTMOD | Mod::RALTMOD) =>
        {
            (key == Scancode::T, key == Scancode::U)
        }
        _ => (false, false),
    }
}

fn key_command(key: Scancode, keymod: Mod) -> Option<Command> {
    let ctrl = keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD);
    let alt = keymod.intersects(Mod::LALTMOD | Mod::RALTMOD);
    // With Alt the keys are system keys (4.1).
    if alt {
        return None;
    }
    // The keypad types digits with Num Lock on and is the arrows and Home to Page Down off.
    let key = match (key, keymod.contains(Mod::NUMMOD)) {
        (_, true) => key,
        (Scancode::Kp4, _) => Scancode::Left,
        (Scancode::Kp6, _) => Scancode::Right,
        (Scancode::Kp8, _) => Scancode::Up,
        (Scancode::Kp2, _) => Scancode::Down,
        (Scancode::Kp7, _) => Scancode::Home,
        (Scancode::Kp1, _) => Scancode::End,
        (Scancode::Kp9, _) => Scancode::PageUp,
        (Scancode::Kp3, _) => Scancode::PageDown,
        _ => key,
    };
    Some(match (key, ctrl) {
        (Scancode::Left, true) => Command::Rotate(false),
        (Scancode::Right, true) => Command::Rotate(true),
        (Scancode::Up, true) => Command::Zoom(true),
        (Scancode::Down, true) => Command::Zoom(false),
        (Scancode::G, true) => Command::Grid,
        (Scancode::D, true) => Command::DevMode,
        (Scancode::Left, false) => Command::Scroll(-1, 0),
        (Scancode::Right, false) => Command::Scroll(1, 0),
        (Scancode::Up, false) => Command::Scroll(0, -1),
        (Scancode::Down, false) => Command::Scroll(0, 1),
        (Scancode::Home, _) => Command::Scroll(-1, -1),
        (Scancode::End, _) => Command::Scroll(-1, 1),
        (Scancode::PageUp, _) => Command::Scroll(1, -1),
        (Scancode::PageDown, _) => Command::Scroll(1, 1),
        // Ctrl+Space still types a space; Ctrl+Pause is another key.
        (Scancode::Pause, false) => Command::Pause,
        (Scancode::Space, _) => Command::Space,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Scancode, keymod: Mod) -> Option<Command> {
        command(&Event::KeyDown {
            timestamp: 0,
            window_id: 1,
            keycode: None,
            scancode: Some(key),
            keymod,
            repeat: false,
            which: 0,
            raw: 0,
        })
    }

    #[test]
    fn the_held_scroll_keys_add_up_and_ctrl_or_alt_makes_them_other_keys() {
        use Scancode::{A, Down, Left, PageUp, Right, Up};
        let held = |keys: &[Scancode], keymod| scroll_held(keys.iter().copied(), keymod);
        assert_eq!(held(&[], Mod::NOMOD), (0, 0));
        assert_eq!(held(&[A, Left], Mod::NOMOD), (-1, 0));
        assert_eq!(held(&[Right, Down], Mod::NOMOD), (1, 1));
        assert_eq!(held(&[Left, Right, Up], Mod::NOMOD), (0, -1));
        assert_eq!(held(&[PageUp, Right], Mod::NOMOD), (1, -1));
        assert_eq!(held(&[Left], Mod::LCTRLMOD), (0, 0), "rotates");
        assert_eq!(held(&[Left], Mod::LALTMOD), (0, 0), "a system key");
    }

    #[test]
    fn ctrl_c_switches_the_cursors_whatever_else_is_held() {
        let down = |key, keymod| {
            ctrl_c(&Event::KeyDown {
                timestamp: 0,
                window_id: 1,
                keycode: None,
                scancode: Some(key),
                keymod,
                repeat: false,
                which: 0,
                raw: 0,
            })
        };
        assert!(down(Scancode::C, Mod::LCTRLMOD));
        assert!(down(
            Scancode::C,
            Mod::RCTRLMOD | Mod::LSHIFTMOD | Mod::CAPSMOD
        ));
        assert!(!down(Scancode::C, Mod::NOMOD));
        assert!(!down(Scancode::C, Mod::LCTRLMOD | Mod::LALTMOD));
        assert!(!down(Scancode::V, Mod::LCTRLMOD));
        assert_eq!(press(Scancode::C, Mod::LCTRLMOD), None, "no other command");
    }

    #[test]
    fn ctrl_t_and_ctrl_u_are_the_viewers_keys_and_nothing_else() {
        let down = |key, keymod, repeat| {
            let event = Event::KeyDown {
                timestamp: 0,
                window_id: 1,
                keycode: None,
                scancode: Some(key),
                keymod,
                repeat,
                which: 0,
                raw: 0,
            };
            assert_eq!((command(&event), interface_command(&event)), (None, None));
            viewer_keys(&event)
        };
        let ctrl = Mod::LCTRLMOD;
        assert_eq!(down(Scancode::T, ctrl, false), (true, false));
        assert_eq!(
            down(Scancode::U, Mod::RCTRLMOD | Mod::NUMMOD, false),
            (false, true)
        );
        for (key, keymod, repeat) in [
            (Scancode::T, Mod::NOMOD, false),
            (Scancode::U, Mod::LSHIFTMOD, false),
            (Scancode::T, ctrl, true),
            (Scancode::U, ctrl, true),
            (Scancode::T, ctrl | Mod::RALTMOD, false),
            (Scancode::K, ctrl, false),
        ] {
            assert_eq!(down(key, keymod, repeat), (false, false), "{key:?}");
        }
    }

    #[test]
    fn alt_enter_is_the_release_of_enter_with_alt_held() {
        let up = |key, keymod| {
            alt_enter(&Event::KeyUp {
                timestamp: 0,
                window_id: 1,
                keycode: None,
                scancode: Some(key),
                keymod,
                repeat: false,
                which: 0,
                raw: 0,
            })
        };
        assert!(up(Scancode::Return, Mod::LALTMOD));
        assert!(up(Scancode::KpEnter, Mod::RALTMOD | Mod::NUMMOD));
        assert!(!up(Scancode::Return, Mod::NOMOD));
        assert!(!up(Scancode::Return, Mod::LCTRLMOD));
        assert!(!up(Scancode::Space, Mod::LALTMOD));
        assert_eq!(
            press(Scancode::Return, Mod::LALTMOD),
            None,
            "key-down does nothing"
        );
    }

    #[test]
    fn the_eight_scroll_keys_step_one_way_and_ignore_shift() {
        let none = Mod::NOMOD;
        for (key, dir) in [
            (Scancode::Left, (-1, 0)),
            (Scancode::Right, (1, 0)),
            (Scancode::Up, (0, -1)),
            (Scancode::Down, (0, 1)),
            (Scancode::Home, (-1, -1)),
            (Scancode::End, (-1, 1)),
            (Scancode::PageUp, (1, -1)),
            (Scancode::PageDown, (1, 1)),
        ] {
            let scroll = Some(Command::Scroll(dir.0, dir.1));
            assert_eq!(press(key, none), scroll, "{key:?}");
            assert_eq!(press(key, Mod::LSHIFTMOD), scroll, "{key:?} with Shift");
        }
        // Home to Page Down ignore Ctrl.
        assert_eq!(
            press(Scancode::End, Mod::RCTRLMOD),
            Some(Command::Scroll(-1, 1))
        );
    }

    #[test]
    fn ctrl_arrows_rotate_and_zoom() {
        let ctrl = Mod::LCTRLMOD;
        assert_eq!(press(Scancode::Left, ctrl), Some(Command::Rotate(false)));
        assert_eq!(press(Scancode::Right, ctrl), Some(Command::Rotate(true)));
        assert_eq!(press(Scancode::Up, ctrl), Some(Command::Zoom(true)));
        assert_eq!(press(Scancode::Down, ctrl), Some(Command::Zoom(false)));
    }

    #[test]
    fn ctrl_d_switches_the_developer_mode() {
        assert_eq!(press(Scancode::D, Mod::LCTRLMOD), Some(Command::DevMode));
        assert_eq!(press(Scancode::D, Mod::NOMOD), None);
    }

    #[test]
    fn ctrl_g_toggles_the_grid() {
        assert_eq!(press(Scancode::G, Mod::LCTRLMOD), Some(Command::Grid));
        assert_eq!(press(Scancode::G, Mod::RCTRLMOD), Some(Command::Grid));
        assert_eq!(press(Scancode::G, Mod::NOMOD), None);
        assert_eq!(press(Scancode::G, Mod::LCTRLMOD | Mod::LALTMOD), None);
    }

    #[test]
    fn pause_and_space_toggle_the_pause_and_alt_makes_system_keys() {
        assert_eq!(press(Scancode::Pause, Mod::NOMOD), Some(Command::Pause));
        assert_eq!(press(Scancode::Space, Mod::NOMOD), Some(Command::Space));
        assert_eq!(press(Scancode::Space, Mod::LCTRLMOD), Some(Command::Space));
        assert_eq!(press(Scancode::Pause, Mod::LALTMOD), None);
        assert_eq!(press(Scancode::Pause, Mod::LCTRLMOD), None);
        assert_eq!(press(Scancode::Left, Mod::LALTMOD), None);
        assert_eq!(press(Scancode::Space, Mod::RALTMOD), None);
        assert_eq!(press(Scancode::A, Mod::NOMOD), None);
        assert_eq!(press(Scancode::Escape, Mod::NOMOD), None, "O4");
    }

    #[test]
    fn the_keypad_scrolls_only_with_num_lock_off() {
        assert_eq!(
            press(Scancode::Kp4, Mod::NOMOD),
            Some(Command::Scroll(-1, 0))
        );
        assert_eq!(
            press(Scancode::Kp3, Mod::NOMOD),
            Some(Command::Scroll(1, 1))
        );
        assert_eq!(
            press(Scancode::Kp8, Mod::LCTRLMOD),
            Some(Command::Zoom(true))
        );
        assert_eq!(press(Scancode::Kp4, Mod::NUMMOD), None);
    }

    #[test]
    fn the_interface_reads_its_keys_with_ctrl_and_shift_and_not_with_alt() {
        let press = |key, keymod| {
            interface_command(&Event::KeyDown {
                timestamp: 0,
                window_id: 1,
                keycode: None,
                scancode: Some(key),
                keymod,
                repeat: false,
                which: 0,
                raw: 0,
            })
        };
        assert_eq!(
            press(Scancode::Return, Mod::NOMOD),
            Some(Command::Key(Key::Enter, false, false))
        );
        assert_eq!(
            press(Scancode::Left, Mod::LSHIFTMOD | Mod::RCTRLMOD),
            Some(Command::Key(Key::Left, true, true))
        );
        assert_eq!(
            press(Scancode::Y, Mod::NOMOD),
            Some(Command::Key(Key::Y, false, false))
        );
        assert_eq!(
            press(Scancode::S, Mod::RCTRLMOD),
            Some(Command::Key(Key::S, true, false))
        );
        assert_eq!(
            press(Scancode::L, Mod::LCTRLMOD),
            Some(Command::Key(Key::L, true, false))
        );
        assert_eq!(press(Scancode::Return, Mod::LALTMOD), None);
        // F1 opens the help window; with Ctrl it is the game's own, and with Alt a system key.
        assert_eq!(
            press(Scancode::F1, Mod::NOMOD),
            Some(Command::Key(Key::F1, false, false))
        );
        assert_eq!(
            press(Scancode::F1, Mod::LCTRLMOD),
            Some(Command::Key(Key::F1, true, false))
        );
        assert_eq!(press(Scancode::F1, Mod::LALTMOD), None);
        // F8 opens the bug report form (an addition of RustyZoo, the original leaves it free).
        assert_eq!(
            press(Scancode::F8, Mod::NOMOD),
            Some(Command::Key(Key::F8, false, false))
        );
        assert_eq!(press(Scancode::F8, Mod::LALTMOD), None);
        assert_eq!(press(Scancode::F2, Mod::NOMOD), None);
        // The buttons of the main bar need Ctrl; typed, the letters are characters.
        for (key, name) in [
            (Scancode::B, Key::B),
            (Scancode::F, Key::F),
            (Scancode::V, Key::V),
            (Scancode::P, Key::P),
        ] {
            assert_eq!(press(key, Mod::NOMOD), None);
            assert_eq!(
                press(key, Mod::LCTRLMOD),
                Some(Command::Key(name, true, false))
            );
        }
        assert_eq!(
            press(Scancode::P, Mod::RCTRLMOD | Mod::RSHIFTMOD),
            Some(Command::Key(Key::P, true, true))
        );
        assert_eq!(press(Scancode::P, Mod::LCTRLMOD | Mod::LALTMOD), None);
    }

    #[test]
    fn a_shift_key_tells_whether_a_shift_is_still_held() {
        let event = |down, scancode, keymod| {
            let (timestamp, window_id, keycode, repeat, which, raw) = (0, 1, None, false, 0, 0);
            match down {
                true => Event::KeyDown {
                    timestamp,
                    window_id,
                    keycode,
                    scancode: Some(scancode),
                    keymod,
                    repeat,
                    which,
                    raw,
                },
                false => Event::KeyUp {
                    timestamp,
                    window_id,
                    keycode,
                    scancode: Some(scancode),
                    keymod,
                    repeat,
                    which,
                    raw,
                },
            }
        };
        assert_eq!(
            shift(&event(true, Scancode::LShift, Mod::LSHIFTMOD)),
            Some(true)
        );
        assert_eq!(
            shift(&event(true, Scancode::RShift, Mod::NOMOD)),
            Some(true)
        );
        assert_eq!(
            shift(&event(false, Scancode::LShift, Mod::NOMOD)),
            Some(false)
        );
        assert_eq!(
            shift(&event(false, Scancode::LShift, Mod::LSHIFTMOD)),
            Some(false)
        );
        let both = Mod::LSHIFTMOD | Mod::RSHIFTMOD;
        assert_eq!(
            shift(&event(false, Scancode::LShift, both)),
            Some(true),
            "the right one is held"
        );
        assert_eq!(shift(&event(true, Scancode::A, Mod::LSHIFTMOD)), None);
        assert_eq!(shift(&event(false, Scancode::Return, Mod::NOMOD)), None);
    }
}
