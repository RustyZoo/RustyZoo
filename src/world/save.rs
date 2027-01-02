//! The state a saved game takes from the live world and gives back (save games 7, 9): the
//! thoughts and the habitat record of each exhibit.

use super::{Shape, World};
use crate::building::Kind;
use crate::entity::type_of;
use crate::entity::{Catalogue, EntityType};
use crate::exhibit::{EXTERIOR, GROUNDS};
use crate::goal;
use crate::guest::thought::Thought;
use crate::render::tank_kind;
use crate::timing::Date;
use crate::unit::{Part, Unit};
use crate::zoo::{Common, Entity, HabitatInfo, Target, Zoo, animal_new, fresh};
use crate::{animal, guest};
use std::collections::HashSet;

/// The target block of a unit from its live state: the numbers of the goal and job objects it holds
/// (-1 for none) and the goal record (task, job, targets and ids, done flags, start, duration).
fn live_goal(u: &Unit, t: &mut Target) {
    let record = &u.goal.record;
    (t.active, t.active_sub) = u.goal.held();
    let pos = |p: &goal::Target| p.pos.map_or([-1; 3], |(x, y, z)| [x, y, z]);
    (t.goal, t.sub_goal) = (i32::from(record.task), i32::from(record.job));
    (t.words, t.bytes) = (
        [record.target.id, record.job_target.id],
        [u8::from(record.done), u8::from(record.job_done)],
    );
    (t.target, t.sub_target) = (pos(&record.target), pos(&record.job_target));
    t.extra = [record.start, record.duration];
}

impl World {
    /// Takes the thoughts of the file, in file order, as the original's load does: one whose
    /// thinker or object is not an entity of the zoo is dropped; the exhibit is the one at the
    /// stored tile, if there is a tile.
    pub(super) fn load_thoughts(&mut self) {
        let ids: HashSet<u32> = (self.zoo.entities.iter())
            .filter_map(|e| e.common.as_ref().map(|c| c.id))
            .collect();
        for &[text, thinker, object, x, y] in self.zoo.thoughts() {
            let known = |id: u32| id == 0 || ids.contains(&id);
            if !known(thinker) || !known(object) {
                continue;
            }
            let tile = (x as i32 != -1 && y as i32 != -1)
                .then(|| self.tile_index(x as i32, y as i32))
                .flatten();
            let exhibit = tile
                .and_then(|t| self.exhibits.region(t))
                .filter(|&r| r != GROUNDS && r != EXTERIOR);
            self.units.thoughts.push_back(Thought {
                text: text as i32,
                thinker,
                object: Some(object).filter(|&o| o != 0),
                exhibit,
                gate: tile,
            });
        }
    }

    /// Adds a water effect of the world manager (simulation 7.2), which a save leaves out and
    /// which marks no exhibit for a new rating, here or at its removal.
    pub(crate) fn add_wave(&mut self, entity: Entity, shape: Shape) -> Option<u32> {
        let id = self.unrecorded(|w| w.add_rated(entity, Some(shape), false))?;
        self.waves.insert(id);
        Some(id)
    }

    /// The zoo as a file stores it: without the entities `known` does not find (the original never
    /// makes them, so it never saves them or their thoughts), with the live thoughts and one habitat
    /// record per live exhibit ([`World::save_habitats`]).
    pub(crate) fn saved(&self, known: impl Fn(&Entity) -> bool) -> Zoo {
        let mut zoo = self.zoo.clone();
        zoo.drop_unknown(known);
        // The water effects are never in a saved zoo (tank staff 9).
        zoo.entities
            .retain(|e| (e.common.as_ref()).is_none_or(|c| !self.waves.contains(&c.id)));
        let ids: HashSet<u32> = (zoo.entities.iter())
            .filter_map(|e| e.common.as_ref().map(|c| c.id))
            .collect();
        let tile = |t: Option<usize>| match t {
            Some(t) => [t as u32 % zoo.width, t as u32 / zoo.width],
            None => [u32::MAX; 2],
        };
        let thoughts = (self.units.thoughts.iter())
            .filter(|t| t.thinker == 0 || ids.contains(&t.thinker))
            .filter(|t| t.object.is_none_or(|o| ids.contains(&o)))
            .map(|t| {
                let [x, y] = tile(t.gate);
                [t.text as u32, t.thinker, t.object.unwrap_or(0), x, y]
            })
            .collect();
        zoo.set_thoughts(thoughts);
        self.save_habitats(&mut zoo);
        zoo
    }

