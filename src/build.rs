//! The map view's current tool and the panels of the building tools: the construction and objects
//! panels, their tabs and item lists, the name and cost of the chosen item (placing 3).
//!
//! A panel is a layout the left bar's buttons show and hide; [`Build::sync`] notices which one is
//! shown, fills its list and chooses an item, and notices when it is hidden again (its close
//! button, the left bar, Escape, the right button). The item chosen is the tool: the type the
//! map view will place. Every change tells one `tool ...` line.

mod choices;
mod fill;
mod items;
mod panel;
pub mod terrain;

use crate::avail::Availability;
use crate::config::{Config, to_float, to_int};
use crate::entity::{Catalogue, EntityType};
use crate::money::{SYMBOL, Symbol};
use crate::month::HELICOPTER_BASE;
use crate::place::unit::{is_unit, price};
use crate::place::{Class, Leg, MIDDLE, fence_run, path_run, side};
use crate::scenario::{Avail, Which};
use crate::staff;
use crate::terrain::Mode;
use crate::text::format::whole_units;
use crate::text::to_cp1252;
use crate::ui::interface::Interface;
use crate::ui::layout::{Expansion, HIDDEN, Picture, SELECTED};
use crate::ui::widgets::Row;
use crate::vfs::Vfs;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use items::*;
pub(crate) use items::{
    cost, drt_base, icons, infoimg, number, plain, preferred_object, unit_text,
};
use panel::*;

/// The expansions a type can be a member of, by selector value minus 1 (the entry ids of
/// research 3.5: base game 1, Dinosaur Digs 2, Marine Mania 3), with their bit in a [`Filter`]'s
/// `on`: the base game is bit 4, the others are those of [`crate::ui::layout::installed_expansions`].
const EXPANSIONS: [(&str, i32); 3] = [("zoo", 4), ("dinosaur", 1), ("aqua", 2)];
/// The selector's value on its last row, Mods (not in the original, the enhanced profile only): the
/// types the mods in use bring. No expansion has it, so an install without the mods, the faithful
/// profile and the original hold it as All.
pub(crate) const MODS: i32 = EXPANSIONS.len() as i32 + 1;
/// The string of that row: no library has it, so its number is far above theirs.
const MODS_ROW: i32 = 1_100_000_006;
/// The tooltip of the title that switches between All and Mods in an install without expansions.
const TIP: (&str, &str) = (
    "Click to show everything or only what comes from mods",
    "Cliquez pour tout afficher ou seulement ce qui vient des mods",
);
/// The string of "All", the selector's first row and its text while nothing is chosen.
const ALL: i32 = 22900;
/// The selector's layout and its list.
const SELECTOR: i32 = 152;
pub(crate) const SELECTOR_LIST: i32 = 22900;
pub(crate) const CONSTRUCTION: i32 = 8;
pub(crate) const OBJECTS: i32 = 4;
pub(crate) const ADOPT: i32 = 3;
pub(crate) const HIRE: i32 = 10;
/// The developer panel's layout (cheats 7.1), shown by the hidden button of the game screen.
pub(crate) const DEVELOPER: i32 = 34;
/// Its two labels: the one over the name (string 2044) and the one over the cash field.
const DEV_LABELS: [i32; 2] = [5009, 5011];
const DEV_NAME_LABEL: i32 = 2044;
/// The Hire panel's title (string 3697) and the text of the duties of the chosen staff type
/// (unit placing 4.1; its salary goes to the panel's cost text).
const HIRE_TITLE: i32 = 3697;
const HIRE_DUTIES: i32 = 3613;
const PANEL_COUNT: usize = 5;
/// The position of the Hire panel in [`PANELS`].
const HIRE_PANEL: usize = 3;
/// The position of the developer panel in [`PANELS`].
const DEV_PANEL: usize = 4;
/// The position of the Adopt panel in [`PANELS`].
const ADOPT_PANEL: usize = 2;
/// The string of the Animals tab's sub-title while the expansion selector is on All.
const CREATURES: i32 = 2025;
/// The Animals tab's sub-title on Dinosaur Digs (unit placing 3.2).
const DINOSAURS: i32 = 2024;
/// The preferred object's picture and its border on the Adopt panel.
const PREFERRED: (i32, i32) = (2060, 2070);
/// The capacity label and number of a shelter on the Adopt panel.
const CAPACITY: [i32; 2] = [2090, 2091];
/// The bulldozer button of the left bar.
pub(crate) const BULLDOZER: i32 = 1028;
/// A bulldozer press becomes an area drag when the pointer moves more than this many pixels.
const SWEEP_PIXELS: i64 = 16;
/// The `cHabitat` and `cLocation` of a type that has none, and the habitat of one that has no good one.
const NO_HABITAT: f32 = 9410.0;
const BAD_HABITAT: f32 = 9414.0;

