//! The exhibit records a zoo holds for the fences and tank walls that wait for their mod
//! (mods 28.2), and their coming back with the pieces (28.4 points 8 and 9), with the assignments of
//! the staff to these exhibits (28.4 point 11), the people who stand in one that closes (point 12) and
//! the crates a thing covers (point 3). Everything here is bounded by the file: a record is read
//! once and a piece looked at once.

use super::World;
use crate::entity::{Catalogue, type_of};
use crate::exhibit::{EXTERIOR, GROUNDS};
use crate::path;
use crate::place::{Class, fenced, snap, uneven};
use crate::render::order::Object;
use crate::unit::Kind;
use crate::zoo::keep::{Keep, Parked, exhibit};
use crate::zoo::{HabitatInfo, Tank};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

impl World {
    /// The exhibit that holds the tile (`x`, `y`), if there is one.
    fn exhibit_at(&self, (x, y): (i32, i32)) -> Option<u32> {
        let t = self.tile_index(x, y)?;
        self.exhibits
            .region(t)
            .filter(|&r| r != GROUNDS && r != EXTERIOR)
    }

    /// The open areas: the exhibits that hold the first tile of a kept exhibit record. They lie over
    /// exhibits that wait, by what the mods took away or by what the player built there since.
    pub(super) fn open_areas(&self) -> HashSet<u32> {
        let kept = self.zoo.carried.keep.exhibits.iter();
        kept.filter_map(|b| self.exhibit_at(first_tile(b)?))
            .collect()
    }

    /// Keeps and gives out the exhibit records of the load, once the exhibits are made from the
    /// fences and before their records are applied: each record the zoo held is given to the
    /// exhibit that holds its first tile when a piece that came back bounds it and no other record
    /// lands there (28.4 point 8), so it takes its name, statistics, gate and water as stored; the
    /// ones left stay kept while a piece waits, with the records of this file whose exhibit is open
    /// now or runs together with another one (28.2 point 1), but for the record of an open area.
    /// The assignments follow. Which records of the file take the name of the exhibit from their own
    /// locale, by their place in the list.
    pub(super) fn load_kept_exhibits(&mut self) -> HashMap<usize, bool> {
        let mut keep = std::mem::take(&mut self.zoo.carried.keep);
        let (held, parked) = (keep.take_exhibits(), keep.take_parked());
        let read: Vec<_> = held.iter().map(|bytes| exhibit::read(bytes)).collect();
        let (areas, gates): (HashSet<_>, HashSet<_>) =
            std::mem::take(&mut keep.open).into_iter().unzip();
        // The records on each exhibit: the held ones and the file's own.
        let mut kept: HashMap<u32, u32> = HashMap::new();
        let own = (self.zoo.habitat_tiles.iter().enumerate())
            .filter(|(n, _)| !areas.contains(&(*n as u32)));
        for r in (read.iter().flatten().map(|r| r.0.0))
            .chain(own.map(|o| *o.1))
            .filter_map(|t| self.exhibit_at(t))
        {
            *kept.entry(r).or_default() += 1;
        }
        let fresh = match keep.has_pieces() {
            true => self.stray_records(&areas, &kept),
            false => Vec::new(),
        };
        let joined: HashSet<u32> = fresh.iter().filter_map(|f| f.0).collect();
        let mut left = Vec::new();
        let bounded = self.bounded_by_pieces();
        let mut at = self.record_places();
        let (mut named, mut closed) = (HashMap::new(), HashSet::new());
        for (bytes, record) in held.into_iter().zip(read) {
            let given = record.and_then(|((tile, place, tank, info, _), locale, _)| {
                let r = self.exhibit_at(tile)?;
                (bounded.contains(&r) && kept[&r] == 1).then_some((
                    r,
                    locale,
                    (tile, place),
                    tank,
                    info,
                ))
            });
            match given {
                Some((r, locale, place, tank, info)) => {
                    let n = self.give_exhibit(r, place, tank, info, &mut at);
                    named.insert(n, locale == self.language.number);
                    closed.insert(r);
                }
                None => left.push(bytes),
            }
        }
        if keep.has_pieces() {
            for bytes in left.into_iter().chain(fresh.into_iter().map(|f| f.1)) {
                keep.push_exhibit(&bytes);
            }
        }
        let now = Now {
            gates,
            joined,
            kept,
            closed,
            back: !bounded.is_empty(),
        };
        self.load_parked(&mut keep, parked, &now);
        self.zoo.carried.keep = keep;
        named
    }

