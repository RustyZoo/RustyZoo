//! The report on a saved zoo that the web tools show: JSON made from the bytes of the file alone,
//! with no game files at hand, and a `game` block that [`report_with_game`] adds from them. Codes
//! and numbers only, the words are the page's; a value the file does not hold is `null`. [`FORMAT`]
//! changes when a field changes its name or its meaning; a field that is added does not.

use std::collections::BTreeMap;
use std::fmt::Write;

use super::{Common, Entity, MAX_SIZE, Zoo, ZooError, addition};
use crate::entity::is_of_class;
use crate::mcp::json::Json;
use crate::panel::animal::percent;
use crate::text::format::whole_units;
use crate::timing::Calendar;
use crate::vfs::Vfs;

pub(crate) mod game;

/// The version of the report's format.
const FORMAT: u32 = 1;

/// The report on the file `bytes`, or its error as `{"ok": false}`. Never fails. The lists are
/// written an item at a time, so the memory used stays in proportion to the file.
pub fn report(bytes: &[u8]) -> String {
    report_with(bytes, None)
}

/// [`report`] with the `game` block: what the game files `vfs` say about the animals of the zoo.
pub fn report_with_game(bytes: &[u8], vfs: &Vfs) -> String {
    report_with(bytes, Some(vfs))
}

fn report_with(bytes: &[u8], game: Option<&Vfs>) -> String {
    match read(bytes, game) {
        Ok(text) => text,
        Err(e) => refused(&e, bytes.len()).to_string(),
    }
}

/// The error of a file of `len` bytes, and the section of the file it is in when the file is
/// damaged.
fn refused(e: &ZooError, len: usize) -> Json {
    let (code, place) = match e {
        ZooError::NotASavedGame => ("not-a-save", None),
        ZooError::TooOld(_) => ("too-old", None),
        ZooError::TooNew(_) => ("too-new", None),
        ZooError::Corrupted(_) if len > MAX_SIZE => ("too-big", None),
        ZooError::Corrupted(why) => ("damaged", why.split(':').next()),
    };
    Json::obj([
        ("format", int(FORMAT)),
        ("ok", Json::Bool(false)),
        ("error", Json::text(code)),
        ("where", place.map_or(Json::Null, Json::text)),
    ])
}

fn read(bytes: &[u8], game: Option<&Vfs>) -> Result<String, ZooError> {
    let (zoo, money, _, end) = Zoo::parse_to_end(bytes, false, None)?;
    let added = addition::read(&bytes[end..]);
    let of = |class: &'static str| {
        let all = zoo.entities.iter();
        all.filter(move |e| is_of_class(&e.class, class))
    };
    let shows = zoo.shows.infos.iter().filter(|s| s.is_some()).count();
    let date = Calendar::at(zoo.clocks.calendar).date();
    let facts = Json::obj([
        ("name", name(&zoo).map_or(Json::Null, Json::text)),
        (
            "date",
            Json::obj([
                // The year the game shows: its calendar starts in 2001, year 1.
                ("year", int(i64::from(date.year) - 2000)),
                ("month", int(date.month)),
                ("day", int(date.day)),
            ]),
        ),
        ("cash", dollars(money.cash)),
        ("rating", bounded(zoo.clocks.status.rating as i32)),
        ("width", int(zoo.width)),
        ("height", int(zoo.height)),
        ("animals", count(of("animals").count())),
        ("guests", count(of("guests").count())),
        ("staff", count(of("staff").count())),
        // The game does not count the show tanks.
        ("exhibits", count(zoo.habitat_info.len() - shows)),
    ]);
    let mut out = format!("{{\"format\":{FORMAT},\"ok\":true,\"zoo\":{facts}");
    let (species, areas) = (species(of("animals")), Areas::of(&zoo));
    let animals = of("animals").filter_map(|e| animal(e, &species, &areas));
    list(&mut out, "animals", animals);
    list(&mut out, "exhibits", exhibits(&zoo));
    list(&mut out, "staff", of("staff").filter_map(staff));
    let from = |v: u32, value: u32| {
        if zoo.version >= v {
            int(value)
        } else {
            Json::Null
        }
    };
    // A record of size 0 holds nothing to read.
    let unread = |e: &&Entity| e.common.is_none() && e.body_size != Some(0);
    let mods = added.mods.unwrap_or_default();
    let game = game.map_or(Json::Null, |vfs| {
        game::block(bytes, vfs, added.vers.as_ref().map(|v| v.profile.as_str()))
    });
    let file = Json::obj([
        ("version", int(zoo.version)),
        ("language", from(69, zoo.locale)),
        ("expansion", from(82, zoo.expansion)),
        ("expansions", expansions(&zoo)),
        (
            "rustyzoo",
            added.vers.map_or(Json::Null, |v| Json::Str(v.profile)),
        ),
        ("mods", Json::Arr(mods.into_iter().map(Json::Str).collect())),
        ("unread", count(zoo.entities.iter().filter(unread).count())),
    ]);
    let _ = write!(out, ",\"file\":{file},\"game\":{game}}}");
    Ok(out)
}

