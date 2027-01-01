//! The building panels (information panels 3, 4.1; guest buildings 7.2, 10.3): the charging panel
//! with the price field, its up and down buttons, the income, upkeep and profit since the
//! building was built and per month, the guests and the items sold, and the panel of a building
//! that charges nothing, with the guests and the upkeep; both show the type's information image
//! and the building's name; the sell button is on for every building and the pick-up button shows
//! for a moveable type only. A type with `cHideCommerceInfo` has nothing filled below the price.
//! Both panels are refreshed every 5 s of the interface clock while shown and the game runs; the
//! clock's refresh of the other one writes its figures only (guests, months open, monthly upkeep),
//! not the name, the picture, the buttons or the tabs.
//!
//! [`Panel`] holds the selected building and the clock; [`Panel::refresh`] writes the layout from
//! the world and returns the `panel` log line when what it shows changed. The tank filter's panel
//! is a third layout of the same [`Panel`], written by [`filter`]; the colour tab is [`colour`].

mod colour;
mod filter;

pub(crate) use colour::{
    BUTTONS as COLOUR_BUTTONS, LAYOUT as COLOURS, PALETTE, SWATCHES, is_colour,
};
pub(crate) use filter::{LAYOUT as FILTER, NAME as FILTER_NAME, SELL as FILTER_SELL};

use crate::building::{Kind, Live, moveable, upgrade};
use crate::config::to_double;
use crate::entity::{Catalogue, EntityType};
use crate::exhibit::members::type_at;
use crate::money::{SYMBOL, Symbol};
use crate::month::upkeep_of;
use crate::panel::exhibit::Clock;
use crate::text::format;
use crate::text::to_cp1252;
use crate::timing::DAY_MS;
use crate::ui::interface::Interface;
use crate::vfs::Vfs;
use crate::world::World;

/// The layout of a charging building and of another one.
pub(crate) const CHARGING: i32 = 21;
pub(crate) const PLAIN: i32 = 20;
/// The up and down buttons of the price, and the tab buttons of each panel (each forces a
/// refresh).
pub(crate) const UP: i32 = 4557;
pub(crate) const DOWN: i32 = 4556;
pub(crate) const TABS: [i32; 6] = [4575, 4576, 4577, 4675, 4678, 4677];
/// The period of the interface clock between two refreshes of a building panel (ms; guest
/// buildings 10.3).
pub(crate) const PERIOD: u64 = 5000;
/// The period of the filter panel's refresh (information panels 18.5).
pub(crate) const FILTER_PERIOD: u64 = 1000;

/// The elements of the charging panel.
pub(crate) const NAME: i32 = 4502;
const PICTURE: i32 = 4550;
pub(crate) const PRICE: i32 = 4555;
pub(crate) const SELL: i32 = 4516;
pub(crate) const PICK_UP: i32 = 4580;
/// Income, upkeep and profit since construction, and per month.
const TOTALS: [i32; 3] = [4531, 4533, 4535];
const MONTHLY: [i32; 3] = [4559, 4561, 4591];
const MONTHS: i32 = 4573;
/// The guests last month, this month and since construction. The shipped layout of the charging
/// panel has none of them; the other one has its own.
const GUESTS: [i32; 3] = [4563, 4565, 4592];
const ITEMS: [i32; 5] = [4567, 4568, 4569, 4570, 4571];
/// The group of the item icons and its label, hidden when the type sells nothing (10.3).
const ITEMS_GROUP: i32 = 4512;
/// The elements of the panel of a building that charges nothing: the guests last month, this
/// month and since construction, and the months open; the layout of the full game also has an
/// upkeep field.
pub(crate) const PLAIN_NAME: i32 = 4602;
const PLAIN_PICTURE: i32 = 4650;
pub(crate) const PLAIN_SELL: i32 = 4616;
const PLAIN_GUESTS: [i32; 3] = [4664, 4666, 4662];
const PLAIN_MONTHS: i32 = 4668;
const PLAIN_UPKEEP: i32 = 4696;
/// The Programs tab of that panel (research 6.3): its tab button, the five upgrade buttons, the
/// upkeep field, and the adult and child bonus, each with its label and icon.
const PROGRAMS_TAB: i32 = 4678;
pub(crate) const UPGRADES: [i32; 5] = [4631, 4632, 4633, 4634, 4635];
const UPGRADE_UPKEEP: i32 = 4642;
const BONUS: [[i32; 3]; 2] = [[4644, 4643, 4647], [4646, 4645, 4648]];

