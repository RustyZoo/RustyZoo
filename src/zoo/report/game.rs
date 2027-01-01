//! The `game` block of the report: what the game files say about the animals of a saved zoo, told
//! with the exhibit panel's own functions so that the numbers and the advice are the ones it shows
//! once it has rated the exhibit. Codes and numbers only; the words are the page's.

use super::{count, int};
use crate::animal;
use crate::entity::{Catalogue, is_of_class};
use crate::exhibit::members::{animals_exhibit, suitability};
use crate::exhibit::rating::{self, bit};
use crate::mcp::json::Json;
use crate::panel::animal::bars;
use crate::panel::exhibit::{Advice, Note, OBJECT_NAMES, plaque_advice};
use crate::profile::Profile;
use crate::render::MapRenderer;
use crate::strings::{Language, StringTables};
use crate::unit::Part;
use crate::vfs::Vfs;
use crate::world::World;
use crate::zoo::{Kind, Missing, Zoo};

/// The block for the file `bytes`, read with the game files `vfs`: its failure is `{"error"}`.
/// `profile` is what the save says made it, none for a save of the original game.
pub(super) fn block(bytes: &[u8], vfs: &Vfs, profile: Option<&str>) -> Json {
    let failed = |code| Json::obj([("error", Json::text(code))]);
    let Ok(catalogue) = Catalogue::load(vfs) else {
        return failed("game-files");
    };
    let Ok(zoo) = Zoo::parse_in(bytes, &catalogue) else {
        return failed("types");
    };
    let missing = Missing::of(&zoo, vfs);
    let renderer = MapRenderer::new(vfs, &catalogue);
    let mut world = World::with_language(zoo, |e| renderer.shape(e), Language::in_game(vfs));
    world.fixes = enhanced(profile);
    let tables = StringTables::of(vfs).ok();
    let name = |id: i32| {
        let text = tables
            .as_ref()
            .map(|t| t.string((OBJECT_NAMES + id) as u32));
        text.unwrap_or_default().to_string()
    };
    from(world, &catalogue, &missing, &name)
}

/// Whether the save says the game that made it played the Enhanced rules; else the Original's.
fn enhanced(profile: Option<&str>) -> bool {
    let profile = profile.and_then(|p| p.parse::<Profile>().ok());
    profile.and_then(|p| p.on("fix_original_bugs")) == Some(true)
}

/// The block for a `world` made of the save, whose `missing` the load counted. The world's
/// `fixes` choose the scoring, and the block says which. `name` gives the text of an object
/// type's name id, in the language of the game files.
pub(crate) fn from(
    mut world: World,
    cat: &Catalogue,
    missing: &Missing,
    name: &dyn Fn(i32) -> String,
) -> Json {
    let rules = if world.fixes { "enhanced" } else { "original" };
    Json::obj([
        ("rules", Json::text(rules)),
        ("missing", missing_counts(missing)),
        (
            "mods_missing",
            Json::Arr(missing.mods().iter().map(Json::text).collect()),
        ),
        // A fence type the game files lack cuts no exhibit: they may merge, and then nothing said
        // of an animal's exhibit holds.
        (
            "animals",
            match missing.count(Kind::Fences) {
                0 => animals(&mut world, cat, name),
                _ => Json::Null,
            },
        ),
    ])
}

/// The records the load skipped for each kind, and the tiles of a ground no type has.
fn missing_counts(missing: &Missing) -> Json {
    let kinds = Kind::ALL.iter().map(|k| (k.name(), missing.count(*k)));
    let fields = kinds.chain([("ground", missing.ground_tiles())]);
    Json::Obj(fields.map(|(name, n)| (name.to_string(), int(n))).collect())
}

/// The animals that stand in an exhibit, after the first rating of each exhibit.
fn animals(world: &mut World, cat: &Catalogue, name: &dyn Fn(i32) -> String) -> Json {
    // What the world manager does at the first rating of an exhibit: compute its records, then
    // write the bits of its animals from them.
    for id in world
        .exhibits()
        .list()
        .iter()
        .map(|e| e.id)
        .collect::<Vec<_>>()
    {
        let input = rating::input(world, cat, id);
        if let Some(e) = world.exhibits_mut().get_mut(id) {
            e.rating.compute(&input);
        }
        crate::animal::home::settle(world, cat, id);
    }
    let records = records(world);
    let list = (0..world.zoo.entities.len()).filter_map(|at| one(world, cat, at, &records, name));
    Json::Arr(list.collect())
}

