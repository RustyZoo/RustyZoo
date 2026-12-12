//! The panels of the launcher below the game folder: the version choice, the questions, and the
//! page that offers an update.

use rustyzoo::text::{Justify, to_cp1252};
use rustyzoo::{Framebuffer, update};

use super::draw::radio;
use super::{
    CREAM, ENHANCED_NOTE, Fonts, GREY, Hit, INK, LEAF, LINK, NOTE, PROFILE_ROW, Profile, QUESTIONS,
    RED, ROW, SAND, State, UPDATES, W, button, checkbox, fit, line, notes, place, update_places,
    write,
};

/// The "Game version" choice under the game folder: Original or Enhanced, and what Enhanced does.
pub(super) fn paint_edition(fb: &mut Framebuffer, fonts: &mut Fonts, state: &State) {
    let (n, extra) = (state.asked().len(), state.extra());
    let y = 138 + extra;
    line(fb, (24, y), (W - 25, y), SAND[2]);
    line(fb, (24, y + 1), (W - 25, y + 1), SAND[1]);
    write(
        fb,
        (&mut fonts.bold, 24, W, y + 16),
        b"Game version",
        INK,
        Justify::Left,
    );
    for (edition, label) in [
        (Profile::Faithful, "Original"),
        (Profile::Enhanced, "Enhanced"),
    ] {
        let [x, top, ..] = place(Hit::Edition(edition), n, extra);
        radio(fb, x, top, state.profile == edition);
        let at = (&mut fonts.body, x + 18, W, top + 6);
        write(fb, at, label.as_bytes(), INK, Justify::Left);
    }
    let at = (&mut fonts.note, 24, W, y + 33);
    write(fb, at, ENHANCED_NOTE.as_bytes(), NOTE, Justify::Left);
}

/// The questions asked, each with its two radio buttons, and the privacy link.
pub(super) fn paint_questions(fb: &mut Framebuffer, fonts: &mut Fonts, state: &State) {
    let asked = state.asked();
    let (n, extra) = (asked.len(), state.extra());
    for (slot, &q) in asked.iter().enumerate() {
        let (question, note) = QUESTIONS[q];
        let y = 154 + extra + PROFILE_ROW + ROW * slot as i32;
        write(
            fb,
            (&mut fonts.bold, 24, W, y),
            question.as_bytes(),
            INK,
            Justify::Left,
        );
        write(
            fb,
            (&mut fonts.note, 24, W, y + 17),
            note.as_bytes(),
            NOTE,
            Justify::Left,
        );
        for yes in [true, false] {
            let [x, top, ..] = place(Hit::Answer(slot, yes), n, extra);
            radio(fb, x, top, state.answers[q] == Some(yes));
            let label: &[u8] = if yes { b"Yes" } else { b"No" };
            write(
                fb,
                (&mut fonts.body, x + 18, W, top + 6),
                label,
                INK,
                Justify::Left,
            );
        }
    }
    if n > 0 {
        let privacy = b"Privacy policy";
        let top = place(Hit::Privacy, n, extra)[1];
        write(
            fb,
            (&mut fonts.note, 0, W - 25, top + 8),
            privacy,
            LINK,
            Justify::Right,
        );
        let left = W - 25 - fonts.note.width(privacy);
        line(fb, (left, top + 15), (W - 25, top + 15), LINK);
    }
}

/// The page that offers a newer version, over the panel already drawn: what each version
/// newer than this one changed, then the choices.
pub(super) fn paint_update(
    fb: &mut Framebuffer,
    fonts: &mut Fonts,
    state: &State,
    offer: &update::Offer,
) {
    let (n, extra) = (state.asked().len(), state.extra());
    let title = format!(
        "RustyZoo {} is available (you have {})",
        offer.version,
        env!("CARGO_PKG_VERSION")
    );
    write(
        fb,
        (&mut fonts.bold, 24, W, 74),
        &to_cp1252(&title),
        INK,
        Justify::Left,
    );
    let (text, colour) = match (&state.note, state.busy) {
        (_, true) => ("Downloading and installing, please wait...", LEAF[2]),
        (Some(note), _) => (note.as_str(), RED),
        _ => ("Nothing is downloaded until you choose Install.", NOTE),
    };
    let shown = fit(&fonts.note, text, W - 48);
    write(
        fb,
        (&mut fonts.note, 24, W, 90),
        &shown,
        colour,
        Justify::Left,
    );
    let empty = notes::Page::new(&[], false, 0, |_| 0);
    let page = state.notes.as_ref().unwrap_or(&empty);
    notes::paint(fb, fonts, page, notes::update_area(n, extra));
    if let Some(on) = state.updates {
        checkbox(fb, fonts, update_places(n, extra)[3].1, (UPDATES, on, INK));
    }
    let (plain, main) = if state.busy {
        ((GREY, [210, 210, 195]), (GREY, [210, 210, 195]))
    } else {
        ((SAND, INK), (LEAF, CREAM))
    };
    let buttons: [(Hit, &[u8], _); 3] = [
        (Hit::Skip, b"Skip this version", plain),
        (Hit::Later, b"Later", plain),
        (Hit::Install, b"Install", main),
    ];
    for (hit, text, (colours, ink)) in buttons {
        let at = update_places(n, extra)
            .into_iter()
            .find(|p| p.0 == hit)
            .map_or([0; 4], |p| p.1);
        let font = if hit == Hit::Install {
            &mut fonts.play
        } else {
            &mut fonts.bold
        };
        button(fb, font, at, text, colours, ink);
    }
}

/// The Changelog page, over the panel already drawn: every version, and a way back.
pub(super) fn paint_log(
    fb: &mut Framebuffer,
    fonts: &mut Fonts,
    state: &State,
    page: &notes::Page,
) {
    let (n, extra) = (state.asked().len(), state.extra());
    write(
        fb,
        (&mut fonts.bold, 24, W, 74),
        b"Changelog",
        INK,
        Justify::Left,
    );
    write(
        fb,
        (&mut fonts.note, 0, W - 25, 74),
        b"Scroll with the mouse wheel",
        NOTE,
        Justify::Right,
    );
    notes::paint(fb, fonts, page, notes::log_area(n, extra));
    let back = place(Hit::Quit, n, extra);
    button(fb, &mut fonts.bold, back, b"Back", SAND, INK);
}