    /// The habitat records of a save: one per exhibit in list order, from the live exhibit (zoo
    /// format 4.1.1). What the model of an exhibit lacks (the side of a gone gate, the show info)
    /// is taken from the record that names the exhibit's tile, the later one if two do; an exhibit
    /// with none has the values its creation gave it.
    fn save_habitats(&self, zoo: &mut Zoo) {
        let width = self.zoo.width.max(1) as usize;
        let at = |t: usize| ((t % width) as i32, (t / width) as i32);
        let region =
            |&(x, y): &(i32, i32)| self.tile_index(x, y).and_then(|t| self.exhibits.region(t));
        let (mut tiles, mut gates, mut infos, mut shows) = (vec![], vec![], vec![], vec![]);
        let mut tanks = self.tank_records().into_iter();
        let mut kept_tanks = Vec::new();
        let (areas, mut open) = (self.open_areas(), Vec::new());
        for e in self.exhibits.list() {
            let rec = (self.zoo.habitat_tiles.iter()).rposition(|p| region(p) == Some(e.id));
            let old = rec.map(|n| (&self.zoo.habitat_gates[n], &self.zoo.habitat_info[n]));
            let gate = match self.gate_slot(e.id) {
                Some((t, d)) => (at(t), d as i32),
                None => ((-1, -1), old.map_or(-1, |(g, _)| g.1)),
            };
            // Kept last month, this month, total; stored this month, last month, total.
            let order = |v: [u32; 3]| [v[1], v[0], v[2]];
            let (d, u) = (e.stats.donations, e.stats.upkeep);
            let bits = |v: [f32; 3]| order(v.map(f32::to_bits));
            let words = [bits(d), bits(u), order(e.stats.count)].concat();
            let was = old.map_or(0, |(_, i)| i.created);
            let created = e
                .stats
                .created
                .map_or(0, |d| match Date::from_file_time(was) == d {
                    true => was,
                    false => d.to_file_time(),
                });
            // The first tile of its list, the last one its last fill put in (3.8).
            let first = at(e.order.first().copied().unwrap_or(e.first));
            // The next load must not take an open area for an exhibit of its own (mods 28.3).
            if areas.contains(&e.id) {
                let gate = crate::staff::gate_tile(self, e.id).unwrap_or([-1; 2]);
                open.push((tiles.len() as u32, gate));
            }
            tiles.push(first);
            if e.tank.is_some() {
                kept_tanks.extend(tanks.next().map(|t| crate::zoo::Tank { tile: first, ..t }));
            }
            gates.push(gate);
            infos.push(HabitatInfo {
                name: e.name.clone(),
                stats: words.try_into().unwrap_or([0; 9]),
                created,
                viewing: e.stats.viewing,
                serviced: e.rating.serviced as u32,
            });
            let slot = self.info_slot_in(&self.exhibits, e.id);
            shows.push(slot.and_then(|n| self.zoo.shows.info(n)).cloned());
        }
        (zoo.habitat_tiles, zoo.habitat_gates, zoo.habitat_info) = (tiles, gates, infos);
        zoo.tanks = kept_tanks;
        zoo.shows.infos = shows;
        zoo.carried.keep.open = open;
    }

    /// The place in the list [`World::saved`] makes that the position `at` of the entity list
    /// has there: the entities before it that a save leaves out do not count.
    pub(crate) fn saved_place(&self, at: usize, known: impl Fn(&Entity) -> bool) -> usize {
        let kept = |e: &&Entity| {
            known(e) && (e.common.as_ref()).is_none_or(|c| !self.waves.contains(&c.id))
        };
        self.zoo.entities[..at.min(self.zoo.entities.len())]
            .iter()
            .filter(kept)
            .count()
    }

