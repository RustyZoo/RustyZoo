//! The exhibit records a zoo holds for the fences and tank walls that wait for their mod
//! (mods 28.2), and their coming back with the pieces (28.4 points 8 and 9), with the assignments of
//! the staff to these exhibits (28.4 point 11) and the people who stand in one that closes (point
//! 12). Everything here is bounded by the file: a record is read once and a piece looked at once.

use super::World;
use crate::entity::{Catalogue, type_of};
use crate::exhibit::{EXTERIOR, GROUNDS};
use crate::path;
use crate::unit::Kind;
use crate::zoo::keep::{Keep, Parked, exhibit};
use crate::zoo::{HabitatInfo, Tank};
use std::collections::{HashMap, HashSet};

impl World {
    /// The exhibit that holds the tile (`x`, `y`), if there is one.
    fn exhibit_at(&self, (x, y): (i32, i32)) -> Option<u32> {
        let t = self.tile_index(x, y)?;
        self.exhibits
            .region(t)
            .filter(|&r| r != GROUNDS && r != EXTERIOR)
    }

    /// Keeps and gives out the exhibit records of the load, once the exhibits are made from the
    /// fences and before their records are applied: each record the zoo held is given to the
    /// exhibit that holds its first tile when a piece that came back bounds it and no other held
    /// record lands there (28.4 point 8), so it takes its name, statistics, gate and water as
    /// stored; the ones left stay kept while a piece waits, with the stray records of this file
    /// (28.2 point 1), and so do the assignments to their exhibits. Which records of the file take
    /// the name of the exhibit from their own locale, by their place in the list.
    pub(super) fn load_kept_exhibits(&mut self) -> HashMap<usize, bool> {
        let mut keep = std::mem::take(&mut self.zoo.carried.keep);
        let fresh = match keep.has_pieces() {
            true => self.stray_records(),
            false => Vec::new(),
        };
        self.zoo.carried.opened = fresh.len() as u32;
        let shared: HashSet<u32> = fresh.iter().filter_map(|f| f.0).collect();
        let (held, parked) = (keep.take_exhibits(), keep.take_parked());
        let mut left = Vec::new();
        let bounded = self.bounded_by_pieces();
        let mut at = self.record_places();
        let read: Vec<_> = held
            .iter()
            .map(|bytes| {
                let ((tile, place, tank, info, _), locale, _) = exhibit::read(bytes)?;
                Some((self.exhibit_at(tile)?, locale, (tile, place), tank, info))
            })
            .collect();
        let mut count: HashMap<u32, u32> = HashMap::new();
        (read.iter().flatten().map(|r| r.0))
            .chain(fresh.iter().filter_map(|f| f.0))
            .for_each(|r| *count.entry(r).or_default() += 1);
        let mut named = HashMap::new();
        for (bytes, record) in held.into_iter().zip(read) {
            let given = record.filter(|r| bounded.contains(&r.0) && count[&r.0] == 1);
            match given {
                Some((r, locale, place, tank, info)) => {
                    let n = self.give_exhibit(r, place, tank, info, &mut at);
                    named.insert(n, locale == self.language.number);
                }
                None => left.push(bytes),
            }
        }
        if keep.has_pieces() {
            for bytes in left.into_iter().chain(fresh.into_iter().map(|f| f.1)) {
                keep.push_exhibit(&bytes);
            }
        }
        self.load_parked(&mut keep, parked, (&count, &shared, &bounded));
        self.zoo.carried.keep = keep;
        named
    }