/// The place in the report's list of exhibits (from 1) of each exhibit of the world: the later
/// record of the same exhibit wins, as in `Areas`.
fn records(world: &World) -> std::collections::BTreeMap<u32, usize> {
    let tiles = world.zoo.habitat_tiles.iter().enumerate();
    let of = |(n, &(x, y)): (usize, &(i32, i32))| {
        let at = world.tile_index(x, y)?;
        Some((world.exhibits().region(at)?, n + 1))
    };
    tiles.filter_map(of).collect()
}

/// An animal of an exhibit: what its panel's bars and plaque say.
fn one(
    world: &World,
    cat: &Catalogue,
    at: usize,
    records: &std::collections::BTreeMap<u32, usize>,
    name: &dyn Fn(i32) -> String,
) -> Option<Json> {
    let entity = &world.zoo.entities[at];
    let c = entity
        .common
        .as_ref()
        .filter(|_| is_of_class(&entity.class, "animals"))?;
    let exhibit = animals_exhibit(world, at)?;
    let unit = world.units.get(c.id)?;
    let Part::Animal(a) = &unit.part else {
        return None;
    };
    let shown = bars(
        a,
        &animal::keys(world, cat, at),
        suitability(world, cat, at),
        unit.carried,
    );
    // An egg's plaque holds its care line only: nothing is said of what its exhibit lacks.
    let advice = match a.egg {
        true => Json::Null,
        false => Json::Arr(
            plaque_advice(world, cat, at)
                .0
                .iter()
                .filter_map(|a| code(a, name))
                .collect(),
        ),
    };
    Some(Json::obj([
        ("id", int(c.id)),
        (
            "exhibit",
            records.get(&exhibit).map_or(Json::Null, |n| count(*n)),
        ),
        ("suitability", int(shown.values[3].clamp(0, 100))),
        (
            "level",
            Json::text(["bad", "poor", "good"][shown.level.min(2)]),
        ),
        ("advice", advice),
    ]))
}

/// A line of the plaque as `{code, important, object, terrain}`: `object` is the name of the
/// disliked scenery, `terrain` the ground number of a terrain code. `None` for a line that says
/// nothing of what the exhibit lacks, or that a save cannot tell (the crowding bit).
fn code((note, important, object): &Advice, name: &dyn Fn(i32) -> String) -> Option<Json> {
    let (code, terrain) = match *note {
        Note::Bit(b) => bit_code(b)?,
        Note::Disliked => ("disliked", None),
        Note::Suited | Note::ShowTank | Note::Egg => return None,
    };
    let object = object.map(name).filter(|n| !n.is_empty());
    Some(Json::obj([
        ("code", Json::text(code)),
        ("important", Json::Bool(*important)),
        ("object", object.map_or(Json::Null, Json::text)),
        ("terrain", terrain.map_or(Json::Null, int)),
    ]))
}

/// The code of the recommendation of bit `b`, with the ground number for the terrain ones. The
/// bits of the animal's own checks, and bit 56, which is the crowding by guests, have none.
fn bit_code(b: u32) -> Option<(&'static str, Option<u32>)> {
    let fixed = [
        (bit::TOO_SHALLOW, "too_shallow"),
        (bit::TOO_DEEP, "too_deep"),
        (bit::SALINITY, "wrong_water"),
        (bit::FEW_TREES, "few_trees"),
        (bit::MANY_TREES, "many_trees"),
        (bit::TOO_FLAT, "too_flat"),
        (bit::TOO_STEEP, "too_steep"),
        (bit::FEW_ROCKS, "few_rocks"),
        (bit::MANY_ROCKS, "many_rocks"),
        (bit::DIRTY_WATER, "dirty_water"),
        (bit::UNUSED_SHELTER, "unused_shelter"),
        (bit::NEEDS_SHELTER, "needs_shelter"),
        (bit::UNUSED_TOYS, "unused_toys"),
        (bit::NEEDS_TOYS, "needs_toys"),
        (bit::STINK, "smell"),
        (bit::NO_LAND, "no_land"),
    ];
    if let Some((_, name)) = fixed.iter().find(|(n, _)| *n == b) {
        return Some((name, None));
    }
    // Terrain `k` has "not enough" at bit 21 + 2k and "too much" at the next one; terrain 17's
    // pair is the water and crowding bits.
    let k = b.checked_sub(21).filter(|k| *k < 2 * 17)?;
    Some((
        if k % 2 == 0 {
            "few_terrain"
        } else {
            "many_terrain"
        },
        Some(k / 2),
    ))
}
