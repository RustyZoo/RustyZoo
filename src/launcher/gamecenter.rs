//! The "Game Center" box of the Apple store builds, left of the privacy link: off by default,
//! kept at once (`[RustyZoo] gameCenter`); ticked, its label says how the sign-in went (see
//! [`crate::gamecenter`]).

use rustyzoo::Framebuffer;
use rustyzoo::text::to_cp1252;

use super::{Face, Fonts, Hit, INK, Shown, State, checkbox, place, text};
use crate::gamecenter::{self, Status};
use std::path::Path;

/// The label of the box, ticked (`on`) or not, cut to `room` pixels of `font`: a long alias ends
/// in "...".
fn label(font: &Face, on: bool, status: &Status, french: bool, room: i32) -> Vec<u8> {
    let tr = |t: &text::Tr| to_cp1252(t.get(french));
    let alias = match status {
        _ if !on => return tr(&text::GAME_CENTER),
        Status::Off => return tr(&text::GAME_CENTER),
        Status::Checking => return tr(&text::GAME_CENTER_CHECKING),
        Status::NotSignedIn => return tr(&text::GAME_CENTER_NOT_SIGNED),
        Status::Failed => return tr(&text::GAME_CENTER_FAILED),
        Status::SignedIn(alias) if alias.is_empty() => return tr(&text::GAME_CENTER_SIGNED),
        Status::SignedIn(alias) => alias.chars().collect::<Vec<_>>(),
    };
    let line = |n: usize| {
        let cut = if n < alias.len() { "..." } else { "" };
        let name: String = alias[..n].iter().collect();
        to_cp1252(&text::GAME_CENTER_AS.fill(french, &[&(name + cut)]))
    };
    (0..=alias.len())
        .rev()
        .map(line)
        .find(|l| font.width(l) <= room)
        .unwrap_or_else(|| tr(&text::GAME_CENTER_SIGNED))
}

/// Draws the box when `shown` has it.
pub(super) fn paint(fb: &mut Framebuffer, fonts: &mut Fonts, state: &State, shown: &Shown) {
    let extra = state.extra();
    if !shown.shows(Hit::GameCenter, extra) {
        return;
    }
    let at @ [l, _, r, _] = place(Hit::GameCenter, shown.len(), extra);
    let status = gamecenter::status();
    let words = label(
        &fonts.body,
        state.game_center,
        &status,
        state.french,
        r - l - 20,
    );
    checkbox(fb, fonts, at, (&words, state.game_center, INK));
}

/// Flips the box and keeps the choice at once; ticked, the sign-in starts.
pub(super) fn toggle(state: &mut State, user: Option<&Path>) {
    state.game_center = !state.game_center;
    if let Err(e) = gamecenter::set_enabled(user, state.game_center) {
        rustyzoo::sayln!("rustyzoo: warning: the Game Center choice is not kept: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::{W, hit, tests_state};

    #[test]
    fn the_game_center_box_says_how_the_sign_in_went_and_fits() {
        let fonts = Fonts::new();
        let [l, _, r, _] = place(Hit::GameCenter, 0, 0);
        let room = r - l - 20;
        let said = |on, status: &Status| {
            let words = label(&fonts.body, on, status, false, room);
            String::from_utf8(words).unwrap()
        };
        let signed = |alias: &str| Status::SignedIn(alias.into());
        // Off, the box is only its name, whatever the last answer.
        for status in [Status::Off, Status::Failed, signed("Bob")] {
            assert_eq!(said(false, &status), "Game Center");
        }
        assert_eq!(said(true, &Status::Checking), "Game Center: signing in");
        assert_eq!(said(true, &signed("Bob")), "Game Center: signed in as Bob");
        assert_eq!(said(true, &signed("")), "Game Center: signed in");
        assert_eq!(
            said(true, &Status::NotSignedIn),
            "Game Center: not signed in"
        );
        assert_eq!(said(true, &Status::Failed), "Game Center: unavailable");
        // A long alias is cut; every line fits beside the privacy link, in both languages.
        let long = signed(&"W".repeat(64));
        assert!(said(true, &long).ends_with("WW..."));
        for french in [false, true] {
            let privacy = fonts.note.width(&to_cp1252(text::PRIVACY.get(french)));
            assert!(r + 8 <= W - 25 - privacy, "{french}");
        }
        for french in [false, true] {
            for status in [
                Status::Checking,
                long.clone(),
                Status::NotSignedIn,
                Status::Failed,
            ] {
                let words = label(&fonts.body, true, &status, french, room);
                assert!(fonts.body.width(&words) <= room, "{status:?} {french}");
            }
        }
        assert_eq!(
            label(&fonts.body, true, &long, false, 0),
            b"Game Center: signed in"
        );
    }

    #[test]
    fn the_game_center_box_shows_only_in_a_store_build_and_is_kept() {
        let mut fonts = Fonts::new();
        let mut state = tests_state(true, [true, true]);
        let page = |on: bool| Shown::new(vec![0, 1], true, false, true).with_game_center(on);
        for n in [0, 2] {
            let [l, t, r, b] = place(Hit::GameCenter, n, 0);
            let (x, y) = ((l + r) / 2, (t + b) / 2);
            let shown = Shown::new((0..n).collect(), true, false, true);
            assert_eq!(
                hit(x, y, &shown.with_game_center(true), 0),
                Some(Hit::GameCenter)
            );
            let shown = Shown::new((0..n).collect(), true, false, true);
            assert_eq!(hit(x, y, &shown, 0), None);
        }
        assert!(!state.asked().shows(Hit::GameCenter, 0) || gamecenter::BUILT);
        // Drawn only where the page has it, ticked or not.
        let draw = |fonts: &mut Fonts, state: &State, shown: &Shown| {
            let mut fb = Framebuffer::new(W as u32, 400);
            paint(&mut fb, fonts, state, shown);
            fb.pixels
        };
        let blank = Framebuffer::new(W as u32, 400).pixels;
        assert_eq!(draw(&mut fonts, &state, &page(false)), blank);
        let off = draw(&mut fonts, &state, &page(true));
        state.game_center = true;
        let on = draw(&mut fonts, &state, &page(true));
        assert!(off != blank && on != blank && on != off);
        // A click keeps the choice at once; no folder: kept nowhere, no failure.
        let user = std::env::temp_dir().join(format!("rustyzoo-gcbox-{}", std::process::id()));
        std::fs::create_dir_all(&user).unwrap();
        state.game_center = false;
        toggle(&mut state, Some(&user));
        assert!(state.game_center && gamecenter::enabled(Some(&user)));
        toggle(&mut state, Some(&user));
        assert!(!state.game_center && !gamecenter::enabled(Some(&user)));
        toggle(&mut state, None);
        assert!(state.game_center);
        std::fs::remove_dir_all(&user).unwrap();
    }
}
