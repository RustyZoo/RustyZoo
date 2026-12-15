//! The units held off the map or off a list (carried, hidden, unlisted): how they are set, and
//! how they keep it across the rebuild of the scene; the scene followed in place.

use super::{World, scene_object};
use crate::render::order::Held;

/// How the entity list moved since the scene was built: the owner index still counts the old one.
#[derive(Clone, Copy)]
pub(super) enum Shift {
    /// The entity at this position left the list.
    Removed(usize),
    /// An entity was put in the list at this position.
    Inserted(usize),
}

impl Shift {
    /// The position now of the entity that stood at `old`; none if it is the one removed.
    fn now(self, old: usize) -> Option<usize> {
        match self {
            Shift::Removed(r) if old == r => None,
            Shift::Removed(r) => Some(old - usize::from(old > r)),
            Shift::Inserted(i) => Some(old + usize::from(old >= i)),
        }
    }
}

impl Shift {
    /// The place of a slot between two entities (the one a held building leaves) after the move:
    /// it stays after the entities before it.
    pub(super) fn slot(self, at: usize) -> usize {
        match self {
            Shift::Removed(r) => at - usize::from(r < at),
            Shift::Inserted(i) => at + usize::from(i < at),
        }
    }
}

impl World {
    /// The ids of the units held off the map or off a list, with how. They keep how they are held
    /// across the rebuild: a carried unit is on no list and not painted (simulation 6.2), a
    /// hidden user is not painted but stays on its list (guest buildings 6.4 point 6), a unit
    /// off its list stays off it (6.7.1).
    pub(super) fn held_units(&self, shift: Option<Shift>) -> Vec<(u32, Held)> {
        (self.scene.held())
            .filter_map(|(o, held)| {
                let at = shift.map_or(Some(self.owner[o]), |s| s.now(self.owner[o]))?;
                let id = self.zoo.entities.get(at)?.common.as_ref()?.id;
                Some((id, held))
            })
            .collect()
    }

    /// Follows in the index an entity put at the end of the list, or one taken out that holds no
    /// slot (a guest arriving or leaving), as a build of the index from the entities would; false
    /// when the index is to be built: another change, or a scene that is no longer what a build
    /// gives (an entity or a tile changed without it).
    pub(super) fn reindex(&mut self, shift: Option<Shift>) -> bool {
        if self.moved {
            return false;
        }
        match shift {
            Some(Shift::Inserted(at)) if at + 1 == self.zoo.entities.len() => {
                let shape = self.shapes.get(at).copied().flatten();
                if let Some(object) = scene_object(&self.zoo.entities[at], &shape) {
                    self.scene.push(object);
                    self.owner.push(at);
                }
            }
            Some(Shift::Removed(at)) => {
                let o = self.owner.partition_point(|&e| e < at);
                if self.owner.get(o) == Some(&at) {
                    if !self.scene.remove_free(o) {
                        return false;
                    }
                    self.owner.remove(o);
                }
                self.owner[o..].iter_mut().for_each(|e| *e -= 1);
            }
            _ => return false,
        }
        self.scene.sort_lists();
        let objects = (self.zoo.entities.iter().zip(&self.shapes).enumerate())
            .filter_map(|(at, (e, s))| Some((at, scene_object(e, s)?)));
        let followed = (self.owner.iter().copied()).zip(self.scene.objects.iter().copied());
        self.scene.is_built_on(&self.zoo.tiles) && objects.eq(followed)
    }

    /// Holds the units again in the rebuilt scene; one that is gone is let go.
    pub(super) fn hold_again(&mut self, held: Vec<(u32, Held)>) {
        for (id, held) in held {
            let Some(at) = self.find(id) else {
                continue;
            };
            match held {
                Held::Unlisted => self.unlist_unit(at),
                Held::Hidden => self.hide_unit(at),
                Held::Lifted => self.lift_unit(at),
                Held::Boxed => {
                    if !self.hold_crate(at) {
                        self.set_crate_flag(at, false);
                    }
                }
            }
        }
    }

    /// Takes the unit at position `at` of the entity list off the map, as the pick-up does (unit
    /// placing 8.2): it stays in the list, stands on no tile and is not drawn, until
    /// [`World::place_unit`] puts it down.
    pub(crate) fn lift_unit(&mut self, at: usize) {
        if let Ok(o) = self.owner.binary_search(&at) {
            self.scene.lift_unit(o);
            self.dirty = true;
        }
    }

    /// Stops painting the unit at position `at` of the entity list; it stays on its tile's unit
    /// list (a user hidden in a building, guest buildings 6.7.1).
    pub(crate) fn hide_unit(&mut self, at: usize) {
        if let Ok(o) = self.owner.binary_search(&at) {
            self.scene.hide_unit(o);
            self.dirty = true;
        }
    }

    /// Takes the unit at position `at` of the entity list off its tile's unit list only (guest
    /// buildings 6.7.1): it keeps its place, is drawn as before and joins a list again at its
    /// first change of tile.
    pub(crate) fn unlist_unit(&mut self, at: usize) {
        if let Ok(o) = self.owner.binary_search(&at) {
            self.scene.unlist_unit(o);
            self.dirty = true;
        }
    }