    /// Finishes a zoo from [`World::saved`] for writing, from the types of `cat`: the record of a
    /// transient type keeps no body (zoo format 6.2, the original refuses a file where it has one;
    /// a fence keeps its figures), an animal gets the record of its live state over the one it was
    /// read with (or the record of a new one, save games 11.3), a guest or a building made in play
    /// gets the record of a new one, a guest's record takes the live guest's fields, a guest
    /// building's record takes its live users and figures (zoo format 6.9; a toy keeps its own record),
    /// and a staff member's
    /// record takes its live state.
    pub(crate) fn finish_save(&self, zoo: &mut Zoo, cat: &Catalogue) {
        // A save writes the install language, whatever the file loaded said (localisation 10).
        zoo.locale = self.language.number;
        let now = crate::timing::file_time(zoo.clocks.calendar);
        for e in &mut zoo.entities {
            let (Some(ty), Some(c)) = (type_of(cat, e), e.common.as_mut()) else {
                continue;
            };
            if !matches!(e.class.as_str(), "fences" | "tankwall") && tank_kind(ty).transient {
                e.common = None;
                continue;
            }
            // A toy's live state is its dead state only: its record stays (11.1.1).
            let live_building =
                (self.units.buildings.get(&c.id)).filter(|_| !crate::building::dead::is_toy(ty));
            match e.class.as_str() {
                "animals" => {
                    let k = animal::Keys::of(ty, &self.units.class).researched(ty, &self.research);
                    let class = &self.units.class;
                    let new = || {
                        let mut a = animal_new(k.initial_happiness, k.max_hits, now);
                        a.female = matches!(e.subtype.as_str(), "f" | "p");
                        // The counters that are not drawn take their creation values.
                        (a.life, a.baby) = (
                            Some(k.time_death.wrapping_sub(1)),
                            k.baby_to_adult.wrapping_sub(1),
                        );
                        (a.interval, a.mate_delay) = (
                            k.reproduction_interval,
                            Some(class.mate_pick_delay.wrapping_sub(1)),
                        );
                        a.boxed = class.boxed.wrapping_sub(1);
                        a
                    };
                    let base = c.animal.take().map_or_else(new, |a| *a);
                    let live = self.units.get(c.id).filter(|u| u.started);
                    c.animal = Some(Box::new(match live.map(|u| &u.part) {
                        Some(Part::Animal(a)) => a.record(base),
                        _ => base,
                    }));
                    if let Some(Part::Animal(a)) = live.map(|u| &u.part) {
                        c.stamp = Some(a.stamp);
                    }
                }
                "guests" => {
                    if c.raw.is_new() {
                        let record = fresh::guest_new(guest::Keys::of(ty).initial_happiness, now);
                        c.guest.get_or_insert_with(|| Box::new(record));
                    }
                    self.live_guest(c);
                }
                "building" => {
                    let kind = Kind::of(ty, self.units.prices.default);
                    if c.raw.is_new() {
                        c.building
                            .get_or_insert_with(|| fresh::building_new(kind.price, now));
                    }
                    // The users, figures and price it has now (zoo format 6.9).
                    if let Some(live) = live_building {
                        let trash = kind.satisfies("trash");
                        c.building = (c.building.take()).map(|b| live.record(b, trash));
                    }
                }
                _ => {}
            }
            // The "show soon" flag of a grandstand is the live one (shows 3.5).
            if let (Some(b), Some(live)) = (c.building.as_mut(), live_building) {
                let default = self.units.prices.default;
                if Kind::of(ty, default).satisfies("grandstand") {
                    b.fill = live.fill;
                }
            }
            // The current upgrade of a building is the live one (research 6.3).
            if let (Some(b), true) = (c.building.as_mut(), live_building.is_some()) {
                b.upgrade = self.units.upgrade_index.get(&c.id).copied().unwrap_or(0);
            }
            if matches!(e.class.as_str(), "keeper" | "maint" | "tour" | "helicopter") {
                let base = c.staff.take().map_or_else(Default::default, |s| *s);
                let live = self.units.get(c.id).filter(|u| u.started);
                c.staff = Some(Box::new(match live.map(|u| &u.part) {
                    Some(Part::Staff(s)) => {
                        let tiles = (s.assigned.iter())
                            .filter_map(|&x| crate::staff::gate_tile(self, x))
                            .collect();
                        let mut record = s.record(
                            base,
                            tiles,
                            crate::staff::duty_kinds(cat),
                            e.class == "tour",
                        );
                        if e.class == "helicopter" {
                            record.own = s.heli.own();
                        }
                        record
                    }
                    _ => base,
                }));
            }
            if matches!(
                e.class.as_str(),
                "animals" | "guests" | "keeper" | "maint" | "tour" | "helicopter"
            ) {
                let cost = cat
                    .guest_non_path_cost
                    .unwrap_or(fresh::DEFAULT_NON_PATH_COST);
                self.unit_made(c, &e.class, cost);
                self.live_way(c, cat, ty);
            }
        }
    }