    /// The assignments to the exhibits that open or close at this load, on the tiles of the file,
    /// before the staff is made from them. `kept` counts the kept exhibit records on each exhibit,
    /// `shared` are the exhibits that received two or more records of the file, and `bounded` the
    /// ones on either side of a piece that came back.
    fn load_parked(
        &mut self,
        keep: &mut Keep,
        mut parked: Vec<Parked>,
        (kept, shared, bounded): (&HashMap<u32, u32>, &HashSet<u32>, &HashSet<u32>),
    ) {
        let waits = keep.has_pieces() && !keep.exhibits.is_empty();
        if !waits && parked.is_empty() {
            return;
        }
        let kept_on = |r: Option<u32>| r.and_then(|r| kept.get(&r)).copied().unwrap_or(0);
        let had: HashSet<u32> = parked.iter().map(|p| p.0).collect();
        let mut seen: HashSet<Parked> = parked.iter().copied().collect();
        let came: HashSet<u32> = self.zoo.carried.came.iter().copied().collect();
        let mut staff: HashMap<u32, usize> = HashMap::new();
        for (at, e) in self.zoo.entities.iter().enumerate() {
            let Some((id, s)) = (e.common.as_ref()).and_then(|c| Some((c.id, c.staff.as_ref()?)))
            else {
                continue;
            };
            staff.entry(id).or_insert(at);
            // What opened now, or was open already when a member who comes back left (28.2 point 5).
            for &tile in s.tiles.iter().filter(|_| waits) {
                let r = self.exhibit_at(tile.into());
                let opened = r.is_none_or(|r| shared.contains(&r));
                let back = came.contains(&id) && !had.contains(&id) && kept_on(r) > 1;
                if (opened || back) && seen.insert((id, tile)) {
                    parked.push((id, tile));
                }
            }
        }
        // An exhibit that closed again takes the place of the open area on the lists of the members
        // who wait for one (28.4 point 11); one that still runs together with others is served whole.
        if !bounded.is_empty() {
            let closed = |r: Option<u32>| {
                let alone = kept_on(r) == 1 || kept_on(r) > 1 && !keep.has_pieces();
                alone && r.is_some_and(|r| bounded.contains(&r))
            };
            let waiting: HashSet<u32> = parked.iter().map(|p| p.0).collect();
            for at in waiting.iter().filter_map(|id| staff.get(id)) {
                let common = self.zoo.entities[*at].common.as_mut();
                let Some(mut record) = common.and_then(|c| c.staff.take()) else {
                    continue;
                };
                (record.tiles).retain(|&tile| !closed(self.exhibit_at(tile.into())));
                if let Some(c) = self.zoo.entities[*at].common.as_mut() {
                    c.staff = Some(record);
                }
            }
            parked.retain(|&(id, tile)| {
                let r = self.exhibit_at(tile.into());
                let closed = closed(r);
                if closed || kept_on(r) > 1 {
                    let common = staff.get(&id).map(|&at| &mut self.zoo.entities[at].common);
                    if let Some(s) = common.and_then(|c| c.as_mut()?.staff.as_mut()) {
                        s.tiles.push(tile);
                    }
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

    /// The staff member `id` was given the exhibit `x`: the exhibits that wait on its ground are his
    /// too when they close again (28.2 point 7.3).
    pub(crate) fn park_under(&mut self, id: u32, x: u32) {
        let mut tiles = Vec::new();
        for bytes in &self.zoo.carried.keep.exhibits {
            let tile = exhibit::read(bytes).map(|r| r.0.0);
            tiles.extend(tile.filter(|&t| self.exhibit_at(t) == Some(x)));
        }
        let keep = &mut self.zoo.carried.keep;
        for (tx, ty) in tiles {
            if !keep.parked.contains(&(id, [tx, ty])) {
                keep.push_parked((id, [tx, ty]));
            }
        }
    }

    /// The people a load closes in (28.4 point 12): each guest and staff member on a tile of an
    /// exhibit that a piece that came back bounds goes out, when it is a tank and he does not dive,
    /// or when it has no gate: to the tile outside the gate, else to the nearest tile of the grounds
    /// he may stand on. With no such tile he stays. A user of a building and a helicopter stay too.
    /// It runs before the units take their saved state.
    pub(crate) fn let_people_out(&mut self, cat: &Catalogue) {
        let bounded = self.bounded_by_pieces();
        if bounded.is_empty() {
            return;
        }
        let users: HashSet<u32> = (self.zoo.entities.iter())
            .filter_map(|e| e.common.as_ref()?.building.as_ref())
            .flat_map(|b| b.users.iter().map(|u| u.0))
            .collect();
        // The nearest free tile of a start is the same for everyone of a kind there.
        let mut near: HashMap<(Kind, usize), Option<usize>> = HashMap::new();
        let width = self.zoo.width as usize;
        let row_and_column = |t: usize| ((t / width) as i64, (t % width) as i64);
        for at in 0..self.zoo.entities.len() {
            let e = &self.zoo.entities[at];
            let kind = Kind::of_class(&e.class)
                .filter(|k| !matches!(k, Kind::Animal | Kind::Heli))
                .filter(|_| (e.common.as_ref()).is_some_and(|c| !users.contains(&c.id)));
            let (Some(kind), Some(x), Some(c)) = (kind, self.exhibit_of(at), e.common.as_ref())
            else {
                continue;
            };
            let Some(here) = self.tile_index(c.x.div_euclid(64), c.y.div_euclid(64)) else {
                continue;
            };
            let dives = type_of(cat, e)
                .and_then(|t| crate::build::number(t, "cUnderwater"))
                .is_some_and(|n| n != 0.0);
            let tank = self.tank_at(here).is_some();
            let gate = crate::staff::service::gate_tiles(self, x);
            if !bounded.contains(&x) || (tank && dives) || (!tank && gate.is_some()) {
                continue;
            }
            let rotation = c.rotation;
            let mover = path::Mover::new(kind.mover(), Some(here));
            let open = |t: &usize| {
                let free = self.in_zoo(*t) && self.tank_at(*t).is_none();
                free && path::terrain(self, &mover, *t, None) < path::MAX
            };
            let out = gate.map(|g| g.1).filter(open).or_else(|| {
                *near.entry((kind, here)).or_insert_with(|| {
                    let ((y0, x0), grounds) = (row_and_column(here), Some(GROUNDS));
                    (0..self.zoo.tiles.len())
                        .filter(|t| self.exhibits.region(*t) == grounds && open(t))
                        .min_by_key(|&t| {
                            let (y, x) = row_and_column(t);
                            ((y - y0).pow(2) + (x - x0).pow(2), y, x)
                        })
                })
            });
            let Some(out) = out else {
                continue;
            };
            let (y, x) = row_and_column(out);
            let z = crate::render::order::ground_height(&self.zoo.tiles[out], 32, 32);
            let point = (64 * x as i32 + 32, 64 * y as i32 + 32, z);
            crate::zoo::put_right(&mut self.zoo.entities[at]);
            self.place_unit(at, point, rotation);
        }
    }

    /// The records of the file whose first tile lies in no exhibit, and all the records of an
    /// exhibit that received two or more, with that exhibit: the walls between them are missing
    /// (28.2 point 1).
    fn stray_records(&self) -> Vec<(Option<u32>, Vec<u8>)> {
        let z = &self.zoo;
        let places: Vec<Option<u32>> = z
            .habitat_tiles
            .iter()
            .map(|&t| self.exhibit_at(t))
            .collect();
        let mut count: HashMap<u32, u32> = HashMap::new();
        places
            .iter()
            .flatten()
            .for_each(|&r| *count.entry(r).or_default() += 1);
        let mut tanks = z.tanks.iter().peekable();
        let mut out = Vec::new();
        let records = z
            .habitat_tiles
            .iter()
            .zip(&z.habitat_gates)
            .zip(&z.habitat_info);
        for (n, ((tile, gate), info)) in records.enumerate() {
            let tank = tanks.next_if(|t| t.tile == *tile);
            if places[n].is_some_and(|r| count[&r] < 2) {
                continue;
            }
            let record = exhibit::make((*tile, *gate), info, tank, z.locale);
            out.extend(record.map(|record| (places[n], record)));
        }
        out
    }

    /// The exhibits on either side of a piece that came back at this load.
    fn bounded_by_pieces(&self) -> HashSet<u32> {
        let back: HashSet<u32> = self.zoo.carried.came.iter().copied().collect();
        let mut out = HashSet::new();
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

/// Whether `class` is one of the four staff classes.
fn is_staff(class: &str) -> bool {
    Kind::of_class(class).is_some_and(|k| !matches!(k, Kind::Animal | Kind::Guest))
}

/// Where the record of each exhibit stands in the lists of the zoo.
struct Places {
    habitat: HashMap<u32, usize>,
    tank: HashMap<u32, usize>,
}