/// A drag: the tile of the press, the mode of the first leg of a path and the side of a fence
/// chosen at the press, which the whole run keeps.
struct Drag {
    start: (i32, i32),
    leg: Option<Leg>,
    side: Option<u32>,
    /// The last computation: the world point, its tile and height step, and the pieces it gave.
    last: Option<Last>,
}

/// A bulldozer press: the tile and the window point it went down at, and the last tile the
/// pointer was on.
struct Sweep {
    start: (i32, i32),
    pixel: (i32, i32),
    last: (i32, i32),
}

/// What the last computation of a run kept (placing 6.2 item 2).
struct Last {
    point: (i64, i64),
    tile: (i64, i64),
    step: i32,
    points: Vec<(i64, i64)>,
}

/// What the player has done in the panels.
pub(crate) struct Build {
    /// The expansions installed (a mask).
    expansions: i32,
    /// The rows of the selector after All, and its value: 0 for All, else the entry id plus 1 of
    /// one of them (a value with no row is held as 0).
    entries: Vec<Expansion>,
    selector: i32,
    /// The types the mods in use bring, as positions in the catalogue: none when none of them can
    /// be bought.
    mods: HashSet<usize>,
    /// The expansion entries a scenario disables (research 3.5): all, base game, Dinosaur Digs,
    /// Marine Mania.
    off: [bool; 4],
    /// The selector's list was filled.
    rowed: bool,
    /// The open list has taken the focus.
    taken: bool,
    /// Which types the lists show (entity types 10.4).
    avail: Availability,
    /// The panel shown, a position in [`PANELS`].
    open: Option<usize>,
    /// The types of the open tab, in the order of its list.
    list: Vec<usize>,
    /// The item each tab remembers (a type), by panel and tab.
    chosen: [[Option<usize>; 4]; PANEL_COUNT],
    /// The type that is the tool, if one is.
    held: Option<usize>,
    /// The rotation step of each panel (placing 4.4).
    step: [usize; PANEL_COUNT],
    /// The rotation step of the pending object: its panel's step, until a placement of a type
    /// that turns by itself advances it.
    turn: usize,
    /// The tab (a position in `tabs`) that `list` was built for.
    listed: Option<usize>,
    /// The first row each tab's list showed last, by panel and tab (placing 3.4).
    tops: [[usize; 4]; PANEL_COUNT],
    /// The mode of the terrain tab that is selected while the construction panel is open: that
    /// tab is the map view's tool.
    terrain: Option<Mode>,
    /// The picture of each `cLocation` and `cHabitat` value: its animation, from `ui/infoimg.cfg`;
    /// read when first needed.
    infoimg: Option<HashMap<i32, String>>,
    /// A path or fence drag in progress (placing 6.2).
    drag: Option<Drag>,
    /// The bulldozer is the tool (the bulldozer button is selected), and the press it holds.
    bulldozer: bool,
    sweep: Option<Sweep>,
    /// How many exhibits the zoo has: the gate button is enabled while there is one.
    exhibits: usize,
    /// The gate button is selected: "place a gate" is the tool (placing 6.4).
    gate: bool,
    /// The game's month is October (the half price of the dinosaur expansion's animals).
    october: bool,
    /// The Hire panel lists the male staff (unit placing 4.3).
    hire_male: bool,
    /// The staff and building types chosen since the last [`Build::take_made`]: each is a pending
    /// staff member made (staff 4.2) or a pending building (its random use time, guest buildings
    /// 10.1).
    made: Vec<usize>,
    /// The Hire panel was closed, and the Adopt list was emptied in full (closed, a tab or the
    /// expansion changed), since the last [`Build::take_ended`]: the facts plaques follow (unit
    /// placing 17.2 points 11 and 12).
    hire_closed: bool,
    adopt_emptied: bool,
    /// The row the developer list remembers, and the cash its field shows when a row is chosen.
    dev_row: usize,
    cash: f32,
}

