//! The undo button and the Backspace key (placing 8): the last press and release's
//! operations are taken back by the world, the cash and the accounts follow, and a removed
//! object that cannot be put back is told in a message box.

use super::*;
use crate::build::cost;
use crate::entity::type_of;
use crate::money::{ANIMAL_PURCHASE, ANIMAL_REFUND, CONSTRUCTION, CONSTRUCTION_REFUND};
use crate::text::format::whole_units;
use crate::world::{Refusal, Spot, Step, Undone};

/// The button of the game screen, grey until something can be undone, and the string that tells
/// an object could not be put back (the object's name goes in its `%s`).
pub(super) const UNDO: i32 = 1075;
const BLOCKED: i32 = 159;

/// The log words of an undone step: what the world did (`remove NAME 12,40 id 7 undo`).
fn told(word: &str, spot: &Spot, end: &str) -> String {
    let side = spot.side.map_or(String::new(), |s| format!(" side {s}"));
    format!(
        "{word} {} {},{}{side} id {}{end}",
        spot.name, spot.tile.0, spot.tile.1, spot.id
    )
}

impl App<'_> {
    /// The button follows the undo list: enabled while there is something to take back.
    pub(super) fn undo_button(&mut self) {
        playing!(self, game, ui);
        let can = game.world.can_undo();
        if can != game.undoable {
            game.undoable = can;
            ui.set_enabled(UNDO, can);
        }
    }

    /// Takes back the last operation. Each action tells a line (`world remove`, `world add`,
    /// `world retype`, `world skip` with `undo` at the end, `terrain undo N` with the price of
    /// the tiles given back, `tool undo N` with the number of actions) and moves its price in
    /// the cash. A removed object that cannot be put back stops the undo (`world blocked`) and
    /// shows string 159 with its name.
    ///
    /// A building held (unit placing 8.7) that the list holds the placement of is put back first
    /// and then goes with the rest, its whole price given back, and nothing is held after; the
    /// undo of another operation leaves it held.
    pub(super) fn undo(&mut self) {
        playing!(self, game);
        let held =
            (game.carry.as_ref()).is_some_and(|c| game.held.is_some() && game.world.undoes(c.id));
        if held {
            self.put_back();
        }
        playing!(self, game);
        if held {
            game.selected = None;
        }
        let mut done = game.world.undo();
        let names = std::mem::take(&mut done.names);
        if !done.is_empty() {
            self.undone(done);
        }
        for name in names {
            self.name_hook(Subject::Exhibit, &name);
        }
    }

    /// Moves the prices of the steps of an undo in the cash and tells what was done.
    pub(super) fn undone(&mut self, done: Undone) {
        for water in &done.waters {
            match water.refused {
                Some(Refusal::Fill(object)) => self.not_filled(water.tank, object),
                Some(Refusal::Drain) => self.not_drained(water.tank),
                None => {}
            }
            playing!(self, game);
            game.money.undo_charge(CONSTRUCTION, water.refund);
        }
        playing!(self, game, ui);
        let cat = self.renderer.catalogue();
        let mut tiles = None;
        for step in &done.steps {
            let line = match step {
                Step::Removed(spot, price) => {
                    let category = match spot.name.starts_with("animals/") {
                        true => ANIMAL_PURCHASE,
                        false => CONSTRUCTION,
                    };
                    game.money.undo_charge(category, *price);
                    told("remove", spot, " undo")
                }
                Step::Copied(spot, entity) => {
                    // The copy was free: the enhanced build gives back nothing (an original bug).
                    let price = match game.world.fixes {
                        true => 0.0,
                        false => type_of(cat, entity).map_or(0.0, cost),
                    };
                    game.money.undo_charge(CONSTRUCTION, price);
                    told("remove", spot, " undo")
                }
                Step::Retyped(spot, price) => {
                    game.money.undo_charge(CONSTRUCTION, *price);
                    told("retype", spot, " undo")
                }
                Step::Back(spot, price) => {
                    crate::show::added(&mut game.world, cat, spot.id);
                    let category = match spot.name.starts_with("animals/") {
                        true => ANIMAL_REFUND,
                        false => CONSTRUCTION_REFUND,
                    };
                    game.money.undo_refund(category, *price);
                    told("add", spot, " undo")
                }
                Step::Skipped(spot) => told("skip", spot, " undo"),
                Step::Tiles(_, price) => {
                    game.money.undo_charge(CONSTRUCTION, *price);
                    *tiles.get_or_insert(0.0) += price;
                    continue;
                }
            };
            self.lines.world.push(line);
        }
        self.lines
            .tool
            .push(format!("tool undo {}", done.steps.len()));
        if let Some(price) = tiles {
            self.lines
                .terrain
                .push(format!("undo {}", whole_units(f64::from(price))));
            if game.terrain.mode().is_some() {
                let habits = |e: &Entity| habit(cat, e);
                game.terrain.refresh(&game.world, &habits);
                game.terrain_marks(cat);
            }
        }
        let blocked = done.blocked.map(|entity| {
            let name = type_of(cat, &entity).map_or(String::new(), |t| ui.string(t.name_id));
            let spot = game.world.spot_of(&entity);
            self.lines.world.push(told("blocked", &spot, ""));
            ui.string(BLOCKED).replacen("%s", &name, 1)
        });
        self.exhibits_told();
        self.terrain_refresh();
        self.aim(false);
        if let Some(text) = blocked {
            self.say(&text);
        }
    }
}
