//! The panels of the launcher below the game folder: the version choice, the questions, and the
//! page that offers an update.

use rustyzoo::text::{Justify, to_cp1252};
use rustyzoo::{Framebuffer, update};

use super::draw::radio;
use super::{
    CREAM, Fonts, GREY, Hit, INK, LEAF, LINK, Look, NOTE, PROFILE_ROW, Profile, QUESTIONS, RED,
    ROW, SAND, State, W, button, checkbox, fit, line, notes, place, text, update_places, write,
};

/// The "Game version" choice under the game folder: Original or Enhanced, and what Enhanced does.
pub(super) fn paint_edition(fb: &mut Framebuffer, fonts: &mut Fonts, state: &State) {
    let (n, extra, fr) = (state.asked().len(), state.extra(), state.french);
    let y = 138 + extra;
    line(fb, (24, y), (W - 25, y), SAND[2]);
    line(fb, (24, y + 1), (W - 25, y + 1), SAND[1]);
    write(
        fb,
        (&mut fonts.bold, 24, W, y + 16),
        &to_cp1252(text::GAME_VERSION.get(fr)),
        INK,
        Justify::Left,
    );
    for (edition, label) in [
        (Profile::Faithful, text::ORIGINAL.get(fr)),
        (Profile::Enhanced, text::ENHANCED.get(fr)),
    ] {
        let [x, top, ..] = place(Hit::Edition(edition), n, extra);
        radio(fb, x, top, state.profile == edition);
        let at = (&mut fonts.body, x + 18, W, top + 6);
        write(fb, at, &to_cp1252(label), INK, Justify::Left);
    }
    let at = (&mut fonts.note, 24, W, y + 33);
    write(
        fb,
        at,
        &to_cp1252(text::ENHANCED_NOTE.get(fr)),
        NOTE,
        Justify::Left,
    );
}

/// The questions asked, each with its two radio buttons, and the privacy link.
pub(super) fn paint_questions(fb: &mut Framebuffer, fonts: &mut Fonts, state: &State) {
    let asked = state.asked();
    let (n, extra, fr) = (asked.len(), state.extra(), state.french);
    for (slot, &q) in asked.iter().enumerate() {
        let (question, note) = QUESTIONS[q];
        let (question, note) = (question.get(fr), note.get(fr));
        let y = 154 + extra + PROFILE_ROW + ROW * slot as i32;
        write(
            fb,
            (&mut fonts.bold, 24, W, y),
            &to_cp1252(question),
            INK,
            Justify::Left,
        );
        write(
            fb,
            (&mut fonts.note, 24, W, y + 17),
            &to_cp1252(note),
            NOTE,
            Justify::Left,
        );
        for yes in [true, false] {
            let [x, top, ..] = place(Hit::Answer(slot, yes), n, extra);
            radio(fb, x, top, state.answers[q] == Some(yes));
            let label = to_cp1252(if yes { text::YES } else { text::NO }.get(fr));
            write(
                fb,
                (&mut fonts.body, x + 18, W, top + 6),
                &label,
                INK,
                Justify::Left,
            );
        }
    }
    if asked.shows(Hit::Privacy, extra) {
        let privacy = to_cp1252(text::PRIVACY.get(fr));
        let privacy = privacy.as_slice();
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
    let (n, extra, fr) = (state.asked().len(), state.extra(), state.french);
    let version = env!("CARGO_PKG_VERSION");
    let title = text::UPDATE_TITLE.fill(fr, &[&offer.version, version]);
    let look = |hit| state.pointer.look(hit);
    write(
        fb,
        (&mut fonts.bold, 24, W, 74),
        &to_cp1252(&title),
        INK,
        Justify::Left,
    );
    let (text, colour) = match (&state.note, state.busy) {
        (_, true) => (text::INSTALLING.get(fr).into(), LEAF[2]),
        (Some(note), _) => (state.shown(note), RED),
        _ if offer.page.is_some() => (text::PAGE_HINT.get(fr).into(), NOTE),
        _ => (text::UPDATE_HINT.get(fr).into(), NOTE),
    };
    let shown = fit(&fonts.note, &text, W - 48);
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
        let label = to_cp1252(text::UPDATES.get(fr));
        checkbox(fb, fonts, update_places(n, extra)[3].1, (&label, on, INK));
    }
    let (plain, main) = if state.busy {
        ((GREY, [210, 210, 195]), (GREY, [210, 210, 195]))
    } else {
        ((SAND, INK), (LEAF, CREAM))
    };
    // An install that cannot replace itself opens the page of the new version instead.
    let get = match (&offer.page, cfg!(feature = "store")) {
        (None, _) => text::INSTALL,
        (Some(_), false) => text::DOWNLOAD,
        (Some(_), true) => text::APP_STORE,
    };
    let buttons = [
        (Hit::Skip, text::SKIP, plain),
        (Hit::Later, text::LATER, plain),
        (Hit::Install, get, main),
    ];
    for (hit, label, (colours, ink)) in buttons {
        let at = update_places(n, extra)
            .into_iter()
            .find(|p| p.0 == hit)
            .map_or([0; 4], |p| p.1);
        let font = if hit == Hit::Install {
            &mut fonts.play
        } else {
            &mut fonts.bold
        };
        let looked = if state.busy { Look::Rest } else { look(hit) };
        button(
            fb,
            font,
            at,
            &to_cp1252(label.get(fr)),
            colours,
            ink,
            looked,
        );
    }
}

/// The Changelog page, over the panel already drawn: every version, and a way back.
pub(super) fn paint_log(
    fb: &mut Framebuffer,
    fonts: &mut Fonts,
    state: &State,
    page: &notes::Page,
) {
    let (n, extra, fr) = (state.asked().len(), state.extra(), state.french);
    write(
        fb,
        (&mut fonts.bold, 24, W, 74),
        &to_cp1252(text::CHANGELOG.get(fr)),
        INK,
        Justify::Left,
    );
    write(
        fb,
        (&mut fonts.note, 0, W - 25, 74),
        &to_cp1252(text::SCROLL.get(fr)),
        NOTE,
        Justify::Right,
    );
    notes::paint(fb, fonts, page, notes::log_area(n, extra));
    let back = place(Hit::Quit, n, extra);
    let (label, look) = (to_cp1252(text::BACK.get(fr)), state.pointer.look(Hit::Back));
    button(fb, &mut fonts.bold, back, &label, SAND, INK, look);
}
