//! The Mods page of the launcher: the mods of the player's `Mods` folder (see `mods`) in the order
//! of use, each with a box for on or off and arrows to move it, and the buttons that add a mod from
//! a file, a folder or a drop (see `modfiles`), remove one, and open the folder. Each change is
//! kept at once in the user settings and applies at the next start of the game; both versions of
//! the game use the same list. The archives are tested when the page opens and after each change,
//! never at each frame, and the mods that are on are checked in the background (see [`check`]). A
//! mod that does not work, or has something worth knowing, has a mark on its row: the line under
//! the title says what for the row under the pointer or the focus, the mark opens a page with what
//! to do (see [`why`]).
//!
//! A file picked or dropped is copied on the next frame, one at a time, so that the page can say
//! what it is adding first. A name that is already there is asked about before it is replaced, and
//! so is each removal; only the copy in the `Mods` folder is ever deleted.

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rustyzoo::modfiles::{self, AddError};
use rustyzoo::mods::{self, Mod, display};
use rustyzoo::text::{Font, Justify, to_cp1252};
use rustyzoo::{Framebuffer, userdir, vfs};
use sdl3::video::Window;

mod check;
mod why;

pub(super) use check::Checker;
use check::{Found, Problem};
use why::Why;

use super::focus::{Dir, Spots};
use super::text::{self, Tr};
use super::{
    AMBER, CREAM, FIELD, Fonts, GREY, Hit, INK, LEAF, Look, NOTE, RED, Rgb, SAND, State, W, bevel,
    button, checkbox, line, notes, place, write,
};

/// The top of the buttons above the list; the list starts under them.
const TOP: i32 = 104;
/// The middle of the line under the title: high enough for the focus ring of the buttons below to
/// leave its letters whole.
const LINE: i32 = 92;
/// The height of a row of the list, and of its buttons.
const ROW: i32 = 22;
const BUTTON: i32 = 18;
/// The right end of the box and the name, and the places of the arrows and of Remove.
const NAME_RIGHT: i32 = 306;
/// Where the name ends on the line of a mod that has a text to read, and the place of the Read me
/// button that takes the room between it and the arrows.
const NAME_RIGHT_READ: i32 = 218;
const READ: [i32; 2] = [224, 306];
/// The place of the mark, before the arrows. The name ends before it, and so does the Read me
/// button.
const MARK: [i32; 2] = [288, 306];
/// How far a name or a Read me button moves left to make room for the mark.
const FOR_MARK: i32 = 24;
/// The room kept between the list's edge and the first box, and above the first row.
const LEFT: i32 = 30;
const ABOVE: i32 = 4;
const UP: [i32; 2] = [316, 336];
const DOWN: [i32; 2] = [340, 360];
const REMOVE: [i32; 2] = [370, 440];
/// The share of the width of a line that is kept free (one in so many), see [`fitted`].
const SLACK: i32 = 14;
/// The colours of a button that does nothing now.
const OFF: ([Rgb; 3], Rgb) = (GREY, [210, 210, 195]);

/// What a click lands on in the page: a row is named by its place in the list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ModHit {
    /// The box and the name of a mod.
    On(usize),
    Up(usize),
    Down(usize),
    Remove(usize),
    /// Opens the text that comes with the mod.
    Read(usize),
    /// The mark: opens the page that says what is wrong with the mod.
    Why(usize),
    Add,
    Open,
    /// The answer to the question asked: do it, or not.
    Yes,
    No,
}

impl ModHit {
    /// The row of a hit on a mod, and the same column on another row.
    fn row(self) -> Option<usize> {
        match self {
            ModHit::On(i)
            | ModHit::Up(i)
            | ModHit::Down(i)
            | ModHit::Remove(i)
            | ModHit::Read(i)
            | ModHit::Why(i) => Some(i),
            _ => None,
        }
    }

    fn at(self, i: usize) -> ModHit {
        match self {
            ModHit::On(_) => ModHit::On(i),
            ModHit::Up(_) => ModHit::Up(i),
            ModHit::Down(_) => ModHit::Down(i),
            ModHit::Remove(_) => ModHit::Remove(i),
            ModHit::Read(_) => ModHit::Read(i),
            ModHit::Why(_) => ModHit::Why(i),
            other => other,
        }
    }
}

