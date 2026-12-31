//! What is wrong with a mod, in whole: the small mark on its row, and the page that the mark opens,
//! with what to do about it. Back returns to the list.

use rustyzoo::Framebuffer;
use rustyzoo::text::{Font, Justify};

use super::check::Problem;
use super::{Page, fit_end};
use crate::launcher::draw::{self, Look};
use crate::launcher::focus::Dir;
use crate::launcher::{Fonts, INK, SAND, State, W, button, notes, write};

/// The page of one mod.
pub(super) struct Why {
    /// The mod as the player reads it.
    name: String,
    problems: Vec<Problem>,
    /// The text, once wrapped to the page, and how many of its lines show.
    text: Option<notes::Page>,
    rows: usize,
}

impl Why {
    pub(super) fn new(name: &str, problems: Vec<Problem>) -> Why {
        Why {
            name: name.to_string(),
            problems,
            text: None,
            rows: 0,
        }
    }

    /// Wraps the text for the page, once.
    pub(super) fn wrap(&mut self, french: bool, body: &Font, (n, extra): (usize, i32)) {
        if self.text.is_some() {
            return;
        }
        let area = area(n, extra);
        let said = |p: &Problem| {
            let [what, fix] = p.words().map(|tr| tr.fill(french, &[p.winner()]));
            format!("{what}\n{fix}")
        };
        let paragraphs: Vec<String> = self.problems.iter().map(said).collect();
        // The font of a larger picture is a little wider than the one measured here.
        let room = area[2] - area[0] - 14;
        let room = room - room / super::SLACK;
        let width = |t: &[u8]| body.width(t);
        self.text = Some(notes::Page::of_paragraphs(&paragraphs, room, width));
        self.rows = notes::rows(body, area);
    }

    /// Scrolls the text down by `by` lines.
    pub(super) fn scroll(&mut self, by: i32) {
        let rows = self.rows;
        self.text.iter_mut().for_each(|text| text.scroll(by, rows));
    }

    /// The D-pad and the arrows scroll too: the page has one button only.
    pub(super) fn roll(&mut self, dir: Dir) {
        match dir {
            Dir::Up => self.scroll(-1),
            Dir::Down => self.scroll(1),
            _ => {}
        }
    }

    /// The text as it is wrapped.
    #[cfg(test)]
    pub(super) fn lines(&self) -> Vec<Vec<u8>> {
        self.text.as_ref().map_or_else(Vec::new, notes::Page::texts)
    }
}

/// The rectangle of the text: that of the list and of what is above it.
pub(super) fn area(n: usize, extra: i32) -> [i32; 4] {
    let [l, _, r, b] = super::area(n, extra);
    [l, 86, r, b]
}

/// The page over the panel already drawn, but for its Back button.
pub(super) fn paint(fb: &mut Framebuffer, fonts: &mut Fonts, state: &State, why: &Why) {
    let (n, extra) = (state.asked().len(), state.extra());
    let name = fit_end(&fonts.bold, &why.name, W - 48);
    let at = (&mut fonts.bold, 24, W, 74);
    write(fb, at, &name, INK, Justify::Left);
    if let Some(text) = &why.text {
        notes::paint(fb, fonts, text, area(n, extra));
    }
}

/// The mark of a mod in the square `at`: a button that opens its page.
pub(super) fn mark(fb: &mut Framebuffer, fonts: &mut Fonts, at: [i32; 4], bad: bool, look: Look) {
    button(fb, &mut fonts.bold, at, b"", SAND, INK, look);
    let shift = i32::from(look == Look::Pressed);
    draw::mark(fb, at[0] + 3 + shift, at[1] + 3 + shift, bad);
}

impl Page {
    /// Gives the page of a mod its text, once it is open.
    pub(in crate::launcher) fn wrap(&mut self, french: bool, body: &Font, at: (usize, i32)) {
        self.why
            .iter_mut()
            .for_each(|why| why.wrap(french, body, at));
    }
}
