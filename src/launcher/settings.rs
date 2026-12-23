//! The Settings page of the launcher: the settings of `[RustyZoo]` that a player would otherwise
//! change in `zoo.ini`, in tabs. The page reads the file with the functions of the game when it
//! opens, and keeps each change there at once; a setting that is not touched is not written. A
//! value set by hand between two steps is shown as it is until the player changes it.
//!
//! The Streaming tab is not on iOS, where no bot nor streaming program reaches the game. The
//! address of the overlay and the key of the bots go to the clipboard and are never drawn. A new
//! setting is a [`Set`], its line in [`Tab::sets`] and its words.

use std::path::Path;

use rustyzoo::text::{Justify, to_cp1252};
use rustyzoo::{Framebuffer, autosave, profile, userdir};

use super::text::{self, Tr};
use super::{
    AMBER, CREAM, FIELD, Fonts, GREY, Hit, INK, LEAF, Look, NOTE, Profile, RED, SAND, State, W,
    bevel, button, checkbox, fit, height, place, write,
};
use crate::window::{self, UiScale, pad};

/// The port the box of the bots writes, unless the file has one.
const PORT: u16 = 21700;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Tab {
    Game,
    Pad,
    Stream,
}

/// A setting of the page: a value with a - and a +, or a box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Set {
    Autosave,
    Size,
    Speed,
    Invert,
    Bots,
    Guests,
    Wait,
    Approval,
}

/// What a button copies to the clipboard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Copied {
    Overlay,
    Key,
}

impl Tab {
    /// The tabs of an iOS app or of the others.
    fn all(ios: bool) -> &'static [Tab] {
        let all = &[Tab::Game, Tab::Pad, Tab::Stream];
        &all[..if ios { 2 } else { 3 }]
    }

    /// Its settings, from the top, and its last line.
    fn sets(self) -> (&'static [Set], &'static Tr) {
        match self {
            Tab::Game => (&[Set::Autosave, Set::Size], &text::AUTOSAVE_NOTE),
            Tab::Pad => (&[Set::Speed, Set::Invert], &text::PAD_NOTE),
            Tab::Stream => (
                &[Set::Bots, Set::Guests, Set::Wait, Set::Approval],
                &text::OVERLAY_NOTE,
            ),
        }
    }

    fn label(self) -> &'static Tr {
        match self {
            Tab::Game => &text::TAB_GAME,
            Tab::Pad => &text::TAB_PAD,
            Tab::Stream => &text::TAB_STREAM,
        }
    }
}

impl Set {
    fn label(self) -> &'static Tr {
        match self {
            Set::Autosave => &text::AUTOSAVE,
            Set::Size => &text::UI_SIZE,
            Set::Speed => &text::PAD_SPEED,
            Set::Invert => &text::PAD_INVERT,
            Set::Bots => &text::BOTS,
            Set::Guests => &text::GUESTS,
            Set::Wait => &text::WAIT,
            Set::Approval => &text::APPROVAL,
        }
    }

    /// The values of the - and the +, from the least; none for a box.
    fn steps(self) -> &'static [u32] {
        match self {
            Set::Autosave => &[0, 1, 2, 3, 6, 12],
            Set::Size => &[SMALL, AUTO, LARGE],
            Set::Speed => &[10, 25, 50, 75, 100, 125, 150, 200, 300, 500, 1000],
            Set::Guests => &[0, 5, 10, 20, 30, 50, 100, 200],
            Set::Wait => &[0, 30, 60, 120, 300, 600, 1800, 3600],
            Set::Invert | Set::Bots | Set::Approval => &[],
        }
    }

    fn key(self) -> &'static str {
        match self {
            Set::Autosave => autosave::KEY,
            Set::Size => profile::UI_SCALE_KEY,
            Set::Speed => pad::SPEED_KEY,
            Set::Invert => pad::INVERT_KEY,
            Set::Bots => streaming::KEYS[0],
            Set::Guests => streaming::KEYS[1],
            Set::Wait => streaming::KEYS[2],
            Set::Approval => streaming::KEYS[3],
        }
    }
}

/// The interface sizes as numbers, in the order of the steps; a scale set by hand is [`CUSTOM`].
const SMALL: u32 = 0;
const CUSTOM: u32 = 1;
const AUTO: u32 = 2;
const LARGE: u32 = 3;