/// Whether the hit is a button (and not the box of a mod).
pub(super) fn is_button(hit: ModHit) -> bool {
    !matches!(hit, ModHit::On(_))
}

/// A mod of the list and what the test of its archive found.
struct Line {
    m: Mod,
    problem: Option<Problem>,
    /// The text file that comes with the mod, for a folder that has one.
    readme: Option<PathBuf>,
}

impl Line {
    /// The name of the mod as the player reads it.
    fn name(&self) -> &str {
        display(&self.m.name, self.m.folder)
    }

    /// The name of its file or folder on disk, which may not be composed.
    fn disk_name(&self) -> String {
        let named = self.m.path.file_name();
        named.map_or_else(|| self.m.name.clone(), |n| n.to_string_lossy().into_owned())
    }
}

/// What the page asks the player.
enum Ask {
    /// Remove the mod of this name on disk from the folder; the name as the player reads it.
    Remove(String, String),
    /// Replace the mod of this name by the file picked.
    Replace(PathBuf, String),
}

/// What the line under the title says: a text of the table, what fills its hole (a name), whether
/// it is bad news, and a number for a second hole.
type Said = (&'static Tr, String, bool, usize);

/// Where the files picked and dropped wait for the page, from another thread.
pub(crate) type Inbox = Arc<Mutex<Vec<PathBuf>>>;

/// Where the files picked wait for the page, as the picker of iOS sees it.
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) type Slot = std::sync::Weak<Mutex<Vec<PathBuf>>>;

/// The page of the mods.
pub(super) struct Page {
    /// The mods folder, and the folder of the settings that hold the list.
    dir: Option<PathBuf>,
    user: Option<PathBuf>,
    lines: Vec<Line>,
    /// The first row shown.
    top: usize,
    said: Option<Said>,
    ask: Option<Ask>,
    /// The page of one mod, over the list.
    why: Option<Why>,
    /// The game folder and what checks the mods with it, and what it found last.
    game: Option<PathBuf>,
    checker: Checker,
    found: Found,
    /// The files to add, one per frame.
    queue: VecDeque<PathBuf>,
    inbox: Inbox,
    ios: bool,
    back: bool,
}

impl Page {
    /// The page of the player's own mods folder, with the list saved in the settings folder `user`.
    pub(super) fn opened(user: Option<&Path>, back: bool) -> Page {
        Page::open(userdir::mods(), user.map(Path::to_path_buf)).reopened(back)
    }

    /// The page as an iOS app shows it, or not: no folder to open, and its own words to add a mod.
    #[cfg(test)]
    pub(super) fn on_ios(self, ios: bool) -> Page {
        Page { ios, ..self }
    }

    /// Whether each mod of the list is on.
    #[cfg(test)]
    pub(super) fn ticked(&self) -> Vec<bool> {
        self.lines.iter().map(|l| l.m.on).collect()
    }

    /// The page of a launcher reopened over a running game (`back`): it says that the changes wait
    /// for the next start of the game.
    pub(super) fn reopened(self, back: bool) -> Page {
        Page { back, ..self }
    }

    /// The page with the mods of the folder `dir` in the order saved in `user`.
    pub(super) fn open(dir: Option<PathBuf>, user: Option<PathBuf>) -> Page {
        let mut page = Page {
            dir,
            user,
            lines: Vec::new(),
            top: 0,
            said: None,
            ask: None,
            why: None,
            game: None,
            checker: Checker::default(),
            found: Found::default(),
            queue: VecDeque::new(),
            inbox: Inbox::default(),
            ios: cfg!(target_os = "ios"),
            back: false,
        };
        page.reload();
        page
    }

