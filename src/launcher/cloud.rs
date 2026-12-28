//! The iCloud line of the launcher, on iOS and in the Mac App Store build: on, or off and why, or
//! what the last sync could not do (see [`crate::icloud`]).

use rustyzoo::Framebuffer;
use rustyzoo::text::{Justify, to_cp1252};

use super::{Fonts, Hit, INK, Shown, State, W, checkbox, place, text, write};
use crate::icloud::{self, Fault, Icloud, Why};
use std::path::Path;

/// The words of `state`, with the box `on` or not and what the last sync could not do; none in a
/// build without iCloud.
fn words(state: &Icloud, on: bool, fault: Option<Fault>) -> Option<&'static text::Tr> {
    match state {
        Icloud::Ready(_) if !on => Some(&text::ICLOUD_SYNC_OFF),
        Icloud::Ready(_) => Some(match fault {
            None => &text::ICLOUD_ON,
            Some(Fault::Full) => &text::ICLOUD_FULL,
            Some(Fault::DeviceFull) => &text::ICLOUD_DEVICE_FULL,
            Some(Fault::Offline) => &text::ICLOUD_OFFLINE,
            Some(Fault::Failed) => &text::ICLOUD_FAILED,
        }),
        Icloud::Off(Why::Platform) => None,
        Icloud::Off(Why::Checking) => Some(&text::ICLOUD_CHECKING),
        // The Mac launcher has its own "Settings" button beside this line.
        Icloud::Off(Why::NoAccount) if cfg!(target_os = "macos") => {
            Some(&text::ICLOUD_NO_ACCOUNT_MAC)
        }
        Icloud::Off(Why::NoAccount) => Some(&text::ICLOUD_NO_ACCOUNT),
        Icloud::Off(Why::NoContainer) => Some(&text::ICLOUD_NO_CONTAINER),
    }
}

/// Draws the line of the state now on the row of the folder's title, at its right end, and the box
/// when `shown` has it.
pub(super) fn paint(fb: &mut Framebuffer, fonts: &mut Fonts, state: &State, shown: &Shown) {
    let (french, extra) = (state.french, state.extra());
    if shown.shows(Hit::Icloud, extra) {
        let label = to_cp1252(text::ICLOUD_SYNC.get(french));
        let at = place(Hit::Icloud, shown.len(), extra);
        checkbox(fb, fonts, at, (&label, state.icloud, INK));
    }
    let Some(words) = words(&icloud::status(), state.icloud, icloud::fault()) else {
        return;
    };
    let at = (&mut fonts.body, 24, W - 24, 74);
    write(fb, at, &to_cp1252(words.get(french)), INK, Justify::Right);
}