    /// The assignments to the exhibits that open or close at this load, on the tiles of the file,
    /// before the staff is made from them.
    fn load_parked(&mut self, keep: &mut Keep, mut parked: Vec<Parked>, now: &Now) {
        let waits = keep.has_pieces() && !keep.exhibits.is_empty();
        if !waits && parked.is_empty() {
            return;
        }
        let shared = |r: u32| now.kept.get(&r).is_some_and(|&n| n > 1);
        let had: HashSet<u32> = parked.iter().map(|p| p.0).collect();
        let mut seen: HashSet<Parked> = parked.iter().copied().collect();
        let returned: HashSet<u32> = self.zoo.carried.came.iter().copied().collect();
        let mut staff: BTreeMap<u32, usize> = BTreeMap::new();
        for (at, e) in self.zoo.entities.iter().enumerate() {
            let Some((id, s)) = (e.common.as_ref()).and_then(|c| Some((c.id, c.staff.as_ref()?)))
            else {
                continue;
            };
            staff.entry(id).or_insert(at);
            // His exhibit opened now, or was open already when a member who comes back left (28.2
            // point 5). The gate of an open area is not parked: it stands for what is parked already.
            let back = returned.contains(&id);
            for &tile in s.tiles.iter().filter(|_| waits) {
                let r = self.exhibit_at(tile.into());
                let opened = r.is_none_or(|r| now.joined.contains(&r));
                let since = back && !had.contains(&id) && r.is_some_and(shared);
                let own = back || !now.gates.contains(&tile);
                if own && (opened || since) && seen.insert((id, tile)) {
                    parked.push((id, tile));
                }
            }
        }
        if now.back {
            // What only stood for an open area leaves the lists of the members who wait for an
            // exhibit, unless it is as open as before for him (28.4 point 11.1).
            let waiting: HashSet<u32> = parked.iter().map(|p| p.0).collect();
            let on: HashSet<(u32, u32)> = (parked.iter())
                .filter_map(|&(id, tile)| Some((id, self.exhibit_at(tile.into())?)))
                .collect();
            for (id, &at) in staff.iter().filter(|(id, _)| waiting.contains(id)) {
                let mut tiles = self.staff_tiles(at).map(std::mem::take).unwrap_or_default();
                tiles.retain(|&tile| {
                    let r = self.exhibit_at(tile.into());
                    let closed = r.is_some_and(|r| now.closed.contains(&r));
                    if returned.contains(id) {
                        return !closed;
                    }
                    let his = r.is_some_and(|r| on.contains(&(*id, r)) && !shared(r));
                    !now.gates.contains(&tile) || his && !closed
                });
                if let Some(own) = self.staff_tiles(at) {
                    *own = tiles;
                }
            }
            // Then the exhibits that closed again go on them, and the ones that still run together
            // with others are served whole (point 11.2).
            parked.retain(|&(id, tile)| {
                let r = self.exhibit_at(tile.into());
                let closed = r.is_some_and(|r| now.closed.contains(&r));
                if (closed || r.is_some_and(shared))
                    && let Some(own) = staff.get(&id).and_then(|&at| self.staff_tiles(at))
                {
                    own.push(tile);
                }
                !closed
            });
        }
        // Dropped with the last piece that waits, and with a member who is gone (28.2 point 8).
        let away: HashSet<u32> = (keep.records.iter())
            .filter(|l| is_staff(&l.class().to_ascii_lowercase()))
            .map(|l| l.id)
            .collect();
        for one in parked.into_iter().filter(|_| waits) {
            if staff.contains_key(&one.0) || away.contains(&one.0) {
                keep.push_parked(one);
            }
        }
    }