    /// The footprint in half tiles, along its own axes, of the crate of the animal at `at`
    /// (`cBoxFootprintX/Y`; the plain one for an entity that has none).
    pub(crate) fn box_footprint(&self, at: usize) -> Option<(i32, i32)> {
        let shape = self.shape(at)?;
        Some(shape.forms.map_or(shape.footprint, |forms| forms[1]))
    }

    /// Whether the unit at position `at` holds the quadrants of its crate (unit placing 9.2.1).
    pub(crate) fn holds(&self, at: usize) -> bool {
        self.owner
            .binary_search(&at)
            .is_ok_and(|o| self.scene.boxed(o).is_some())
    }

    /// The footprint of the crate whose quadrants the entity at `at` holds, if it holds any.
    pub(super) fn held_footprint(&self, at: usize) -> Option<(i32, i32)> {
        let o = self.owner.binary_search(&at).ok()?;
        self.scene.boxed(o)
    }

    /// The crate at position `at` takes its box quadrants around where it stands and leaves its
    /// tile's list, as the add of a unit with the map flag does (unit placing 9.2.1 point 2), all
    /// or none; the flag is saved. Only the slot test is made: the fit test is the caller's.
    pub(crate) fn hold_crate(&mut self, at: usize) -> bool {
        let (Some(fp), Ok(o)) = (self.box_footprint(at), self.owner.binary_search(&at)) else {
            return false;
        };
        let held = self.scene.hold(o, fp);
        if held {
            self.set_crate_flag(at, true);
            self.dirty = true;
        }
        held
    }

    /// The crate at position `at` frees the quadrants it holds and stands on its tile's list again.
    pub(crate) fn free_crate(&mut self, at: usize) {
        if let Ok(o) = self.owner.binary_search(&at) {
            self.scene.release(o);
            self.dirty = true;
        }
    }

    /// The map flag of the unit at position `at` (unit placing 9.2.1): the crate holds, or held
    /// before it was picked up, the quadrants of its box.
    pub(crate) fn crate_flag(&self, at: usize) -> bool {
        let unit = (self.zoo.entities.get(at)).and_then(|e| e.common.as_ref()?.unit.as_deref());
        unit.is_some_and(|u| u.b11 != 0)
    }

    /// Sets the saved map flag of the unit at position `at`.
    pub(crate) fn set_crate_flag(&mut self, at: usize, on: bool) {
        let Some(c) = self
            .zoo
            .entities
            .get_mut(at)
            .and_then(|e| e.common.as_mut())
        else {
            return;
        };
        if c.unit.is_some() || on {
            let block = c
                .unit
                .get_or_insert_with(|| Box::new(crate::zoo::fresh::unit_new(None)));
            block.b11 = u8::from(on);
        }
    }

    /// The crates a loaded zoo saved with the map flag take their quadrants at once, the slot test
    /// only; one that finds a quadrant held stays a unit (unit placing 9.2.1 point 5).
    pub(super) fn load_crates(&mut self) {
        for at in 0..self.zoo.entities.len() {
            let e = &self.zoo.entities[at];
            let crated = e.common.as_ref().is_some_and(|c| {
                e.class == "animals" && c.animal.as_ref().is_some_and(|a| a.crated)
            });
            if crated && self.crate_flag(at) && !self.hold_crate(at) {
                self.set_crate_flag(at, false);
            }
        }
    }

    /// Whether an object holding a quarter of tile `t` has a footprint other than exactly 1 by 1
    /// half tiles: the tile then keeps its shape when the ground is shaped.
    pub(crate) fn sized(&self, t: usize) -> bool {
        (0..4)
            .filter_map(|q| self.quadrant(t, q))
            .filter_map(|e| self.quad_footprint(e))
            .any(|fp| fp != (1, 1))
    }

    /// The footprint of the entity at `e` that holds quadrants: its crate's for a crate (unit
    /// placing 9.2.1 point 12), else its shape's.
    pub(super) fn quad_footprint(&self, e: usize) -> Option<(i32, i32)> {
        self.held_footprint(e)
            .or_else(|| self.shapes[e].map(|s| s.footprint))
    }

    /// Whether the object holding the quarter of tile `t` at local (32..64, 32..64) has a footprint
    /// above 2 half tiles in x or in y.
    pub(crate) fn big(&self, t: usize) -> bool {
        self.quadrant(t, 3)
            .and_then(|e| self.quad_footprint(e))
            .is_some_and(|fp| fp.0 > 2 || fp.1 > 2)
    }

    /// Whether the entity at position `at` is painted.
    #[cfg(test)]
    pub(crate) fn is_drawn(&self, at: usize) -> bool {
        self.fits(at)
    }

    /// Paints the unit at position `at` where it stands, on no tile list.
    pub(crate) fn paint_unit(&mut self, at: usize) {
        if let Ok(o) = self.owner.binary_search(&at) {
            self.scene.paint_unit(o);
            self.dirty = true;
        }
    }
}
