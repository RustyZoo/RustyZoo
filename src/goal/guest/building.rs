//! The use of buildings by guests and, for the chain of tasks 0x66 to 0x6a, by animals going to a
//! shelter: the seek of a need ([`Cx::seek`], guests 6.4 to 6.9, 7), the chain
//! of tasks 0x66 to 0x6a (goals 11.3; guest buildings 6 and 7) and eating (goals 11.4, guests 9).
//!
//! A building target is a building id on the guest ([`crate::guest::Guest::building`]) with the
//! slot and entrance it was given; the guest walks to the entrance (0x66, 0x67), to the slot (0x68),
//! is a user for the time inside (0x6a) and is released (0x69). The users, the counts and the
//! income are the building's ([`crate::building::Live`]). The thoughts and the notes left on a
//! tile are the thoughts issue's; the log lines are `building use` and `building buy`.

use super::super::{
    Cx, ENTER_BUILDING, ENTRANCE, EXIT_BUILDING, GO_BUILDING as GO, SHOWTRICK, USE,
};
use super::IN_BUILDING;
use crate::behaviour::Op;
use crate::building::items::{Item, LITTER};
use crate::building::{self, Kind, Live, Mood, Point};
use crate::guest::{Guest, NO_SLOT};
use crate::unit::Part;
use crate::zoo::Entity;

mod eat;
mod head;
mod inside;
mod litter;
mod ride;
mod shortcut;

pub(in crate::goal) use ride::Ride;
pub(crate) use ride::rides_loaded;

/// The thought of a guest too crowded to be served by a building (guests 7.2).
pub(super) const CROWDED: i32 = 10243;

/// The thoughts of a need: wanting it and finding nothing to serve it (guests 14).
fn wants(need: &str) -> (i32, i32) {
    match need {
        "bathroom" => (10084, 10086),
        "food" => (10079, 10081),
        "drink" => (10082, 10083),
        "energy" => (10092, 10093),
        _ => (10090, 10091),
    }
}

/// The slot of an item by need (guests 9.2).
fn slot_of(need: &str) -> Option<usize> {
    match need {
        "food" | "eat" => Some(0),
        "drink" => Some(1),
        "fungift" => Some(2),
        "gift" => Some(3),
        "trash" => Some(4),
        _ => None,
    }
}

impl Cx<'_, '_> {
    fn guest(&mut self) -> Option<&mut Guest> {
        match &mut self.unit.part {
            Part::Guest(g) => Some(g),
            _ => None,
        }
    }

    /// The building `id`: a copy of its entity and its kind.
    pub(in crate::goal) fn building(&self, id: u32) -> Option<(Entity, Kind)> {
        let e = self.world.zoo.entities.get(self.world.find(id)?)?.clone();
        let kind = building::kind_of(self.ctx.cat, &e, self.world.units.prices.default)?;
        Some((e, kind))
    }

    /// The type of the unit, which the slots of a building test (guest buildings 6.1 point 7).
    pub(in crate::goal) fn species(&self) -> Option<building::Species> {
        let e = self.world.zoo.entities.get(self.at)?;
        let egg = matches!(&self.unit.part, Part::Animal(a) if a.egg);
        let mut who = building::Species::of(self.ctx.cat, e, egg)?;
        if let Part::Guest(g) = &self.unit.part {
            who.grandstand = g.need == Some("grandstand");
            who.returning = g.returning;
        }
        Some(who)
    }

    fn tile_at(&self, (x, y): Point) -> Option<usize> {
        self.world.tile_index(x.div_euclid(64), y.div_euclid(64))
    }

    /// Guests 7.1 and 7.2: the building that satisfies `need` nearest to the guest within
    /// `radius` tiles, with the expensive ones farther and the cheap ones nearer; a tie is
    /// drawn. When none is found and `crowded` the draw of the crowded building is made: the
    /// error holds the one drawn among all that satisfy the need, if any.
    pub(super) fn nearest(
        &mut self,
        need: &str,
        radius: i64,
        crowded: bool,
    ) -> Result<u32, Option<u32>> {
        let here = self.tile().ok_or(None)?;
        let who = self.species();
        let (all, ties) =
            building::satisfiers(self.world, self.ctx.cat, here, need, radius, who.as_ref());
        let rng = &mut *self.ctx.rng;
        match ties.len() {
            0 if crowded && !all.is_empty() => Err(Some(all[rng.pick(all.len() as u32) as usize])),
            0 => Err(None),
            n => Ok(ties[rng.pick(n as u32) as usize]),
        }
    }

