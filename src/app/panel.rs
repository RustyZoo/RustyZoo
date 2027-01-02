//! The information panels in the game: what opens the exhibit panel (the gate of an exhibit under
//! the pointer, the exhibit list button) and the animal panel (an animal under the pointer, a row
//! of the exhibit panel's animal list), what their lists, fields and buttons do, and their
//! refresh on the interface clock (information panels 4, 5, 6, 10).

use super::*;
use crate::panel::building;
use crate::panel::exhibit::{BUTTON, LAYOUT, NAME, PLAQUE};
use crate::panel::unitlist as lists;
use crate::panel::{animal, guest, recovery, research, staff};
use crate::text::from_cp1252;
use crate::unit::Part;

impl App<'_> {
    /// A release on the map with no tool and no unit under the pointer (those are
    /// [`App::pick_or_select`]'s, and [`App::units_sync`] shows their panels): the gate of an
    /// exhibit opens the exhibit panel on that exhibit, and a guest building, a tank filter or the helicopter base becomes the
    /// selected entity, which shows its panel (`tool select ID`).
    pub(super) fn select(&mut self) {
        let (Some(game), Some(ui)) = (&self.game, &self.ui) else {
            return;
        };
        let world = &game.world;
        let point = game.camera.view_point(ui.pointer());
        let hit = (game.staged)
            .pick(point, 0, |id| world.find(id).is_some())
            .and_then(|id| world.find(id));
        let gate = hit.filter(|&at| world.is_door(at)).and_then(|at| {
            let id = world.zoo.entities[at].common.as_ref()?.id;
            (world.exhibits().list().iter())
                .find(|e| e.gate == Some(id))
                .map(|e| e.id)
        });
        let id = hit
            .and_then(|at| world.zoo.entities[at].common.as_ref())
            .map(|c| c.id);
        if let Some(gate) = gate {
            // The gate is the selected entity too, and carries the marker (information panels 4.1).
            if let Some(game) = &mut self.game {
                game.selected = id;
            }
            return self.open_exhibit(gate);
        }
        if let Some(id) = id.filter(|&id| self.building_layout(id).is_some() || self.is_base(id))
            && let Some(game) = &mut self.game
        {
            game.selected = Some(id);
            self.lines.tool.push(format!("tool select {id}"));
            self.type_sound(id, "placesound");
        }
    }

    /// Whether a click here would select what is under the pointer ([`App::pick_or_select`] and
    /// [`App::select`]: a unit, a building with a panel, the gate of an exhibit); false while a
    /// tool or a carried unit takes the click.
    pub(super) fn over_selectable(&self) -> bool {
        let (Some(game), Some(ui)) = (&self.game, &self.ui) else {
            return false;
        };
        let world = &game.world;
        if game.build.tool().is_some() || game.build.gating() || game.carry.is_some() {
            return false;
        }
        let Some(id) = (game.staged).pick(game.camera.view_point(ui.pointer()), 0, |id| {
            world.find(id).is_some()
        }) else {
            return false;
        };
        let gate = world.find(id).is_some_and(|at| world.is_door(at))
            && world.exhibits().list().iter().any(|e| e.gate == Some(id));
        world.units.get(id).is_some()
            || self.building_layout(id).is_some()
            || self.is_base(id)
            || gate
    }

    /// Shows the exhibit panel, with the exhibit list button down, on exhibit `id`.
    pub(super) fn open_exhibit(&mut self, id: u32) {
        let Some(ui) = &mut self.ui else { return };
        if !ui.shown(LAYOUT) {
            ui.press_button(BUTTON);
        }
        // Without the main panel (or a button that was down already) the layout is shown directly.
        if !ui.shown(LAYOUT) {
            ui.show(LAYOUT);
        }
        self.panel_sync();
        playing!(self, game);
        game.panel.current = Some(id);
        game.panel.clock.force = true;
        self.show_exhibit_set();
    }

    /// Notices that the layout was shown or hidden since the last look (4.2): the button follows
    /// it, a shown panel starts with no exhibit and a hidden one forgets it.
    fn panel_sync(&mut self) {
        playing!(self, game, ui);
        let shown = ui.shown(LAYOUT);
        if shown != game.panel.shown {
            ui.set_button(BUTTON, shown, true);
            match shown {
                true => game.panel.opened(),
                false => {
                    game.panel.closed();
                    ui.set_hidden(crate::panel::show::LAYOUT, true);
                }
            }
        }
        if !ui.shown(PLAQUE) {
            game.panel.plaque = None;
        }
    }

    /// A row of the exhibit list was selected (10.1): that exhibit is current, the view centres
    /// on its gate tile and the gate is selected, which deselects an animal and hides its panel;
    /// no row makes none current.
    pub(super) fn panel_row(&mut self, row: i32) {
        playing!(self, game);
        let id = usize::try_from(row)
            .ok()
            .and_then(|r| game.panel.exhibit_of(r));
        game.panel.current = id;
        game.panel.clock.force = true;
        let slot = id.and_then(|id| game.world.gate_slot(id));
        if let Some((tile, _)) = slot {
            let width = game.world.zoo.width as usize;
            let (x, y) = ((tile % width) as u32, (tile / width) as u32);
            game.camera.centre_on(&game.world.zoo, x, y);
            if let Some(ui) = &mut self.ui {
                ui.touch();
            }
            self.close_animal();
        }
        self.show_exhibit_set();
        // Selecting the gate sets the same exhibit again (19.3 point 1).
        if slot.is_some() {
            self.show_exhibit_set();
        }
    }

    /// A row of the exhibit panel's animal list was selected (10.5): that animal is selected,
    /// its panel opens and the view centres on it.
    pub(super) fn panel_animal(&mut self, row: i32) {
        playing!(self, game);
        let id = usize::try_from(row)
            .ok()
            .and_then(|r| game.panel.animal_of(r));
        let tile = id.and_then(|id| game.world.find(id)).and_then(|at| {
            let c = game.world.zoo.entities[at].common.as_ref()?;
            Some((c.x.div_euclid(64), c.y.div_euclid(64)))
        });
        if let Some((id, (x, y))) = id.zip(tile) {
            self.open_animal(id);
            playing!(self, game);
            if let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) {
                game.camera.centre_on(&game.world.zoo, x, y);
            }
        }
    }

    /// Selects the animal with entity id `id` and shows its panel, filled at once (4.1, 4.3). The
    /// exhibit panel, when shown, follows it (4.5); a recommendations plaque that is open follows
    /// it too.
    pub(super) fn open_animal(&mut self, id: u32) {
        playing!(self, game, ui);
        game.selected = Some(id);
        game.animal.select(id);
        ui.show(animal::LAYOUT);
        if ui.shown(LAYOUT) {
            game.panel.current = (game.world.find(id))
                .and_then(|at| crate::exhibit::members::animals_exhibit(&game.world, at));
            game.panel.clock.force = true;
        }
        if ui.is_down(animal::RECOMMENDATIONS) {
            game.panel.show_plaque(id);
        }
        if ui.shown(LAYOUT) {
            self.show_exhibit_set();
        }
    }

    /// Hides the animal panel: the next look clears the selection.
    pub(super) fn close_animal(&mut self) {
        if let Some(ui) = &mut self.ui {
            ui.set_hidden(animal::LAYOUT, true);
        }
    }

    /// Notices what the player did to the animal panel since the last look: a closed panel or an
    /// animal that left the world clears the selection (4.1, 4.4); the recommendations button
    /// shows or hides the plaque, and the plaque's own close releases the button; the unit
    /// panels sit above the exhibit panel while it is shown (4.2).
    fn animal_sync(&mut self) {
        playing!(self, game, ui);
        let gone = game.animal.selected.is_some_and(|id| {
            game.world.find(id).is_none()
                || !(game.world.units.get(id))
                    .is_some_and(|u| matches!(&u.part, Part::Animal(a) if !a.dying))
        });
        if gone || !ui.shown(animal::LAYOUT) {
            if game.animal.selected.is_some() {
                self.lines.panel.push("animal none".into());
            }
            game.animal.deselect();
            ui.set_hidden(animal::LAYOUT, true);
        }
        ui.set_alt(animal::LAYOUT, ui.shown(LAYOUT) || lists::any_shown(ui));
        let selected = game.animal.selected;
        let (down, shown) = (ui.is_down(animal::RECOMMENDATIONS), ui.shown(PLAQUE));
        match (selected, down, shown) {
            (Some(id), true, false) if !game.animal.plaque_shown => {
                game.panel.show_plaque(id);
                ui.show(PLAQUE);
            }
            (None, ..) | (_, true, false) => {
                ui.set_button(animal::RECOMMENDATIONS, false, true);
                ui.set_hidden(PLAQUE, true);
            }
            (_, false, true) => {
                ui.set_hidden(PLAQUE, true);
            }
            _ => {}
        }
        game.animal.plaque_shown = ui.shown(PLAQUE);
        game.panel.animal = game.animal.selected;
    }

    /// The unit the view follows: the selected animal or staff member whose panel's follow button
    /// is down.
    fn followed(&self) -> Option<u32> {
        let (game, ui) = (self.game.as_ref()?, self.ui.as_ref()?);
        let animal = game.animal.selected.filter(|_| ui.is_down(animal::FOLLOW));
        let staff = game.staff.selected.filter(|_| ui.is_down(staff::FOLLOW));
        let team = game
            .recovery
            .selected
            .filter(|_| ui.is_down(recovery::FOLLOW));
        let guest = game.guest.selected.filter(|_| ui.is_down(guest::FOLLOW));
        animal.or(staff).or(team).or(guest)
    }

    /// Whether the view follows a unit.
    pub(super) fn following(&self) -> bool {
        self.followed().is_some()
    }

    /// The view moves at the interface pass: it follows its unit, else it scrolls at the screen
    /// edge while the map view has the keys (camera 6.2, 10.3).
    pub(super) fn scroll_view(&mut self, now: u64) {
        self.follow();
        if !self.options.smooth
            && self.map_keys()
            && !self.following()
            && let Some(game) = &mut self.game
        {
            game.camera.edge_scroll(&game.world.zoo, now, self.pointer);
        }
    }

    /// The speed of the smooth scrolling, in pixels a second, for the direction `keys` of the held
    /// scroll keys and the screen edge the pointer is at: none where neither would scroll.
    pub fn scroll_speed(&self, keys: (i32, i32)) -> (f32, f32) {
        match &self.game {
            Some(game) if self.map_keys() && !self.following() => {
                game.camera.scroll_speed(keys, self.pointer)
            }
            _ => (0.0, 0.0),
        }
    }

    /// At the interface pass of a following view, the unit is at the centre (camera 10.3).
    pub(super) fn follow(&mut self) {
        let followed = self.followed();
        let Some(game) = self.game.as_mut().filter(|_| followed.is_some()) else {
            return;
        };
        let at = followed.and_then(|id| game.world.find(id));
        if let Some(c) = at.and_then(|at| game.world.zoo.entities[at].common.as_ref()) {
            game.camera
                .centre_on_point(&game.world.zoo, (c.x, c.y, c.z));
        }
    }

    /// The sell button of the animal panel (unit placing 10.1): the selected animal is removed as
    /// the bulldozer removes it, after the question with its price from its live happiness and
    /// health when `[UI] confirmSell` asks for one.
    pub(super) fn animal_sell(&mut self) {
        if let Some(id) = self.game.as_ref().and_then(|g| g.animal.selected) {
            self.remove_one(id);
        }
    }

    /// The pick-up button of the animal panel (unit placing 8.2.1): the selected animal is picked
    /// up as a second click on it does.
    pub(super) fn animal_pick_up(&mut self) {
        if let Some(id) = self.game.as_ref().and_then(|g| g.animal.selected) {
            self.carry_up(id);
        }
    }

    /// The exhibit button of the animal panel (4.5): an animal on the grounds does nothing, shown
    /// panel or not (the grounds test comes first); else the exhibit panel closes when shown and
    /// opens on the animal's exhibit when hidden.
    pub(super) fn animal_exhibit(&mut self) {
        let (Some(game), Some(ui)) = (&self.game, &mut self.ui) else {
            return;
        };
        let at = game.animal.selected.and_then(|id| game.world.find(id));
        let Some(x) = at.and_then(|at| crate::exhibit::members::animals_exhibit(&game.world, at))
        else {
            return;
        };
        if !ui.shown(LAYOUT) {
            self.open_exhibit(x);
        } else if !ui.press_button(BUTTON) {
            ui.set_hidden(LAYOUT, true);
        }
    }

    /// The player ended editing the animal's name field: a text with a visible character is its
    /// name (exhibits and money 3.6); the field shows the name again either way.
    pub(super) fn animal_rename(&mut self) {
        let selected = self.game.as_ref().and_then(|g| g.animal.selected);
        self.entity_hook(Subject::Animal, animal::NAME, selected);
        let (Some(game), Some(ui)) = (&mut self.game, &self.ui) else {
            return;
        };
        let at = game.animal.selected.and_then(|id| game.world.find(id));
        let bytes = ui.text(animal::NAME).unwrap_or_default();
        if let Some(at) = at {
            game.world.rename_entity(at, &bytes);
        }
        game.animal.reselect();
    }

    /// The player ended editing the name field (10.2): a text with a visible character is the
    /// exhibit's name; the field and the list show the name again either way.
    pub(super) fn panel_rename(&mut self) {
        let (Some(game), Some(ui)) = (&mut self.game, &self.ui) else {
            return;
        };
        let Some(id) = game.panel.current else { return };
        let bytes = ui.text(NAME).unwrap_or_default();
        game.panel.clock.force = true;
        game.show.clock.force = true;
        if crate::text::visible(game.world.language_number(), &bytes) {
            let text: String = bytes.iter().map(|&b| from_cp1252(b)).collect();
            self.lines.exhibit.push(format!("name {id} {text:?}"));
            game.world.rename(id, text.clone());
            self.name_hook(Subject::Exhibit, &text);
        }
    }

    /// Refreshes the panel and the plaque when due (5.1): at the interface update, not while the
    /// game is paused, and at once when something forced it. Writes the `panel` lines.
    pub(super) fn panel_pass(&mut self, now: u64) {
        self.panel_sync();
        self.units_sync();
        self.facts_sync();
        self.animal_sync();
        self.staff_sync();
        self.recovery_sync();
        self.guest_sync();
        self.building_sync();
        let ticking = self.fired.interface.is_some() && !self.paused() && !self.modal();
        self.show_pass(now, ticking);
        self.lists_pass(now, ticking);
        self.options_pass();
        self.help_pass();
        playing!(self, game, ui);
        let (vfs, cat) = (self.renderer.vfs(), self.renderer.catalogue());
        if ui.shown(LAYOUT) && game.panel.clock.due(now, ticking, exhibit::PERIOD) {
            if let Some(x) = game.panel.current {
                exhibit::sort_animals(&mut game.world, cat, x, &mut self.sim.rng);
            }
            let lines = game.panel.refresh(ui, &game.world, cat, vfs);
            self.lines.panel.extend(lines);
        }
        if ui.shown(animal::LAYOUT) && game.animal.clock.due(now, ticking, animal::PERIOD) {
            let when = self.sim.calendar().elapsed_ms();
            self.lines
                .panel
                .extend(game.animal.refresh(ui, &game.world, cat, vfs, when));
        }
        if ui.shown(staff::LAYOUT) && game.staff.clock.due(now, ticking, staff::PERIOD) {
            let placing = game.placing.pending.is_some() || game.carry.is_some();
            self.lines
                .panel
                .extend(game.staff.refresh(ui, &game.world, cat, vfs, placing));
        }
        if ui.shown(recovery::LAYOUT) && game.recovery.clock.due(now, ticking, recovery::PERIOD) {
            let line = game.recovery.refresh(ui, &game.world, cat, vfs);
            self.lines.panel.extend(line);
        }
        if ui.shown(guest::LAYOUT) && game.guest.clock.due(now, ticking, guest::PERIOD) {
            let date = self.sim.calendar().date();
            self.lines
                .panel
                .extend(game.guest.refresh(ui, &game.world, cat, vfs, date));
        }
        let shown = ui.shown(research::LAYOUT);
        // A panel just shown runs its last tab again and is filled at once, a paused game or not
        // (research 8.1).
        if shown && !game.research.shown {
            ui.reselect(&research::TABS);
            game.research.clock.force = true;
        }
        game.research.shown = shown;
        if shown && game.research.clock.due(now, ticking, research::PERIOD) {
            let selector = (game.build.research_value(), game.build.research_label(ui));
            let line =
                game.research
                    .refresh(ui, self.sim.research(), vfs, (selector.0, &selector.1));
            self.lines.panel.extend(line);
        }
        game.awards_page
            .refresh(ui, &game.world.zoo.awards, &cat.awards, vfs);
        let layout = game.building.layout;
        // The filter panel refreshes every second (information panels 18.5), the others every 5 s.
        let period = match layout {
            building::FILTER => building::FILTER_PERIOD,
            _ => building::PERIOD,
        };
        if ui.shown(layout) && game.building.clock.due(now, ticking, period) {
            // The clock's refresh of the other panel writes its figures only (guest buildings 10.3).
            game.building.clocked = !game.building.clock.forced;
            let when = self.sim.calendar().elapsed_ms();
            self.lines
                .panel
                .extend(game.building.refresh(ui, &game.world, cat, vfs, when));
        }
        if game.panel.plaque.is_some() && game.panel.plaque_clock.due(now, ticking, exhibit::PERIOD)
        {
            let lines = game.panel.refresh_plaque(ui, &game.world, cat, vfs);
            self.lines.panel.extend(lines);
        }
        self.zoo_window_pass(now, ticking);
    }
}

/// The view stops following a unit: the follow buttons of the panels come up (camera 10.1).
pub(super) fn stop_following(ui: &mut Interface) {
    for follow in [
        animal::FOLLOW,
        staff::FOLLOW,
        recovery::FOLLOW,
        guest::FOLLOW,
    ] {
        if ui.is_down(follow) {
            ui.set_button(follow, false, true);
        }
    }
}
