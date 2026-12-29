//! The exhibit records a zoo holds for the fences and tank walls that wait for their mod
//! (mods 28.2), and their coming back with the pieces (28.4 points 8 and 9). Everything here is
//! bounded by the file: a record is read once and a piece looked at once.

use super::World;
use crate::exhibit::{EXTERIOR, GROUNDS};
use crate::zoo::keep::exhibit;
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
    /// (28.2 point 1). Which records of the file take the name of the exhibit from their own
    /// locale, by their place in the list.
    pub(super) fn load_kept_exhibits(&mut self) -> HashMap<usize, bool> {
        let mut keep = std::mem::take(&mut self.zoo.carried.keep);
        let fresh = match keep.has_pieces() {
            true => self.stray_records(),
            false => Vec::new(),
        };
        let held = keep.take_exhibits();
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
        read.iter()
            .flatten()
            .for_each(|r| *count.entry(r.0).or_default() += 1);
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
            for bytes in left.into_iter().chain(fresh) {
                keep.push_exhibit(&bytes);
            }
        }
        self.zoo.carried.keep = keep;
        named
    }

    /// The records of the file whose first tile lies in no exhibit, and all the records of an
    /// exhibit that received two or more: the walls between them are missing (28.2 point 1).
    fn stray_records(&self) -> Vec<Vec<u8>> {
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
            out.extend(exhibit::make((*tile, *gate), info, tank, z.locale));
        }
        out
    }

    /// The exhibits on either side of a piece that came back at this load.
    fn bounded_by_pieces(&self) -> HashSet<u32> {
        let back: HashSet<u32> = self.zoo.carried.pieces.iter().copied().collect();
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

/// Where the record of each exhibit stands in the lists of the zoo.
struct Places {
    habitat: HashMap<u32, usize>,
    tank: HashMap<u32, usize>,
}