    /// Reads the folder again and tests its archives.
    fn reload(&mut self) {
        let saved = self.user.as_deref().map(mods::read).unwrap_or_default();
        let mut warnings = Vec::new();
        let found = match &self.dir {
            Some(dir) => mods::list(dir, &saved, &mut warnings),
            None => Vec::new(),
        };
        for warning in warnings {
            rustyzoo::sayln!("rustyzoo: warning: {warning}");
        }
        self.lines = found
            .into_iter()
            .map(|m| {
                let problem = (!m.folder)
                    .then(|| vfs::check_archive(&m.path).err())
                    .flatten()
                    .map(|e| match e.system {
                        true => Problem::Unreadable,
                        false => Problem::NotZip,
                    });
                let readme = m.folder.then(|| modfiles::readme_of(&m.path)).flatten();
                Line { m, problem, readme }
            })
            .collect();
        self.check();
    }

    fn say(&mut self, tr: &'static Tr, detail: &str, bad: bool) {
        self.said = Some((tr, detail.to_string(), bad, 0));
    }

    /// Keeps the list as it is shown.
    fn keep(&mut self) {
        let shown: Vec<Mod> = self.lines.iter().map(|l| l.m.clone()).collect();
        let done = self
            .user
            .as_deref()
            .ok_or("the system gives no user folder");
        let done = done
            .map_err(String::from)
            .and_then(|user| mods::write(user, &shown));
        self.said = None;
        if let Err(e) = done {
            rustyzoo::sayln!("rustyzoo: warning: the list of mods is not kept: {e}");
            self.say(&text::NOT_KEPT, "", true);
        }
        self.check();
    }

    fn swap(&mut self, a: usize, b: usize) {
        if a < self.lines.len() && b < self.lines.len() {
            self.lines.swap(a, b);
            self.keep();
        }
    }

    /// What a click on `hit` does. `window` is where the picker of files opens.
    pub(super) fn act(&mut self, hit: Hit, window: &Window) {
        match hit {
            Hit::Mod(ModHit::Add) => self.pick(window),
            Hit::Mod(ModHit::Open) => self.open_folder(),
            Hit::Mod(ModHit::Read(i)) => self.open_readme(i),
            Hit::Mod(hit) => self.change(hit),
            _ => {}
        }
    }

    /// What a click does to the list, the questions and the files.
    pub(super) fn change(&mut self, hit: ModHit) {
        match hit {
            ModHit::On(i) if i < self.lines.len() => {
                self.lines[i].m.on = !self.lines[i].m.on;
                self.keep();
            }
            ModHit::Up(i) => self.swap(i.wrapping_sub(1), i),
            ModHit::Down(i) => self.swap(i, i.saturating_add(1)),
            ModHit::Remove(i) => {
                let line = self.lines.get(i);
                // The file is named as it is on disk, the question as the player reads it.
                self.ask = line.map(|l| Ask::Remove(l.disk_name(), l.name().to_string()));
            }
            ModHit::Yes => match self.ask.take() {
                Some(Ask::Remove(name, shown)) => self.remove(&name, &shown),
                Some(Ask::Replace(source, _)) => self.add(&source, true),
                None => {}
            },
            ModHit::No => self.ask = None,
            ModHit::Why(i) => {
                let problems: Vec<Problem> = self.problems(i).into_iter().cloned().collect();
                let line = self.lines.get(i).filter(|_| !problems.is_empty());
                self.why = line.map(|l| Why::new(l.name(), problems));
            }
            ModHit::Read(_) | ModHit::On(_) | ModHit::Add | ModHit::Open => {}
        }
    }