/// Adds the field `key` with the array of `items` to an object being written.
fn list(out: &mut String, key: &str, items: impl Iterator<Item = Json>) {
    let _ = write!(out, ",\"{key}\":[");
    for (i, item) in items.enumerate() {
        let _ = write!(out, "{}{item}", if i > 0 { "," } else { "" });
    }
    out.push(']');
}

fn int(n: impl Into<i64>) -> Json {
    Json::Num(n.into() as f64)
}

fn count(n: usize) -> Json {
    Json::Num(n as f64)
}

/// A percentage, whatever a damaged file holds.
fn bounded(n: i32) -> Json {
    int(n.clamp(0, 100))
}

/// Whole units of money, cut as the game cuts them.
fn dollars(amount: f32) -> Json {
    int(whole_units(f64::from(amount)))
}

/// An animal, its needs as its panel shows them (animals 13.1): a full bar, 100, is good, and an
/// egg is happy and fed. `None` when its record could not be read.
fn animal(e: &Entity, species: &BTreeMap<&str, &str>, areas: &Areas) -> Option<Json> {
    let c: &Common = e.common.as_ref()?;
    let a = c.animal.as_ref()?;
    let need = |v: i32, lo: i32| match a.egg {
        true => int(100),
        false => bounded(percent(v, lo, 100)),
    };
    let states = [
        ("sick", a.at_minimum_health),
        ("escaped", a.escaped),
        ("crated", a.crated),
        ("young", e.subtype.eq_ignore_ascii_case("y")),
        ("egg", a.egg),
    ];
    let states = states.iter().filter(|(_, on)| *on);
    Some(Json::obj([
        ("id", int(c.id)),
        ("name", Json::text(&c.name)),
        ("type", Json::text(&e.type_name)),
        (
            "species",
            (species.get(&*e.type_name)).map_or(Json::Null, |s| Json::text(*s)),
        ),
        ("exhibit", areas.at(c).map_or(Json::Null, count)),
        ("sex", Json::text(if a.female { "f" } else { "m" })),
        ("happiness", need(a.happiness, -100)),
        // The file holds a hunger and a tiredness that rise.
        ("hunger", need(100i32.saturating_sub(a.hunger), 0)),
        // The points of a species in full health are in the game's files: only none is known here.
        ("health", if a.health > 0 { Json::Null } else { int(0) }),
        ("hits", int(a.health.max(0))),
        ("energy", bounded(100i32.saturating_sub(a.energy))),
        (
            "state",
            Json::Arr(states.map(|(name, _)| Json::text(*name)).collect()),
        ),
    ]))
}

