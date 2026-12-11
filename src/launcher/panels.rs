//! The panels of the launcher below the game folder: the version choice, the questions, and the
//! page that offers an update.

use rustyzoo::text::{Justify, to_cp1252};
use rustyzoo::{Framebuffer, update};

use super::draw::radio;
use super::{
    CREAM, ENHANCED_NOTE, Fonts, GREY, Hit, INK, LEAF, LINK, NOTE, PROFILE_ROW, Profile, QUESTIONS,
    RED, ROW, SAND, State, UPDATES, W, button, checkbox, fit, line, place, update_places, write,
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

/// The page that offers a newer version, over the panel already drawn.
pub(super) fn paint_update(
    fb: &mut Framebuffer,
    fonts: &mut Fonts,
    state: &State,
    offer: &update::Offer,
) {
    let (n, extra) = (state.asked().len(), state.extra());
    let lines = [
        (
            &mut fonts.bold,
            format!("RustyZoo {} is available", offer.version),
            INK,
            74,
        ),
        (
            &mut fonts.body,
            format!("You have {}.", env!("CARGO_PKG_VERSION")),
            INK,
            93,
        ),
        (
            &mut fonts.note,
            "Nothing is downloaded until you choose Install.".into(),
            NOTE,
            110,
        ),
    ];
    for (font, text, colour, y) in lines {
        write(
            fb,
            (font, 24, W, y),
            &to_cp1252(&text),
            colour,
            Justify::Left,
        );
    }
    let (text, colour) = match (&state.note, state.busy) {
        (_, true) => ("Downloading and installing, please wait...", LEAF[2]),
        (Some(note), _) => (note.as_str(), RED),
        _ => ("", INK),
    };
    let shown = fit(&fonts.note, text, W - 48);
    write(
        fb,
        (&mut fonts.note, 24, W, 126),
        &shown,
        colour,
        Justify::Left,
    );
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