    /// How the empty page says to add a mod.
    fn empty_how(&self) -> &'static Tr {
        if self.ios {
            &text::MODS_EMPTY_IOS
        } else {
            &text::MODS_EMPTY_2
        }
    }

    /// Closes the question asked or the page of a mod; whether there was one. Back does this
    /// before it leaves the page.
    pub(super) fn cancel(&mut self) -> bool {
        self.why.take().is_some() || self.ask.take().is_some()
    }

    fn remove(&mut self, name: &str, shown: &str) {
        let done = match &self.dir {
            Some(dir) => modfiles::remove(dir, name),
            None => Err(String::from("the system gives no folder for mods")),
        };
        let done = done.and_then(|()| match &self.user {
            Some(user) => mods::forget(user, name),
            None => Ok(()),
        });
        match done {
            Ok(()) => self.say(&text::MOD_REMOVED, shown, false),
            Err(e) => {
                rustyzoo::sayln!("rustyzoo: warning: {name} is not removed: {e}");
                self.say(&text::MOD_NOT_REMOVED, &e, true);
            }
        }
        self.reload();
    }

    /// Adds the file or folder `source` to the folder, now.
    fn add(&mut self, source: &Path, replace: bool) {
        let Some(dir) = self.dir.clone() else {
            self.say(&text::NO_MODS_FOLDER, "", true);
            self.queue.clear();
            return;
        };
        let (tr, detail, bad, more) = match modfiles::add(&dir, source, replace) {
            Ok(added) if !added.options.is_empty() => {
                let more = added.options.len();
                let tr = if more == 1 {
                    &text::MOD_ADDED_1
                } else {
                    &text::MOD_ADDED_N
                };
                self.reload();
                self.put_options(&added);
                self.said = Some((tr, display(&added.name, false).to_string(), false, more));
                return;
            }
            Ok(added) if replace => (&text::MOD_REPLACED, added.name, false, 0),
            Ok(added) => (&text::MOD_ADDED, added.name, false, 0),
            Err(AddError::Taken(name)) => {
                self.ask = Some(Ask::Replace(source.to_path_buf(), name));
                return;
            }
            Err(AddError::NotAMod) => (&text::NOT_A_MOD, String::new(), true, 0),
            Err(AddError::BadName) => (&text::MOD_NAME, String::new(), true, 0),
            Err(AddError::Unsafe) => (&text::MOD_UNSAFE, String::new(), true, 0),
            Err(AddError::TooBig) => (&text::MOD_TOO_BIG, String::new(), true, 0),
            Err(AddError::NoMod) => (&text::MOD_NO_MOD, String::new(), true, 0),
            Err(AddError::Damaged) => (&text::MOD_DAMAGED, String::new(), true, 0),
            Err(AddError::Io(why)) => {
                rustyzoo::sayln!("rustyzoo: warning: the mod is not added: {why}");
                (&text::MOD_NOT_ADDED, why, true, 0)
            }
        };
        self.said = Some((tr, detail, bad, more));
        self.reload();
    }

    /// Puts the options of a mod just added before it, turned off, and keeps the list.
    fn put_options(&mut self, added: &modfiles::Added) {
        let is_option = |l: &Line| added.options.contains(&l.m.name);
        let (mut options, mut rest): (Vec<Line>, Vec<Line>) = std::mem::take(&mut self.lines)
            .into_iter()
            .partition(is_option);
        for line in &mut options {
            line.m.on = false;
        }
        let at = rest.iter().position(|l| l.m.name == added.name);
        let at = at.unwrap_or(rest.len());
        rest.splice(at..at, options);
        self.lines = rest;
        self.keep();
    }

    /// Opens the text that comes with the mod on row `i` in the program the system has for it.
    #[cfg(not(target_os = "ios"))]
    fn open_readme(&mut self, i: usize) {
        let Some(path) = self.lines.get(i).and_then(|l| l.readme.clone()) else {
            return;
        };
        if let Err(e) = sdl3::url::open_url(&file_url(&path)) {
            rustyzoo::sayln!("rustyzoo: warning: the text does not open: {e}");
            self.say(&text::FOLDER_NOT_OPENED, "", true);
        }
    }

    /// There is no such button on iOS.
    #[cfg(target_os = "ios")]
    fn open_readme(&mut self, _i: usize) {}

    /// Takes the files that arrived, and adds the next one of the queue unless a question waits.
    /// Gives whether more are waiting, so that the window need not sleep.
    pub(super) fn tick(&mut self) -> bool {
        if let Ok(mut inbox) = self.inbox.lock() {
            self.queue.extend(inbox.drain(..));
        }
        if let Some(found) = self.checker.answer() {
            self.found = found;
        }
        if self.ask.is_none()
            && let Some(source) = self.queue.pop_front()
        {
            self.add(&source, false);
        }
        !self.queue.is_empty() && self.ask.is_none()
    }

    /// Queues a file or folder dropped on the window.
    pub(super) fn dropped(&mut self, path: &str) {
        self.queue.push_back(PathBuf::from(path));
    }

    /// Opens the picker of files; the files picked land in the inbox.
    #[cfg(not(target_os = "ios"))]
    fn pick(&mut self, window: &Window) {
        use sdl3::dialog::{DialogError, DialogFileFilter, show_open_file_dialog};
        let slot = Arc::downgrade(&self.inbox);
        let filters = [DialogFileFilter {
            name: "Mods",
            pattern: "ztd;zip",
        }];
        let shown = show_open_file_dialog(
            &filters,
            None::<&Path>,
            true,
            window,
            Box::new(move |result, _| {
                super::refocus::closed();
                match result {
                    Ok(files) => {
                        if let Some(inbox) = slot.upgrade()
                            && let Ok(mut inbox) = inbox.lock()
                        {
                            inbox.extend(files);
                        }
                    }
                    Err(DialogError::Canceled) => {}
                    Err(e) => rustyzoo::sayln!("rustyzoo: warning: no file picker: {e}"),
                }
            }),
        );
        if let Err(e) = shown {
            rustyzoo::sayln!("rustyzoo: warning: no file picker: {e}");
        }
    }

    /// The document picker of iOS copies what is picked into the app first.
    #[cfg(target_os = "ios")]
    fn pick(&mut self, _window: &Window) {
        crate::ios::pick_mods(Arc::downgrade(&self.inbox));
    }

    /// Opens the folder in the file manager of the system, making it first when it is missing.
    #[cfg(not(target_os = "ios"))]
    fn open_folder(&mut self) {
        let Some(dir) = &self.dir else {
            self.say(&text::NO_MODS_FOLDER, "", true);
            return;
        };
        let opened = std::fs::create_dir_all(dir)
            .map_err(|e| e.to_string())
            .and_then(|()| sdl3::url::open_url(&file_url(dir)).map_err(|e| e.to_string()));
        if let Err(e) = opened {
            rustyzoo::sayln!("rustyzoo: warning: the mods folder does not open: {e}");
            self.say(&text::FOLDER_NOT_OPENED, "", true);
        }
    }

    /// There is no file manager to show it in on iOS: the button is not there.
    #[cfg(target_os = "ios")]
    fn open_folder(&mut self) {}

    /// The numbers of the mods shown.
    fn shown(&self, n: usize, extra: i32) -> std::ops::Range<usize> {
        let rows = rows_in(n, extra);
        let top = self.top.min(self.lines.len().saturating_sub(rows));
        top..(top + rows).min(self.lines.len())
    }

    /// Scrolls the list down by `by` rows.
    pub(super) fn scroll(&mut self, by: i32, n: usize, extra: i32) {
        if let Some(why) = &mut self.why {
            why.scroll(by);
            return;
        }
        let top = self.shown(n, extra).start as i32;
        self.top = top.saturating_add(by).max(0) as usize;
    }

    /// The focus on a row that steps in direction `dir` to one that is not among the places
    /// `spots`: the list scrolls by one row. Gives where the focus goes.
    pub(super) fn roll(&mut self, from: Hit, dir: Dir, spots: &Spots) -> Option<Hit> {
        if let Some(why) = &mut self.why {
            why.roll(dir);
            return Some(from);
        }
        let Hit::Mod(hit) = from else { return None };
        let at = hit.row()?;
        // Every row has a box; not every one has a mark or a Read me button.
        let shown = |i| spots.iter().any(|s| s.0 == Hit::Mod(ModHit::On(i)));
        let first = (0..=at).rev().take_while(|&i| shown(i)).last()?;
        let (to, top) = match dir {
            Dir::Down => (at + 1, first + 1),
            Dir::Up => (at.checked_sub(1)?, first.saturating_sub(1)),
            _ => return None,
        };
        let row = to;
        if shown(to) || to >= self.lines.len() {
            return None;
        }
        self.top = top;
        let to = Some(hit.at(to)).filter(|&hit| self.has(hit));
        Some(Hit::Mod(to.unwrap_or(ModHit::On(row))))
    }

    /// Where everything on the page is; a click and the focus land there.
    pub(super) fn places(&self, n: usize, extra: i32) -> Vec<(Hit, [i32; 4])> {
        let back = (Hit::Back, place(Hit::Quit, n, extra));
        if self.why.is_some() {
            return vec![back];
        }
        if self.ask.is_some() {
            let [_, t, ..] = area(n, extra);
            let (yes, no) = (
                [W / 2 - 110, t + 44, W / 2 - 10, t + 64],
                [W / 2 + 10, t + 44, W / 2 + 110, t + 64],
            );
            return vec![
                (Hit::Mod(ModHit::Yes), yes),
                (Hit::Mod(ModHit::No), no),
                back,
            ];
        }
        let mut all = vec![(Hit::Mod(ModHit::Add), [24, TOP + 1, 160, TOP + 19])];
        if !self.ios {
            all.push((Hit::Mod(ModHit::Open), [168, TOP + 1, 304, TOP + 19]));
        }
        let top = area(n, extra)[1] + ABOVE;
        for (row, i) in self.shown(n, extra).enumerate() {
            let t = top + ROW * row as i32;
            let at = |[l, r]: [i32; 2]| [l, t, r, t + BUTTON];
            let (read, marked) = (self.has(ModHit::Read(i)), self.has(ModHit::Why(i)));
            let left = if marked { FOR_MARK } else { 0 };
            let right = if read { NAME_RIGHT_READ } else { NAME_RIGHT } - left;
            all.push((Hit::Mod(ModHit::On(i)), [LEFT, t, right, t + BUTTON]));
            if read {
                all.push((Hit::Mod(ModHit::Read(i)), at(READ.map(|x| x - left))));
            }
            if marked {
                all.push((Hit::Mod(ModHit::Why(i)), at(MARK)));
            }
            all.push((Hit::Mod(ModHit::Up(i)), at(UP)));
            all.push((Hit::Mod(ModHit::Down(i)), at(DOWN)));
            all.push((Hit::Mod(ModHit::Remove(i)), at(REMOVE)));
        }
        all.push(back);
        all
    }

    /// What a click at (`x`, `y`) lands on.
    pub(super) fn hit(&self, x: i32, y: i32, n: usize, extra: i32) -> Option<Hit> {
        let places = self.places(n, extra).into_iter();
        let inside =
            |&(_, [l, t, r, b]): &(Hit, [i32; 4])| (l..=r).contains(&x) && (t..=b).contains(&y);
        places.into_iter().find(inside).map(|p| p.0)
    }

    /// The line under the title, cut to the width of the panel, and its colour: what is being done
    /// or what went wrong, else what is wrong with the mod on the row `over`, else what was done or
    /// the help.
    fn line(&self, french: bool, font: &Font, over: Option<usize>) -> (Vec<u8>, Rgb) {
        let room = W - 48;
        let make = |tr: &Tr, detail: &str, more: usize, ink| {
            let more = more.to_string();
            let fill = |n: &str| tr.fill(french, &[n, &more]);
            (fitted(font, fill, detail, room), ink)
        };
        if let Some(source) = self.queue.front() {
            let name = source.file_name().map(|n| n.to_string_lossy().into_owned());
            return make(&text::MOD_ADDING, &name.unwrap_or_default(), 0, NOTE);
        }
        let failed = self.said.as_ref().is_some_and(|said| said.2);
        let problems = over.map_or_else(Vec::new, |i| self.problems(i));
        if let Some(problem) = problems.first().filter(|_| !failed && self.ask.is_none()) {
            let ink = if problem.is_bad() { RED } else { AMBER[1] };
            return make(problem.words()[0], problem.winner(), 0, ink);
        }
        match &self.said {
            Some((tr, detail, bad, more)) => {
                make(tr, detail, *more, if *bad { RED } else { LEAF[2] })
            }
            None => make(&text::MODS_NOTE, "", 0, NOTE),
        }
    }
}