    /// The assignment tiles of the staff member at `at` of the entity list.
    fn staff_tiles(&mut self, at: usize) -> Option<&mut Vec<[i32; 2]>> {
        let staff = self.zoo.entities[at].common.as_mut()?.staff.as_mut()?;
        Some(&mut staff.tiles)
    }

    /// The staff member `id` was given the exhibit `x`: the exhibits that wait on its ground are his
    /// too when they close again (28.2 point 7.3).
    pub(crate) fn park_under(&mut self, id: u32, x: u32) {
        let tiles: Vec<_> = (self.zoo.carried.keep.exhibits.iter())
            .filter_map(|b| first_tile(b))
            .filter(|&t| self.exhibit_at(t) == Some(x))
            .collect();
        let keep = &mut self.zoo.carried.keep;
        let mut seen: HashSet<Parked> = keep.parked.iter().copied().collect();
        for (tx, ty) in tiles {
            if seen.insert((id, [tx, ty])) {
                keep.push_parked((id, [tx, ty]));
            }
        }
    }

    /// The people a load closes in (28.4 point 12): each guest and staff member on a tile of an
    /// exhibit that a piece that came back bounds goes out, when it is a tank and he does not dive,
    /// or when it has no gate: to the tile outside the gate, else to the nearest tile of the grounds
    /// where he may stand. With no such tile he stays. A user of a building and a helicopter stay
    /// too. It runs before the units take their saved state.
    pub(crate) fn let_people_out(&mut self, cat: &Catalogue) {
        // The exhibits people may have to leave, with whether each is a tank and the tile outside
        // its gate.
        let mut leave: HashMap<u32, (bool, Option<usize>)> = HashMap::new();
        for x in self.bounded_by_pieces() {
            let tank = self.exhibits.get(x).map(|e| e.tank.is_some());
            let gate = crate::staff::service::gate_tiles(self, x).map(|g| g.1);
            if let Some(tank) = tank.filter(|tank| *tank || gate.is_none()) {
                leave.insert(x, (tank, gate));
            }
        }
        if leave.is_empty() {
            return;
        }
        let seated: HashSet<u32> = (self.zoo.entities.iter())
            .filter_map(|e| e.common.as_ref()?.building.as_ref())
            .flat_map(|b| b.users.iter().map(|u| u.0))
            .collect();
        let mut grounds: HashMap<Kind, Open> = HashMap::new();
        let mut moved = HashSet::new();
        let width = self.zoo.width as usize;
        for at in 0..self.zoo.entities.len() {
            let e = &self.zoo.entities[at];
            let kind = Kind::of_class(&e.class).filter(|k| !matches!(k, Kind::Animal | Kind::Heli));
            let (Some(kind), Some(c)) = (kind, e.common.as_ref()) else {
                continue;
            };
            let here = (c.x.div_euclid(64), c.y.div_euclid(64));
            let Some(&(tank, gate)) = self.exhibit_at(here).and_then(|x| leave.get(&x)) else {
                continue;
            };
            let dives = type_of(cat, e)
                .and_then(|t| crate::build::number(t, "cUnderwater"))
                .is_some_and(|n| n != 0.0);
            if seated.contains(&c.id) || tank && dives {
                continue;
            }
            let (id, rotation) = (c.id, c.rotation);
            let open = grounds.entry(kind).or_insert_with(|| Open::of(self, kind));
            let out = gate.filter(|&t| open.free[t]);
            let Some(out) = out.or_else(|| open.nearest(here)) else {
                continue;
            };
            let z = crate::render::order::ground_height(&self.zoo.tiles[out], 32, 32);
            let (x, y) = ((out % width) as i32, (out / width) as i32);
            crate::zoo::put_right(&mut self.zoo.entities[at]);
            self.place_unit(at, (64 * x + 32, 64 * y + 32, z), rotation);
            moved.insert(id);
        }
        crate::zoo::keep::unclaim(&mut self.zoo.entities, &moved);
    }

