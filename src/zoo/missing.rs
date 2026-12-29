//! What a load leaves out because no type has the names of a record: the records skipped, by kind
//! and by their three names, and the ground numbers no terrain type has. Nothing here changes the
//! load; it only counts what it does.

use std::collections::BTreeMap;

use super::{Tile, Zoo};
use crate::vfs::Vfs;

/// The kind of thing a record is, from the class it stores.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Animals,
    Buildings,
    Scenery,
    Fences,
    Paths,
    Guests,
    Staff,
    Other,
}

impl Kind {
    /// Every kind, in the order a message lists them.
    pub const ALL: [Kind; 8] = [
        Kind::Animals,
        Kind::Buildings,
        Kind::Scenery,
        Kind::Fences,
        Kind::Paths,
        Kind::Guests,
        Kind::Staff,
        Kind::Other,
    ];

    /// The kind of a stored class name (any letter case); food, filters, rubble and ambient
    /// things are `Other`.
    pub fn of(class: &str) -> Kind {
        match class.to_ascii_lowercase().as_str() {
            "animals" => Kind::Animals,
            "building" => Kind::Buildings,
            "objects" => Kind::Scenery,
            "fences" | "tankwall" => Kind::Fences,
            "paths" => Kind::Paths,
            "guests" => Kind::Guests,
            "keeper" | "maint" | "tour" | "helicopter" | "staff" => Kind::Staff,
            _ => Kind::Other,
        }
    }

    /// The name of the kind in a log line.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Animals => "animals",
            Kind::Buildings => "buildings",
            Kind::Scenery => "scenery",
            Kind::Fences => "fences",
            Kind::Paths => "paths",
            Kind::Guests => "guests",
            Kind::Staff => "staff",
            Kind::Other => "other",
        }
    }
}

/// How many log lines [`Missing::say`] writes for the types.
const NAMED: usize = 100;

/// The records of a file skipped for want of a type, and the tiles of a ground no type has.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Missing {
    /// Records skipped, by kind and by the three names as stored.
    types: BTreeMap<(Kind, [String; 3]), u32>,
    /// Tiles of each ground number no terrain type has.
    ground: BTreeMap<u8, u32>,
    /// The mods the file names that are not on now (mods 26 point 5).
    mods: Vec<String>,
    /// Records of this load that the save keeps for their mods (mods 28), and the ones of a class
    /// whose loss is only said in the log.
    pub(super) kept: u32,
    quiet: u32,
    /// What the load did with what the file's `KEEP` held, as [`Zoo::bring_back`] left it.
    waiting: u32,
    back: super::Back,
    damaged: bool,
    later: bool,
    /// The exhibits that opened at this load, and the staff assignments kept for the ones that are
    /// open, known once the world is built.
    opened: u32,
    parked: u32,
    /// The piles that gave way to the records put back.
    gave_way: u32,
}

impl Missing {
    /// One more record skipped, of the class, type name and subtype stored.
    pub fn add(&mut self, class: &str, type_name: &str, subtype: &str) {
        let names = [class, type_name, subtype].map(str::to_string);
        let n = self.types.entry((Kind::of(class), names)).or_default();
        *n = n.saturating_add(1);
        self.quiet = self
            .quiet
            .saturating_add(u32::from(super::keep::quiet(class)));
    }

    /// What `zoo` lacks: the records its load skipped and its tiles of a ground no terrain type of
    /// the install `vfs` has.
    pub fn of(zoo: &Zoo, vfs: &Vfs) -> Missing {
        let types = crate::terrain::types(vfs);
        let mut lost = zoo.missing.clone();
        lost.mods = Missing::mods_of(zoo, vfs);
        lost.carry(zoo);
        // An install with no terrain types at all has nothing to compare the tiles with.
        if !types.is_empty() {
            lost.add_ground(&zoo.tiles, |t| types.iter().any(|ty| ty.kind == t));
        }
        lost
    }

    /// Notes what the load did with the records the file of `zoo` kept.
    pub(super) fn carry(&mut self, zoo: &Zoo) {
        let carried = &zoo.carried;
        self.waiting = carried.keep.records.len() as u32;
        (self.back, self.damaged, self.later) = (carried.back, carried.lost, carried.later);
        self.gave_way = carried.gave_way;
    }

    /// Notes what the world made of `zoo` kept: the exhibits that opened and the assignments.
    pub(crate) fn built(&mut self, zoo: &Zoo) {
        self.opened = zoo.carried.opened;
        self.parked = zoo.carried.keep.parked.len() as u32;
    }

    /// The mods `zoo` names that `vfs` does not have on, each once, in the order of the file.
    pub fn mods_of(zoo: &Zoo, vfs: &Vfs) -> Vec<String> {
        let now: Vec<String> = vfs.mod_names().map(str::to_string).collect();
        super::absent(&zoo.carried.mods, &now)
    }

    /// The mods the file names that are not on now.
    pub fn mods(&self) -> &[String] {
        &self.mods
    }

    /// The names of the missing mods, one line each (at most [`NAMED`] and a line for the rest).
    pub fn mod_lines(mods: &[String]) -> Vec<String> {
        let named = mods.iter().take(NAMED);
        let mut lines: Vec<String> = (named.map(|m| plain(m)))
            .map(|m| format!("rustyzoo:  mod {m}"))
            .collect();
        if mods.len() > NAMED {
            let more = mods.len() - NAMED;
            lines.push(format!("rustyzoo:  and {more} more mods"));
        }
        lines
    }

    /// Says the counts on the standard error, as one line, when something is missing from `what`
    /// (a run with no player to tell).
    pub fn warn(zoo: &Zoo, vfs: &Vfs, what: &str) {
        let lost = Missing::of(zoo, vfs);
        let lines = lost.line(what).into_iter();
        let mods = if lost.is_empty() {
            Vec::new()
        } else {
            Missing::mod_lines(&lost.mods)
        };
        lines.chain(mods).for_each(|line| crate::sayln!("{line}"));
    }