/// How many rows the list shows: whole rows, `ABOVE` from the top and clear of the bottom by as
/// much (the last row needs its button's height, not a whole row).
pub(super) fn rows_in(n: usize, extra: i32) -> usize {
    let [_, t, _, b] = area(n, extra);
    ((b - t - 2 * ABOVE - BUTTON) / ROW + 1).max(1) as usize
}

/// The rectangle of the list: under the buttons, above the end of the panel.
fn area(n: usize, extra: i32) -> [i32; 4] {
    [24, TOP + 26, W - 24, place(Hit::Quit, n, extra)[1] - 19]
}

/// The address that opens the folder `path` in the file manager.
#[cfg_attr(target_os = "ios", allow(dead_code))]
fn file_url(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut url = String::from("file://");
    if !text.starts_with('/') {
        url.push('/');
    }
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => {
                url.push(char::from(byte));
            }
            _ => {
                let _ = write!(url, "%{byte:02X}");
            }
        }
    }
    url
}

/// The page, over the panel already drawn.
pub(super) fn paint(fb: &mut Framebuffer, fonts: &mut Fonts, state: &State, page: &Page) {
    let (n, extra, fr) = (state.asked().len(), state.extra(), state.french);
    let [_, t, r, b] = place(Hit::Quit, n, extra);
    let mid = (t + b) / 2;
    let saved = to_cp1252(text::SAVED_AT_ONCE.get(fr));
    let y = if page.back { mid - 7 } else { mid };
    write(
        fb,
        (&mut fonts.body, r + 16, W, y),
        &saved,
        CREAM,
        Justify::Left,
    );
    // Reopened over a game, a second line says when the changes count.
    if page.back {
        let restart = to_cp1252(text::MODS_RESTART.get(fr));
        write(
            fb,
            (&mut fonts.note, r + 16, W, mid + 8),
            &restart,
            CREAM,
            Justify::Left,
        );
    }
    if let Some(why) = &page.why {
        why::paint(fb, fonts, state, why);
        let label = to_cp1252(text::BACK.get(fr));
        let look = state.pointer.look(Hit::Back);
        button(fb, &mut fonts.bold, [24, t, r, b], &label, SAND, INK, look);
        return;
    }
    let words = |tr: &Tr| to_cp1252(tr.get(fr));
    write(
        fb,
        (&mut fonts.bold, 24, W, 74),
        &words(&text::MODS),
        INK,
        Justify::Left,
    );
    let over = match state.focus.or(state.pointer.over()) {
        Some(Hit::Mod(hit)) => hit.row(),
        _ => None,
    };
    let (line, ink) = page.line(fr, &fonts.note, over);
    write(
        fb,
        (&mut fonts.note, 24, W, LINE),
        &line,
        ink,
        Justify::Left,
    );
    let list = area(n, extra);
    bevel(fb, list, [FIELD, SAND[2], SAND[1]], 1);
    let shown = page.shown(n, extra);
    if page.ask.is_none() {
        notes::bar(fb, list, (shown.start, shown.len(), page.lines.len()));
    }
    match &page.ask {
        Some(ask) => paint_ask(fb, fonts, state, ask, list),
        None if page.lines.is_empty() => {
            for (row, tr) in [&text::MODS_EMPTY_1, page.empty_how()]
                .into_iter()
                .enumerate()
            {
                let at = (
                    &mut fonts.body,
                    list[0] + 8,
                    W,
                    list[1] + 14 + 18 * row as i32,
                );
                write(fb, at, &words(tr), NOTE, Justify::Left);
            }
        }
        None => {}
    }
    for (hit, at) in page.places(n, extra) {
        let Hit::Mod(hit) = hit else {
            let label = to_cp1252(text::BACK.get(fr));
            let look = state.pointer.look(Hit::Back);
            button(fb, &mut fonts.bold, at, &label, SAND, INK, look);
            continue;
        };
        let look = state.pointer.look(Hit::Mod(hit));
        let sand = ((SAND, INK), look);
        let (label, ((colours, ink), look)) = match hit {
            ModHit::Add => (&text::ADD_MOD, sand),
            ModHit::Open => (&text::OPEN_FOLDER, sand),
            ModHit::Yes if matches!(page.ask, Some(Ask::Remove(..))) => (&text::REMOVE, sand),
            ModHit::Yes => (&text::REPLACE, sand),
            ModHit::No => (&text::CANCEL, sand),
            ModHit::Remove(_) => (&text::REMOVE, sand),
            ModHit::Read(_) => (&text::READ_ME, sand),
            ModHit::On(i) => {
                paint_row(fb, fonts, (&page.lines[i], at));
                continue;
            }
            ModHit::Why(i) => {
                let bad = page.problems(i).iter().any(|p| p.is_bad());
                why::mark(fb, fonts, at, bad, look);
                continue;
            }
            ModHit::Up(i) | ModHit::Down(i) => {
                let up = matches!(hit, ModHit::Up(_));
                let last = page.lines.len().saturating_sub(1);
                let can = if up { i > 0 } else { i < last };
                let ((colours, ink), look) = if can { sand } else { (OFF, Look::Rest) };
                button(fb, &mut fonts.bold, at, b"", colours, ink, look);
                arrow(fb, at, up, ink);
                continue;
            }
        };
        button(fb, &mut fonts.bold, at, &words(label), colours, ink, look);
    }
}

