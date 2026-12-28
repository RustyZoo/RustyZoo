//! The window gets the keyboard back after a picker of the system closes, chosen or cancelled.
//!
//! On macOS the picker is a sheet of the window, and the window is not the key window again when
//! it closes: the keyboard reaches nothing until a click, and that click only makes the window key
//! (the window does not take a click that gives it the focus). So the window is raised, which makes
//! it key, when a picker closes and the window has no keyboard focus; and again for a second
//! while the focus has not come back.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sdl3::video::Window;

/// Set by the answer of a picker, whatever it was.
static CLOSED: AtomicBool = AtomicBool::new(false);

/// How long the window is raised again while it has no focus.
const RETRY: Duration = Duration::from_secs(1);

/// A picker closed (called from its answer, which may come from the system's own thread).
pub(super) fn closed() {
    CLOSED.store(true, Ordering::Relaxed);
}

#[derive(Default)]
pub(super) struct Refocus {
    /// Until when the window is raised again if it has no focus.
    until: Option<Instant>,
}

impl Refocus {
    /// Whether the window is to be raised now, `focus` telling whether it has the keyboard.
    fn wanted(&mut self, now: Instant, focus: bool) -> bool {
        if CLOSED.swap(false, Ordering::Relaxed) {
            self.until = Some(now + RETRY);
        }
        match self.until {
            Some(_) if focus => {
                self.until = None;
                false
            }
            Some(until) if now < until => true,
            _ => {
                self.until = None;
                false
            }
        }
    }

    /// Raises the window when a picker has closed and it has lost the keyboard. Only macOS needs it.
    pub(super) fn tick(&mut self, window: &mut Window, now: Instant) {
        let focus = window.has_input_focus();
        if self.wanted(now, focus) && cfg!(target_os = "macos") {
            window.raise();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closed_picker_raises_a_window_without_focus_until_it_has_it_or_a_second_has_passed() {
        let (mut r, t) = (Refocus::default(), Instant::now());
        let ms = |n| t + Duration::from_millis(n);
        // Nothing closed: never, with or without focus.
        assert!(!r.wanted(t, false) && !r.wanted(t, true));
        // Closed, no focus: raised on every frame until the second is over.
        closed();
        assert!(r.wanted(ms(0), false) && r.wanted(ms(500), false) && r.wanted(ms(999), false));
        assert!(!r.wanted(ms(1000), false) && !r.wanted(ms(1001), false));
        // Closed while the window already has the focus: nothing to do, and nothing later.
        closed();
        assert!(!r.wanted(ms(2000), true) && !r.wanted(ms(2001), false));
        // Focus back after a first raise: stops.
        closed();
        assert!(
            r.wanted(ms(3000), false) && !r.wanted(ms(3100), true) && !r.wanted(ms(3200), false)
        );
        // A second closing starts a new second.
        closed();
        assert!(r.wanted(ms(5000), false));
        closed();
        assert!(r.wanted(ms(5900), false) && r.wanted(ms(6800), false));
    }
}
