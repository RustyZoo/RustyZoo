//! The outside events (not in the original) as the enhanced profile applies them. What may come in
//! was decided outside ([`crate::stream`]); here is only what every run, a replay too, does with a
//! command.

use std::collections::HashMap;

use super::{App, Command, External, NAME_LIMIT, SAY_LIMIT, kinds};
use crate::behaviour::Library;
use crate::money::{BUILDING_UPKEEP, DONATIONS, SYMBOL, Symbol};
use crate::text::to_cp1252;

/// The most guests of a group.
const GROUP_LIMIT: u32 = 100;

/// The units that can carry a viewer's name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Guest,
    Animal,
}

/// The names of the guests and the animals in the zoo, by kind and id.
pub type Names = HashMap<(Kind, u32), String>;

/// A species the player can adopt.
pub struct Species {
    /// The name id of its types.
    pub id: i32,
    /// Its name in the game's language.
    pub name: String,
    /// Whether the zoo has one.
    pub had: bool,
}

/// The longest name of a species: a mod can give any text.
const SPECIES_LIMIT: usize = 40;

impl App<'_> {
    /// Applies the outside event `event`; whether it was taken, a refusal being a warning. It needs
    /// the enhanced profile, a text the log reads back as it and that fits (a name in the game's
    /// name fields), and the others need a zoo that can take them now.
    pub(super) fn external(&mut self, event: External) -> bool {
        let (kind, text, limit) = match event {
            External::Name(_, name) => ("name", name, NAME_LIMIT),
            External::Join(name) => ("join", name, NAME_LIMIT),
            External::Say(text) => ("say", text, SAY_LIMIT),
            External::Cash(_) => ("cash", "", 0),
            External::Guests(_) => ("guests", "", 0),
        };
        let command = Command::External(event);
        let why = if !self.options.external {
            "not in this profile"
        } else if text.chars().count() > limit || command.to_string().parse() != Ok(command) {
            "not a text the game can keep"
        } else {
            let taken = match event {
                External::Name(id, name) => {
                    self.name_unit(id, name);
                    true
                }
                External::Join(name) => self.join(name),
                External::Cash(units) => self.outside_cash(units),
                External::Guests(n) => self.group(n),
                External::Say(text) => self.say_outside(text),
            };
            if !taken {
                // Not in the log of the crash reports, which a busy chat would fill.
                crate::sayln!(
                    "rustyzoo: warning: external {kind} refused: the zoo cannot take it now"
                );
            }
            return taken;
        };
        // Without the text: the last warnings go into the crash reports.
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

    /// The cash goes up by `units`, booked as a donation, or down by at most what there is, booked
    /// with the upkeep of the buildings: the accounts have no line for a repair. Whether a game
    /// runs.
    fn outside_cash(&mut self, units: i32) -> bool {
        let held = self.held();
        let Some(game) = self.game.as_mut().filter(|_| !held) else {
            return false;
        };
        let (money, amount) = (&mut game.money, units.unsigned_abs() as f32);
        if units >= 0 {
            money.refund(DONATIONS, amount);
        } else {
            money.spend(BUILDING_UPKEEP, amount.min(money.cash.max(0.0)));
        }
        true
    }

    /// At most `n` guests come in, no more than the zoo has room for; whether one did.
    fn group(&mut self, n: u32) -> bool {
        let room = i64::from(self.sim.ai.max_guests) - i64::from(self.sim.status.sums.guests);
        let n = room.min(n.min(GROUP_LIMIT).into());
        (0..n).fold(false, |came, _| self.arrive().is_some() || came)
    }

    /// A guest comes in and takes the name; whether one did.
    fn join(&mut self, name: &str) -> bool {
        let Some(id) = self.arrive() else {
            return false;
        };
        if let Some(game) = &mut self.game
            && let Some(at) = game.world.find(id)
        {
            let made = game.world.zoo.entities[at].common.as_ref();
            self.joined = made.map(|c| (id, c.name.clone()));
            game.world.rename_entity(at, &to_cp1252(name));
        }
        true
    }

    /// A guest comes in as the new guest check makes one, without its draw for the rating and the
    /// price; its id. None while no step runs (no game, a pause, a question), nor when the check
    /// would let nobody in (no animal on show, one loose, the zoo full, no entrance).
    fn arrive(&mut self) -> Option<u32> {
        if self.held() {
            return None;
        }
        let game = self.game.as_mut()?;
        let cat = self.renderer.catalogue();
        if !crate::guest::occupied(&game.world, cat) {
            return None;
        }
        let data = Library {
            catalogue: cat,
            vfs: self.renderer.vfs(),
            timings: &self.timings,
        };
        let (season, vehicles) = (&mut self.cheats.season, &mut game.vehicles);
        let (world, money) = (&mut game.world, &mut game.money);
        let id = self
            .sim
            .guest_arrives(world, cat, money, &mut |sim, world| {
                crate::cheat::guest_flights(season, &data, cat, sim, world, vehicles);
            })?;
        self.guest_created(self.cheats.flags.lions_tigers_bears);
        Some(id)
    }

    /// Whether the zoo has room and an animal on show for a guest, were it running.
    pub fn takes_guests(&self) -> bool {
        self.game.as_ref().is_some_and(|game| {
            game.world.zoo.entrance != (0, 0)
                && self.sim.status.sums.guests < self.sim.ai.max_guests
                && crate::guest::occupied(&game.world, self.renderer.catalogue())
        })
    }

    /// The number of the open zoo, another one each time a zoo opens; none in the menu.
    pub fn zoo_number(&self) -> Option<u32> {
        self.game.as_ref().map(|_| self.opened)
    }

    /// Shows `text` on the message line, a pause or not. Whether a game is open.
    pub fn say_outside(&mut self, text: &str) -> bool {
        if let (Some(_), Some(ui)) = (&self.game, &mut self.ui) {
            ui.message_after_pause(&to_cp1252(text), kinds::PLAIN);
        }
        self.game.is_some()
    }

    /// Whether a game is open and stands still: a pause, a question or a scenario's popup to come.
    pub fn held(&self) -> bool {
        self.game.is_some() && (self.paused() || self.scenario_held())
    }

    /// The guest that the last `external join` made and the name it had before, once.
    pub fn take_joined(&mut self) -> Option<(u32, String)> {
        self.joined.take()
    }

    /// The species the player can adopt now in the open zoo, whatever the cash.
    pub fn species(&self) -> Vec<Species> {
        let (Some(game), Some(ui)) = (&self.game, &self.ui) else {
            return Vec::new();
        };
        let cat = self.renderer.catalogue();
        let animals = (game.world.zoo.entities.iter()).filter(|e| e.class == "animals");
        let had: Vec<i32> = animals
            .filter_map(|e| crate::entity::type_of(cat, e).map(|ty| ty.name_id))
            .collect();
        let mut all: Vec<Species> = Vec::new();
        for ty in game.build.adoptable(cat) {
            let id = cat.types[ty].name_id;
            let name = ui.string(id);
            let name = name.chars().filter(|c| !c.is_control());
            let name: String = name.take(SPECIES_LIMIT).collect();
            let name = name.trim().to_string();
            if !name.is_empty() && all.iter().all(|s| s.id != id) {
                let had = had.contains(&id);
                all.push(Species { id, name, had });
            }
        }
        all
    }

    /// The name ids of the animals the player adopted in the last pass, not those born.
    pub fn adopted(&self) -> &[i32] {
        &self.adopted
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

    /// The cash in whole units; `None` in the menu.
    pub fn cash(&self) -> Option<i64> {
        Some(self.game.as_ref()?.money.bar().0)
    }

    /// The rating of the zoo and its cash as the status bar writes it; `None` in the menu.
    pub fn standing(&self) -> Option<(i32, String)> {
        Some((self.sim.status.rating, self.amount(self.cash()?)))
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
