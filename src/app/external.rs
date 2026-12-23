//! The outside events (not in the original) as the enhanced profile applies them. What may come in
//! was decided outside ([`crate::stream`]); here is only what every run, a replay too, does with a
//! command.

use std::collections::HashMap;

use super::{App, Command, External, NAME_LIMIT};
use crate::behaviour::Library;
use crate::money::{SYMBOL, Symbol};
use crate::text::to_cp1252;

/// The units that can carry a viewer's name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Guest,
    Animal,
}

/// The names of the guests and the animals in the zoo, by kind and id.
pub type Names = HashMap<(Kind, u32), String>;

impl App<'_> {
    /// Applies the outside event `event`; whether it was taken, a refusal being a warning. It needs
    /// the enhanced profile, a text the log reads back as it and a name that fits the game's name
    /// fields, and a guest that joins needs a zoo that can take it now.
    pub(super) fn external(&mut self, event: External) -> bool {
        let (kind, name) = match event {
            External::Name(_, name) => ("name", name),
            External::Join(name) => ("join", name),
        };
        let command = Command::External(event);
        let why = if !self.options.external {
            "not in this profile"
        } else if name.chars().count() > NAME_LIMIT || command.to_string().parse() != Ok(command) {
            "not a name the game can keep"
        } else {
            match event {
                External::Name(id, name) => self.name_unit(id, name),
                External::Join(name) if !self.join(name) => {
                    // Not in the log of the crash reports, which a busy chat would fill.
                    eprintln!("rustyzoo: warning: external join refused: no guest can come in now");
                    return false;
                }
                External::Join(_) => {}
            }
            return true;
        };
        // Without the name: the last warnings go into the crash reports.
        crate::logln!("rustyzoo: warning: external {kind} refused: {why}");
        false
    }

    /// The guest or the animal with this id takes the name, without the name cheats.
    fn name_unit(&mut self, id: u32, name: &str) {
        if let Some(game) = &mut self.game
            && let Some(at) = game.world.find(id)
            && matches!(&*game.world.zoo.entities[at].class, "guests" | "animals")
        {
            game.world.rename_entity(at, &to_cp1252(name));
            game.guest.reselect();
            game.animal.reselect();
        }
    }

    /// A guest comes in as the new guest check makes one, without its draw for the rating and the
    /// price, and takes the name. Whether one did: not while no step runs (no game, a pause, a
    /// question), nor when the check would let nobody in (no animal on show, one loose, the zoo
    /// full, no entrance).
    fn join(&mut self, name: &str) -> bool {
        if self.held() {
            return false;
        }
        let Some(game) = &mut self.game else {
            return false;
        };
        let cat = self.renderer.catalogue();
        if !crate::guest::occupied(&game.world, cat) {
            return false;
        }
        let data = Library {
            catalogue: cat,
            vfs: self.renderer.vfs(),
            timings: &self.timings,
        };
        let (season, vehicles) = (&mut self.cheats.season, &mut game.vehicles);
        let (world, money) = (&mut game.world, &mut game.money);
        let Some(id) = self
            .sim
            .guest_arrives(world, cat, money, &mut |sim, world| {
                crate::cheat::guest_flights(season, &data, cat, sim, world, vehicles);
            })
        else {
            return false;
        };
        if let Some(at) = world.find(id) {
            let made = world.zoo.entities[at].common.as_ref();
            self.joined = made.map(|c| (id, c.name.clone()));
            world.rename_entity(at, &to_cp1252(name));
        }
        self.guest_created(self.cheats.flags.lions_tigers_bears);
        true
    }

    /// Whether a game is open and stands still: a pause, a question or a scenario's popup to come.
    pub fn held(&self) -> bool {
        self.game.is_some() && (self.paused() || self.scenario_held())
    }

    /// The guest that the last `external join` made and the name it had before, once.
    pub fn take_joined(&mut self) -> Option<(u32, String)> {
        self.joined.take()
    }

    /// The names of the guests and the animals in the zoo.
    pub fn unit_names(&self) -> Names {
        let entities = self.game.iter().flat_map(|g| &g.world.zoo.entities);
        let named = |e: &crate::zoo::Entity| {
            let kind = match &*e.class {
                "guests" => Kind::Guest,
                "animals" => Kind::Animal,
                _ => return None,
            };
            let c = e.common.as_ref()?;
            Some(((kind, c.id), c.name.clone()))
        };
        entities.filter_map(named).collect()
    }

    /// The rating of the zoo and its cash as the status bar writes it; `None` in the menu.
    pub fn standing(&self) -> Option<(i32, String)> {
        let game = self.game.as_ref()?;
        Some((self.sim.status.rating, self.amount(game.money.bar().0)))
    }

    /// An amount in whole units in the game's form of money.
    pub fn amount(&self, units: i64) -> String {
        let symbol = self.ui.as_ref().map(|ui| ui.string(SYMBOL));
        Symbol::new(symbol.unwrap_or_default()).text(units)
    }

    /// The animals (ids) born, laid as an egg or adopted in the last pass, in that order in time;
    /// never those a loaded zoo came with.
    pub fn newborns(&self) -> &[u32] {
        (self.game.as_ref()).map_or(&[], |g| &g.world.units.newborns)
    }
}