    /// The seek part of a need check (guests 6.4 to 6.9): a guest that is not heading for a
    /// building looks for one that satisfies `need`. The energy seek has the class radius and,
    /// finding nothing, resets the goal and raises the wandered flag.
    pub(crate) fn seek(&mut self, need: &'static str) {
        let Some(k) = crate::guest::keys(self.world, self.ctx.cat, self.at) else {
            return;
        };
        if self.guest().is_none() || self.heads_for_need() {
            return;
        }
        let energy = need == "energy";
        let radius = if energy { k.search_radius } else { 46_340 };
        let (want, none) = wants(need);
        self.think(want, None);
        let found = self.nearest(need, i64::from(radius), !energy);
        match found {
            // The bathroom, hunger, thirst and gift seeks store the target and return; the
            // ladder starts the walk once the guest's own walk is over (guests 6.4).
            Ok(b) if !energy => return self.store_target(b, need),
            Ok(b) if self.head_for_at(b, need, true) => return,
            Err(Some(b)) => self.think(CROWDED, Some(b)),
            _ => self.think(none, None),
        }
        if energy {
            self.reset();
            self.unit.goal.wandered = true;
        }
    }

    /// Guests 6.4 and 7.3: the need being served, the building and its position, with no walk
    /// started and none stopped.
    fn store_target(&mut self, b: u32, need: &'static str) {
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

    /// The first open slot of building `id` whose entrance the guest can reach, the nearest
    /// first (guest buildings 6.2); the guest then holds the path to the entrance. Without one
    /// its path stays as it was.
    fn open_slot(&mut self, id: u32) -> Option<(usize, Point)> {
        let (e, kind) = self.building(id)?;
        let c = self.world.zoo.entities.get(self.at)?.common.as_ref()?;
        let (from, here) = ((c.x, c.y), self.tile());
        let who = self.species();
        let live = self.world.units.buildings.get(&id);
        let list = building::entrances(self.world, &e, &kind, live, from, who.as_ref());
        let saved = (
            self.unit.path.clone(),
            self.unit.levels.clone(),
            self.unit.destination,
        );
        for (_, slot, p) in list {
            if let Some(t) = self.tile_at(p)
                && (Some(t) == here || self.path_to(t, false))
            {
                return Some((slot, p));
            }
        }
        (self.unit.path, self.unit.levels, self.unit.destination) = saved;
        None
    }

    /// Whether building `id` has a slot and its users have reached `cCapacity` (the crowded test
    /// of guest buildings 6.2 point 2).
    fn at_capacity(&self, id: u32) -> bool {
        let Some((_, kind)) = self.building(id) else {
            return false;
        };
        let live = self.world.units.buildings.get(&id);
        let users = live.map_or(0, |l| l.users_now() as usize);
        !kind.slots.is_empty() && users >= kind.capacity.max(0) as usize
    }

    /// The walk of [`Cx::head_for`] to the entrance of the nearest open slot of building `b`.
    pub(in crate::goal) fn set_out(&mut self, b: u32) -> bool {
        let Some((_, kind)) = self.building(b) else {
            return false;
        };
        if IN_BUILDING.contains(&self.record().task) {
            return true;
        }
        // The building target and its tiles are set: the cost is written back (pathfinding 6.5).
        self.cost_back();
        let Some((slot, p)) = self.open_slot(b) else {
            return false;
        };
        // The slot is written before the step test and the walk start, so a failed start keeps it
        // (goals 11.3.1 point 2).
        if let Some((_, s, e)) = self.aim() {
            (*s, *e) = (slot, p);
        }
        let Some(t) = self.tile_at(p) else {
            return false;
        };
        // An entrance on the unit's own tile is a walk like any other: the path becomes that tile
        // (pathfinding 3.1 point 4), so an older walk does not carry the unit away from it.
        if Some(t) == self.tile() && !self.path_to(t, false) {
            return false;
        }
        // The step into the building is tested from the entrance tile (guest buildings 6.2
        // point 3.2).
        if let Some(inside) = self.inside_tile_from(b, t)
            && !self.step_open(t, inside)
        {
            return false;
        }
        // 0x66 ends on the tile before the entrance tile; 0x67 of a direct entrance goes all the
        // way (guest buildings 6.2 points 3.3 and 3.4).
        let stop = match kind.direct {
            true => t,
            false => self.stop_short().unwrap_or(t),
        };
        if !self.return_walk(true, false) {
            return false;
        }
        self.set_task(if kind.direct { ENTRANCE } else { GO }, 0, b, Some(stop));
        true
    }

    /// The unit has no building target and a guest serves no need; a guest forgets its slot (goals
    /// 11.3.1 point 2), an animal keeps its slot.
    /// An animal keeps the need byte it has (shows 32.1 point 2).
    pub(in crate::goal) fn clear_target(&mut self) {
        if let Some(g) = self.guest() {
            g.need = None;
        }
        // An animal's reset does not write the slot (goals 11.3.1 point 2).
        let guest = self.guest().is_some();
        if let Some((b, s, _)) = self.aim() {
            *b = 0;
            if guest {
                *s = NO_SLOT;
            }
        }
    }

    /// The building target of a guest or an animal (a shelter): the building, 0 for none, the slot
    /// and the entrance.
    fn aim(&mut self) -> Option<(&mut u32, &mut usize, &mut Point)> {
        match &mut self.unit.part {
            Part::Guest(g) => Some((&mut g.building, &mut g.slot, &mut g.entrance)),
            Part::Animal(a) => Some((&mut a.building, &mut a.slot, &mut a.entrance)),
            _ => None,
        }
    }

    /// The building and the slot the unit aims at; 0 and 0 for a unit with no target.
    pub(in crate::goal) fn target(&mut self) -> (u32, usize) {
        self.aim().map_or((0, 0), |(b, s, _)| (*b, *s))
    }

    /// The need being served: a guest's, `animalrest` for an animal with a shelter, `showtrick` for
    /// one at a toy.
    fn need(&mut self) -> Option<&'static str> {
        match &self.unit.part {
            Part::Guest(g) => g.need,
            Part::Animal(a) => {
                (a.building != 0).then_some(match a.need == crate::guest::TOY_NEED {
                    true => SHOWTRICK,
                    false => crate::animal::NEED,
                })
            }
            _ => None,
        }
    }

