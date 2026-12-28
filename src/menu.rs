//! The main menu (layout 26): what is set when it appears and what its buttons do that the
//! layout does not already say (main menu 4). The screens it opens (scenarios, freeform maps,
//! credits) are layouts shown by the buttons' own actions; the scenario and freeform screens fill
//! their lists and pictures when they are shown (`screens`).
//!
//! The credits are a layout of pages that replace one another on the interface clock. Exit ends
//! the program; Continue, and Play on a scenario or a freeform map, ask the game to open a file
//! ([`Request`]), which [`Menu::load`] reads and the app starts.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use crate::config::{Config, to_int};
use crate::lists::{self, Cash, Freeform, Scenario};
use crate::money::{Money, StartCash};
use crate::music::Music;
use crate::scenario::Ended;
use crate::text::format::{Arg, Strings, expand};
use crate::timing::{ini_value, ini_whole};
use crate::ui::interface::Interface;
use crate::ui::layout::{DISABLED, HIDDEN};
use crate::userdir;
use crate::vfs::Vfs;
use crate::zoo::Zoo;

mod screens;
pub(crate) use screens::{SAVED_LIST, SAVED_LOAD, enable_load, show_saved};

/// The layout of the main menu and the elements the code touches.
pub(crate) const LAYOUT: i32 = 26;
const BACKGROUND: i32 = 7100;
const CONTINUE: i32 = 7113;
/// The string of the message when the file Continue names cannot be opened.
pub(crate) const CANNOT_OPEN: i32 = 318;
pub(crate) const LOAD: i32 = 7112;
const ZOO_ITEMS: i32 = 7114;
pub(crate) const EXIT: i32 = 7116;
const VERSION: i32 = 7119;
const CREDITS: i32 = 7115;
/// The layout of the credits.
const CREDITS_LAYOUT: i32 = 40;
/// The layouts of the scenario and freeform screens.
const SCENARIO_LAYOUT: i32 = 32;
pub(crate) const FREEFORM_LAYOUT: i32 = 39;
/// Seconds a credits page stays when no registry file says.
const CREDITS_DELAY: i32 = 8;
/// The string of the version label and the tooltips of Continue.
const VERSION_TEXT: i32 = 1526;
const CONTINUE_TIP: i32 = 7123;
const NO_CONTINUE_TIP: i32 = 7127;
/// What the tooltip adds to a string number when `[UI] helpType` is not 0.
const LONG_HELP: i32 = 30000;

/// Templates of the game's strings take their values from the call, never from a string number.
struct NoStrings;

impl Strings for NoStrings {
    fn string(&self, _: u32) -> &str {
        ""
    }
}

/// The layouts of the credits pages in order, and the seconds each stays: from the registry files
/// `ui/credits/credit*.cfg`, taken in descending order of their names, those whose
/// `[credits] version` is above 0; every section but `[credits]` is a page whose `layout` is the
/// id of its layout (in the order the configuration reader lists sections), and the last file
/// that has a `delay` sets it.
pub fn credit_pages(vfs: &Vfs) -> (Vec<i32>, u32) {
    let mut files = vfs.list(Some("ui/credits/credit*.cfg"));
    files.sort_by(|a, b| b.cmp(a));
    let (mut pages, mut delay) = (Vec::new(), CREDITS_DELAY);
    for file in files {
        let Some(config) = vfs.read(&file).ok().and_then(|b| Config::parse(&b).ok()) else {
            continue;
        };
        let head = config.section("credits");
        let number = |key: &str| head.and_then(|h| h.get(key)).and_then(to_int);
        if number("version").is_none_or(|v| v <= 0) {
            continue;
        }
        delay = number("delay").unwrap_or(delay);
        for (name, section) in config.sections() {
            if !name.eq_ignore_ascii_case(b"credits")
                && let Some(layout) = section.get("layout").and_then(to_int)
            {
                pages.push(layout);
            }
        }
    }
    (pages, u32::try_from(delay).unwrap_or(0))
}