    /// The crates a load covers: a crate that waits keeps no place from a thing that comes back
    /// (28.4 point 3.6), which would hide it, so it goes to the nearest place on the grounds where
    /// every tile its box covers is free, and stands there as a drop puts it. With no such place it
    /// stays. It runs before the units take their saved state.
    pub(crate) fn let_crates_out(&mut self) {
        let back: HashSet<u32> = self.zoo.carried.came.iter().copied().collect();
        if back.is_empty() {
            return;
        }
        let all = (self.zoo.entities.iter().enumerate()).filter(|(_, e)| {
            let animal = e.common.as_ref().and_then(|c| c.animal.as_ref());
            animal.is_some_and(|a| a.crated)
        });
        let all: Vec<usize> = all.map(|(at, _)| at).collect();
        // The quadrants of the box of a crate.
        let under = |at: usize| {
            let object = self.owner.binary_search(&at).ok();
            let object = object.zip(self.box_footprint(at)).map(|(o, fp)| Object {
                footprint: fp,
                ..self.scene.objects[o]
            });
            object
                .into_iter()
                .flat_map(|o| self.scene.quadrants_under(o))
        };
        let covered = |&at: &usize| {
            under(at).any(|(t, q)| {
                let by = self.quadrant(t, q).filter(|&e| e != at);
                let id = by.and_then(|e| self.zoo.entities[e].common.as_ref().map(|c| c.id));
                id.is_some_and(|id| back.contains(&id))
            })
        };
        let crates: Vec<usize> = all.iter().copied().filter(covered).collect();
        if crates.is_empty() {
            return;
        }
        let mut free: Vec<bool> = (0..self.zoo.tiles.len())
            .map(|t| {
                let empty = self.is_empty(t) && self.scene.units_on(t).is_empty();
                let dry = !self.is_water(t) && self.tank_at(t).is_none();
                empty
                    && dry
                    && self.path(t).is_none()
                    && self.in_zoo(t)
                    && self.exhibits.region(t) == Some(GROUNDS)
            })
            .collect();
        // A crate that holds nothing yet is on the list of one of its tiles only.
        for (t, _) in all.into_iter().flat_map(under) {
            free[t] = false;
        }
        let width = self.zoo.width as usize;
        // The places of the boxes of each size, by the first tile a box covers. One that a crate
        // took since is left out when it is found.
        let mut places: HashMap<(i32, i32), Open> = HashMap::new();
        for at in crates {
            let (Some(c), Some(fp)) = (
                self.zoo.entities[at].common.as_ref(),
                self.box_footprint(at),
            ) else {
                continue;
            };
            let (here, rotation) = ((c.x.div_euclid(64), c.y.div_euclid(64)), c.rotation);
            let (fx, fy) = match rotation.is_multiple_of(4) {
                true => fp,
                false => (fp.1, fp.0),
            };
            let tiles = |first: usize| -> Option<Vec<usize>> {
                let (x, y) = ((first % width) as i32, (first / width) as i32);
                (0..(fy + 1) / 2)
                    .flat_map(|j| (0..(fx + 1) / 2).map(move |i| (i, j)))
                    .map(|(i, j)| self.tile_index(x + i, y + j))
                    .collect()
            };
            let is_free = |free: &[bool], first: usize| {
                free[first]
                    && tiles(first).is_some_and(|t| {
                        let corner = ((first % width) as i32 * 64, (first / width) as i32 * 64);
                        t.iter().all(|&t| free[t])
                            && !uneven(self, &t)
                            && !fenced(self, corner.0, corner.1, (fx, fy))
                    })
            };
            let open = places.entry((fx, fy)).or_insert_with(|| {
                let first = (0..free.len()).map(|t| is_free(&free, t));
                Open::new(self, first.collect())
            });
            let out = loop {
                match open.nearest(here) {
                    Some(t) if !is_free(&free, t) => open.leave_out(t),
                    found => break found,
                }
            };
            let Some(out) = out else {
                continue;
            };
            for t in tiles(out).into_iter().flatten() {
                free[t] = false;
            }
            // The tile whose point the drop snaps to the middle of the box.
            let middle = |t: usize, f: i32| (t as i32 + f / 4) * 64 + 32;
            let point = (middle(out % width, fx), middle(out / width, fy));
            let (x, y) = snap(Class::Fixed, point, (fx, fy), 0);
            let z = crate::render::order::ground_height(&self.zoo.tiles[out], 32, 32);
            self.place_unit(at, (x, y, z), rotation);
        }
    }