/// The title of the other panel, whose `textid` list holds one text for each title, and its tabs
/// (status, colour, programs), hidden with the sell button for a type with `cHideRegularInfo`.
const PLAIN_TITLE: i32 = 4620;
const PLAIN_TABS: [i32; 3] = [4675, 4677, PROGRAMS_TAB];

/// The status and finance tab buttons, hidden when the type hides its commerce info.
const HIDDEN_TABS: [i32; 2] = [4575, 4576];

/// The name of the animation of the panel's picture, `cInfoImageName` of the type: none if the type
/// names none.
fn info_image(ty: &EntityType) -> Option<String> {
    let value = ty
        .config
        .as_deref()?
        .section("Characteristics/Strings")?
        .get("cInfoImageName")?;
    let name = crate::vfs::name_from_bytes(value.trim_ascii());
    (!name.is_empty()).then_some(name)
}

/// The months a building has been open at game time `now` when it was built at `built` (ms):
/// `(d + 29) / 30` (the ceiling of `d / 30`) for `d` whole days, at least 1 (guest buildings 10.3).
pub(crate) fn months(built: i64, now: i64) -> i64 {
    let days = now.saturating_sub(built) / DAY_MS as i64;
    ((days.max(0) + 29) / 30).max(1)
}

/// The figures the charging panel shows (guest buildings 10.3): income, upkeep and profit since
/// construction, the first two cut toward zero and the profit their difference, and the same
/// per month (whole division).
pub(crate) fn figures(live: &Live, months: i64) -> ([i64; 3], [i64; 3]) {
    let (income, upkeep) = (
        f64::from(live.income[2]) as i64,
        f64::from(live.upkeep) as i64,
    );
    let total = [income, upkeep, income.saturating_sub(upkeep)];
    (total, total.map(|v| v / months))
}

/// The number the player typed into the price field (guest buildings 7.2): the first currency
/// `symbol` and then the first money group separator `group` (the host's, in the field's code
/// page) cut out, the rest read as `atof` does. A non-empty `decimal` (the Enhanced profile) is
/// then read as a decimal point, like the comma ([`read`]).
pub(crate) fn typed(text: &[u8], symbol: &[u8], group: &[u8], decimal: &[u8]) -> f64 {
    let mut text = text.to_vec();
    let cut = |text: &mut Vec<u8>, part: &[u8]| {
        if let Some(at) = text.windows(part.len()).position(|w| w == part) {
            text.drain(at..at + part.len());
        }
    };
    if !symbol.is_empty() {
        cut(&mut text, symbol);
    }
    read(&text, decimal, |t| {
        if !group.is_empty() {
            cut(t, group);
        }
    })
}

/// Reads `text` (its symbol already cut) after `group` cut the group marks. With a non-empty
/// `decimal` (the Enhanced profile) a last "," or "." followed by 1 or 2 digits is the decimal
/// mark on every host, decided before the group cut; followed by 3 digits it is a group mark.
pub(crate) fn read(text: &[u8], decimal: &[u8], group: impl Fn(&mut Vec<u8>)) -> f64 {
    let mut t = text.to_vec();
    if !decimal.is_empty()
        && let Some(at) = t.iter().rposition(|&b| b == b',' || b == b'.')
    {
        match t[at + 1..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count()
        {
            1 | 2 => {
                let tail = t.split_off(at + 1);
                t.pop();
                group(&mut t);
                t = point(&t, decimal);
                t.push(b'.');
                t.extend(tail);
                return to_double(&t);
            }
            3 => {
                t.remove(at);
            }
            _ => {}
        }
    }
    group(&mut t);
    to_double(&point(&t, decimal))
}

/// `text` with the host `decimal` mark and every comma turned into a point, for the Enhanced
/// profile (the original reads the C locale: "12,50" is 12); `decimal` empty leaves it alone.
pub(crate) fn point(text: &[u8], decimal: &[u8]) -> Vec<u8> {
    if decimal.is_empty() {
        return text.to_vec();
    }
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if text[i..].starts_with(decimal) {
            out.push(b'.');
            i += decimal.len();
        } else {
            out.push(if text[i] == b',' { b'.' } else { text[i] });
            i += 1;
        }
    }
    out
}

