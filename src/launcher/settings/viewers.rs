//! What the player types on the Settings page: the Twitch channel, and the page of the words that
//! the names of viewers may not hold. While a field is typed in, the keys go to it and to nothing
//! else; a click elsewhere, Return, Escape, a button of a gamepad or the on-screen keyboard put
//! away leaves it. The channel is checked and kept when its field is left; a word is kept with
//! Add or Return, and each change reads the file again first.

use std::path::Path;

use rustyzoo::Framebuffer;
use rustyzoo::text::{Justify, to_cp1252};
use sdl3::event::{Event, WindowEvent};
use sdl3::gamepad::{Axis, Button};
use sdl3::keyboard::{Keycode, Mod};
use sdl3::mouse::MouseButton;

use super::streaming::{CHANNEL, channel_name, names};
use super::{OFF, Page, TOP};
use crate::launcher::focus::{Dir, PUSHED, Spots};
use crate::launcher::text::{self, Tr};
use crate::launcher::{
    FIELD, Fonts, Hit, INK, Look, NOTE, RED, SAND, State, W, bevel, button, fit, notes, place,
    write,
};

/// The most characters a field takes: the address of a channel's page fits.
const LIMIT: usize = 200;
/// The height of a row of the list, and of its button.
const ROW: i32 = 20;
const BUTTON: i32 = 15;

/// The page of the blocked words.
pub(super) struct Words {
    /// What the field holds.
    typed: String,
    /// The words of the file; none when it cannot be read.
    list: Option<Vec<String>>,
    /// The first word shown, or a number past the last page of the list.
    top: usize,
}

impl Words {
    fn open(user: Option<&Path>) -> Words {
        let mut words = Words {
            typed: String::new(),
            list: None,
            top: 0,
        };
        words.read(user);
        words
    }

    fn read(&mut self, user: Option<&Path>) {
        self.list = user.and_then(|dir| {
            let list = names::entries(dir);
            let list = list.inspect_err(|e| {
                rustyzoo::sayln!("rustyzoo: warning: the blocked words cannot be read: {e}");
            });
            list.ok()
        });
    }

    fn len(&self) -> usize {
        self.list.as_ref().map_or(0, Vec::len)
    }

    /// The numbers of the words shown.
    fn shown(&self, n: usize, extra: i32) -> std::ops::Range<usize> {
        let [_, t, _, b] = area(n, extra);
        let rows = ((b - t - 4 + ROW - BUTTON) / ROW).max(1) as usize;
        let top = self.top.min(self.len().saturating_sub(rows));
        top..(top + rows).min(self.len())
    }

    /// Where everything on the page is; only the way back when the file cannot be read.
    pub(super) fn places(&self, n: usize, extra: i32) -> Vec<(Hit, [i32; 4])> {
        let mut all = Vec::new();
        if self.list.is_some() {
            all.push((Hit::Field, [24, TOP + 1, W - 114, TOP + 19]));
            all.push((Hit::Add, [W - 106, TOP + 1, W - 24, TOP + 19]));
        }
        let top = area(n, extra)[1] + 4;
        for (row, i) in self.shown(n, extra).enumerate() {
            let t = top + ROW * row as i32;
            all.push((Hit::Remove(i), [W - 106, t, W - 38, t + BUTTON]));
        }
        all.push((Hit::Back, place(Hit::Quit, n, extra)));
        all
    }
}

/// The rectangle of the list: under the field, above the end of the panel.
fn area(n: usize, extra: i32) -> [i32; 4] {
    [24, TOP + 26, W - 24, place(Hit::Quit, n, extra)[1] - 19]
}

impl Page {
    /// What the field of the page holds.
    fn field(&mut self) -> &mut String {
        match &mut self.words {
            Some(words) => &mut words.typed,
            None => &mut self.channel,
        }
    }

    /// Typed or pasted `text` goes to the end of the field.
    fn type_text(&mut self, text: &str) {
        self.said = None;
        let field = self.field();
        let room = LIMIT.saturating_sub(field.chars().count());
        field.extend(text.chars().filter(|c| !c.is_control()).take(room));
    }

    /// The channel in its field, clean; empty for none, and `None` when it is not one.
    fn clean_channel(&self) -> Option<String> {
        match self.channel.trim() {
            "" => Some(String::new()),
            typed => channel_name(typed),
        }
    }

    /// Whether the field was left with something that is not a channel.
    pub(super) fn bad_channel(&self) -> bool {
        !self.typing && self.clean_channel().is_none()
    }

    /// The player leaves the field. A channel becomes its clean name and is kept if it changed;
    /// one that is wrong stays in the field and the file keeps the last good one.
    fn leave(&mut self, user: Option<&Path>) {
        let typing = std::mem::take(&mut self.typing);
        if !typing || self.words.is_some() || self.channel == self.kept {
            return;
        }
        let Some(name) = self.clean_channel() else {
            return;
        };
        if name != self.kept {
            self.keep(user, CHANNEL, &name);
            if self.said.is_none() {
                self.kept.clone_from(&name);
            }
        }
        self.channel = name;
    }