    /// The building a unit aims at: its building target, else the task's target.
    fn target_building(&mut self) -> u32 {
        match self.aim() {
            Some((b, _, _)) => *b,
            None => self.record().target.id,
        }
    }

    /// Guests visit 3.5: a guest that has used an attraction (the stay's check done, the release
    /// of a user visible inside), or gives it up at a step of the chain, has seen it; its tile joins the seen list. Only a building that satisfies `fun` or `showtrick` is a site.
    fn saw(&mut self, id: u32) {
        let at = self
            .building(id)
            .filter(|(_, k)| k.satisfies("fun") || k.satisfies("showtrick"));
        let tile = at.and_then(|(e, _)| e.common.and_then(|c| self.tile_at((c.x, c.y))));
        if let (Some(t), Some(g)) = (tile, self.guest()) {
            crate::guest::view::see(g, t);
        }
    }

    /// Whether building `id` exists and satisfies the need being served, for a unit that holds a
    /// slot (goals 11.3, 11.3.1 point 4: the slot search finds no building otherwise).
    fn serves(&mut self, id: u32) -> bool {
        if self.guest().is_some_and(|g| g.slot == NO_SLOT) {
            return false;
        }
        let need = self.need();
        (self.building(id)).is_some_and(|(_, k)| need.is_none_or(|n| k.satisfies(n)))
    }

    /// A building with no free slot (goals 11.3): a guest thinks it is crowded, the building joins
    /// its seen list when it is a site, and the goal ends.
    fn crowded(&mut self, id: u32) {
        if self.guest().is_some() {
            self.think(CROWDED, Some(id));
        }
        self.saw(id);
        self.clear_goal();
    }