    /// The unit block of a unit made in play (save games 11.2, 11.3). A unit that has had its first
    /// turn (`typed`, set by the first turn; a staff member is started at hiring, before it) writes
    /// the numbers of the goal and job objects it holds (-1 for none) and is on the ground, and a guest its live non-path cost; one
    /// that has not writes the values of a new one, a guest's cost being its type's. A loaded unit
    /// keeps its stored block.
    fn unit_made(&self, c: &mut Common, class: &str, cost: u32) {
        if !c.raw.is_new() {
            // A loaded guest writes the cost it runs with now (pathfinding 6.5).
            if let (true, Some(b), Some(u)) = (
                class == "guests",
                c.unit.as_deref_mut(),
                self.units.get(c.id),
            ) {
                b.w4 = u.mover.cost_word();
            }
            return;
        }
        let guest = (class == "guests").then_some(cost);
        let mut block = c.unit.take().map_or_else(|| fresh::unit_new(guest), |b| *b);
        if let Some(u) = self.units.get(c.id).filter(|u| u.typed) {
            live_goal(u, &mut block.target);
            // A helicopter's movement is the free one, or none (staff 7.11.1 point 10).
            block.move_kind = match (class == "helicopter", u.walking) {
                (false, _) => 2,
                (true, flying) => {
                    if flying {
                        1
                    } else {
                        -1
                    }
                }
            };
            if guest.is_some() {
                block.w4 = u.mover.cost_word();
            }
        }
        c.unit = Some(Box::new(block));
    }