/// A game to open, asked by a button (main menu 8).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Start {
    /// The file to load as a saved game: a path, absolute or relative to the install folder.
    pub path: String,
    /// What the log calls it.
    pub label: String,
    /// Whether `[user] lastfile` is emptied when the game starts (scenarios and freeform maps).
    pub forget_last: bool,
    /// Whether it is a freeform map (its start updates the music once more).
    pub freeform: bool,
    /// The cash the game starts with, and whether its accounts are cleared first.
    pub cash: StartCash,
    pub reset: bool,
    /// Whether every fence piece is made healthy at the start: `resetfences` above 0 (8.3).
    pub reset_fences: bool,
    /// The scenario file to play, for a scenario or a freeform map.
    pub scenario: Option<String>,
}

impl Start {
    /// The opening of the saved game `path` as Continue does: `lastfile` stays, no scenario.
    pub(crate) fn load(path: &str) -> Start {
        Start {
            path: path.to_string(),
            label: "load".to_string(),
            forget_last: false,
            freeform: false,
            cash: Default::default(),
            reset: false,
            reset_fences: false,
            scenario: None,
        }
    }
}

/// What a button asks of the game.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Request {
    Open(Start),
    /// Something to tell the player, in a question box.
    Message(String),
}

/// The credits being shown: the page and the clock (ms) at which it changes. Showing the credits
/// leaves it unset, and the first interface update after only sets it; an update that changes a
/// page sets the deadline of the next one.
struct Showing {
    page: usize,
    deadline: Option<u64>,
}

pub struct Menu {
    ini: Config,
    /// The install folder, which a relative `lastfile` is relative to.
    root: PathBuf,
    /// The folder of the settings that are written back; none: they are not.
    user: Option<PathBuf>,
    /// The product version of the executable, for the label at the bottom of the picture.
    version: Option<String>,
    /// The expansion flags (bit 1 and bit 2, the `id` of an `xpac*.cfg`).
    expansions: i32,
    /// The credits pages (layout ids) and the seconds each stays.
    pages: Vec<i32>,
    delay: u32,
    credits: Option<Showing>,
    /// The scenario and freeform lists, built at start-up, and the entry selected in each (an
    /// index; the freeform list shows a line of its own when it is empty).
    scenarios: Vec<Scenario>,
    freeforms: Vec<Freeform>,
    scenario: Option<usize>,
    /// The entry last loaded by describing a row: a description with no row shows its goals (5.3.1
    /// point 4.2).
    loaded: Option<usize>,
    /// The scenario that just ended: the scenario screen shows its win or lose picture, story and
    /// final objectives, with Play off, until a row is described afresh (5.3.1 points 8 and 9).
    ended: Option<Ended>,
    freeform: Option<usize>,
    /// The starting cash of the freeform screen.
    cash: Cash,
    /// What the last button asked of the game, until [`Menu::take_request`].
    request: Option<Request>,
    /// The table of unlocked ids (entity types 10.4): emptied and refilled at each lookup, and each
    /// id the append step lists is marked, whether it has a type or not.
    marked: HashSet<i32>,
    /// A user-made type with a name was loaded and the end of the start-up has not looked yet
    /// (main menu 3.5 point 6.1).
    user_types: bool,
}

/// [`Menu::last_path`] for the settings `ini` of the install folder `root`.
pub(crate) fn last_path(ini: &Config, root: &Path) -> Option<PathBuf> {
    let last = ini_value(ini, "user", "lastfile")?;
    let last = crate::vfs::name_from_bytes(last).trim().replace('\\', "/");
    (!last.is_empty()).then(|| root.join(last))
}

impl Menu {
    pub fn new(
        ini: Config,
        root: &Path,
        user: Option<PathBuf>,
        version: Option<String>,
        expansions: i32,
    ) -> Menu {
        Menu {
            ini,
            root: root.to_path_buf(),
            user,
            version,
            expansions,
            pages: Vec::new(),
            delay: CREDITS_DELAY as u32,
            credits: None,
            scenarios: Vec::new(),
            freeforms: Vec::new(),
            scenario: None,
            loaded: None,
            ended: None,
            freeform: None,
            cash: Cash::from_settings(&Config::default()),
            request: None,
            marked: HashSet::new(),
            user_types: false,
        }
    }

