//! The report on a saved zoo that the web tools show: JSON made from the bytes of the file alone,
//! with no game files at hand. Codes and numbers only, the words are the page's; a value the file
//! does not hold is `null`. [`FORMAT`] changes when a field changes its name or its meaning.

use std::fmt::Write;

use super::{Common, Entity, MAX_SIZE, Zoo, ZooError, addition};
use crate::entity::is_of_class;
use crate::mcp::json::Json;
use crate::panel::animal::percent;
use crate::text::format::whole_units;
use crate::timing::Calendar;

/// The version of the report's format.
pub const FORMAT: u32 = 1;

/// The report on the file `bytes`, or its error as `{"ok": false}`. Never fails. The lists are
/// written an item at a time, so the memory used stays in proportion to the file.
pub fn report(bytes: &[u8]) -> String {
    match read(bytes) {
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

fn read(bytes: &[u8]) -> Result<String, ZooError> {
    let (zoo, money, _, end) = Zoo::parse_to_end(bytes, false, None)?;
    let added = addition::read(&bytes[end..]);
    let of = |class: &'static str| {
        let all = zoo.entities.iter();
        all.filter(move |e| is_of_class(&e.class, class))
    };
    let shows = zoo.shows.infos.iter().filter(|s| s.is_some()).count();
    let date = Calendar::at(zoo.clocks.calendar).date();
    let facts = Json::obj([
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
    list(&mut out, "animals", of("animals").filter_map(animal));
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
    let file = Json::obj([
        ("version", int(zoo.version)),
        ("language", from(69, zoo.locale)),
        ("expansion", from(82, zoo.expansion)),
        (
            "rustyzoo",
            added.vers.map_or(Json::Null, |v| Json::Str(v.profile)),
        ),
        ("mods", Json::Arr(mods.into_iter().map(Json::Str).collect())),
        ("unread", count(zoo.entities.iter().filter(unread).count())),
    ]);
    let _ = write!(out, ",\"file\":{file}}}");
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
fn animal(e: &Entity) -> Option<Json> {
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
