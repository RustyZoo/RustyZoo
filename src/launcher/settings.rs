//! The Settings page of the launcher: the settings of `[RustyZoo]` that a player would otherwise
//! change in `zoo.ini`, in tabs. The page reads the file with the functions of the game when it
//! opens, and keeps each change there at once; a setting that is not touched is not written. A
//! value set by hand between two steps is shown as it is until the player changes it.
//!
//! The tab "OBS and bots" is not on iOS, where no bot nor streaming program reaches the game. The
//! address of the overlay and the key of the bots go to the clipboard and are never drawn. A new
//! setting is a [`Set`], its line in [`Tab::sets`] and its words. The Twitch channel and the
//! blocked words are typed (see [`viewers`]).

use std::path::Path;

use rustyzoo::text::{Justify, to_cp1252};
use rustyzoo::{Framebuffer, autosave, profile, userdir};

use super::text::{self, Tr};
use super::{
    AMBER, CREAM, FIELD, Fonts, GREY, Hit, INK, LEAF, Look, NOTE, Profile, RED, Rgb, SAND, State,
    W, bevel, button, checkbox, fit, height, place, write,
};
use crate::window::{self, UiScale, glide, pad};

mod viewers;
pub(super) use viewers::{typed, typed_at};

/// The port the box of the bots writes, unless the file has one.
const PORT: u16 = 21700;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Tab {
    Game,
    Pad,
    Viewers,
    Votes,
    Obs,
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
    VoteLength,
    VoteWait,
    VoteAuto,
    VoteDonation,
    VoteGuests,
    VoteExpense,
    VoteName,
    VoteExhibit,
    Smooth,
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
        let all = &[Tab::Game, Tab::Pad, Tab::Viewers, Tab::Votes, Tab::Obs];
        &all[..if ios { 4 } else { 5 }]
    }

    /// The width of its button, for its name in both languages.
    fn width(self) -> i32 {
        match self {
            Tab::Game => 46,
            Tab::Pad => 69,
            Tab::Viewers => 84,
            Tab::Votes => 44,
            Tab::Obs => 96,
        }
    }

    /// Its settings, from the top, and its line of help.
    fn sets(self) -> (&'static [Set], &'static Tr) {
        match self {
            Tab::Game => (
                &[Set::Smooth, Set::Autosave, Set::Size],
                &text::AUTOSAVE_NOTE,
            ),
            Tab::Pad => (&[Set::Speed, Set::Invert], &text::PAD_NOTE),
            Tab::Viewers => (
                &[Set::Guests, Set::Wait, Set::Approval],
                &text::CHANNEL_NOTE,
            ),
            Tab::Votes => (
                &[
                    Set::VoteLength,
                    Set::VoteWait,
                    Set::VoteAuto,
                    Set::VoteDonation,
                    Set::VoteGuests,
                    Set::VoteExpense,
                    Set::VoteName,
                    Set::VoteExhibit,
                ],
                &text::VOTE_NOTE,
            ),
            Tab::Obs => (&[Set::Bots], &text::OVERLAY_NOTE),
        }
    }

    /// The top of row `row` and the height of its buttons: closer together in the low window of a
    /// build without questions.
    fn row(self, row: usize, n: usize, extra: i32) -> (i32, i32) {
        // Five rows and the line of help above the end of the panel; six and two for the votes.
        let (second, rows, least) = match self {
            Tab::Votes => (LINE, 7, 13),
            _ => (0, 6, 16),
        };
        let pitch = ((height(n, extra) - 48 - TOP - second) / rows).clamp(least, 26);
        // The help of the viewers is about the channel, the first row, and stands under it.
        let help = if self == Tab::Viewers && row > 0 {
            pitch * 2 / 3
        } else {
            0
        };
        let top = TOP + (pitch - 18).max(0) + pitch * row as i32 + help;
        (top, (pitch - 2).min(20))
    }

    /// The middle of the line of help.
    fn help(self, n: usize, extra: i32) -> i32 {
        match self {
            Tab::Viewers => {
                let ((t, h), (next, _)) = (self.row(0, n, extra), self.row(1, n, extra));
                (t + h + next) / 2
            }
            // Under the copy buttons.
            Tab::Obs => self.row(2, n, extra).0 + 6,
            Tab::Votes => self.row(6, n, extra).0 + 6,
            _ => self.row(self.sets().0.len(), n, extra).0 + 6,
        }
    }

    /// The row of its setting `i`, and the ends of the place of a box: the events of a vote are
    /// side by side, but the last one, whose words are long.
    fn cell(self, i: usize) -> (usize, i32, i32) {
        match (self, i) {
            // The channel is above the settings of the viewers.
            (Tab::Viewers, _) => (i + 1, 24, BOX_RIGHT),
            (Tab::Votes, 7) => (5, 24, BOX_RIGHT),
            (Tab::Votes, 3..) if i % 2 == 1 => (3 + (i - 3) / 2, 24, 236),
            (Tab::Votes, 3..) => (3 + (i - 3) / 2, 244, W - 24),
            _ => (i, 24, BOX_RIGHT),
        }
    }

    fn label(self) -> &'static Tr {
        match self {
            Tab::Game => &text::TAB_GAME,
            Tab::Pad => &text::TAB_PAD,
            Tab::Viewers => &text::TAB_VIEWERS,
            Tab::Votes => &text::TAB_VOTES,
            Tab::Obs => &text::TAB_OBS,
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
            Set::VoteLength => &text::VOTE_LENGTH,
            Set::VoteWait => &text::VOTE_WAIT,
            Set::VoteAuto => &text::VOTE_AUTO,
            Set::VoteDonation => &text::VOTE_DONATION,
            Set::VoteGuests => &text::VOTE_GUESTS,
            Set::VoteExpense => &text::VOTE_EXPENSE,
            Set::VoteName => &text::VOTE_NAME,
            Set::VoteExhibit => &text::VOTE_EXHIBIT,
            Set::Smooth => &text::CAMERA,
        }
    }

    /// The values of the - and the +, from the least; none for a box.
    fn steps(self) -> &'static [u32] {
        match self {
            Set::Autosave => &[0, 1, 2, 3, 6, 12],
            Set::Size => &[SMALL, AUTO, LARGE],
            Set::Smooth => &[0, 1],
            Set::Speed => &[10, 25, 50, 75, 100, 125, 150, 200, 300, 500, 1000],
            Set::Guests => &[0, 5, 10, 20, 30, 50, 100, 200],
            Set::Wait => &[0, 30, 60, 120, 300, 600, 1800, 3600],
            Set::VoteLength => &[10, 20, 30, 45, 60, 90, 120, 180, 300, 600],
            Set::VoteWait => &[60, 120, 300, 600, 900, 1200, 1800, 3600],
            _ => &[],
        }
    }

    fn key(self) -> &'static str {
        match self {
            Set::Autosave => autosave::KEY,
            Set::Size => profile::UI_SCALE_KEY,
            Set::Speed => pad::SPEED_KEY,
            Set::Invert => pad::INVERT_KEY,
            Set::Smooth => glide::KEY,
            Set::Bots => streaming::KEYS[0],
            Set::Guests => streaming::KEYS[1],
            Set::Wait => streaming::KEYS[2],
            Set::Approval => streaming::KEYS[3],
            _ => streaming::VOTES[self as usize - Set::VoteLength as usize].0,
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
    values: [u32; 17],
    /// The interface scale read, for one set by hand.
    scale: UiScale,
    /// The port of the bots, the one of the file if it has one.
    port: u16,
    /// Whether the bots are on and the port cannot be opened; tested when the tab opens and when
    /// the box changes, not at each frame.
    blocked: bool,
    /// What the field of the Twitch channel holds, and the channel in the file.
    channel: String,
    kept: String,
    /// The player types in the field of the page.
    typing: bool,
    /// The page of the blocked words, while it is shown.
    words: Option<viewers::Words>,
    /// What the last button did, in place of the line of help, and whether it failed.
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
        let votes = streaming::votes(user);
        let channel =
            user.and_then(|dir| userdir::setting(dir, profile::SECTION, streaming::CHANNEL));
        // 0 turns the chat off, as nothing does.
        let channel = channel.filter(|name| name.trim() != "0");
        let channel = channel.unwrap_or_default();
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
                votes[0],
                votes[1],
                votes[2],
                votes[3],
                votes[4],
                votes[5],
                votes[6],
                votes[7],
                glide::wanted(&ini).into(),
            ],
            scale,
            port: port.unwrap_or(PORT),
            blocked: false,
            kept: channel.clone(),
            channel,
            typing: false,
            words: None,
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
            (Set::Smooth, 0) => text::TRADITIONAL,
            (Set::Smooth, _) => text::SMOOTH,
            (Set::Speed, _) => return fill(text::PERCENT, n),
            (Set::Guests, 0) => text::NOBODY,
            (Set::Wait, 0) => text::NO_WAIT,
            (Set::Wait | Set::VoteLength | Set::VoteWait, _) if n.is_multiple_of(60) => {
                return fill(text::MINUTES, n / 60);
            }
            (Set::Wait | Set::VoteLength | Set::VoteWait, _) => return fill(text::SECONDS, n),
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
                self.test_port();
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
                        rustyzoo::sayln!("rustyzoo: warning: nothing copied: {e}");
                        (&text::COPY_FAILED, true)
                    }
                });
                return;
            }
            _ => return self.act_words(hit, user),
        };
        self.values[set as usize] = value;
        self.keep(user, set.key(), &self.written(set));
        self.test_port();
    }

    /// Opens the port and closes it at once, when the tab of the bots is shown and they are on.
    fn test_port(&mut self) {
        let shown = self.tab == Tab::Obs && self.value(Set::Bots) != 0;
        self.blocked = shown && streaming::busy(self.port);
    }

    /// Writes the setting `key` in the folder `user`; the page says when it cannot.
    fn keep(&mut self, user: Option<&Path>, key: &str, value: &str) {
        let kept = user
            .ok_or_else(|| NO_FOLDER.to_string())
            .and_then(|dir| userdir::save(dir, profile::SECTION, key, value));
        self.said = kept.err().map(|e| {
            rustyzoo::sayln!("rustyzoo: warning: the setting is not kept: {e}");
            (&text::NOT_KEPT, true)
        });
    }

    /// The line of help of the tab, or what there is to say in its place, and its colour.
    fn line(&self) -> (&'static Tr, Rgb) {
        match (self.said, self.tab) {
            (Some((said, false)), _) => (said, LEAF[2]),
            (Some((said, true)), _) => (said, RED),
            (None, Tab::Viewers) if self.bad_channel() => (&text::CHANNEL_BAD, RED),
            (None, Tab::Obs) if self.value(Set::Bots) == 0 => (&text::ALLOW_FIRST, NOTE),
            (None, Tab::Obs) if self.blocked => (&text::PORT_BUSY, RED),
            (None, Tab::Votes) if self.kept.is_empty() && self.value(Set::Bots) == 0 => {
                (&text::VOTE_NEEDS, NOTE)
            }
            (None, tab) => (tab.sets().1, NOTE),
        }
    }

    /// The line under the one about the keys of the votes.
    fn second_line(&self) -> Option<&'static Tr> {
        (*self.line().0 == text::VOTE_NOTE).then_some(&text::VOTE_CHAT)
    }

    /// Where everything on the page is; a click and the focus land there.
    pub(super) fn places(&self, n: usize, extra: i32) -> Vec<(Hit, [i32; 4])> {
        self.places_of(Tab::all(cfg!(target_os = "ios")), n, extra)
    }

    fn places_of(&self, tabs: &[Tab], n: usize, extra: i32) -> Vec<(Hit, [i32; 4])> {
        if let Some(words) = &self.words {
            return words.places(n, extra);
        }
        let mut all = Vec::new();
        let mut left = W - 24 + 6 - tabs.iter().map(|tab| tab.width() + 6).sum::<i32>();
        for &tab in tabs {
            all.push((Hit::Tab(tab), [left, 64, left + tab.width(), 84]));
            left += tab.width() + 6;
        }
        let sets = self.tab.sets().0;
        // The blocked words are under the settings of the viewers.
        let viewers = self.tab == Tab::Viewers;
        if viewers {
            // Lower than a button in the low window: its focus ring stays off the line of help.
            let (t, h) = self.tab.row(0, n, extra);
            let h = if h < 20 { h - 3 } else { h };
            all.push((Hit::Field, [FIELD_LEFT, t, W - 24, t + h]));
        }
        for (i, &set) in sets.iter().enumerate() {
            let (row, left, right) = self.tab.cell(i);
            let (t, h) = self.tab.row(row, n, extra);
            if set.steps().is_empty() {
                all.push((Hit::Flip(set), [left, t, right, t + h]));
            } else {
                all.push((Hit::Step(set, false), [LESS, t, LESS + 20, t + h]));
                all.push((Hit::Step(set, true), [W - 44, t, W - 24, t + h]));
            }
        }
        if viewers {
            let (t, h) = self.tab.row(sets.len() + 1, n, extra);
            all.push((Hit::Words, [W - 110, t, W - 24, t + h]));
        }
        // Without a server the address and the key open nothing.
        if self.tab == Tab::Obs && self.value(Set::Bots) != 0 {
            all.extend(copies(n, extra));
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
/// From the middle of the line of help to that of the line under it.
const LINE: i32 = 12;
/// The left end of the field of the channel.
const FIELD_LEFT: i32 = 200;
/// The colours of a button that does nothing now.
const OFF: ([Rgb; 3], Rgb) = (GREY, [210, 210, 195]);

/// The two copy buttons, under the box of the bots.
fn copies(n: usize, extra: i32) -> [(Hit, [i32; 4]); 2] {
    let (t, h) = Tab::Obs.row(1, n, extra);
    [
        (Hit::Copy(Copied::Overlay), [24, t, 236, t + h]),
        (Hit::Copy(Copied::Key), [244, t, W - 24, t + h]),
    ]
}

/// The page, over the panel already drawn.
pub(super) fn paint(fb: &mut Framebuffer, fonts: &mut Fonts, state: &State, page: &Page) {
    let (n, extra, fr) = (state.asked().len(), state.extra(), state.french);
    let [_, t, r, b] = place(Hit::Quit, n, extra);
    let kept = (&mut fonts.body, r + 16, W, (t + b) / 2);
    let saved = to_cp1252(text::SAVED_AT_ONCE.get(fr));
    write(fb, kept, &saved, CREAM, Justify::Left);
    if let Some(words) = &page.words {
        viewers::paint(fb, fonts, state, (page, words));
        return;
    }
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
                    None => (OFF, Look::Rest),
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
            Hit::Field => {
                let label = (&mut fonts.body, 24, W, (at[1] + at[3]) / 2);
                write(fb, label, &words(&text::CHANNEL), INK, left);
                viewers::field(fb, fonts, at, (&page.channel, page.typing));
            }
            Hit::Words => {
                button(fb, font, at, &words(&text::EDIT), SAND, INK, look(hit));
                let label = (&mut fonts.body, 24, W, (at[1] + at[3]) / 2);
                write(fb, label, &words(&text::BLOCKED), INK, left);
            }
            Hit::Back => button(fb, font, at, &words(&text::BACK), SAND, INK, look(hit)),
            _ => {}
        }
    }
    if page.tab == Tab::Obs {
        let on = page.value(Set::Bots) != 0;
        for ((hit, at), label) in copies(n, extra)
            .into_iter()
            .zip([&text::COPY_OVERLAY, &text::COPY_KEY])
        {
            let ((colours, ink), look) = match on {
                true => ((SAND, INK), look(hit)),
                false => (OFF, Look::Rest),
            };
            button(fb, &mut fonts.bold, at, &words(label), colours, ink, look);
        }
    }
    let (line, ink) = page.line();
    let mid = page.tab.help(n, extra);
    let line = to_cp1252(&line.fill(fr, &[&page.port.to_string()]));
    write(fb, (&mut fonts.note, 24, W, mid), &line, ink, left);
    if let Some(line) = page.second_line() {
        let at = (&mut fonts.note, 24, W, mid + LINE);
        write(fb, at, &words(line), ink, left);
    }
}