/// A triangle in the middle of `at`, up or down.
fn arrow(fb: &mut Framebuffer, [l, t, r, b]: [i32; 4], up: bool, ink: Rgb) {
    let (x, y) = ((l + r) / 2, (t + b) / 2);
    for k in 0..4 {
        let at = if up { y - 2 + k } else { y + 2 - k };
        line(fb, (x - k, at), (x + k, at), ink);
    }
}

/// The box and the name of a mod.
fn paint_row(fb: &mut Framebuffer, fonts: &mut Fonts, (line, at): (&Line, [i32; 4])) {
    let name = fit_end(&fonts.body, line.name(), at[2] - at[0] - 26);
    checkbox(fb, fonts, at, (&name, line.m.on, INK));
}

/// The question over the list, in its middle, with the name cut at its end to fit.
fn paint_ask(fb: &mut Framebuffer, fonts: &mut Fonts, state: &State, ask: &Ask, list: [i32; 4]) {
    let fr = state.french;
    let (question, note, shown) = match ask {
        Ask::Remove(_, shown) => (&text::ASK_REMOVE, &text::ASK_REMOVE_NOTE, shown.as_str()),
        Ask::Replace(_, name) => (
            &text::ASK_REPLACE,
            &text::ASK_REPLACE_NOTE,
            display(name, false),
        ),
    };
    let ask = fitted(
        &fonts.bold,
        |n| question.fill(fr, &[n]),
        shown,
        list[2] - list[0] - 12,
    );
    let (left, right) = (list[0], list[2]);
    write(
        fb,
        (&mut fonts.bold, left, right, list[1] + 16),
        &ask,
        INK,
        Justify::Center,
    );
    let note = to_cp1252(note.get(fr));
    write(
        fb,
        (&mut fonts.note, left, right, list[1] + 32),
        &note,
        NOTE,
        Justify::Center,
    );
}

