//! The exhibit records a zoo holds for the fences and tank walls that wait for their mod
//! (mods 28.2), and their coming back with the pieces (28.4 points 8 and 9). Everything here is
//! bounded by the file: a record is read once and a piece looked at once.

use super::World;
use crate::exhibit::{EXTERIOR, GROUNDS};
use crate::zoo::keep::exhibit;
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
    /// exhibit that holds its first tile when a piece that came back bounds it, so it takes its
    /// name, statistics, gate and water as stored; the ones left stay kept while a piece waits,
    /// with the stray records of this file (28.2 point 1).
    pub(super) fn load_kept_exhibits(&mut self) {
        let mut keep = std::mem::take(&mut self.zoo.carried.keep);
        let fresh = match keep.has_pieces() {
            true => self.stray_records(),
            false => Vec::new(),
        };
        let held = keep.take_exhibits();
        let mut left = Vec::new();
        let bounded = self.bounded_by_pieces();
        let mut at = self.record_places();
        for bytes in held {
            if !self.give_exhibit(&bytes, &bounded, &mut at) {
                left.push(bytes);
            }
        }
        if keep.has_pieces() {
            for bytes in left.into_iter().chain(fresh) {
                keep.push_exhibit(&bytes);
            }
        }
        self.zoo.carried.keep = keep;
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

    /// Gives the record `bytes` to the exhibit that holds its first tile, if a piece that came
    /// back bounds that exhibit (28.4 point 8); it overwrites the record the exhibit has, and
    /// carries no show. Whether it was given.
    fn give_exhibit(&mut self, bytes: &[u8], bounded: &HashSet<u32>, at: &mut Places) -> bool {
        let Some(((tile, (gate, side), tank, info, _), _)) = exhibit::read(bytes, self.zoo.locale)
        else {
            return false;
        };
        let Some(r) = self.exhibit_at(tile).filter(|r| bounded.contains(r)) else {
            return false;
        };
        let z = &mut self.zoo;
        match at.habitat.get(&r) {
            Some(&n) => {
                (z.habitat_tiles[n], z.habitat_gates[n], z.habitat_info[n]) =
                    (tile, (gate, side), info);
            }
            None => {
                at.habitat.insert(r, z.habitat_tiles.len());
                z.habitat_tiles.push(tile);
                z.habitat_gates.push((gate, side));
                z.habitat_info.push(info);
            }
        }
        if let Some(tank) = tank {
            match at.tank.get(&r) {
                Some(&n) => z.tanks[n] = tank,
                None => {
                    at.tank.insert(r, z.tanks.len());
                    z.tanks.push(tank);
                }
            }
        }
        true
    }
}

/// Where the record of each exhibit stands in the lists of the zoo.
struct Places {
    habitat: HashMap<u32, usize>,
    tank: HashMap<u32, usize>,
}