    /// A started unit writes its live path (with its levels, -1 for none), destination, pending set
    /// name and behaviour set (the chain of calls it runs), its frightened flag and kept predator,
    /// and, once it has a goal object, its live goal record, not the ones its block was read with
    /// (behaviours 4.7, goals 3.4, zoo format 6.14), and its held flag (staff 7.7).
    fn live_way(&self, c: &mut Common, cat: &Catalogue, ty: &EntityType) {
        let Some(u) = self.units.get(c.id).filter(|u| u.started) else {
            return;
        };
        let Some(block) = c.unit.as_deref_mut() else {
            return;
        };
        // A unit with no goal object has had no goal update since its load: its record is the one
        // the file gave, and may hold a task the engine does not run.
        if u.goal.held() != (-1, -1) {
            live_goal(u, &mut block.target);
        }
        let width = self.zoo.width;
        block.records = (u.path.iter().enumerate())
            .map(|(i, &t)| {
                let level = u.levels.get(i).map_or(u32::MAX, |&l| l as u32);
                [t as u32 % width, t as u32 / width, level]
            })
            .collect();
        block.b7 = u8::from(u.held);
        // The walk's live state (behaviours 5.10.2 point 1); a flag byte that reads as the live
        // value is left as it is, and the speed is written only while it is read (movement 7.2:
        // the stop may keep 0 or not, the value is never read).
        if (block.b8 != 0) != u.moving {
            block.b8 = u8::from(u.moving);
        }
        if u.moving {
            block.w5 = u.speed;
        }
        block.short = u.anim_speed;
        // A guest and an animal write their live slot byte, 0xff for none (the constructor writes
        // 0xff for every kind); a staff member never changes it, so its block keeps the byte it has
        // (goals 11.3.1 point 2).
        if let Part::Guest(guest::Guest { slot, .. }) | Part::Animal(animal::Animal { slot, .. }) =
            &u.part
        {
            block.slot = u8::try_from(*slot).unwrap_or(0xff);
        }
        // The position of the own target tile, of every unit; the tile is rebuilt at load
        // (shows 32.2 point 6, staff 19 point 2), and an animal's need being served.
        block.p1 = u.own_pos;
        // The tile of the building it aims at too, so that a toy trick goes on after the load.
        if let Part::Animal(a) = &u.part {
            block.need = a.need;
            let target = (self.find(a.building)).and_then(|e| self.zoo.entities[e].common.as_ref());
            block.building = target.map_or([-1; 2], |c| [c.x.div_euclid(64), c.y.div_euclid(64)]);
        }
        // A guest's building, the point inside its tile, the entrance and the need (guest buildings
        // 4.3).
        if let Part::Guest(g) = &u.part {
            let target = (self.find(g.building)).and_then(|e| self.zoo.entities[e].common.as_ref());
            (block.building, block.w2, block.w3) =
                target.map_or(([-1; 2], u32::MAX, u32::MAX), |c| {
                    let tile = [c.x.div_euclid(64), c.y.div_euclid(64)];
                    let inside = |n: i32| n.rem_euclid(64) as u32;
                    (tile, inside(c.x), inside(c.y))
                });
            if let Some(c) = target {
                block.p2 = [g.entrance.0, g.entrance.1, c.z];
            }
            let need = g
                .need
                .and_then(|n| guest::NEED_LIST.iter().position(|l| *l == n));
            block.need = need.map_or(guest::NO_NEED, |n| n as u8);
        }
        (block.b5, block.b6) = (u8::from(u.called), u8::from(u.back));
        // The trick id and the show id are read only when their flag is exactly 1; a block that
        // reads as the live value is left as it is (shows 26 point 2).
        let stored = |f: (u8, u16)| if f.0 == 1 { f.1 } else { 0 };
        for (flag, live) in block.flags.iter_mut().zip([u.trick, u.show]) {
            if stored(*flag) != live {
                *flag = (u8::from(live != 0), live);
            }
        }
        block.p3 = u.destination.map_or([-1; 3], |(x, y, z)| [x, y, z]);
        (block.b1, block.w1, block.b2) = (u8::from(u.frightened), u.predator, u8::from(u.caught));
        block.pending = u.runner.queued().unwrap_or_default().to_string();
        if u.runner.queued().is_some() {
            block.pending_flag = u8::from(u.runner.queued_flag());
        }
        let sets = |name: &str| cat.behaviour_set(ty, name.as_bytes());
        if let Some(set) = u.runner.saved(&block.behaviour, sets) {
            block.behaviour = set;
        }
    }

    /// A guest record takes the live guest's fields (a guest made in play has its drawn countdowns
    /// and its start values here, save games 11.3). A guest the game never made, which has no
    /// arrival date, keeps the record it has.
    fn live_guest(&self, c: &mut Common) {
        let unit = self.units.get(c.id);
        let live = unit.and_then(|u| match &u.part {
            Part::Guest(g) if g.arrived.is_some() => Some((g, u.goal.wandered, u.afraid)),
            _ => None,
        });
        if let (Some(base), Some((g, wandered, afraid))) = (c.guest.as_deref().copied(), live) {
            c.guest = Some(Box::new(g.record(&base, wandered, afraid)));
        }
    }
}