/// The decimal mark a typed amount may use: the host's in the Enhanced profile, none otherwise.
pub(crate) fn decimal(fixes: bool) -> Vec<u8> {
    if fixes {
        to_cp1252(format::money_decimal())
    } else {
        Vec::new()
    }
}

/// The selected building and the refresh clock.
#[derive(Debug, Default)]
pub(crate) struct Panel {
    /// The selected building, by entity id, and the layout of its panel.
    pub selected: Option<u32>,
    pub layout: i32,
    pub clock: Clock,
    /// Just selected: the next refresh also sets the name field and the buttons.
    fresh: bool,
    /// The next refresh of the other panel is the clock's: its figures only.
    pub clocked: bool,
    told: String,
    /// The part of the log line the tabs gave at the last full refresh of the other panel.
    tabs_told: String,
    /// The colour group whose palette is open (guest buildings 20 point 4).
    choosing: Option<usize>,
}

impl Panel {
    /// Selects the building with entity id `id`, shown in `layout`: the panel is filled at once.
    pub(crate) fn select(&mut self, id: u32, layout: i32) {
        self.selected = Some(id);
        self.layout = layout;
        self.fresh = true;
        self.clock.force = true;
        self.told.clear();
        self.choosing = None;
    }

    /// Fills the panel again from the start: the name field shows the building's name.
    pub(crate) fn reselect(&mut self) {
        if let Some(id) = self.selected {
            self.select(id, self.layout);
        }
    }

    pub(crate) fn deselect(&mut self) {
        self.selected = None;
        self.told.clear();
    }

    /// Writes the panel for the selected building at game time `now` (ms) and returns the log
    /// line when something it shows changed.
    pub(crate) fn refresh(
        &mut self,
        ui: &mut Interface,
        world: &World,
        cat: &Catalogue,
        vfs: &Vfs,
        now: i64,
    ) -> Option<String> {
        if self.layout == FILTER {
            return self.filter(ui, world, cat, vfs, now);
        }
        let id = self.selected?;
        let at = world.find(id)?;
        let ty = type_at(world, cat, at)?;
        let kind = Kind::of(ty, world.units.prices.default);
        let live = (world.units.buildings.get(&id).cloned()).unwrap_or_else(|| Live::new(&kind));
        let charging = self.layout == CHARGING;
        let given = world.zoo.entities[at].common.as_ref().map(|c| &c.name);
        let name = match given.filter(|n| !n.is_empty()) {
            Some(n) => n.clone(),
            None => ui.string(ty.name_id),
        };
        let fresh = std::mem::take(&mut self.fresh);
        let clocked = std::mem::take(&mut self.clocked) && !fresh;
        let name_field = if charging { NAME } else { PLAIN_NAME };
        if fresh {
            ui.set_text(name_field, &to_cp1252(&name));
            // The type's information image at the top left of the element, set only now; a type
            // that names none shows no picture (guest buildings 10.3.1).
            let picture = info_image(ty).and_then(|name| ui.tree.picture(vfs, &name));
            ui.set_picture(if charging { PICTURE } else { PLAIN_PICTURE }, picture);
            if charging {
                for tab in HIDDEN_TABS {
                    ui.set_hidden(tab, kind.hide_info);
                    ui.set_enabled(tab, !kind.hide_info);
                }
            }
            // A building can always be sold; the pick-up button shows for a moveable type only
            // (guest buildings 10.3).
            for button in [SELL, PLAIN_SELL] {
                ui.set_enabled(button, true);
            }
            ui.set_hidden(PICK_UP, !moveable(ty));
            ui.set_enabled(PICK_UP, moveable(ty));
            let colors = world.zoo.entities[at]
                .common
                .as_ref()
                .map(|c| &c.colors[..]);
            self.colours(ui, vfs, (ty, colors.unwrap_or_default()), charging);
            if !charging {
                Self::regular(ui, &kind);
            }
        }
        let told = if charging {
            self.charging(ui, world, cat, vfs, (&kind, &live), now)
        } else {
            let counts = [live.guests[1], live.guests[0], live.guests[2]];
            let shown = counts.map(|n| n.to_string());
            let open = months(live.built, now);
            let texts = PLAIN_GUESTS.iter().zip(&shown);
            for (&element, text) in texts.chain([(&PLAIN_MONTHS, &open.to_string())]) {
                ui.set_text(element, text.as_bytes());
            }
            let mut told = format!(
                "guests last {} this {} total {} months {open}",
                shown[0], shown[1], shown[2]
            );
            // The full game's layout also shows the monthly upkeep, money with two decimals.
            if ui.tree.find(PLAIN_UPKEEP).is_some() {
                let symbol = Symbol::new(ui.string(SYMBOL));
                let upkeep = f64::from(upkeep_of(&world.units, ty, id));
                let upkeep = format::money_cents(&symbol, upkeep, false);
                ui.set_text(PLAIN_UPKEEP, &to_cp1252(&upkeep));
                told += &format!(" upkeep {upkeep}");
            }
            if !clocked {
                self.tabs_told = Self::programs(ui, world, vfs, (ty, id), kind.hide_regular);
            }
            told + &self.tabs_told
        };
        let told = format!("building {id} {name:?} {told}");
        match told == self.told {
            true => None,
            false => {
                self.told.clone_from(&told);
                Some(told)
            }
        }
    }