    /// The lists of the scenario and freeform screens, see [`crate::lists`].
    pub fn set_lists(&mut self, scenarios: Vec<Scenario>, freeforms: Vec<Freeform>) {
        (self.scenarios, self.freeforms) = (scenarios, freeforms);
    }

    /// The expansion flags.
    pub(crate) fn expansions(&self) -> i32 {
        self.expansions
    }

    /// A scenario ended (scenarios 5.4, 9.2): its result is written to `[scenario]` when it is
    /// lower than the stored one, and a win appends the types it unlocks to `[user]`
    /// `unlockEntityN` (the types already listed are not listed twice). The lines for the log, and
    /// the ids newly listed.
    pub(crate) fn scenario_ended(&mut self, end: &Ended) -> (Vec<String>, Vec<i32>) {
        let mut log = Vec::new();
        let found = self.scenarios.iter().position(|s| s.file == end.file);
        // A tutorial goes back to the main menu, not to the scenario screen (9.1).
        self.ended = found
            .filter(|_| !crate::scenario::is_tutorial(&end.file))
            .map(|_| end.clone());
        if let Some(i) = found {
            let key = self.scenarios[i].result_key.clone();
            let new = if end.won { 1 } else { 2 };
            if new < lists::result(&self.ini, &key) {
                self.write_back("scenario", &key, &new.to_string());
                log.push(format!("scenario result {key} {new}"));
            }
        }
        let listed = self.unlock(&end.unlocks);
        log.extend(listed.iter().map(|id| format!("scenario unlock {id}")));
        (log, listed)
    }

    /// The `unlock_all_scenarios` cheat (cheats 4.2 C): the result of every scenario becomes 0,
    /// "unlocked by a cheat", a win included. The lines for the log.
    pub(crate) fn unlock_all_scenarios(&mut self) -> Vec<String> {
        let keys: Vec<String> = self
            .scenarios
            .iter()
            .map(|s| s.result_key.clone())
            .collect();
        let mut log = Vec::new();
        for key in keys {
            if lists::result(&self.ini, &key) != 0 {
                self.write_back("scenario", &key, "0");
                log.push(format!("scenario result {key} 0"));
            }
        }
        log
    }

    /// The settings as they are now: the rewards unlocked during this run are in them.
    pub(crate) fn settings(&self) -> &Config {
        &self.ini
    }

    /// The lookup of the recorded rewards at a game load or a scenario start (entity types 10.4):
    /// the table of unlocked ids is emptied and refilled with the recorded ids that `typed` says
    /// have a type. The scan is bounded.
    pub(crate) fn look_up(&mut self, typed: impl Fn(i32) -> bool) {
        let count = ini_whole(&self.ini, "user", "unlockCount").unwrap_or(0);
        self.marked = (0..count.clamp(0, 4096))
            .filter_map(|n| ini_whole(&self.ini, "user", &format!("unlockEntity{n}")))
            .filter(|&id| id > 0 && typed(id))
            .collect();
    }

    /// Appends types to the rewards of `[user] unlockEntityN` (an id already in the table of
    /// unlocked ids is not listed again, an id of 0 or less is skipped). Returns the ids newly
    /// listed.
    pub(crate) fn unlock(&mut self, ids: &[i32]) -> Vec<i32> {
        let mut listed_now = Vec::new();
        // The scan is bounded: a list that long is a hostile file.
        let count = ini_whole(&self.ini, "user", "unlockCount").unwrap_or(0);
        let start = count.clamp(0, 4096);
        let mut n = start;
        for &id in ids.iter().filter(|&&id| id > 0) {
            if self.marked.insert(id) {
                self.write_back("user", &format!("unlockEntity{n}"), &id.to_string());
                listed_now.push(id);
                n += 1;
            }
        }
        if n != start {
            self.write_back("user", "unlockCount", &n.to_string());
        }
        listed_now
    }

    /// The credits pages, see [`credit_pages`].
    pub fn set_credits(&mut self, pages: Vec<i32>, delay: u32) {
        (self.pages, self.delay) = (pages, delay);
    }