/// The text `make` gives for `name` in `room` pixels of `font`: the name is cut at its end, with
/// "..." after it, until it fits. The text is measured with the font of the layout; the font of a
/// larger picture is a little wider, so a few pixels of the room are kept free.
pub(super) fn fitted(font: &Font, make: impl Fn(&str) -> String, name: &str, room: i32) -> Vec<u8> {
    cut(font, make, name, room - room / SLACK)
}

/// `name` cut at its end to `room` pixels of `font`, with "..." after it when cut.
fn fit_end(font: &Font, name: &str, room: i32) -> Vec<u8> {
    cut(font, str::to_string, name, room - room / SLACK)
}

fn cut(font: &Font, make: impl Fn(&str) -> String, name: &str, room: i32) -> Vec<u8> {
    let chars: Vec<char> = name.chars().collect();
    for keep in (0..=chars.len()).rev() {
        let kept: String = chars[..keep].iter().collect();
        let short = if keep == chars.len() {
            kept
        } else {
            format!("{kept}...")
        };
        let mut text = make(&short);
        if keep < chars.len() {
            // A text that goes on with dots after the name does not show six of them.
            text = text.replacen("......", "...", 1);
        }
        let bytes = to_cp1252(&text);
        if font.width(&bytes) <= room {
            return bytes;
        }
    }
    to_cp1252(&make(""))
}

#[cfg(test)]
mod tests;