    /// The records of the file to keep, each with its exhibit (28.2 point 1): the ones whose first
    /// tile lies in no exhibit, and the ones that share their exhibit with another record, by the
    /// counts `kept`: the walls between them are missing. The ones at the places `areas` are of open
    /// areas and never kept. Counts the exhibits that opened now.
    fn stray_records(
        &mut self,
        areas: &HashSet<u32>,
        kept: &HashMap<u32, u32>,
    ) -> Vec<(Option<u32>, Vec<u8>)> {
        let z = &self.zoo;
        let mut tanks = z.tanks.iter().peekable();
        let (mut out, mut opened) = (Vec::new(), 0);
        let records = z
            .habitat_tiles
            .iter()
            .zip(&z.habitat_gates)
            .zip(&z.habitat_info);
        for (n, ((tile, gate), info)) in records.enumerate() {
            let tank = tanks.next_if(|t| t.tile == *tile);
            let (area, on) = (areas.contains(&(n as u32)), self.exhibit_at(*tile));
            if on.is_some_and(|r| area || kept[&r] < 2) {
                continue;
            }
            opened += 1;
            if !area {
                let record = exhibit::make((*tile, *gate), info, tank, z.locale);
                out.extend(record.map(|record| (on, record)));
            }
        }
        self.zoo.carried.opened = opened;
        out
    }

    /// The exhibits on either side of a piece that came back at this load.
    fn bounded_by_pieces(&self) -> BTreeSet<u32> {
        let back: HashSet<u32> = self.zoo.carried.came.iter().copied().collect();
        let mut out = BTreeSet::new();
        if back.is_empty() {
            return out;
        }
        for (at, e) in self.zoo.entities.iter().enumerate() {
            if !e.common.as_ref().is_some_and(|c| back.contains(&c.id)) {
                continue;
            }
            let Some((t, d)) = self.slot_of(at) else {
                continue;
            };
            for tile in [Some(t), self.neighbour(t, d)].into_iter().flatten() {
                out.extend(self.exhibits.region(tile));
            }
        }
        out
    }

    /// The record each exhibit has now, the habitat one and the tank one: the later wins, as in
    /// the file.
    fn record_places(&self) -> Places {
        let of = |tiles: &mut dyn Iterator<Item = (i32, i32)>| {
            let mut at = HashMap::new();
            for (n, tile) in tiles.enumerate() {
                at.extend(self.exhibit_at(tile).map(|r| (r, n)));
            }
            at
        };
        Places {
            habitat: of(&mut self.zoo.habitat_tiles.iter().copied()),
            tank: of(&mut self.zoo.tanks.iter().map(|t| t.tile)),
        }
    }