    /// The tutorial that starts by itself at the end of the start-up, and the `[UI]` keys that are
    /// set once it started (main menu 3.5 points 1 to 3). Only the first one that applies is tried:
    /// a flag that is not 0 (a missing or unreadable key is 0) means it started already, and an
    /// expansion tutorial needs its expansion.
    pub fn first_tutorial(&self) -> Option<(&'static str, &'static [&'static str])> {
        let todo = |key| ini_whole(&self.ini, "UI", key).unwrap_or(0) == 0;
        if todo("startedFirstTutorial") {
            Some((
                "scenario/scn01a/scn01a.scn",
                &[
                    "startedFirstTutorial",
                    "startedDinoTutorial",
                    "startedAquaTutorial",
                ],
            ))
        } else if todo("startedDinoTutorial") && self.expansions & 1 != 0 {
            Some((
                "scenario/scn19/scn19.scn",
                &["startedDinoTutorial", "startedAquaTutorial"],
            ))
        } else if todo("startedAquaTutorial") && self.expansions & 2 != 0 {
            Some(("scenario/scn27/scn27.scn", &["startedAquaTutorial"]))
        } else {
            None
        }
    }

    /// The catalogue held a user-made type with a name (main menu 3.5 point 6.1).
    pub fn set_user_types(&mut self, found: bool) {
        self.user_types = found;
    }

    /// Whether the warning about user-made types is due, once: the flag of the catalogue is read
    /// and cleared, and `[user] showUserEntityWarning` (a missing, empty or unreadable value is 1)
    /// must not be 0 (main menu 3.5 points 6.2, 6.3).
    pub(crate) fn warning_due(&mut self) -> bool {
        std::mem::take(&mut self.user_types)
            && ini_whole(&self.ini, "user", "showUserEntityWarning").unwrap_or(1) != 0
    }

    /// The plain file a start's path names, if it exists.
    pub(crate) fn file(&self, path: &str) -> Option<PathBuf> {
        find_file(&self.root, path)
    }

    /// Whether the map of a start is a plain file that exists.
    pub(crate) fn has_file(&self, path: &str) -> bool {
        find_file(&self.root, path).is_some()
    }

    fn setting(&self, section: &str, key: &str) -> Option<&[u8]> {
        ini_value(&self.ini, section, key)
    }

    /// Writes `key` of `section` back, to the memory of the menu and to the settings of the user.
    pub(crate) fn write_back(&mut self, section: &str, key: &str, value: &str) {
        self.ini.set(section, key, value);
        if let Some(dir) = &self.user
            && let Err(e) = userdir::save(dir, section, key, value)
        {
            crate::logln!("rustyzoo: warning: {e}");
        }
    }

    /// Shows the main menu: the background of the expansion flags, Continue enabled or not with
    /// its tooltip, Zoo Items disabled, the version label. Returns the lines for the log.
    pub(crate) fn show(&mut self, ui: &mut Interface) -> Vec<String> {
        let mut log = Vec::new();
        self.credits = None;
        ui.show(LAYOUT);
        // The layout lists one picture per combination of the flags; the first is drawn.
        if let Some(i) = ui.tree.find(BACKGROUND) {
            let look = &mut ui.tree.elements[i].look;
            if let Some(&picture) = look.animation.get(self.expansions as usize & 3) {
                look.animation = vec![picture];
            }
        }
        self.check_continue(ui, &mut log);
        // Zoo Items needs the original's download service.
        enable(ui, ZOO_ITEMS, false);
        enable(ui, LOAD, true);
        if let Some(version) = &self.version
            && let Some(i) = ui.tree.find(VERSION)
        {
            ui.tree.elements[i].look.text_id = vec![VERSION_TEXT];
            let text = expand(
                &NoStrings,
                &ui.template(VERSION_TEXT),
                &[Arg::Text(version)],
            );
            ui.set_string(VERSION_TEXT, text);
            log.push(format!("version {version}"));
        }
        ui.touch();
        log
    }

    /// Continue is enabled when `[user] lastfile` names a file: the tooltip names it. Otherwise
    /// the button is grey, `lastfile` is emptied and the tooltip says the game was not saved.
    fn check_continue(&mut self, ui: &mut Interface, log: &mut Vec<String>) {
        let last = self
            .setting("user", "lastfile")
            .map(|v| crate::vfs::name_from_bytes(v).trim().to_string())
            .unwrap_or_default();
        let exists = !last.is_empty() && find_file(&self.root, &last.replace('\\', "/")).is_some();
        let long = ini_whole(&self.ini, "UI", "helpType").is_some_and(|n| n != 0);
        let offset = if long { LONG_HELP } else { 0 };
        let tip = if exists {
            CONTINUE_TIP
        } else {
            NO_CONTINUE_TIP
        };
        if let Some(i) = ui.tree.find(CONTINUE) {
            ui.tree.elements[i].help_id = vec![tip];
        }
        enable(ui, CONTINUE, exists);
        if exists {
            let name = last.rsplit('\\').next().unwrap_or_default();
            let text = expand(
                &NoStrings,
                &ui.template(CONTINUE_TIP + offset),
                &[Arg::Text(name)],
            );
            ui.set_string(CONTINUE_TIP + offset, text);
            log.push(format!("continue enabled {name}"));
        } else {
            if !last.is_empty() {
                self.write_back("user", "lastfile", "");
            }
            log.push("continue disabled".to_string());
        }
    }

    /// `[user] lastfile` as a path: relative to the install folder unless it is absolute, with
    /// the slashes of the system; `None` when it is empty.
    pub(crate) fn last_path(&self) -> Option<PathBuf> {
        last_path(&self.ini, &self.root)
    }

    /// A game was saved to or loaded from `path`: it becomes `[user] lastfile`, the file Continue
    /// opens.
    pub(crate) fn set_last_file(&mut self, path: &str) {
        self.write_back("user", "lastfile", path);
    }

    /// The button `id` was selected: the lines for the log and whether the program ends.
    pub(crate) fn selected(
        &mut self,
        vfs: &Vfs,
        ui: &mut Interface,
        id: i32,
    ) -> (Vec<String>, bool) {
        match id {
            EXIT => (vec!["exit".to_string()], true),
            CREDITS => (self.show_credits(ui), false),
            CONTINUE => (self.continue_game(ui), false),
            _ => (self.pressed(vfs, ui, id), false),
        }
    }

    /// What the last button asked of the game, once.
    pub(crate) fn take_request(&mut self) -> Option<Request> {
        self.request.take()
    }

    /// Continue: the file `[user] lastfile` names is loaded as a saved game; if it cannot be
    /// opened the player is told (main menu 7.2).
    fn continue_game(&mut self, ui: &Interface) -> Vec<String> {
        let last = self
            .setting("user", "lastfile")
            .map(|v| crate::vfs::name_from_bytes(v).trim().to_string())
            .unwrap_or_default();
        if last.is_empty() {
            return Vec::new();
        }
        let path = last.replace('\\', "/");
        self.request = Some(match find_file(&self.root, &path) {
            Some(_) => Request::Open(Start {
                path: path.clone(),
                label: "continue".to_string(),
                forget_last: false,
                freeform: false,
                cash: StartCash::default(),
                reset: false,
                reset_fences: false,
                scenario: None,
            }),
            None => Request::Message(ui.string(CANNOT_OPEN)),
        });
        vec![format!("continue {path}")]
    }

    /// Reads the file of `start` as a saved game: a plain file, not one of the game's resources;
    /// a refusal is a message that says which file and why.
    pub(crate) fn load(
        &self,
        path: &str,
        catalogue: &crate::entity::Catalogue,
    ) -> Result<(Zoo, Money), String> {
        let file = find_file(&self.root, path).ok_or_else(|| format!("{path}: no such file"))?;
        let bytes = std::fs::read(&file).map_err(|e| format!("{path}: {e}"))?;
        Zoo::parse_money_in(&bytes, catalogue).map_err(|e| format!("{path}: {e}"))
    }

    /// A game starts: the menu layouts are hidden (the map view under them is the game's), and
    /// scenarios and freeform maps empty `lastfile`.
    pub(crate) fn hide(&mut self, ui: &mut Interface, forget_last: bool) {
        self.credits = None;
        self.ended = None;
        for id in [LAYOUT, SCENARIO_LAYOUT, FREEFORM_LAYOUT, CREDITS_LAYOUT] {
            if let Some(i) = ui.tree.find(id) {
                ui.tree.hide(i);
            }
        }
        ui.forget_pointer();
        ui.touch();
        if forget_last {
            self.write_back("user", "lastfile", "");
        }
    }

    /// The menu music the settings ask for, started from its beginning.
    pub(crate) fn music(&self) -> Option<Music> {
        Music::from_config(&self.ini)
    }

    /// Shows page `page` of the credits and none of the others: the credits layout shows all its
    /// pages, one over the other. A page with no layout (an expansion that is not there) shows
    /// nothing and keeps its time.
    fn show_page(&mut self, ui: &mut Interface, page: usize, deadline: Option<u64>) -> String {
        for &id in &self.pages {
            if let Some(i) = ui.tree.find(id) {
                ui.tree.elements[i].state |= HIDDEN;
            }
        }
        let id = self.pages[page];
        let shown = ui.show(id);
        self.credits = Some(Showing { page, deadline });
        let empty = if shown { "" } else { " (no layout)" };
        format!("credits page {} layout {id}{empty}", page + 1)
    }

    fn show_credits(&mut self, ui: &mut Interface) -> Vec<String> {
        match self.pages.is_empty() {
            true => Vec::new(),
            false => vec![self.show_page(ui, 0, None)],
        }
    }

    /// An interface update at the clock `now` (ms): the first one after the credits were shown
    /// only sets the deadline, `delay` seconds later. The first update at or after the deadline
    /// replaces the page with the next one and sets the deadline of that one in the same update;
    /// after the last one the credits hide themselves. Credits that were closed (Exit hides the
    /// layout) are over.
    pub(crate) fn update(&mut self, ui: &mut Interface, now: u64) -> Vec<String> {
        let Some(shown) = &mut self.credits else {
            return Vec::new();
        };
        let open = ui
            .tree
            .find(CREDITS_LAYOUT)
            .is_some_and(|i| ui.tree.elements[i].state & HIDDEN == 0);
        if !open {
            self.credits = None;
            return vec!["credits closed".to_string()];
        }
        let delay = u64::from(self.delay) * 1000;
        let Some(deadline) = shown.deadline else {
            shown.deadline = Some(now.saturating_add(delay));
            return Vec::new();
        };
        if now < deadline {
            return Vec::new();
        }
        let next = shown.page + 1;
        if next < self.pages.len() {
            return vec![self.show_page(ui, next, Some(now.saturating_add(delay)))];
        }
        self.credits = None;
        if let Some(i) = ui.tree.find(CREDITS_LAYOUT) {
            ui.tree.hide(i);
        }
        ui.touch();
        vec!["credits end".to_string()]
    }
}

/// The file `path` names (relative to `root`, or absolute), each part matched ignoring letter case
/// as every file of the game is; `None` if there is none.
fn find_file(root: &Path, path: &str) -> Option<PathBuf> {
    let mut found = PathBuf::new();
    for part in Path::new(path).components() {
        if found.as_os_str().is_empty()
            && !matches!(part, Component::RootDir | Component::Prefix(_))
        {
            found.push(root);
        }
        let Component::Normal(name) = part else {
            found.push(part);
            continue;
        };
        let exact = found.join(name);
        found = if exact.exists() {
            exact
        } else {
            std::fs::read_dir(&found)
                .ok()?
                .flatten()
                .find(|e| e.file_name().eq_ignore_ascii_case(name))?
                .path()
        };
    }
    found.is_file().then_some(found)
}

/// Enables or disables the button `id`, which draws grey and takes no click while disabled.
fn enable(ui: &mut Interface, id: i32, on: bool) {
    if let Some(i) = ui.tree.find(id) {
        match on {
            true => ui.tree.elements[i].state &= !DISABLED,
            false => ui.tree.elements[i].state |= DISABLED,
        }
    }
}

#[cfg(test)]
mod tests;
