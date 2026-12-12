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
