//! What the mouse does to the launcher's buttons: a button under the pointer is lit, one held
//! down is drawn pressed, and a click keeps it pressed for at least [`HOLD`] before its action
//! runs, so even a quick click is seen. [`Pointer`] is the whole state; the caller gives it the
//! time, so tests need no clock.

use std::time::{Duration, Instant};

use super::Hit;
use super::draw::Look;

/// How long a button stays pressed at least, from the press to its action.
pub(super) const HOLD: Duration = Duration::from_millis(100);

/// Whether `hit` is a button (drawn with a look, acting on release) and not a box or a link.
pub(super) fn is_button(hit: Hit) -> bool {
    matches!(
        hit,
        Hit::Browse
            | Hit::Quit
            | Hit::Play
            | Hit::Changelog
            | Hit::Report
            | Hit::Back
            | Hit::Install
            | Hit::Later
            | Hit::Skip
            | Hit::Trial(_)
            | Hit::Accept
            | Hit::Decline
    )
}

#[derive(Default)]
pub(super) struct Pointer {
    /// What the pointer is over.
    over: Option<Hit>,
    /// The button held down and since when.
    down: Option<(Hit, Instant)>,
    /// A released button whose action runs at that time.
    due: Option<(Hit, Instant)>,
}

impl Pointer {
    /// The pointer moved over `over`.
    pub(super) fn moved(&mut self, over: Option<Hit>) {
        self.over = over;
    }

    /// The pointer left the window.
    pub(super) fn left(&mut self) {
        self.over = None;
    }

    /// The mouse button went down on the button `hit`. Nothing starts while an action waits.
    pub(super) fn press(&mut self, hit: Hit, now: Instant) {
        if self.due.is_none() {
            self.over = Some(hit);
            self.down = Some((hit, now));
        }
    }

    /// The mouse button went up over `over`: on the button pressed, its action is due once it
    /// has been pressed for [`HOLD`]; elsewhere the press is dropped.
    pub(super) fn release(&mut self, over: Option<Hit>, now: Instant) {
        self.over = over;
        if let Some((hit, since)) = self.down.take()
            && over == Some(hit)
        {
            self.due = Some((hit, now.max(since + HOLD)));
        }
    }

    /// The button whose action is due at `now`, once.
    pub(super) fn take_due(&mut self, now: Instant) -> Option<Hit> {
        match self.due {
            Some((hit, at)) if now >= at => {
                self.due = None;
                Some(hit)
            }
            _ => None,
        }
    }

    /// How long until the action waiting is due, if one waits.
    pub(super) fn wait(&self, now: Instant) -> Option<Duration> {
        self.due.map(|(_, at)| at.saturating_duration_since(now))
    }

    /// How `hit` is drawn: pressed while held with the pointer on it, or while its action waits;
    /// lit while the pointer is on it.
    pub(super) fn look(&self, hit: Hit) -> Look {
        let held = self.down.is_some_and(|d| d.0 == hit);
        let waits = self.due.is_some_and(|d| d.0 == hit);
        match (self.over == Some(hit), held) {
            _ if waits => Look::Pressed,
            (true, true) => Look::Pressed,
            (true, false) if self.down.is_none() => Look::Hover,
            _ => Look::Rest,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Hit = Hit::Play;
    const B: Hit = Hit::Quit;

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    #[test]
    fn a_quick_click_stays_pressed_for_the_hold_before_its_action() {
        let t0 = Instant::now();
        let mut p = Pointer::default();
        p.moved(Some(A));
        assert_eq!(p.look(A), Look::Hover);
        p.press(A, t0);
        assert_eq!(p.look(A), Look::Pressed);
        // Released after 30 ms: nothing runs yet, the button is still drawn pressed.
        p.release(Some(A), ms(t0, 30));
        assert_eq!(p.look(A), Look::Pressed);
        assert_eq!(p.take_due(ms(t0, 30)), None);
        assert_eq!(p.wait(ms(t0, 30)), Some(Duration::from_millis(70)));
        assert_eq!(p.take_due(ms(t0, 99)), None);
        assert_eq!(p.take_due(ms(t0, 100)), Some(A));
        // Once only, and the button is lit again, not pressed.
        assert_eq!(p.take_due(ms(t0, 500)), None);
        assert_eq!(p.wait(ms(t0, 500)), None);
        assert_eq!(p.look(A), Look::Hover);
    }

    #[test]
    fn a_slow_click_acts_at_the_release() {
        let t0 = Instant::now();
        let mut p = Pointer::default();
        p.press(A, t0);
        assert_eq!(p.take_due(ms(t0, 900)), None);
        assert_eq!(p.look(A), Look::Pressed);
        p.release(Some(A), ms(t0, 900));
        assert_eq!(p.take_due(ms(t0, 900)), Some(A));
    }

    #[test]
    fn a_press_released_elsewhere_is_dropped() {
        let t0 = Instant::now();
        let mut p = Pointer::default();
        for off in [None, Some(B)] {
            p.press(A, t0);
            // Dragged off the button: drawn at rest (and the other is not lit while held).
            p.moved(off);
            assert_eq!(p.look(A), Look::Rest);
            assert_eq!(p.look(B), Look::Rest);
            p.release(off, ms(t0, 10));
            assert_eq!(p.take_due(ms(t0, 1000)), None);
            assert_eq!(p.wait(ms(t0, 1000)), None);
        }
        // A release without a press does nothing.
        p.release(Some(A), ms(t0, 2000));
        assert_eq!(p.take_due(ms(t0, 3000)), None);
    }

    #[test]
    fn the_button_under_the_pointer_is_lit_until_it_leaves() {
        let mut p = Pointer::default();
        assert_eq!(p.look(A), Look::Rest);
        p.moved(Some(A));
        assert_eq!((p.look(A), p.look(B)), (Look::Hover, Look::Rest));
        p.moved(Some(B));
        assert_eq!((p.look(A), p.look(B)), (Look::Rest, Look::Hover));
        p.left();
        assert_eq!((p.look(A), p.look(B)), (Look::Rest, Look::Rest));
    }

    #[test]
    fn nothing_new_starts_while_an_action_waits() {
        let t0 = Instant::now();
        let mut p = Pointer::default();
        p.press(A, t0);
        p.release(Some(A), ms(t0, 10));
        p.press(B, ms(t0, 20));
        p.release(Some(B), ms(t0, 30));
        assert_eq!(p.take_due(ms(t0, 100)), Some(A));
        assert_eq!(p.take_due(ms(t0, 1000)), None);
        // The press on B never started: it is only lit, as the pointer is on it.
        assert_eq!(p.look(B), Look::Hover);
    }

    #[test]
    fn only_buttons_press_not_boxes_or_links() {
        for hit in [
            Hit::Play,
            Hit::Quit,
            Hit::Browse,
            Hit::Changelog,
            Hit::Back,
            Hit::Install,
        ] {
            assert!(is_button(hit), "{hit:?}");
        }
        for hit in [
            Hit::Trial(0),
            Hit::Trial(1),
            Hit::Accept,
            Hit::Decline,
            Hit::Later,
            Hit::Skip,
        ] {
            assert!(is_button(hit), "{hit:?}");
        }
        for hit in [Hit::Privacy, Hit::Show, Hit::Updates, Hit::Answer(0, true)] {
            assert!(!is_button(hit), "{hit:?}");
        }
        assert!(!is_button(Hit::Edition(crate::launcher::Profile::Enhanced)));
    }
}