/// The Settings page and what it shows.
pub(super) struct Page {
    tab: Tab,
    /// The value of each [`Set`]; 0 or 1 for a box.
    values: [u32; 8],
    /// The interface scale read, for one set by hand.
    scale: UiScale,
    /// The port of the bots, the one of the file if it has one.
    port: u16,
    /// What the last button did, in place of the line of the tab, and whether it failed.
    said: Option<(&'static Tr, bool)>,
}

impl Page {
    /// The page on its first tab, with the settings of the folder `user`.
    pub(super) fn open(user: Option<&Path>) -> Page {
        // A file that cannot be read gives the defaults here; a change then says it is not kept.
        let ini = user.and_then(|dir| userdir::read(dir).ok());
        let ini = ini.unwrap_or_default();
        let scale = user.and_then(|dir| userdir::setting(dir, profile::SECTION, Set::Size.key()));
        let scale = window::resolve_ui_scale(None, scale.as_deref());
        let pad = pad::Settings::read(&ini);
        let (port, viewers) = streaming::read(user);
        Page {
            tab: Tab::Game,
            values: [
                autosave::months(&ini),
                match scale {
                    UiScale::Fixed(1.0) => SMALL,
                    UiScale::Fixed(_) => CUSTOM,
                    UiScale::Auto => AUTO,
                    UiScale::Max => LARGE,
                },
                pad.speed,
                pad.invert_y.into(),
                port.is_some().into(),
                viewers[0],
                viewers[1],
                viewers[2].min(1),
            ],
            scale,
            port: port.unwrap_or(PORT),
            said: None,
        }
    }

    fn value(&self, set: Set) -> u32 {
        self.values[set as usize]
    }

    /// The step after (`up`) or before the value of `set`; none at the end.
    fn next(&self, set: Set, up: bool) -> Option<u32> {
        let (mut steps, now) = (set.steps().iter().copied(), self.value(set));
        match up {
            true => steps.find(|&s| s > now),
            false => steps.rfind(|&s| s < now),
        }
    }

    /// The value of `set` as the file holds it.
    fn written(&self, set: Set) -> String {
        match (set, self.value(set)) {
            (Set::Size, SMALL) => "1".into(),
            (Set::Size, AUTO) => UiScale::Auto.to_string(),
            (Set::Size, LARGE) => UiScale::Max.to_string(),
            (Set::Size, _) => self.scale.to_string(),
            (Set::Bots, 1) => self.port.to_string(),
            (_, n) => n.to_string(),
        }
    }

    /// The value of `set` in the player's words.
    fn shown(&self, set: Set, french: bool) -> String {
        let n = self.value(set);
        let fill = |tr: Tr, n: u32| tr.fill(french, &[&n.to_string()]);
        let word = match (set, n) {
            (Set::Autosave, 0) => text::NEVER,
            (Set::Autosave, 1) => text::EACH_MONTH,
            (Set::Autosave, _) => return fill(text::EACH_MONTHS, n),
            (Set::Size, SMALL) => text::SMALL,
            (Set::Size, AUTO) => text::AUTO,
            (Set::Size, LARGE) => text::LARGE,
            (Set::Size, _) => return text::TIMES.fill(french, &[&self.scale.to_string()]),
            (Set::Speed, _) => return fill(text::PERCENT, n),
            (Set::Guests, 0) => text::NOBODY,
            (Set::Wait, 0) => text::NO_WAIT,
            (Set::Wait, _) if n.is_multiple_of(60) => return fill(text::MINUTES, n / 60),
            (Set::Wait, _) => return fill(text::SECONDS, n),
            _ => return n.to_string(),
        };
        word.get(french).into()
    }

    /// What a click on `hit` does: a change is kept in the folder `user` at once, a copy goes to
    /// `clipboard`.
    pub(super) fn act(
        &mut self,
        hit: Hit,
        user: Option<&Path>,
        clipboard: impl FnOnce(&str) -> Result<(), String>,
    ) {
        let (set, value) = match hit {
            Hit::Tab(tab) => {
                (self.tab, self.said) = (tab, None);
                return;
            }
            Hit::Step(set, up) => match self.next(set, up) {
                Some(value) => (set, value),
                None => return,
            },
            Hit::Flip(set) => (set, 1 - self.value(set).min(1)),
            Hit::Copy(what) => {
                let done = user.ok_or_else(|| NO_FOLDER.to_string());
                let done = done.and_then(|dir| streaming::secret(dir, self.port, what));
                self.said = Some(match done.and_then(|secret| clipboard(&secret)) {
                    Ok(()) => (&text::COPIED, false),
                    Err(e) => {
                        eprintln!("rustyzoo: warning: nothing copied: {e}");
                        (&text::COPY_FAILED, true)
                    }
                });
                return;
            }
            _ => return,
        };
        self.values[set as usize] = value;
        let kept = user
            .ok_or_else(|| NO_FOLDER.to_string())
            .and_then(|dir| userdir::save(dir, profile::SECTION, set.key(), &self.written(set)));
        self.said = kept.err().map(|e| {
            eprintln!("rustyzoo: warning: the setting is not kept: {e}");
            (&text::NOT_KEPT, true)
        });
    }