    /// The other panel when it is shown (guest buildings 10.3.2 point 7): its title is the
    /// `cAlternatePanelTitle`-th text of the title element (an index outside the list leaves the
    /// title), and a type with `cHideRegularInfo` hides the sell button and the three tabs, yet
    /// the colour tab is the chosen one, so the colour page shows.
    fn regular(ui: &mut Interface, kind: &Kind) {
        let text = ui.tree.find(PLAIN_TITLE).and_then(|i| {
            let ids = &ui.tree.elements[i].look.text_id;
            usize::try_from(kind.alt_title)
                .ok()
                .and_then(|n| ids.get(n).copied())
        });
        if let Some(id) = text {
            ui.set_text(PLAIN_TITLE, &to_cp1252(&ui.string(id)));
        }
        // The colour and programs tabs are shown by their own rules; this one only hides them.
        let (always, hide_only) = ([PLAIN_SELL, PLAIN_TABS[0]], &PLAIN_TABS[1..]);
        let hide = kind.hide_regular;
        for button in always
            .into_iter()
            .chain(hide_only.iter().copied().filter(|_| hide))
        {
            ui.set_hidden(button, hide);
            ui.set_enabled(button, !hide);
        }
        if kind.hide_regular {
            ui.select_member(PLAIN_TABS[1]);
        }
    }

    /// The Programs tab (research 6.3): one button for each of the first five upgrades of the
    /// type, the current one pressed, and the current upgrade's upkeep and bonuses; a bonus of -1
    /// is hidden with its label and icon. With no upgrade the tab is hidden. Returns the part of
    /// the log line.
    fn programs(
        ui: &mut Interface,
        world: &World,
        vfs: &Vfs,
        (ty, id): (&EntityType, u32),
        hidden: bool,
    ) -> String {
        let held = world
            .units
            .upgrades
            .get(&ty.name_id)
            .map_or(&[][..], Vec::as_slice);
        // A type with `cHideRegularInfo` hides the tab whatever it holds (10.3.2 point 7).
        let tab = !held.is_empty() && !hidden;
        ui.set_hidden(PROGRAMS_TAB, !tab);
        ui.set_enabled(PROGRAMS_TAB, tab);
        let now = upgrade::current(&world.units, ty.name_id, id);
        let index = world.units.upgrade_index.get(&id).copied().unwrap_or(0) as usize;
        for (n, &button) in UPGRADES.iter().enumerate() {
            let up = held.get(n);
            ui.set_hidden(button, up.is_none());
            ui.set_button(button, up.is_some() && n == index, up.is_some());
            let picture = up.and_then(|u| ui.tree.picture(vfs, &u.icon));
            ui.set_icon(button, picture);
            if let Some(i) = ui.tree.find(button) {
                ui.tree.elements[i].help_id = up.map(|u| u.name).into_iter().collect();
            }
        }
        let symbol = Symbol::new(ui.string(SYMBOL));
        let upkeep = now.map(|u| format::money_cents(&symbol, f64::from(u.upkeep), false));
        ui.set_text(
            UPGRADE_UPKEEP,
            &to_cp1252(upkeep.as_deref().unwrap_or_default()),
        );
        for (shown, [field, label, icon]) in [now.map(|u| u.adult), now.map(|u| u.child)]
            .into_iter()
            .zip(BONUS)
        {
            let shown = shown.filter(|&v| v != -1);
            ui.set_text(
                field,
                shown.map(|v| v.to_string()).unwrap_or_default().as_bytes(),
            );
            for element in [field, label, icon] {
                ui.set_hidden(element, shown.is_none());
            }
        }
        match now {
            Some(u) => format!(
                " upgrades {} current {index} upkeep {} adult {} child {}",
                held.len(),
                u.upkeep,
                u.adult,
                u.child
            ),
            None if held.is_empty() => String::new(),
            None => format!(" upgrades {} current none", held.len()),
        }
    }