/// Flips the box and keeps the choice at once: the sync stops or starts now.
pub(super) fn toggle(state: &mut State, user: Option<&Path>) {
    state.icloud = !state.icloud;
    if let Some(Err(e)) = user.map(|dir| icloud::set_enabled(dir, state.icloud)) {
        rustyzoo::sayln!("rustyzoo: warning: the iCloud choice is not kept: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The least space between the folder title and the line at its right.
    const MIN_GAP: i32 = 16;

    fn gap_after_title(fonts: &Fonts, french: bool, line: &str) -> i32 {
        let title = fonts.bold.width(&to_cp1252(text::GAME_FOLDER.get(french)));
        let width = fonts.body.width(&to_cp1252(line));
        (W - 24 - width) - (24 + title)
    }

    #[test]
    fn each_state_has_its_line_right_of_the_title_and_none_where_not_built() {
        let ready = Icloud::Ready("/c".into());
        for on in [false, true] {
            assert!(words(&Icloud::Off(Why::Platform), on, Some(Fault::Full)).is_none());
        }
        let fonts = Fonts::new();
        let faults = [
            None,
            Some(Fault::Full),
            Some(Fault::DeviceFull),
            Some(Fault::Offline),
            Some(Fault::Failed),
        ];
        let mut lines = Vec::new();
        for state in [
            ready.clone(),
            Icloud::Off(Why::Checking),
            Icloud::Off(Why::NoAccount),
            Icloud::Off(Why::NoContainer),
        ] {
            for (on, fault) in faults.iter().flat_map(|&f| [(true, f), (false, f)]) {
                for french in [false, true] {
                    let line = words(&state, on, fault).unwrap().get(french);
                    assert!(line.starts_with("iCloud"), "{state:?}");
                    assert!(gap_after_title(&fonts, french, line) >= MIN_GAP, "{line}");
                    lines.push(line);
                }
            }
        }
        // Off, the box says so whatever the last sync did; on, a failure shows until a good sync.
        for fault in faults {
            assert_eq!(
                words(&ready, false, fault).unwrap().get(false),
                "iCloud: sync off"
            );
        }
        let said = |fault| words(&ready, true, fault).unwrap().get(false);
        assert_eq!(said(None), "iCloud: on");
        assert_eq!(said(Some(Fault::Full)), "iCloud: storage full");
        assert_eq!(said(Some(Fault::DeviceFull)), "iCloud: device storage full");
        assert_eq!(said(Some(Fault::Offline)), "iCloud: offline, will retry");
        assert_eq!(said(Some(Fault::Failed)), "iCloud: sync failed, will retry");
        let off = Icloud::Off(Why::NoAccount);
        let off_words = |on, fault| words(&off, on, fault).unwrap().get(false);
        assert_eq!(off_words(true, Some(Fault::Full)), off_words(false, None));
        // Both systems' sign-in words fit, whatever the host, with the same gap as the others.
        for tr in [&text::ICLOUD_NO_ACCOUNT, &text::ICLOUD_NO_ACCOUNT_MAC] {
            for french in [false, true] {
                let line = tr.get(french);
                assert!(gap_after_title(&fonts, french, line) >= MIN_GAP, "{line}");
            }
        }
        lines.sort();
        lines.dedup();
        assert_eq!(lines.len(), 18);
    }

    #[test]
    fn the_box_shows_beside_a_game_found_while_icloud_is_on_and_switches_the_sync() {
        use crate::launcher::{PLACES, hit, tests_state};
        let mut fonts = Fonts::new();
        let mut state = tests_state(true, [false; 2]);
        let page = |n: usize, icloud: bool, found: bool| {
            let shown = Shown::new((0..n).collect(), true, !found, true);
            shown.with_icloud(icloud)
        };
        for n in 0..=2 {
            let [l, t, r, b] = place(Hit::Icloud, n, 0);
            let (x, y) = ((l + r) / 2, (t + b) / 2);
            assert_eq!(hit(x, y, &page(n, true, true), 0), Some(Hit::Icloud));
            // Not while iCloud is off, nor beside the longer line of a folder without the game.
            assert_eq!(hit(x, y, &page(n, false, true), 0), None);
            assert_eq!(hit(x, y, &page(n, true, false), 0), None);
            for (other, _) in PLACES.iter().filter(|p| p.0 != Hit::Icloud) {
                let [ol, ot, or, ob] = place(*other, n, 0);
                assert!(r < ol || or < l || b < ot || ob < t, "{other:?}");
            }
        }
        // Its words fit inside the panel, right of the longest line of a game found.
        let [l, ..] = place(Hit::Icloud, 0, 0);
        for french in [false, true] {
            let label = fonts.body.width(&to_cp1252(text::ICLOUD_SYNC.get(french)));
            assert!(l + 20 + label <= W - 24, "{french}");
            let lcids = [
                0,
                0x04,
                0x06,
                0x07,
                0x09,
                0x0a,
                0x0c,
                0x10,
                0x11,
                0x12,
                0x13,
                0x14,
                0x15,
                0x16,
                0x1d,
                0xffff_ffff,
            ];
            for lcid in lcids {
                let name = text::language_name(lcid, french);
                let found = text::FOUND.fill(french, &[&name]);
                assert!(
                    42 + fonts.body.width(&to_cp1252(&found)) + 16 <= l,
                    "{found}"
                );
            }
        }
        // Drawn ticked or not, only where the page has it.
        let draw = |fonts: &mut Fonts, state: &State, shown: &Shown| {
            let mut fb = Framebuffer::new(W as u32, 340);
            paint(&mut fb, fonts, state, shown);
            fb.pixels
        };
        let blank = Framebuffer::new(W as u32, 340).pixels;
        assert_eq!(draw(&mut fonts, &state, &page(0, false, true)), blank);
        let on = draw(&mut fonts, &state, &page(0, true, true));
        state.icloud = false;
        let off = draw(&mut fonts, &state, &page(0, true, true));
        assert!(on != blank && off != blank && on != off);
        // A click keeps the choice in the user settings at once; no folder: a warning only.
        let user = std::env::temp_dir().join(format!("rustyzoo-cloud-{}", std::process::id()));
        std::fs::create_dir_all(&user).unwrap();
        toggle(&mut state, Some(&user));
        assert!(state.icloud && icloud::enabled(Some(&user)));
        toggle(&mut state, Some(&user));
        assert!(!state.icloud && !icloud::enabled(Some(&user)));
        toggle(&mut state, None);
        assert!(state.icloud);
        std::fs::remove_dir_all(&user).unwrap();
    }
}