    /// The top of row `row` of the tab and the height of its buttons: closer together in the low
    /// window of a build without questions.
    fn row(row: usize, n: usize, extra: i32) -> (i32, i32) {
        // Five rows and the last line above the end of the panel.
        let pitch = ((height(n, extra) - 48 - TOP) / 6).clamp(18, 26);
        (TOP + pitch - 18 + pitch * row as i32, (pitch - 2).min(20))
    }

    /// Where everything on the page is; a click and the focus land there.
    pub(super) fn places(&self, n: usize, extra: i32) -> Vec<(Hit, [i32; 4])> {
        self.places_of(Tab::all(cfg!(target_os = "ios")), n, extra)
    }

    fn places_of(&self, tabs: &[Tab], n: usize, extra: i32) -> Vec<(Hit, [i32; 4])> {
        let mut all = Vec::new();
        for (i, &tab) in tabs.iter().enumerate() {
            let left = W - 24 - 92 * (tabs.len() - i) as i32 + 6;
            all.push((Hit::Tab(tab), [left, 64, left + 86, 84]));
        }
        let sets = self.tab.sets().0;
        for (i, &set) in sets.iter().enumerate() {
            let (t, h) = Page::row(i, n, extra);
            if set.steps().is_empty() {
                all.push((Hit::Flip(set), [24, t, BOX_RIGHT, t + h]));
            } else {
                all.push((Hit::Step(set, false), [LESS, t, LESS + 20, t + h]));
                all.push((Hit::Step(set, true), [W - 44, t, W - 24, t + h]));
            }
        }
        // Without a server the address and the key open nothing.
        if self.tab == Tab::Stream && self.value(Set::Bots) != 0 {
            all.extend(copies(sets.len(), n, extra));
        }
        all.push((Hit::Back, place(Hit::Quit, n, extra)));
        all
    }

    /// What a click at (`x`, `y`) lands on.
    pub(super) fn hit(&self, x: i32, y: i32, n: usize, extra: i32) -> Option<Hit> {
        let places = self.places(n, extra).into_iter();
        places
            .filter(|(_, [l, t, r, b])| (l..=r).contains(&&x) && (t..=b).contains(&&y))
            .map(|p| p.0)
            .next()
    }
}

const NO_FOLDER: &str = "the system gives no user folder";
/// The top of the first row, when the rows are at their closest.
const TOP: i32 = 104;
/// The right end of the place of a box, and the left end of the - button.
const BOX_RIGHT: i32 = 340;
const LESS: i32 = 300;

/// The two copy buttons, in row `row`.
fn copies(row: usize, n: usize, extra: i32) -> [(Hit, [i32; 4]); 2] {
    let (t, h) = Page::row(row, n, extra);
    [
        (Hit::Copy(Copied::Overlay), [24, t, 236, t + h]),
        (Hit::Copy(Copied::Key), [244, t, W - 24, t + h]),
    ]
}

/// The page, over the panel already drawn.
pub(super) fn paint(fb: &mut Framebuffer, fonts: &mut Fonts, state: &State, page: &Page) {
    let (n, extra, fr) = (state.asked().len(), state.extra(), state.french);
    let look = |hit| state.pointer.look(hit);
    let words = |tr: &Tr| to_cp1252(tr.get(fr));
    let left = Justify::Left;
    let title = (&mut fonts.bold, 24, W, 74);
    write(fb, title, &words(&text::SETTINGS), INK, left);
    let (note, ink) = match state.profile {
        Profile::Enhanced => (&text::ENHANCED_ONLY, NOTE),
        Profile::Faithful => (&text::NOT_ENHANCED, AMBER[1]),
    };
    write(fb, (&mut fonts.note, 24, W, 95), &words(note), ink, left);
    let grey = (GREY, [210, 210, 195]);
    for (hit, at) in page.places(n, extra) {
        let font = &mut fonts.bold;
        match hit {
            Hit::Tab(tab) => {
                let (colours, ink) = match tab == page.tab {
                    true => (LEAF, CREAM),
                    false => (SAND, INK),
                };
                button(fb, font, at, &words(tab.label()), colours, ink, look(hit));
            }
            Hit::Step(set, up) => {
                let mid = (at[1] + at[3]) / 2;
                if !up {
                    write(
                        fb,
                        (&mut fonts.body, 24, W, mid),
                        &words(set.label()),
                        INK,
                        left,
                    );
                    let field = [at[2] + 4, at[1], W - 48, at[3]];
                    bevel(fb, field, [FIELD, SAND[2], SAND[1]], 1);
                    // Cut only for a value set by hand with many digits.
                    let value = fit(&fonts.body, &page.shown(set, fr), field[2] - field[0] - 6);
                    let field = (&mut fonts.body, field[0], field[2] + 1, mid);
                    write(fb, field, &value, INK, Justify::Center);
                }
                // The wide dash is as wide as the plus.
                let sign: &[u8] = if up { b"+" } else { b"\x96" };
                let ((colours, ink), look) = match page.next(set, up) {
                    Some(_) => ((SAND, INK), look(hit)),
                    None => (grey, Look::Rest),
                };
                button(fb, &mut fonts.bold, at, sign, colours, ink, look);
            }
            Hit::Flip(set) => {
                let on = page.value(set) != 0;
                checkbox(fb, fonts, at, (&words(set.label()), on, INK));
                if set == Set::Bots && on {
                    let port = to_cp1252(&text::PORT.fill(fr, &[&page.port.to_string()]));
                    let at = (&mut fonts.note, 0, W - 24, (at[1] + at[3]) / 2);
                    write(fb, at, &port, NOTE, Justify::Right);
                }
            }
            Hit::Back => button(fb, font, at, &words(&text::BACK), SAND, INK, look(hit)),
            _ => {}
        }
    }
    let (sets, line) = page.tab.sets();
    let mut rows = sets.len();
    if page.tab == Tab::Stream {
        let on = page.value(Set::Bots) != 0;
        for ((hit, at), label) in copies(rows, n, extra)
            .into_iter()
            .zip([&text::COPY_OVERLAY, &text::COPY_KEY])
        {
            let ((colours, ink), look) = match on {
                true => ((SAND, INK), look(hit)),
                false => (grey, Look::Rest),
            };
            button(fb, &mut fonts.bold, at, &words(label), colours, ink, look);
        }
        rows += 1;
    }
    let line = match page.tab == Tab::Stream && page.value(Set::Bots) == 0 {
        true => &text::ALLOW_FIRST,
        false => line,
    };
    let (line, ink) = match page.said {
        None => (line, NOTE),
        Some((said, false)) => (said, LEAF[2]),
        Some((said, true)) => (said, RED),
    };
    let mid = Page::row(rows, n, extra).0 + 6;
    write(fb, (&mut fonts.note, 24, W, mid), &words(line), ink, left);
    let [_, t, r, b] = place(Hit::Quit, n, extra);
    let kept = (&mut fonts.body, r + 16, W, (t + b) / 2);
    write(fb, kept, &words(&text::SAVED_AT_ONCE), CREAM, left);
}

/// What the page asks of the stream API.
#[cfg(not(target_os = "emscripten"))]
mod streaming {
    use std::path::Path;