    /// Counts the tiles whose ground number `known` refuses.
    pub fn add_ground(&mut self, tiles: &[Tile], known: impl Fn(u8) -> bool) {
        for tile in tiles.iter().filter(|t| !known(t.terrain)) {
            let n = self.ground.entry(tile.terrain).or_default();
            *n = n.saturating_add(1);
        }
    }

    /// How many records of `kind` were skipped.
    pub fn count(&self, kind: Kind) -> u32 {
        let of = self.types.iter().filter(|((k, _), _)| *k == kind);
        of.fold(0u32, |sum, (_, n)| sum.saturating_add(*n))
    }

    /// How many tiles have a ground no type has.
    pub fn ground_tiles(&self) -> u32 {
        self.ground
            .values()
            .fold(0u32, |sum, n| sum.saturating_add(*n))
    }

    /// The records skipped: what a save over the file would lose. A ground number no type has
    /// is kept in the save, so it is not part of this.
    pub fn records(&self) -> u32 {
        Kind::ALL
            .iter()
            .fold(0u32, |sum, k| sum.saturating_add(self.count(*k)))
    }

    /// Records skipped and tiles of an unknown ground, together.
    pub fn total(&self) -> u32 {
        self.records().saturating_add(self.ground_tiles())
    }

    /// Whether the load left nothing out and has nothing to say of the kept records.
    pub fn is_empty(&self) -> bool {
        self.nothing_skipped()
            && self.waiting == 0
            && self.back == super::Back::default()
            && !self.damaged
            && !self.later
    }

    /// Whether no record and no ground was left out by this load.
    pub fn nothing_skipped(&self) -> bool {
        self.types.is_empty() && self.ground.is_empty()
    }

    /// The records of this load kept for their mods.
    pub fn kept(&self) -> u32 {
        self.kept
    }

    /// The records skipped that would really be lost by a save of the Enhanced version: the ones
    /// not kept, but those of a class said in the log only (visitors, birds, rubble).
    pub fn lost(&self) -> u32 {
        self.records()
            .saturating_sub(self.kept)
            .saturating_sub(self.quiet)
    }

    /// The records the file held that still wait for their mod.
    pub fn waiting(&self) -> u32 {
        self.waiting
    }

    /// The records put back by this load, and the ones that found their place taken.
    pub fn back(&self) -> (u32, u32) {
        (self.back.back, self.back.no_room)
    }

    /// The exhibits that opened at this load for want of a fence or a tank wall (mods 28.7 point 7).
    pub fn opened(&self) -> u32 {
        self.opened
    }

    /// The kept records of the file could not be read.
    pub fn damaged(&self) -> bool {
        self.damaged
    }

    /// The addition of the file is of a later game, which this one does not read.
    pub fn later(&self) -> bool {
        self.later
    }

    /// One line with the counts, for a run that tells nobody else: `None` when nothing is missing.
    pub fn line(&self, what: &str) -> Option<String> {
        if self.nothing_skipped() {
            return None;
        }
        let mut parts: Vec<String> = Kind::ALL
            .iter()
            .filter(|k| self.count(**k) > 0)
            .map(|k| format!("{} {}", k.name(), self.count(*k)))
            .collect();
        if self.ground_tiles() > 0 {
            parts.push(format!("ground tiles {}", self.ground_tiles()));
        }
        Some(format!(
            "rustyzoo: {what}: {} missing ({})",
            self.total(),
            parts.join(", ")
        ))
    }

    /// One line for a run that tells nobody else, on the records kept for their mods: `None` when
    /// there is nothing to say of them.
    pub fn keep_line(&self, what: &str) -> Option<String> {
        let (back, no_room) = self.back();
        let parts = [
            (self.kept, "kept"),
            (self.waiting, "waiting"),
            (back, "back"),
            (no_room, "without room"),
            (self.gave_way, "piles gave way"),
            (self.opened, "exhibits opened"),
            (self.parked, "assignments"),
            (u32::from(self.damaged), "damaged"),
        ];
        let parts: Vec<String> = (parts.iter().filter(|(n, _)| *n > 0))
            .map(|(n, word)| format!("{word} {n}"))
            .collect();
        (!parts.is_empty())
            .then(|| format!("rustyzoo: {what}: missing mods left: {}", parts.join(", ")))
    }

    /// The three names of each missing type with its count, and the ground numbers with their
    /// tiles, one line each (at most [`NAMED`] types).
    pub fn lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for ((kind, names), n) in self.types.iter().take(NAMED) {
            let [class, type_name, subtype] = names.each_ref().map(|s| plain(s));
            lines.push(format!(
                "  {} {class} / {type_name} / {subtype}: {n}",
                kind.name()
            ));
        }
        if self.types.len() > NAMED {
            lines.push(format!("  and {} more types", self.types.len() - NAMED));
        }
        for (ground, n) in &self.ground {
            lines.push(format!("  ground {ground}: {n} tiles"));
        }
        lines
    }

    /// Writes [`Missing::lines`] to the log file and the standard error, never to the crash
    /// reports.
    pub fn say(&self, what: &str) {
        if self.nothing_skipped() {
            return;
        }
        if let Some(line) = self.line(what) {
            crate::sayln!("{line}");
        }
        for line in self.lines() {
            crate::sayln!("rustyzoo:{line}");
        }
        for line in Missing::mod_lines(&self.mods) {
            crate::sayln!("{line}");
        }
    }
}

/// A name of a file, with no control character in it.
fn plain(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

#[cfg(test)]
mod tests;