/// The name of the zoo, which is the one of the entrance building: the one in the middle of the
/// entrance tile (zoo status 21.2).
fn name(zoo: &Zoo) -> Option<&str> {
    let middle = |t: u32| i64::from(t) * 64 + 32;
    let at = (middle(zoo.entrance.0), middle(zoo.entrance.1));
    let buildings = zoo.entities.iter().filter(|e| e.class == "building");
    buildings
        .filter_map(|e| e.common.as_ref())
        .find(|c| (i64::from(c.x), i64::from(c.y)) == at)
        .map(|c| c.name.as_str())
}

/// The expansions the zoo certainly uses: the scientist is of Dinosaur Digs, the tanks and their
/// trainer are of Marine Mania. `null` when it shows neither; the file does not say more.
fn expansions(zoo: &Zoo) -> Json {
    let has = |class: &str, name: &str| {
        let mut all = zoo.entities.iter();
        all.any(|e| e.class == class && (name.is_empty() || e.type_name == name))
    };
    let marine = !zoo.tanks.is_empty() || has("tankwall", "") || has("keeper", "trainer");
    let used = [("dino", has("keeper", "scient")), ("marine", marine)];
    let used: Vec<_> = used.iter().filter(|(_, on)| *on).collect();
    match used.is_empty() {
        true => Json::Null,
        false => Json::Arr(used.iter().map(|(name, _)| Json::text(*name)).collect()),
    }
}

/// The longest name of a species, in bytes: it is written once for each animal of the type, so a
/// hostile one could make a report far bigger than its file.
const MAX_SPECIES: usize = 100;

/// The readable name of each animal type, which the file holds only in the names the game gave
/// its animals, the species and a number: the one most of them have, none when all were renamed.
fn species<'a>(animals: impl Iterator<Item = &'a Entity>) -> BTreeMap<&'a str, &'a str> {
    let mut counts: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for e in animals {
        let name = e.common.as_ref().and_then(|c| c.name.rsplit_once(' '));
        if let Some((species, number)) = name
            && (1..=MAX_SPECIES).contains(&species.len())
            && !number.is_empty()
            && number.bytes().all(|b| b.is_ascii_digit())
        {
            *counts.entry((&e.type_name, species)).or_default() += 1;
        }
    }
    let mut best: BTreeMap<&str, (usize, &str)> = BTreeMap::new();
    for ((ty, species), n) in counts {
        let entry = best.entry(ty).or_insert((n, species));
        if n > entry.0 {
            *entry = (n, species);
        }
    }
    best.into_iter().map(|(ty, (_, name))| (ty, name)).collect()
}

/// The exhibit of each tile, from the first tile of each exhibit up to the fences (zoo format
/// 4.1). Which fences are too low to end an exhibit is in the game's files, so every fence ends it
/// here: a part of an exhibit behind such a fence is in none.
struct Areas {
    width: i32,
    height: i32,
    /// The area of each tile, 0 for none.
    of: Vec<u32>,
    /// The place in the list of the record of each area; the later record wins, as in the game.
    record: Vec<Option<usize>>,
}

impl Areas {
    fn of(zoo: &Zoo) -> Areas {
        let side = |n: u32| i32::try_from(n).unwrap_or(0);
        let mut areas = Areas {
            width: side(zoo.width),
            height: side(zoo.height),
            of: vec![0; zoo.tiles.len()],
            record: vec![None],
        };
        // The sides of each tile that a fence closes, a bit for each of the four directions.
        let mut closed = vec![0u8; zoo.tiles.len()];
        let fences = zoo.entities.iter();
        for c in fences
            .filter(|e| matches!(e.class.as_str(), "fences" | "tankwall"))
            .filter_map(|e| e.common.as_ref().filter(|c| c.rotation % 2 == 0))
        {
            let (x, y, d) = (
                c.x.div_euclid(64),
                c.y.div_euclid(64),
                c.rotation as usize / 2,
            );
            let (dx, dy) = STEPS[d];
            for (x, y, d) in [(x, y, d), (x + dx, y + dy, (d + 2) % 4)] {
                if let Some(t) = areas.index(x, y) {
                    closed[t] |= 1 << d;
                }
            }
        }
        for (n, &(x, y)) in zoo.habitat_tiles.iter().enumerate() {
            let Some(t) = areas.index(x, y) else { continue };
            if areas.of[t] == 0 {
                areas.fill(t, &closed);
            }
            areas.record[areas.of[t] as usize] = Some(n + 1);
        }
        // An exhibit that is open is a part of the grounds, with the entrance.
        let entrance = areas.index(side(zoo.entrance.0), side(zoo.entrance.1));
        if let Some(t) = entrance {
            areas.record[areas.of[t] as usize] = None;
        }
        areas
    }