    /// Gives a record to the exhibit `r` that holds its first tile; it overwrites the record the
    /// exhibit has, and carries no show. Its place in the list.
    fn give_exhibit(
        &mut self,
        r: u32,
        (tile, (gate, side)): ((i32, i32), ((i32, i32), i32)),
        tank: Option<Tank>,
        info: HabitatInfo,
        at: &mut Places,
    ) -> usize {
        let z = &mut self.zoo;
        let n = match at.habitat.get(&r) {
            Some(&n) => {
                (z.habitat_tiles[n], z.habitat_gates[n], z.habitat_info[n]) =
                    (tile, (gate, side), info);
                n
            }
            None => {
                let n = z.habitat_tiles.len();
                at.habitat.insert(r, n);
                z.habitat_tiles.push(tile);
                z.habitat_gates.push((gate, side));
                z.habitat_info.push(info);
                n
            }
        };
        if let Some(tank) = tank {
            match at.tank.get(&r) {
                Some(&n) => z.tanks[n] = tank,
                None => {
                    at.tank.insert(r, z.tanks.len());
                    z.tanks.push(tank);
                }
            }
        }
        n
    }
}

/// What a load made of the exhibits, for the assignments to them.
struct Now {
    /// The gate tiles the file has for its open areas.
    gates: HashSet<[i32; 2]>,
    /// The exhibits of which a record of the file is kept at this load.
    joined: HashSet<u32>,
    /// How many records lie on each exhibit, those of open areas left out.
    kept: HashMap<u32, u32>,
    /// The exhibits that closed again and got their record back.
    closed: HashSet<u32>,
    /// Whether a piece came back.
    back: bool,
}

/// The tiles of the grounds where people of one kind may stand, or a crate of one size with its first
/// tile, to find the nearest one of many starts at a small cost each.
struct Open {
    /// The tiles they may stand on, those outside the grounds too.
    free: Vec<bool>,
    /// The columns of the free tiles of the grounds, row by row.
    rows: Vec<Vec<i64>>,
}

impl Open {
    fn of(world: &World, kind: Kind) -> Open {
        let mover = path::Mover::new(kind.mover(), None);
        let free: Vec<bool> = (0..world.zoo.tiles.len())
            .map(|t| {
                world.tank_at(t).is_none()
                    && path::terrain(world, &mover, t, None) < path::MAX
                    && !path::blocked(world, &mover, t)
            })
            .collect();
        Open::new(world, free)
    }

    fn new(world: &World, free: Vec<bool>) -> Open {
        let width = world.zoo.width.max(1) as usize;
        let grounds = |t: usize| free[t] && world.exhibits.region(t) == Some(GROUNDS);
        let rows = (0..free.len().div_ceil(width))
            .map(|y| {
                let row = (0..width).filter(|x| grounds(y * width + x));
                row.map(|x| x as i64).collect()
            })
            .collect();
        Open { free, rows }
    }

    /// The tile `t` of the grounds is free no more.
    fn leave_out(&mut self, t: usize) {
        let width = self.free.len() / self.rows.len().max(1);
        self.rows[t / width].retain(|&x| x != (t % width) as i64);
    }

    /// The nearest free tile of the grounds, the lowest row and then column first.
    fn nearest(&self, (x0, y0): (i32, i32)) -> Option<usize> {
        let (x0, y0) = (i64::from(x0), i64::from(y0));
        let width = self.free.len() / self.rows.len().max(1);
        let near = |(y, row): (usize, &Vec<i64>)| {
            let after = row.partition_point(|&x| x < x0);
            let sides = [after.checked_sub(1), Some(after)];
            (sides.into_iter().flatten().filter_map(|n| row.get(n)))
                .map(|&x| ((x - x0).pow(2) + (y as i64 - y0).pow(2), y, x))
                .min()
        };
        let (_, y, x) = (self.rows.iter().enumerate()).filter_map(near).min()?;
        Some(y * width + x as usize)
    }
}

/// The first tile of a held record.
fn first_tile(bytes: &[u8]) -> Option<(i32, i32)> {
    exhibit::read(bytes).map(|r| r.0.0)
}

/// Whether `class` is one of the four staff classes.
fn is_staff(class: &str) -> bool {
    Kind::of_class(class).is_some_and(|k| !matches!(k, Kind::Animal | Kind::Guest))
}

/// Where the record of each exhibit stands in the lists of the zoo.
struct Places {
    habitat: HashMap<u32, usize>,
    tank: HashMap<u32, usize>,
}