    /// 0x66 complete (goals 11.3): at the entrance the unit goes on (0x67) when the slot it holds still
    /// takes it, else it finds the building crowded; no other slot is looked for (guest buildings
    /// 6.9.5 point 2).
    pub(in crate::goal) fn building_arrived(&mut self) {
        self.cost_back();
        let (id, slot) = self.target();
        // A building that is gone (rubble) or no longer serves the need only ends the goal: no
        // thought, no note (goals 11.3).
        if !self.serves(id) {
            return self.clear_goal();
        }
        if !self.may_add(id, slot) {
            return self.crowded(id);
        }
        self.set_task(ENTRANCE, 0, id, None);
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

    /// 0x67 complete: with its slot taken the building is crowded, whatever its price; a charging
    /// attraction or show building with an expensive price turns a guest away angry (an animal
    /// never, shows 30.6 point 2); else the unit takes the slot and goes on to 0x68, with no
    /// target: the decide of 0x68 starts the walk at the next update.
    pub(in crate::goal) fn entrance_arrived(&mut self) {
        self.cost_back();
        let Some((id, slot)) = self.aim().map(|(b, s, _)| (*b, *s)) else {
            return;
        };
        let Some((_, kind)) = self.building(id).filter(|_| self.serves(id)) else {
            return self.clear_goal();
        };
        if !self.may_add(id, slot) {
            return self.crowded(id);
        }
        // Guest buildings 7.3: only a building that satisfies `fun` or `showtrick` refuses.
        // Enhanced (12.2 point 20.1): a returning guest paid when it went out and is not tested.
        let returning = self.guest().is_some_and(|g| g.returning.is_some());
        let shown = kind.satisfies("fun") || kind.satisfies("showtrick");
        let tested = self.guest().is_some() && !(self.world.fixes && returning);
        if tested && kind.commerce && shown && self.mood(id, &kind) == Mood::Angry {
            self.react(Mood::Angry, id);
            self.saw(id);
            // A returning guest keeps its done goal: it is turned away again at each update
            // (guest buildings 12.2 point 20, open point 13).
            if returning {
                return;
            }
            self.reset();
            self.unit.goal.wandered = true;
            return;
        }
        self.set_task(ENTER_BUILDING, 0, id, None);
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

    /// 0x68 check done: one time in 15 the goal ends when the building is gone or no longer
    /// serves the need (a full slot is left to the complete); done at the slot.
    pub(in crate::goal) fn enter_check_done(&mut self) {
        let id = self.target().0;
        if self.ctx.rng.pick(15) == 0 && !self.serves(id) {
            // A toy trick that loses its toy here tells the show it failed (shows 30.6 point 1,
            // issue 1123); the original waits for ever.
            if self.world.fixes && self.toy_need() {
                return self.clear_goal();
            }
            return self.reset();
        }
        if self.reached(false) {
            self.record().done = true;
        }
    }

    /// Whether the user of a building of this kind is released by its use set (guest buildings
    /// 6.4.1, 6.5, 12.1): a guest or an animal that is visible inside (bench, picnic table, shelter).
    fn uses_set(&self, kind: &Kind) -> bool {
        matches!(self.unit.part, Part::Animal(_) | Part::Guest(_)) && !kind.hide && !kind.outside
    }

    /// 0x68 complete: the building takes the unit as a user; a user visible inside starts its use
    /// set instead, which does (guest buildings 6.4, 6.4.1).
    pub(in crate::goal) fn enter_arrived(&mut self) {
        self.unit.path.clear();
        let (id, slot) = self.target();
        // A building that no longer serves the need ends the goal only (goals 11.3, 11.3.1).
        if !self.serves(id) {
            return self.clear_goal();
        }
        let set = self.building(id).filter(|(_, k)| self.uses_set(k));
        let started = match set {
            Some((e, _)) if self.may_add(id, slot) => {
                // A set without `fEnterBuilding` (the base data) follows the 1.0 program: the
                // building takes the unit here (guest buildings 6.9.7).
                let (name, enters) = self.use_set(&e);
                let added = enters || self.add_user(id, slot);
                if added {
                    self.start_with(&name, false, true);
                }
                added
            }
            Some(_) => false,
            None => self.add_user(id, slot),
        };
        match started {
            true => self.set_task(USE, 0, id, None),
            false if self.building(id).is_some() => self.crowded(id),
            false => self.clear_goal(),
        }
    }

    /// The use set of a visible-inside user of building `e` and whether it adds the unit itself
    /// with `fEnterBuilding` (guest buildings 6.4.1, 6.9.7). A trick's set names the trick, not
    /// the need.
    fn use_set(&mut self, e: &Entity) -> (String, bool) {
        let need = self.need().unwrap_or_default();
        let need = (self.trick_name())
            .filter(|_| need == SHOWTRICK)
            .unwrap_or(need.into());
        let name = format!("b{}{need}{}", e.subtype, self.target().1);
        let unit = &self.world.zoo.entities[self.at];
        let calls = self.data.set(unit, &name).unwrap_or_default();
        let enters = calls.iter().any(|c| c.op == Op::EnterBuilding);
        (name, enters)
    }

    /// Guest buildings 6.1: the building `id` takes the unit in slot `slot`.
    fn may_add(&self, id: u32, slot: usize) -> bool {
        let Some((e, kind)) = self.building(id) else {
            return false;
        };
        let live = self.world.units.buildings.get(&id);
        building::can_add(self.world, &e, &kind, live, slot, self.species().as_ref())
    }

    /// `fEnterBuilding` of a use set (guest buildings 6.4.1): the building adds the unit when it
    /// serves the need and has room; else everything stops, and the set still asked for stays.
    pub(in crate::goal) fn set_enters(&mut self) {
        let (id, slot) = self.target();
        let serves = self
            .need()
            .is_some_and(|n| self.building(id).is_some_and(|(_, k)| k.satisfies(n)));
        if self.record().task == USE && !(serves && self.add_user(id, slot)) {
            // A toy that cannot take the animal aborts its trick (shows 23.4 point 3).
            if self.toy_need() {
                self.tell_trick(crate::show::event::FAILED);
            }
            let runner = &self.unit.runner;
            let pending = runner
                .queued()
                .map(|p| (p.to_string(), runner.queued_flag()));
            super::super::stop_use(self.unit);
            pending
                .iter()
                .for_each(|(p, f)| self.unit.runner.keep(p, *f));
        }
    }

    /// Enhanced build, issue 675 (guest buildings 6.4.1): the top set of a unit in task 0x6a at a
    /// visible-inside building ended with no stop: the unit leaves as a user, and a goal that is
    /// still the use is reset as when the entry fails. A set without `fEnterBuilding` ends by the
    /// time instead (6.9.7).
    pub(in crate::goal) fn use_set_ended(&mut self) {
        if self.record().task != USE {
            return;
        }
        let id = self.target().0;
        let Some((e, _)) = self.building(id).filter(|(_, k)| !k.hide && !k.outside) else {
            return;
        };
        if !self.use_set(&e).1 {
            return;
        }
        let unit = self.unit.id;
        let listed = (self.world.units.buildings.get(&id))
            .is_some_and(|l| l.users.iter().any(|u| u.0 == unit));
        if listed {
            self.remove_user();
        }
        if self.record().task == USE {
            super::super::stop_use(self.unit);
        }
    }

    /// `fExitBuilding` of a use set (guest buildings 6.4.1): a normal leave. A type whose users use
    /// the exit puts the unit there and resets its goal, which ends the use (6.5, 6.7).
    pub(in crate::goal) fn set_exits(&mut self) {
        if self.record().task != USE {
            return;
        }
        let id = self.target().0;
        let uses_exit = self.building(id).is_some_and(|(_, k)| k.uses_exit);
        // Leaving a toy ends the trick (shows 23.4 point 4).
        if self.toy_need() && self.building(id).is_some() {
            self.tell_trick(crate::show::event::FINISHED);
        }
        self.saw(id);
        self.remove_user();
        if uses_exit {
            super::super::stop_use(self.unit);
        }
    }

    /// Guest buildings 6.4: the unit becomes a user of slot `slot` of building `id`. The building
    /// lists it and hides it or puts it at the slot; a guest is also counted, thinks, and is sold
    /// an item. Whether it did.
    pub(in crate::goal) fn add_user(&mut self, id: u32, slot: usize) -> bool {
        let Some((e, kind)) = self.building(id) else {
            return false;
        };
        if !self.may_add(id, slot) {
            return false;
        }
        let (unit, now) = (self.unit.id, self.now());
        let live = (self.world.units.buildings.entry(id)).or_insert_with(|| Live::new(&kind));
        live.users.push((unit, slot, now));
        live.tops.insert(slot, unit);
        // A returning guest is not counted, thinks nothing and buys nothing (12.2 point 14).
        let guest = matches!(self.unit.part, Part::Guest(_));
        let returning = matches!(&self.unit.part, Part::Guest(g) if g.returning.is_some());
        if guest && !returning {
            live.guests[0] += 1;
            live.guests[2] += 1;
        }
        if returning {
            live.members.retain(|&m| m != unit);
        }
        let price = live.price;
        self.world.units.building_note(format!("use {id} {unit}"));
        building::use_sound::entered(self.world, self.ctx.cat, id);
        // The slot's seating comes first, whatever the type does with its user (shows 4.3).
        let s = &kind.slots[slot];
        let seat = (s.places.as_ref()).and_then(|p| {
            let live = self.world.units.buildings.get_mut(&id)?;
            live.seat(slot, s.capacity, p, unit, &mut |n| self.ctx.rng.pick(n))
        });
        let spot = building::seat_at(&e, s, seat);
        let face = building::facing(&e, s.facing);
        if seat.is_some() {
            self.unit.snaps = false;
            self.world.place_unit(self.at, spot, face);
        }
        if kind.hide {
            self.unit.hidden = true;
            self.world.hide_unit(self.at);
        } else if kind.outside {
            let tile = (e.common.as_ref()).map(|c| (c.x.div_euclid(64), c.y.div_euclid(64)));
            if let Some(t) = tile.filter(|_| kind.faces_user) {
                crate::animal::food::turn(self.unit, self.world, self.at, t);
            }
        } else if seat.is_none() {
            self.world.place_unit(self.at, spot, face);
        }
        // Guest buildings 6.4 step 7, for a guest: the used thought, the items the building removes,
        // the sale.
        if !guest {
            return true;
        }
        if returning {
            self.pay_show(id, &kind, price);
            return true;
        }
        if !kind.used.is_empty() {
            let at = self.ctx.rng.pick(kind.used.len() as u32) as usize;
            self.think(kind.used[at], None);
        }
        let items = &self.ctx.cat.items;
        let takes = (kind.removes.iter()).any(|n| items.get(n).is_some_and(|i| i.id == LITTER));
        self.bin_litter(id, takes);
        self.sell(id, &kind, price);
        self.pay_show(id, &kind, price);
        true
    }

    /// Shows 7.3: a seat in a grandstand of a show is paid for, whoever sits (a returning guest
    /// too): the show's figures and the cash take the price times the type's factor.
    fn pay_show(&mut self, id: u32, kind: &Kind, price: f32) {
        let show = self.world.units.buildings.get(&id).map_or(0, |l| l.show_id);
        let r = kind.factor * price;
        if show != 0 && crate::show::pay(self.world, show, r) {
            self.world.units.show_income.push(r);
        }
    }

    /// Guest buildings 7.4: a building that sells nothing consumes the guest's item for its need;
    /// else one of its items is drawn and, unless the price is expensive, bought.
    fn sell(&mut self, id: u32, kind: &Kind, price: f32) {
        let need = self.guest().and_then(|g| g.need);
        if kind.sells.is_empty() {
            let item = need.and_then(slot_of).and_then(|s| self.guest()?.items[s]);
            return item.map_or((), |i| self.consume(i));
        }
        let name = &kind.sells[self.ctx.rng.pick(kind.sells.len() as u32) as usize];
        let Some(item) = self.ctx.cat.items.get(name).cloned() else {
            return;
        };
        match self.mood(id, kind) {
            Mood::Angry => return self.react(Mood::Angry, id),
            mood => self.react(mood, id),
        }
        self.world
            .units
            .building_note(format!("buy {id} {name} {price}"));
        let slot = need
            .and_then(slot_of)
            .filter(|&s| s != 4 || self.guest().is_some_and(|g| g.items[4].is_none()));
        if let (Some(s), Some(g)) = (slot, self.guest()) {
            g.items[s] = Some(item.id);
            g.gift &= s != 3;
            if item.now {
                self.consume_item(item);
            }
        }
    }

    /// How the price of building `id` strikes a guest (guest buildings 7.3).
    fn mood(&self, id: u32, kind: &Kind) -> Mood {
        building::mood(self.world, id, kind)
    }

    /// The price reaction (guests 9.4): the happiness changes by the class key, and the thought is
    /// about the building.
    fn react(&mut self, mood: Mood, building: u32) {
        let (world, cat, at) = (&mut *self.world, self.ctx.cat, self.at);
        building::leave::react(world, cat, at, self.unit, mood, building);
    }

    /// Guests 9.3: the guest consumes the first item of name id `id` (guests 9.1 point 3).
    fn consume(&mut self, id: i32) {
        if let Some(item) = self.ctx.cat.items.values().find(|i| i.id == id).cloned() {
            self.consume_item(item);
        }
    }

    /// Guests 9.3: the guest consumes this very item; a sale passes the one it found by name
    /// (guest buildings 7.4 point 4).
    fn consume_item(&mut self, item: Item) {
        let id = item.id;
        let Item {
            record,
            remove,
            litter,
            thought,
            ..
        } = item;
        if thought != 0 {
            self.think(thought, None);
        }
        building::leave::apply(self.unit, record);
        if let Some(g) = self.guest() {
            if remove {
                let at = [0, 1, 3, 4, 2]
                    .into_iter()
                    .find(|&s| g.items[s] == Some(id));
                at.into_iter().for_each(|s| g.items[s] = None);
            }
            if litter && g.items[4].is_none() {
                g.items[4] = Some(LITTER);
            }
        }
    }

    /// 0x6a check done (goals 11.3, guest buildings 6.5): the time inside is over. A building that
    /// is gone, or that does not list the guest, ends the goal.
    pub(in crate::goal) fn use_check_done(&mut self) {
        let id = self.target().0;
        let unit = self.unit.id;
        let entered = self
            .world
            .units
            .buildings
            .get(&id)
            .and_then(|l| l.users.iter().find(|u| u.0 == unit))
            .map(|u| u.2);
        let found = self.building(id).filter(|(_, k)| self.uses_set(k));
        // The use set of a visible-inside user releases it (6.5); a building that is gone ends it.
        // A set without `fEnterBuilding` ends by the time, once it has played out (6.9.7).
        let playing = match found.map(|(e, _)| self.use_set(&e)) {
            Some((_, true)) => return,
            Some((name, false)) => self.unit.runner.plays(&name),
            None => false,
        };
        let kind = self.building(id).map(|b| b.1);
        let (Some(entered), Some(kind)) = (entered, kind) else {
            self.clear_goal();
            return;
        };
        let over = self.now().wrapping_sub(entered) >= kind.time_inside.max(0) as u32;
        let done = over && !kind.holds && !playing;
        if done && !self.record().done {
            self.saw(id);
        }
        self.record().done = done;
    }

    /// A hidden guest is shown again where it stands.
    fn show(&mut self) {
        building::leave::show(self.world, self.at, self.unit);
    }

    /// 0x6a complete: the guest sets out to leave (0x69); the building still lists it.
    pub(in crate::goal) fn use_done(&mut self) {
        self.unit.path.clear();
        let id = self.target().0;
        self.set_task(EXIT_BUILDING, 1, id, None);
    }

    /// 0x69 decide (goals 11.3): a user that uses the exit or stays outside is done where it
    /// stands; any other walks, with the building flag, to one entrance of its slot (one draw;
    /// slot 0 for a unit that has none). A refused walk, a slot with no entrance, an entrance off
    /// the map or a building that is gone sets no target and leaves the flag up: the decide runs
    /// again, with a new draw, at the next update.
    pub(in crate::goal) fn exit_decide(&mut self) {
        if self.record().target.tile.is_some() {
            return;
        }
        let id = self.target_building();
        // No slot reads the entrances of slot 0 (goals 11.3.1 point 4.5).
        let slot = self.target().1 % NO_SLOT;
        let own = self.tile();
        let found = self.building(id);
        if found
            .as_ref()
            .is_some_and(|(_, k)| k.uses_exit || k.outside)
        {
            return self.set_task(EXIT_BUILDING, 1, id, own);
        }
        let entrance = found.and_then(|(e, k)| {
            let list = &k.slots.get(slot)?.entrances;
            let n = (!list.is_empty()).then_some(list.len() as u32)?;
            Some(building::place(&e, list[self.ctx.rng.pick(n) as usize]))
        });
        let tile = entrance.and_then(|p| self.tile_at(p));
        self.unit.through_building = true;
        let Some(t) = tile else {
            return;
        };
        if self.path_to(t, false) && self.start_walk(false, false, true) {
            self.set_task(EXIT_BUILDING, 1, id, Some(t));
        }
    }

    /// Guest buildings 6.6: the building lets the guest go. A charging building books its price
    /// times its factor as concessions; the type's change record is given to the guest; a type
    /// whose users use the exit puts it there (6.7), any other shows a hidden guest where it stands.
    pub(in crate::goal) fn remove_user(&mut self) {
        let id = self.target().0;
        let unit = self.unit.id;
        self.unit.snaps = true;
        let Some((e, kind)) = self.building(id) else {
            return self.show();
        };
        let me = Some((unit, self.record().task));
        let Some(slot) = building::top::yank(self.world, id, unit, me) else {
            return self.show();
        };
        let (world, cat, at) = (&mut *self.world, self.ctx.cat, self.at);
        building::leave::pay(world, cat, at, self.unit, id, &kind);
        match kind.uses_exit {
            true => {
                let out =
                    building::leave::put_out(self.world, cat, self.at, self.unit, &e, &kind, slot);
                if !out {
                    crate::goal::stop_use(self.unit);
                }
            }
            false => self.show(),
        }
        building::ret::left(self.world, self.unit, id, &e, &kind, false);
    }

    /// Goals 6.2, guest buildings 11.3: a unit on tile `t` whose quarter 3 holds a building of a
    /// whole tile or more that stops it (on a tank tile, only within the building's depth and
    /// height), out of a tank and outside tasks 0x68 to 0x6a, is sent out of it (0x69). Its slot
    /// is forgotten; it does not move and nothing is drawn.
    pub(in crate::goal) fn send_out(&mut self, t: usize) {
        let Some(e) = self.world.quadrant(t, 3) else {
            return;
        };
        let b = &self.world.zoo.entities[e];
        let here = self.world.zoo.entities.get(self.at);
        let (Some(s), Some(c), Some(u)) = (
            self.world.shape(e),
            b.common.as_ref(),
            here.and_then(|u| u.common.as_ref()),
        ) else {
            return;
        };
        let through = if self.unit.mover.tall {
            s.walkable.1
        } else {
            s.walkable.0
        };
        if b.class != "building"
            || matches!(self.mode(), 1 | 3)
            || through
            || !crate::path::in_reach(self.world, e, t, u.z.div_euclid(16))
            || s.footprint.0.saturating_mul(s.footprint.1) <= 3
            || IN_BUILDING.contains(&self.unit.goal.record.task)
        {
            return;
        }
        let id = c.id;
        self.reset();
        if let Some((b, _, _)) = self.aim() {
            *b = id;
        }
        self.set_task(EXIT_BUILDING, 1, id, None);
    }

    /// 0x69 check done: one time in 15 the building is looked at again (it is gone: the goal ends
    /// and the guest is shown) and the goal is done when quarter 3 of the unit's tile holds no
    /// building; done at the target.
    pub(in crate::goal) fn exit_check_done(&mut self) {
        let id = self.target_building();
        if self.ctx.rng.pick(15) == 0 {
            if self.building(id).is_none() {
                return self.reset();
            }
            let on = (self.tile()).and_then(|t| self.world.quadrant(t, 3));
            if on.is_none_or(|e| self.world.zoo.entities[e].class != "building") {
                self.record().done = true;
            }
        }
        if self.reached(false) {
            self.record().done = true;
        }
    }

    /// 0x69 complete (goals 11.3): the building lets the guest go; one that holds no food wanders
    /// on after a stand (guests 8). Any other unit is only shown and reset.
    pub(in crate::goal) fn exit_done(&mut self) {
        self.unit.through_building = false;
        let building = self.target_building();
        // A guest with no slot leaves the building untouched (goals 11.3.1 point 4.5).
        if self.aim().is_some() && self.guest().is_none_or(|g| g.slot != NO_SLOT) {
            self.remove_user();
        }
        // A failed exit left it hidden; the goal shows it whatever the removal did (6.7.1).
        if std::mem::take(&mut self.unit.hidden) {
            self.world.paint_unit(self.at);
        }
        self.reset();
        // A guest that has just left a return building rides on the water, wandered flag down
        // (guest buildings 12.2 point 16).
        // One that finds no building there gives target id 0, so that the ride's init fails
        // (open point 12).
        if self.guest().is_some_and(|g| g.returning.is_some()) {
            self.unit.animation = Default::default();
            let target = self.building(building).map_or(0, |_| building);
            return self.set_task(super::super::RETURN_TO_BUILDING, 0, target, None);
        }
        if let Some(g) = self.guest() {
            let food = g.items[0].is_some();
            self.unit.goal.wandered = !food;
        }
    }
}

#[cfg(test)]
mod tests;