    /// What a click on `hit` does to the fields and the list; each change is kept at once.
    pub(super) fn act_words(&mut self, hit: Hit, user: Option<&Path>) {
        match (hit, &mut self.words) {
            (Hit::Field, _) => self.typing = true,
            (Hit::Words, words) => (*words, self.said) = (Some(Words::open(user)), None),
            (Hit::Add, _) => self.add(user),
            (Hit::Remove(i), Some(words)) => {
                let word = words.list.as_ref().and_then(|list| list.get(i));
                let (Some(word), Some(dir)) = (word, user) else {
                    return;
                };
                let done = names::remove(dir, word);
                self.changed(user, done);
            }
            _ => {}
        }
    }

    /// Whether a word that can be added is typed.
    fn has_word(&self) -> bool {
        let words = self.words.as_ref();
        words.is_some_and(|words| names::entry(&words.typed).is_some())
    }

    /// Adds the word typed, unless it would block nothing.
    fn add(&mut self, user: Option<&Path>) {
        let (Some(words), Some(dir)) = (&mut self.words, user) else {
            return;
        };
        let Some(word) = names::entry(&words.typed) else {
            return;
        };
        let done = names::add(dir, &word);
        let twice = matches!(done, Ok(false));
        if let Ok(true) = done {
            words.typed.clear();
            // The new word is the last one.
            words.top = usize::MAX;
        }
        self.changed(user, done.map(|_| ()));
        if twice {
            self.said = Some((&text::BLOCKED_TWICE, true));
        }
    }

    /// Reads the list again after a change, and says when it was not kept.
    fn changed(&mut self, user: Option<&Path>, done: std::io::Result<()>) {
        self.said = done.err().map(|e| {
            rustyzoo::sayln!("rustyzoo: warning: the blocked words are not kept: {e}");
            (&text::NOT_KEPT, true)
        });
        self.words.iter_mut().for_each(|words| words.read(user));
    }

    /// Goes back from the page of the blocked words; false when it is not shown.
    pub(in crate::launcher) fn close_words(&mut self) -> bool {
        let open = self.words.take().is_some();
        if open {
            (self.typing, self.said) = (false, None);
        }
        open
    }

    /// Scrolls the list down by `by` words.
    pub(in crate::launcher) fn scroll(&mut self, by: i32, n: usize, extra: i32) {
        if let Some(words) = &mut self.words {
            let top = words.shown(n, extra).start as i32;
            words.top = top.saturating_add(by).max(0) as usize;
        }
    }

    /// The focus on the word `from` steps in direction `dir` to one that is not among the places
    /// `spots`: the list scrolls by one word. Gives where the focus goes.
    pub(in crate::launcher) fn roll(&mut self, from: Hit, dir: Dir, spots: &Spots) -> Option<Hit> {
        let (words, Hit::Remove(at)) = (self.words.as_mut()?, from) else {
            return None;
        };
        let shown = |i| spots.iter().any(|s| s.0 == Hit::Remove(i));
        let first = (0..=at).rev().take_while(|&i| shown(i)).last()?;
        let (to, top) = match dir {
            Dir::Down => (at + 1, first + 1),
            Dir::Up => (at.checked_sub(1)?, first.saturating_sub(1)),
            _ => return None,
        };
        if shown(to) || to >= words.len() {
            return None;
        }
        words.top = top;
        Some(Hit::Remove(to))
    }

    /// The line of the page of the blocked words and its colour.
    fn words_line(&self, words: &Words) -> (&'static Tr, super::Rgb) {
        match self.said {
            _ if words.list.is_none() => (&text::BLOCKED_UNREADABLE, RED),
            Some((said, _)) => (said, RED),
            None => (&text::BLOCKED_NOTE, NOTE),
        }
    }
}

/// Where the field typed in is, with the line under it, which an on-screen keyboard must not hide;
/// none while nothing is typed.
pub(in crate::launcher) fn typed_at(state: &State) -> Option<[i32; 4]> {
    let page = state.settings.as_ref().filter(|page| page.typing)?;
    let places = page.places(state.asked().len(), state.extra());
    let [l, t, r, b] = places.iter().find(|p| p.0 == Hit::Field)?.1;
    Some([l, t, r, b + 18])
}

