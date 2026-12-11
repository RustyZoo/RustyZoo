//! The tank tab of the exhibit panel (exhibits and money 3.10, 4.7): the wall and ground
//! buttons, the two fill buttons and the drain button. Each press pays as the other tools do
//! (refused with 10002 when the cash does not cover it, booked as construction), and a refusal of
//! the water of a tank with a gate shows its message in the message line (`tool message N`).

use super::*;
use crate::exhibit::members::type_at;
use crate::exhibit::price::Prices;
use crate::money::CONSTRUCTION;
use crate::place::NO_FUNDS;

/// The strings that tell the water of a tank cannot be filled (the object's name goes in) and
/// cannot be drained.
const NOT_FILLED: i32 = 10550;
const NOT_DRAINED: i32 = 10551;

impl App<'_> {
    /// The buttons of the tank tab (4.7); whether `id` is one of them.
    pub(super) fn tank_button(&mut self, id: i32) -> bool {
        match id {
            exhibit::WALL_DOWN | exhibit::WALL_UP => self.tank_wall(id == exhibit::WALL_UP),
            exhibit::GROUND_DOWN | exhibit::GROUND_UP => self.tank_ground(id == exhibit::GROUND_UP),
            exhibit::SALT | exhibit::FRESH => self.tank_fill(id == exhibit::SALT),
            exhibit::DRAIN => self.tank_drain(),
            _ => return false,
        }
        true
    }

    /// The tank of the exhibit the panel shows, with its prices.
    fn panel_tank(&self) -> Option<(u32, Prices)> {
        let game = self.game.as_ref()?;
        let id = game.panel.current?;
        let prices = Prices::of(&game.world, self.renderer.catalogue(), id)?;
        Some((id, prices))
    }

    /// Shows message `id` (with `name` in its `%s`) in the message line, and logs it.
    fn tank_message(&mut self, id: i32, name: &str) {
        self.lines.tool.push(format!("tool message {id}"));
        if let Some(ui) = &mut self.ui {
            let text = ui.string(id).replacen("%s", name, 1);
            ui.message(&to_cp1252(&text), kinds::REFUSAL);
        }
    }

    /// Tells the water message `id` (3.10): only a tank with a gate shows it.
    fn water_message(&mut self, tank: u32, id: i32, name: &str) {
        let game = self.game.as_ref();
        if game.is_some_and(|g| {
            g.world
                .exhibits()
                .get(tank)
                .is_some_and(|x| x.gate.is_some())
        }) {
            self.tank_message(id, name);
        }
    }

    /// The wall buttons (4.7): the walls go one step up or down; the price of the step is paid
    /// only when the height really changed, and a raise the cash does not cover is refused.
    pub(super) fn tank_wall(&mut self, up: bool) {
        let Some((id, prices)) = self.panel_tank() else {
            return;
        };
        playing!(self, game);
        let (Some(tank), floor) = (game.world.tank(id), game.world.tank_config().height) else {
            return;
        };
        let price = prices.step(tank.height, floor[usize::from(tank.show)], up, tank.filled);
        if price > 0.0 && !game.money.can_pay(price) {
            return self.tank_message(NO_FUNDS, "");
        }
        let next = if up {
            tank.height.saturating_add(1)
        } else {
            tank.height.saturating_sub(1)
        };
        game.world.set_height(id, next);
        let moved = game.world.tank(id).is_some_and(|t| t.height != tank.height);
        if moved {
            game.money.charge(CONSTRUCTION, price);
        }
        game.panel.clock.force = true;
        self.exhibits_told();
    }

    /// The ground buttons (4.7): the tank's ground goes one level up or down, within the limits of
    /// the ground. The price of a step (the tiles times the price of elevation) is the same both
    /// ways and is paid, not given back, only when the level really changed.
    pub(super) fn tank_ground(&mut self, up: bool) {
        let Some((id, prices)) = self.panel_tank() else {
            return;
        };
        playing!(self, game);
        let Some(ground) = game.world.ground(id) else {
            return;
        };
        let next = ground.saturating_add(if up { 1 } else { -1 });
        if next.abs() > crate::terrain::shape::LIMIT {
            return;
        }
        if prices.ground > 0.0 && !game.money.can_pay(prices.ground) {
            return self.tank_message(NO_FUNDS, "");
        }
        game.world.flatten(id, next, false);
        game.money.charge(CONSTRUCTION, prices.ground);
        game.panel.clock.force = true;
        self.exhibits_told();
    }

    /// The fill buttons (4.7), enabled while the tank is empty and not filled: the cash is
    /// checked, the salinity set (a change drains first; an animal in the tank refuses that with
    /// 10551, and the rest goes on), the price paid, then the tank filled. An object that may not
    /// be in water refuses the fill with 10550 naming it; the price stays paid (the enhanced build
    /// charges nothing then). Both messages
    /// need a gate.
    pub(super) fn tank_fill(&mut self, salt: bool) {
        let Some((id, prices)) = self.panel_tank() else {
            return;
        };
        playing!(self, game);
        if (game.world.tank(id)).is_none_or(|t| t.level > 0 || t.filled) {
            return;
        }
        let price = prices.fill[usize::from(!salt)];
        if price > 0.0 && !game.money.can_pay(price) {
            return self.tank_message(NO_FUNDS, "");
        }
        // An animal in the empty tank refuses the drain and says so, but the rest goes on.
        let told = !game.world.set_salinity(id, salt);
        // The enhanced build charges only when the fill starts (an original bug).
        let price = if game.world.fixes && !game.world.unfit(id, false).is_empty() {
            0.0
        } else {
            price
        };
        game.money.charge(CONSTRUCTION, price);
        let refused = game.world.fill(id);
        game.world.note_water(id, None, false, price);
        game.panel.clock.force = true;
        if told {
            self.water_message(id, NOT_DRAINED, "");
        }
        if let Some(object) = refused {
            self.not_filled(id, object);
        }
        self.exhibits_told();
    }

    /// Tells that tank `id` was not filled because of the entity `object` (10550 with its name).
    pub(super) fn not_filled(&mut self, id: u32, object: u32) {
        playing!(self, game);
        let cat = self.renderer.catalogue();
        let world = &game.world;
        let ty = world.find(object).and_then(|at| type_at(world, cat, at));
        let name = ty.and_then(|t| (t.name_id != 0).then_some(t.name_id));
        let name = name.map_or(String::new(), |n| {
            self.ui.as_ref().map_or(String::new(), |u| u.string(n))
        });
        self.water_message(id, NOT_FILLED, &name);
    }

    /// Tells that tank `id` was not drained (10551).
    pub(super) fn not_drained(&mut self, id: u32) {
        self.water_message(id, NOT_DRAINED, "");
    }

    /// The drain button (4.7): free; refused while an animal is in the tank (10551, with a gate).
    pub(super) fn tank_drain(&mut self) {
        let Some((id, _)) = self.panel_tank() else {
            return;
        };
        playing!(self, game);
        let purity = game.world.tank(id).map(|t| t.purity);
        let drained = game.world.drain(id);
        if game.world.tank(id).is_some_and(|t| !t.filled) {
            game.world.note_water(id, purity, true, 0.0);
        }
        game.panel.clock.force = true;
        if !drained {
            self.not_drained(id);
        }
        self.exhibits_told();
    }
}