/// What the page asks of the stream API.
#[cfg(not(target_os = "emscripten"))]
mod streaming {
    use std::path::Path;

    pub(super) use rustyzoo::stream::busy;
    pub(super) use rustyzoo::stream::names;
    pub(super) use rustyzoo::stream::twitch::{KEY as CHANNEL, channel_name};
    pub(super) use rustyzoo::stream::votes::{SETTINGS as VOTES, read as votes};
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
    pub(super) const VOTES: [(&str, u32); 8] = [("", 0); 8];
    pub(super) const CHANNEL: &str = "";

    pub(super) fn channel_name(_: &str) -> Option<String> {
        None
    }

    pub(super) mod names {
        use std::io::{Error, Result};
        use std::path::Path;

        pub fn entries(_: &Path) -> Result<Vec<String>> {
            Err(Error::other("no stream API"))
        }

        pub fn entry(_: &str) -> Option<String> {
            None
        }

        pub fn add(_: &Path, _: &str) -> Result<bool> {
            Err(Error::other("no stream API"))
        }

        pub fn remove(_: &Path, _: &str) -> Result<()> {
            Err(Error::other("no stream API"))
        }
    }

    pub(super) fn read(_: Option<&Path>) -> (Option<u16>, [u32; 3]) {
        (None, [0; 3])
    }

    pub(super) fn busy(_: u16) -> bool {
        false
    }

    pub(super) fn votes(_: Option<&Path>) -> [u32; 8] {
        [0; 8]
    }

    pub(super) fn secret(_: &Path, _: u16, _: super::Copied) -> Result<String, String> {
        Err("no stream API".into())
    }
}

#[cfg(test)]
mod tests;
