//! The walk start of a guest on a building target (guest buildings 6.2): [`Cx::head_for`] and the
//! building step it ends in.

use super::CROWDED;
use crate::goal::Cx;

impl Cx<'_, '_> {
    /// Guest buildings 6.2: the guest takes building `b` for `need` and sets out for the entrance
    /// of the nearest open slot: task 0x66, or 0x67 for a type with a direct entrance. Whether it
    /// did. If not (guest buildings 6.2 point 2, goals 12.2.1 point 2): a guest thinks 10243 when
    /// the building is at its capacity and the goal record has a target tile; a returning guest
    /// recovers from the water and the start counts as done; any other guest clears its goal,
    /// which raises its wandered flag.
    pub(in crate::goal) fn head_for(&mut self, b: u32, need: &'static str) -> bool {
        self.head_for_at(b, need, false)
    }

    /// [`Cx::head_for`]; `shortcut` for the searches that pass 1 to the walk start (the energy
    /// seek and the first trash search), whose failure is never the water recovery.
    pub(in crate::goal) fn head_for_at(
        &mut self,
        b: u32,
        need: &'static str,
        shortcut: bool,
    ) -> bool {
        let mut prior = None;
        if let Some(g) = self.guest() {
            prior = g.need;
            (g.need, g.building) = (Some(need), b);
        }
        self.building_step(b, shortcut, prior)
    }

    /// The building step of guest buildings 6.2 on the guest's building target, whose need being
    /// served (`prior` is the one before, for the shortcut) is kept as it is.
    pub(in crate::goal) fn building_step(
        &mut self,
        b: u32,
        shortcut: bool,
        prior: Option<&'static str>,
    ) -> bool {
        let tiled = self.record().target.tile.is_some();
        if self.set_out(b) {
            return true;
        }
        let returning = self.guest().is_some_and(|g| g.returning.is_some());
        if self.guest().is_some() {
            if tiled && self.at_capacity(b) {
                self.think(CROWDED, Some(b));
            }
            if returning && !shortcut {
                self.recover_from_water(b);
                return true;
            }
            // Goals 12.2.1: the energy seek and the first trash search end in the shortcut.
            if !(shortcut && self.sit_or_trash(prior)) {
                self.clear_goal();
            }
        }
        self.clear_target();
        false
    }

    /// Guests 6.4 and 7.3: the need being served, the building and its position, with no walk
    /// started and none stopped.
    pub(super) fn store_target(&mut self, b: u32, need: &'static str) {
        let at = self
            .building(b)
            .and_then(|(e, _)| e.common.map(|c| (c.x, c.y)));
        if let Some(g) = self.guest() {
            g.need = Some(need);
            g.building = b;
            if let Some(p) = at {
                g.entrance = p;
            }
        }
    }

    /// 0x67 decide (goals 11.3, 11.3.4 point 2): the walk of the last tile, to the entrance tile
    /// of the entrance the building step kept, forced. No path or no walk ends the goal.
    pub(in crate::goal) fn entrance_decide(&mut self) {
        let entrance = self.aim().map(|(_, _, e)| *e);
        let Some(t) = entrance.and_then(|e| self.tile_at(e)) else {
            return self.clear_goal();
        };
        if !(self.path_to(t, false) && self.return_walk(true, false)) {
            return self.clear_goal();
        }
        self.unit.goal.record.target.set_tile(self.world, Some(t));
    }

    /// 0x68 decide (goals 11.3, 11.3.2): a user that stays outside or is put inside is done on its
    /// own tile, at the entrance; any other walks to the inside tile found from its own tile (the
    /// slot is not read), and a refused walk, a result off the map or a building that is gone ends
    /// the goal.
    pub(in crate::goal) fn enter_decide(&mut self) {
        let id = self.target().0;
        let Some((_, kind)) = self.building(id) else {
            return self.clear_goal();
        };
        let own = self.tile();
        if kind.outside || kind.teleports {
            return self.unit.goal.record.target.set_tile(self.world, own);
        }
        let Some(t) = self.inside_tile(id) else {
            return self.clear_goal();
        };
        // The step from the unit's tile towards it must be open (goals 11.3.2 point 8).
        if !self.first_step_open(t) {
            return self.clear_goal();
        }
        // The walk into the building looks at the edge cost only (pathfinding 4.2).
        self.unit.through_building = true;
        if !(self.path_to(t, false) && self.return_walk(true, false)) {
            self.unit.through_building = false;
            return self.clear_goal();
        }
        self.unit.goal.record.target.set_tile(self.world, Some(t));
    }
}