    use rustyzoo::stream::{self, viewers};
    use rustyzoo::{profile, userdir};

    use super::Copied;

    /// The keys of the port, the guests, the wait and the approval.
    pub(super) const KEYS: [&str; 4] = [
        stream::KEY,
        viewers::CAP.0,
        viewers::COOLDOWN.0,
        viewers::APPROVAL.0,
    ];

    /// The port of the folder `user`, if the bots are allowed, and the other three values.
    pub(super) fn read(user: Option<&Path>) -> (Option<u16>, [u32; 3]) {
        let port = user.and_then(|dir| userdir::setting(dir, profile::SECTION, stream::KEY));
        let limits = [viewers::CAP, viewers::COOLDOWN, viewers::APPROVAL];
        let limits = limits.map(|l| user.map_or(l.1, |dir| viewers::number(dir, l)));
        (stream::port(port.as_deref()), limits)
    }

    /// The address of the overlay or the key of the bots, from the files of the folder `dir`, made
    /// like at the start of a game if they are missing.
    pub(super) fn secret(dir: &Path, port: u16, what: Copied) -> Result<String, String> {
        let secrets = stream::secrets(dir, port).map_err(|e| e.to_string())?;
        match what {
            Copied::Key => Ok(secrets.token),
            Copied::Overlay => std::fs::read_to_string(dir.join(stream::OVERLAY_FILE))
                .map(|url| url.trim().to_string())
                .map_err(|e| e.to_string()),
        }
    }
}

/// The web build has no stream API, nor this window: its page is the launcher.
#[cfg(target_os = "emscripten")]
mod streaming {
    use std::path::Path;

    pub(super) const KEYS: [&str; 4] = [""; 4];

    pub(super) fn read(_: Option<&Path>) -> (Option<u16>, [u32; 3]) {
        (None, [0; 3])
    }

    pub(super) fn secret(_: &Path, _: u16, _: super::Copied) -> Result<String, String> {
        Err("no stream API".into())
    }
}

#[cfg(test)]
mod tests;