/// Gives `event` to the field that is typed in, if there is one, with `target` telling what lies
/// at a place of the window and `paste` the text of the clipboard. Gives whether the event ends
/// there: then it is no click, no press of a button and no step of the focus.
pub(in crate::launcher) fn typed(
    state: &mut State,
    event: Option<&Event>,
    user: Option<&Path>,
    target: impl Fn(&State, f32, f32) -> Option<Hit>,
    paste: impl Fn() -> Option<String>,
) -> bool {
    let Some(event) = event.filter(|_| state.settings.as_ref().is_some_and(|p| p.typing)) else {
        return false;
    };
    let on = match *event {
        Event::MouseButtonDown { x, y, .. } => target(state, x, y),
        _ => None,
    };
    let Some(page) = &mut state.settings else {
        return false;
    };
    match event {
        Event::TextInput { text, .. } => page.type_text(text),
        Event::KeyDown {
            keycode,
            keymod,
            repeat,
            ..
        } => match keycode {
            Some(Keycode::Backspace) => {
                page.said = None;
                page.field().pop();
            }
            Some(Keycode::V)
                if keymod
                    .intersects(Mod::LCTRLMOD | Mod::RCTRLMOD | Mod::LGUIMOD | Mod::RGUIMOD) =>
            {
                page.type_text(&paste().unwrap_or_default());
            }
            // The next word can be typed at once; without one the field is left.
            Some(Keycode::Return | Keycode::KpEnter) if !repeat && page.has_word() => {
                page.add(user);
            }
            Some(Keycode::Return | Keycode::KpEnter | Keycode::Escape) if !repeat => {
                page.leave(user);
            }
            _ => {}
        },
        // A click on Add adds the word typed; any other leaves the field first, and only that
        // when what it holds is wrong, which the page then says.
        Event::MouseButtonDown {
            mouse_btn: MouseButton::Left,
            ..
        } if !matches!(on, Some(Hit::Field | Hit::Add)) => {
            page.leave(user);
            return page.words.is_none() && page.bad_channel();
        }
        Event::GamepadButtonDown { button, .. } => {
            page.leave(user);
            return matches!(button, Button::South | Button::East);
        }
        Event::GamepadAxisMotion {
            axis: Axis::LeftX | Axis::LeftY,
            value,
            ..
        } if value.unsigned_abs() >= PUSHED as u16 => {
            page.leave(user);
            return false;
        }
        Event::Quit { .. }
        | Event::Window {
            win_event: WindowEvent::CloseRequested,
            ..
        } => {
            page.leave(user);
            return false;
        }
        e if crate::window::keyboard_hidden(e) => page.leave(user),
        _ => return false,
    }
    true
}

/// A text field in the rectangle `at` with `text`, cut at the start when it is long, and a caret
/// while it is typed in.
pub(super) fn field(
    fb: &mut Framebuffer,
    fonts: &mut Fonts,
    at: [i32; 4],
    (text, typing): (&str, bool),
) {
    bevel(fb, at, [FIELD, SAND[2], SAND[1]], 1);
    let caret = if typing { "|" } else { "" };
    let shown = fit(&fonts.body, &format!("{text}{caret}"), at[2] - at[0] - 10);
    let mid = (at[1] + at[3]) / 2;
    let line = (&mut fonts.body, at[0] + 6, at[2], mid);
    write(fb, line, &shown, INK, Justify::Left);
}

/// The page of the blocked words, over the panel already drawn.
pub(super) fn paint(
    fb: &mut Framebuffer,
    fonts: &mut Fonts,
    state: &State,
    (page, words): (&Page, &Words),
) {
    let (n, extra) = (state.asked().len(), state.extra());
    let say = |tr: &Tr| to_cp1252(tr.get(state.french));
    let left = Justify::Left;
    let title = (&mut fonts.bold, 24, W, 74);
    write(fb, title, &say(&text::BLOCKED), INK, left);
    let (line, ink) = page.words_line(words);
    write(fb, (&mut fonts.note, 24, W, 95), &say(line), ink, left);
    let list = area(n, extra);
    if let Some(all) = &words.list {
        bevel(fb, list, [FIELD, SAND[2], SAND[1]], 1);
        let shown = words.shown(n, extra);
        notes::bar(fb, list, (shown.start, shown.len(), all.len()));
        if all.is_empty() {
            let none = (&mut fonts.body, list[0] + 6, W, list[1] + 12);
            write(fb, none, &say(&text::BLOCKED_NONE), NOTE, left);
        }
    }
    for (hit, at) in words.places(n, extra) {
        let sand = ((SAND, INK), state.pointer.look(hit));
        let (label, ((colours, ink), look)) = match hit {
            Hit::Field => {
                field(fb, fonts, at, (&words.typed, page.typing));
                continue;
            }
            Hit::Add if !page.has_word() => (&text::ADD, (OFF, Look::Rest)),
            Hit::Add => (&text::ADD, sand),
            Hit::Remove(i) => {
                let word = words.list.iter().flatten().nth(i);
                let word = word.map_or("", String::as_str);
                let word = fit(&fonts.body, word, at[0] - list[0] - 14);
                let line = (&mut fonts.body, list[0] + 6, W, (at[1] + at[3]) / 2);
                write(fb, line, &word, INK, left);
                (&text::REMOVE, sand)
            }
            _ => (&text::BACK, sand),
        };
        button(fb, &mut fonts.bold, at, &say(label), colours, ink, look);
    }
}

#[cfg(test)]
mod tests;