impl Build {
    /// The state at the start of a game on an install with these `expansions` (a mask).
    pub(crate) fn new(expansions: i32) -> Build {
        Build {
            expansions,
            entries: Vec::new(),
            selector: 0,
            mods: HashSet::new(),
            off: [false; 4],
            rowed: false,
            taken: false,
            avail: Availability::default(),
            open: None,
            list: Vec::new(),
            chosen: [[None; 4]; PANEL_COUNT],
            held: None,
            step: [0; PANEL_COUNT],
            turn: 0,
            listed: None,
            tops: [[0; 4]; PANEL_COUNT],
            terrain: None,
            infoimg: None,
            drag: None,
            bulldozer: false,
            sweep: None,
            exhibits: 0,
            gate: false,
            october: false,
            hire_male: false,
            made: Vec::new(),
            hire_closed: false,
            adopt_emptied: false,
            dev_row: 0,
            cash: 0.0,
        }
    }

    /// Whether the Hire panel was closed and whether the Adopt list was emptied in full since the
    /// last call.
    pub(crate) fn take_ended(&mut self) -> (bool, bool) {
        let ended = (self.hire_closed, self.adopt_emptied);
        (self.hire_closed, self.adopt_emptied) = (false, false);
        ended
    }

    /// The Adopt list is emptied in full when its panel closes, a tab is released or the
    /// expansion or an availability changes; the sex and rotate buttons keep the pending unit.
    pub(super) fn emptied(&mut self, p: usize) {
        self.adopt_emptied |= p == ADOPT_PANEL;
    }

    /// Makes the panel `p` the open one without showing it: the next [`Build::sync`] closes it.
    #[cfg(test)]
    pub(crate) fn open_hidden(&mut self, p: usize) {
        self.open = Some(p);
    }