    /// Makes an area of the tiles that can be reached from `from`.
    fn fill(&mut self, from: usize, closed: &[u8]) {
        let area = self.record.len() as u32;
        self.record.push(None);
        self.of[from] = area;
        let mut next = vec![from];
        while let Some(t) = next.pop() {
            let (x, y) = (t as i32 % self.width, t as i32 / self.width);
            for (d, (dx, dy)) in STEPS.iter().enumerate() {
                let near = self.index(x + dx, y + dy);
                if let Some(n) = near.filter(|&n| closed[t] & 1 << d == 0 && self.of[n] == 0) {
                    self.of[n] = area;
                    next.push(n);
                }
            }
        }
    }

    fn index(&self, x: i32, y: i32) -> Option<usize> {
        let on = (0..self.width).contains(&x) && (0..self.height).contains(&y);
        on.then(|| y as usize * self.width as usize + x as usize)
    }

    /// The exhibit an entity stands in, as `id` of the list of exhibits.
    fn at(&self, c: &Common) -> Option<usize> {
        let t = self.index(c.x.div_euclid(64), c.y.div_euclid(64))?;
        self.record[self.of[t] as usize]
    }
}

/// The neighbour of a tile in each direction of a fence: 0, 2, 4 and 6 of the map.
const STEPS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

/// The exhibits in file order, their money as stored: this month, last month and in all.
fn exhibits(zoo: &Zoo) -> impl Iterator<Item = Json> {
    let mut tanks = zoo.tanks.iter().peekable();
    let records = zoo.habitat_info.iter().zip(&zoo.habitat_tiles);
    records
        .zip(&zoo.shows.infos)
        .enumerate()
        .map(move |(n, ((info, tile), show))| {
            let tank = tanks.next_if(|t| t.tile == *tile).is_some();
            let kind = match (show, tank) {
                (Some(_), _) => "show",
                (None, true) => "tank",
                (None, false) => "land",
            };
            let money = |k: usize| {
                let stat = |k: usize| dollars(f32::from_bits(info.stats[k]));
                Json::obj([("donations", stat(k)), ("upkeep", stat(3 + k))])
            };
            Json::obj([
                ("id", count(n + 1)),
                ("name", Json::text(&info.name)),
                ("kind", Json::text(kind)),
                ("month", money(0)),
                ("last", money(1)),
                ("total", money(2)),
            ])
        })
}

/// A staff member and how many exhibits he is assigned to, `None` when the record could not be
/// read.
fn staff(e: &Entity) -> Option<Json> {
    let c = e.common.as_ref()?;
    let s = c.staff.as_ref()?;
    let is = |name: &str| e.type_name.eq_ignore_ascii_case(name);
    let role = match e.class.as_str() {
        "maint" => "maintenance",
        "tour" => "guide",
        "helicopter" => "helicopter",
        _ if is("scient") => "scientist",
        _ if is("trainer") => "trainer",
        _ => "keeper",
    };
    Some(Json::obj([
        ("name", Json::text(&c.name)),
        ("role", Json::text(role)),
        ("assigned", count(s.tiles.len())),
    ]))
}

#[cfg(test)]
mod tests;