    /// The charging panel's fields; returns the part of the log line.
    fn charging(
        &self,
        ui: &mut Interface,
        world: &World,
        cat: &Catalogue,
        vfs: &Vfs,
        (kind, live): (&Kind, &Live),
        now: i64,
    ) -> String {
        let max = world.units.prices.max;
        let symbol = Symbol::new(ui.string(SYMBOL));
        let price = format::money_cents(&symbol, f64::from(live.price), true);
        ui.set_text(PRICE, &to_cp1252(&price));
        // With `cHideCostChange` the field is disabled and the two buttons are hidden.
        ui.set_enabled(PRICE, !kind.fixed_price);
        for (button, enabled) in [
            (UP, kind.can_raise(live.price, max)),
            (DOWN, kind.can_lower(live.price)),
        ] {
            ui.set_enabled(button, enabled);
            ui.set_hidden(button, kind.fixed_price);
        }
        let open = months(live.built, now);
        let (total, monthly) = figures(live, open);
        let shown = |v: [i64; 3]| v.map(|n| format::money(&symbol, n, true));
        let (total, monthly) = (shown(total), shown(monthly));
        let guests = [live.guests[1], live.guests[0], live.guests[2]];
        let counts = guests.map(|n| n.to_string());
        // With `cHideCommerceInfo` the money figures, counts and months are not filled at all: the
        // layout's text stays.
        if !kind.hide_info {
            let pairs = (TOTALS.iter().zip(&total)).chain(MONTHLY.iter().zip(&monthly));
            for (&element, text) in pairs.chain(GUESTS.iter().zip(&counts)) {
                ui.set_text(element, &to_cp1252(text));
            }
            ui.set_text(MONTHS, &to_cp1252(&open.to_string()));
        }
        // The item icons are part of the block `cHideCommerceInfo` leaves alone.
        if !kind.hide_info {
            ui.set_hidden(ITEMS_GROUP, kind.sells.is_empty());
            // One picture per item sold, from the left, each with its name as tooltip.
            for (n, &element) in ITEMS.iter().enumerate() {
                let item = kind.sells.get(n).and_then(|name| cat.items.get(name));
                let picture = item
                    .filter(|i| !i.icon.is_empty())
                    .and_then(|i| ui.tree.picture(vfs, &i.icon));
                ui.set_picture(element, picture);
                if let Some(i) = ui.tree.find(element) {
                    ui.tree.elements[i].help_id = item.map(|i| i.id).into_iter().collect();
                }
            }
        }
        // The line says when the buttons are hidden (` fixed`) and the figures are not filled.
        let price = if kind.fixed_price {
            format!("{price} fixed")
        } else {
            price
        };
        if kind.hide_info {
            return format!("price {price}");
        }
        let [t, u, p] = total;
        let [mt, mu, mp] = monthly;
        format!(
            "price {price} income {t} upkeep {u} profit {p} month {mt} {mu} {mp} months {open} \
             guests last {} this {} total {} sells {:?}",
            guests[0], guests[1], guests[2], kind.sells
        )
    }
}

#[cfg(test)]
mod tests;