    /// The staff and building types chosen since the last call, in order: the app creates a
    /// pending object for each.
    pub(crate) fn take_made(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.made)
    }

    /// Applies the rewards of the ini file after a load or a start (entity types 10.4).
    pub(crate) fn unlocked(mut self, cat: &Catalogue, ini: &Config) -> Build {
        self.avail.unlock(cat, ini);
        self
    }

    /// The selector has the rows of `entries` (those of the three known expansions) and the value
    /// a file stored (zoo format 9.2).
    pub(crate) fn with_selector(mut self, entries: Vec<Expansion>, stored: u32) -> Build {
        entries
            .into_iter()
            .filter(|e| (0..EXPANSIONS.len() as i32).contains(&e.id))
            .for_each(|e| self.entries.push(e));
        if !self.mods.is_empty() {
            self.entries.push(Expansion {
                id: MODS - 1,
                list: MODS_ROW,
            });
        }
        self.set(i32::try_from(stored).unwrap_or(0));
        self
    }

    /// The zoo's cash, which the developer list shows for a chosen row.
    pub(crate) fn set_cash(&mut self, cash: f32) {
        self.cash = cash;
    }

    /// The month of the game's date, 1 to 12.
    pub(crate) fn set_month(&mut self, month: u32) {
        self.october = month == 10;
    }

    /// Whether the game's month is October.
    pub(crate) fn october(&self) -> bool {
        self.october
    }

    /// The zoo has `n` exhibits at the start of a game.
    pub(crate) fn with_exhibits(mut self, n: usize) -> Build {
        self.exhibits = n;
        self
    }

    /// The zoo has `n` exhibits now: the gate button is enabled while there is one, and the gate
    /// tool ends with the last one (placing 6.4).
    pub(crate) fn set_exhibits(&mut self, ui: &mut Interface, n: usize, log: &mut Vec<String>) {
        self.exhibits = n;
        if n == 0 {
            self.stop_gate(ui, log);
        }
        if let Some((gate, _)) = PANELS[0].gate {
            ui.set_enabled(gate, n > 0);
        }
    }

    /// Whether the gate tool is the tool.
    pub(crate) fn gating(&self) -> bool {
        self.gate
    }

    /// The gate tool ends: its button is released.
    fn stop_gate(&mut self, ui: &mut Interface, log: &mut Vec<String>) {
        if std::mem::take(&mut self.gate) {
            if let Some((gate, _)) = PANELS[0].gate {
                ui.set_button(gate, false, true);
            }
            log.push("tool gate off".into());
        }
    }

    /// The gate button was pressed or released: noticed from its state, the gate tool becomes
    /// the tool, which clears the item of the panel and the bulldozer, and a second press ends
    /// it (placing 6.4).
    fn notice_gate(&mut self, ui: &mut Interface, log: &mut Vec<String>) {
        let Some((button, _)) = PANELS[0].gate else {
            return;
        };
        let on = ui
            .tree
            .find(button)
            .is_some_and(|i| ui.tree.elements[i].state & SELECTED != 0);
        if on == self.gate {
            return;
        }
        self.gate = on;
        if !on {
            return log.push("tool gate off".into());
        }
        self.drag = None;
        self.stop_bulldozer(ui, log);
        let held = self.held.take().is_some();
        if let Some(p) = self.open {
            if held {
                ui.select_item(PANELS[p].list, None);
            }
            Self::no_item(ui, &PANELS[p]);
        }
        log.push("tool gate on".into());
    }

    /// Whether the bulldozer is the tool.
    pub(crate) fn bulldozing(&self) -> bool {
        self.bulldozer
    }

    /// The left button went down on the map with the bulldozer as the tool, at the window point
    /// `pixel`, on `tile` (none off the map).
    pub(crate) fn sweep_press(&mut self, tile: Option<(u32, u32)>, pixel: (i32, i32)) {
        let tile = tile.and_then(|(x, y)| Some((i32::try_from(x).ok()?, i32::try_from(y).ok()?)));
        self.sweep = tile.filter(|_| self.bulldozer).map(|start| Sweep {
            start,
            pixel,
            last: start,
        });
    }

    /// The rectangle of tiles (the press tile and the one under the pointer, both included) while
    /// the press is an area drag: the pointer left the press tile or is more than 16 pixels from
    /// the press point on an axis; back on the press tile within 16 pixels on both it is a click
    /// again. A pointer
    /// off the map keeps the last tile it was on. `None` without a press or in a click.
    pub(crate) fn sweep_area(
        &mut self,
        tile: Option<(i32, i32)>,
        pixel: (i32, i32),
    ) -> Option<((i32, i32), (i32, i32))> {
        let sweep = self.sweep.as_mut()?;
        sweep.last = tile.unwrap_or(sweep.last);
        let (dx, dy) = (
            i64::from(pixel.0) - i64::from(sweep.pixel.0),
            i64::from(pixel.1) - i64::from(sweep.pixel.1),
        );
        let far = dx.abs() > SWEEP_PIXELS || dy.abs() > SWEEP_PIXELS;
        (sweep.last != sweep.start || far).then_some((sweep.start, sweep.last))
    }

    /// The bulldozer press is over: released, or dropped with the tool.
    pub(crate) fn end_sweep(&mut self) {
        self.sweep = None;
    }

    /// The bulldozer stops being the tool: its button is released and a held press dropped.
    fn stop_bulldozer(&mut self, ui: &mut Interface, log: &mut Vec<String>) {
        if std::mem::take(&mut self.bulldozer) {
            ui.set_button(BULLDOZER, false, true);
            log.push("tool bulldozer off".into());
        }
        self.sweep = None;
    }

    /// The bulldozer button was pressed or released: noticed from its state, the bulldozer
    /// becomes the tool, which clears the item (and the terrain tab) of the open panel, and a
    /// second press ends it (placing 7.1).
    fn notice_bulldozer(&mut self, ui: &mut Interface, log: &mut Vec<String>) {
        let on = ui
            .tree
            .find(BULLDOZER)
            .is_some_and(|i| ui.tree.elements[i].state & SELECTED != 0);
        if on == self.bulldozer {
            return;
        }
        self.bulldozer = on;
        self.sweep = None;
        if !on {
            return log.push("tool bulldozer off".into());
        }
        self.drag = None;
        self.stop_gate(ui, log);
        if let Some(p) = self.open {
            if self.terrain.take().is_some() {
                terrain::hide(ui);
            }
            if self.held.take().is_some() {
                ui.select_item(PANELS[p].list, None);
            }
            Self::no_item(ui, &PANELS[p]);
        }
        log.push("tool bulldozer on".into());
    }

    /// The left button went down on `tile` of the map, at the world point `point`: with a path or
    /// a fence as the tool, the tile starts a drag, and a fence keeps the side of the point
    /// (placing 6.2 item 1).
    pub(crate) fn press(&mut self, cat: &Catalogue, tile: Option<(u32, u32)>, point: (i64, i64)) {
        let class = self.held.and_then(|ty| cat.types.get(ty)).map(Class::of);
        let tile = tile.and_then(|(x, y)| Some((i32::try_from(x).ok()?, i32::try_from(y).ok()?)));
        let side = (class == Some(Class::Fence))
            .then(|| side(point.0.rem_euclid(64) as i32, point.1.rem_euclid(64) as i32));
        self.drag = tile
            .filter(|_| matches!(class, Some(Class::Path | Class::Fence)))
            .map(|start| Drag {
                start,
                leg: None,
                side,
                last: None,
            });
    }

    /// Whether a path or fence drag is in progress.
    pub(crate) fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// The world points of the pieces of the drag if the mouse is at `point` (height `z`, on tile
    /// `cell`) now, the start first: the middle of each tile of a path, the middle of the side of
    /// each piece of a fence; none without a drag. The run is computed again only when the tile or
    /// the height step (`z / 16`) changes or the point is more than 16 world units from the last
    /// computation (in y, and in x for a fence; placing 6.2 item 2); otherwise the last run stays,
    /// and so does the last point.
    pub(crate) fn run(&mut self, cell: (i32, i32), point: (i64, i64), z: i32) -> Vec<(i64, i64)> {
        let Some(drag) = &mut self.drag else {
            return Vec::new();
        };
        let tile = (i64::from(cell.0), i64::from(cell.1));
        if let Some(last) = &drag.last
            && last.tile == tile
            && last.step == z / 16
            && last.point.1.abs_diff(point.1) <= 16
            && (drag.side.is_none() || last.point.0.abs_diff(point.0) <= 16)
        {
            return last.points.clone();
        }
        let at = |(x, y): (i32, i32), (dx, dy): (i32, i32)| {
            (
                i64::from(x) * 64 + i64::from(dx),
                i64::from(y) * 64 + i64::from(dy),
            )
        };
        let points: Vec<(i64, i64)> = match drag.side {
            Some(first) => fence_run(drag.start, first, point)
                .into_iter()
                .map(|(t, s)| at(t, MIDDLE[s as usize / 2]))
                .collect(),
            None => path_run(drag.start, cell, &mut drag.leg)
                .into_iter()
                .map(|t| at(t, (32, 32)))
                .collect(),
        };
        drag.last = Some(Last {
            point,
            tile,
            step: z / 16,
            points: points.clone(),
        });
        points
    }

    /// The drag is over: released, or dropped with the tool.
    pub(crate) fn end_drag(&mut self) {
        self.drag = None;
    }

    /// A game was opened: the panels reopen on their first tab (placing 3.5). The reset writes no
    /// enabled flag: a disabled first tab gives the next enabled one, and the sex buttons are left
    /// as they are, grey in a trial and pressed as the last game left them (unit placing 3.2).
    pub(crate) fn first_tabs(ui: &mut Interface) {
        for panel in &PANELS {
            Self::first_tab(ui, panel);
        }
    }

    fn first_tab(ui: &mut Interface, panel: &Panel) {
        let tabs: Vec<i32> = panel.tabs.iter().chain(panel.other_tabs).copied().collect();
        let first = tabs.iter().position(|&t| ui.is_enabled(t)).unwrap_or(0);
        for (n, &tab) in tabs.iter().enumerate() {
            ui.set_selected(tab, n == first);
        }
    }

    /// The type that is the tool: an index into the catalogue.
    pub(crate) fn tool(&self) -> Option<usize> {
        self.held
    }

    /// Makes the type `ty` (a position in the catalogue) the tool, as a test needs it without
    /// the panels.
    #[cfg(test)]
    pub(crate) fn hold(&mut self, ty: usize) {
        self.held = Some(ty);
    }

    /// The catalogue positions the chosen tab lists, in its order, as a test looks for an item.
    #[cfg(test)]
    pub(crate) fn listed(&self) -> &[usize] {
        &self.list
    }

    /// The staff type `ty` makes a pending staff member without a choice in the panels: the new
    /// pending unit of the same item after a hire (unit placing 7.1 step 6), or a test.
    pub(crate) fn chose(&mut self, ty: usize) {
        self.made.push(ty);
    }

    /// The rotation step of the pending object, 0 to 3 (placing 4.4).
    pub(crate) fn step(&self) -> usize {
        self.turn
    }

    /// An object of the type was placed: a type with `cAutoRotate` turns by one step, so that a
    /// row of trees does not look cloned (placing 4.4). Whether it did.
    pub(crate) fn placed(&mut self, ty: &EntityType) -> bool {
        let turns = number(ty, "cAutoRotate") == Some(1.0);
        if turns {
            self.turn = (self.turn + 1) % 4;
        }
        turns
    }

    /// The mode of the terrain tab that is the tool, if one is.
    pub(crate) fn terrain_mode(&self) -> Option<Mode> {
        self.terrain
    }

    /// Hides every tool panel: the next [`Build::sync`] closes the open one and drops its tool.
    pub(crate) fn hide_panels(ui: &mut Interface) {
        for panel in &PANELS {
            ui.set_hidden(panel.layout, true);
        }
    }

    /// Notices that a panel was shown or hidden since the last call, and acts on it.
    pub fn sync(&mut self, ui: &mut Interface, vfs: &Vfs, cat: &Catalogue, log: &mut Vec<String>) {
        if !std::mem::replace(&mut self.rowed, true) {
            self.fill_selector(ui, vfs);
        }
        self.watch_selector(ui);
        self.notice_bulldozer(ui, log);
        self.notice_gate(ui, log);
        let visible = |p: usize| {
            ui.tree
                .find(PANELS[p].layout)
                .is_some_and(|i| ui.tree.elements[i].state & HIDDEN == 0)
        };
        // A panel shown while another is open takes its place.
        let shown = (0..PANEL_COUNT)
            .find(|&p| visible(p) && Some(p) != self.open)
            .or(self.open.filter(|&p| visible(p)));
        if shown == self.open {
            return;
        }
        if let Some(old) = self.open {
            self.close(ui, old, log);
        }
        if let Some(new) = shown {
            self.open = Some(new);
            log.push(format!("tool panel {}", PANELS[new].name));
            self.fill(ui, vfs, cat, new, log);
        }
    }

    /// The panel `p` is closed: hidden, its left bar button released, no tool.
    fn close(&mut self, ui: &mut Interface, p: usize, log: &mut Vec<String>) {
        self.remember_top(ui, p);
        self.listed = None;
        self.hire_closed |= p == HIRE_PANEL;
        self.emptied(p);
        if let Some(i) = ui.tree.find(PANELS[p].layout) {
            ui.tree.hide(i);
        }
        ui.set_button(PANELS[p].bar, false, true);
        ui.touch();
        self.close_selector(ui);
        self.stop_gate(ui, log);
        if p == DEV_PANEL {
            ui.set_items(PANELS[p].list, &[]);
            Self::release(ui, &PANELS[p]);
        }
        (self.open, self.held, self.terrain, self.drag) = (None, None, None, None);
        log.push("tool panel none".into());
    }

    /// Escape or the right button drops the tool and clears the list selection; the next one
    /// closes the panel (input 4.6 steps 7 and 10). Whether it did something.
    #[cfg(test)]
    pub(crate) fn cancel(&mut self, ui: &mut Interface, log: &mut Vec<String>) -> bool {
        self.cancel_modes(ui, log) || self.cancel_held(ui, log)
    }

    /// The tool modes of the cancel cascade (input 4.6 steps 2 to 5): the bulldozer, the gate
    /// placement, then the terrain editing. Whether one was left.
    pub(crate) fn cancel_modes(&mut self, ui: &mut Interface, log: &mut Vec<String>) -> bool {
        if self.bulldozer {
            self.stop_bulldozer(ui, log);
            log.push("tool drop".into());
            return true;
        }
        if self.gate {
            self.stop_gate(ui, log);
            log.push("tool drop".into());
            return true;
        }
        if self.open.is_some() {
            self.drag = None;
            if self.terrain.take().is_some() {
                terrain::hide(ui);
                log.push("tool drop".into());
                return true;
            }
        }
        false
    }

    /// The held item of the cancel cascade (input 4.6 step 7): dropped, or the open panel closed
    /// when none is held. Whether a panel was open.
    pub(crate) fn cancel_held(&mut self, ui: &mut Interface, log: &mut Vec<String>) -> bool {
        let Some(p) = self.open else { return false };
        match self.held.take() {
            Some(_) => {
                ui.select_item(PANELS[p].list, None);
                // The Adopt list's own release hides the details (unit placing 3.3 item 9); the
                // rotate buttons follow the tab.
                if matches!(PANELS[p].layout, ADOPT | DEVELOPER) {
                    Self::release(ui, &PANELS[p]);
                }
                log.push("tool drop".into());
            }
            None => self.close(ui, p, log),
        }
        true
    }

    /// A button of the interface was released as selected: a tab, a rotate button or an item.
    pub(crate) fn selected(
        &mut self,
        ui: &mut Interface,
        vfs: &Vfs,
        cat: &Catalogue,
        id: i32,
        log: &mut Vec<String>,
    ) {
        let Some(p) = self.open else { return };
        let panel = &PANELS[p];
        if self.switches(ui, p, id) {
            self.pick_row(ui, vfs, cat, i32::from(self.value() == 0), log);
        } else if panel.tabs.contains(&id)
            || panel.other_tabs.contains(&id)
            || panel.sexes.contains(&id)
        {
            if !panel.sexes.contains(&id) {
                self.emptied(p);
            }
            self.fill(ui, vfs, cat, p, log);
        } else if let Some(turn) = panel.rotate.iter().position(|&r| r == id) {
            self.step[p] = (self.step[p] + if turn == 0 { 3 } else { 1 }) % 4;
            log.push(format!("tool rotate {} {}", panel.name, self.step[p]));
            self.fill(ui, vfs, cat, p, log);
        } else if let Some(at) = ui.item_of(panel.list, id) {
            match p {
                DEV_PANEL => self.choose_developer(ui, cat, at, log),
                _ => self.choose(ui, vfs, cat, p, at, log),
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
