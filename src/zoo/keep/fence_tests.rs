//! The fences and tank walls a missing mod left, and the exhibit records they need, on small
//! mods that the tests make themselves: pens beside each other, a tank, a keeper.

use crate::config::Config;
use crate::entity::{Catalogue, EntityType};
use crate::money::Money;
use crate::profile::Profile;
use crate::sim::Sim;
use crate::strings::Language;
use crate::unit::Part;
use crate::world::World;
use crate::zoo::keep::{Keep, exhibit};
use crate::zoo::{Back, Clocks, Entity, Extra, HabitatInfo, Tank, Zoo, knows};
use crate::zoo::{Tile, tests as format};
use std::sync::Arc;

pub(super) type Thing = (&'static str, &'static str, &'static str, Vec<u8>);

/// A type of the game or of a mod; `ini` is its definition file.
pub(super) fn kind(class: &'static str, name: &str, sub: &str, ini: &str) -> EntityType {
    EntityType {
        class,
        type_name: name.as_bytes().to_vec(),
        subtype: sub.as_bytes().to_vec(),
        file: None,
        config: Some(Arc::new(Config::parse(ini.as_bytes()).unwrap())),
        name_id: 0,
        footprint: [1, 1, 1],
        height: 0,
    }
}

/// The types of the game, and with `mods` (`Z`, `Y`) the types of those mods: Zebras has the fence
/// `zrail` with its gate, the tank wall `ztank`, the keeper `zkeeper`; Yaks has the fence `yrail`.
pub(super) fn cat(mods: &str) -> Catalogue {
    let mut cat = Catalogue::default();
    let fence = "[HabitatFence]\n";
    let mut push = |t| cat.push(t);
    for sub in ["f", "g"] {
        push(kind("fences", "rail", sub, fence));
        if mods.contains('Z') {
            push(kind("fences", "zrail", sub, fence));
        }
    }
    push(kind("animals", "lion", "m", ""));
    push(kind("keeper", "hand", "m", ""));
    if mods.contains('Z') {
        push(kind(
            "tankwall",
            "ztank",
            "f",
            "[TankFence]\n[Characteristics/Integers]\ncIsShowFence=1\n",
        ));
        push(kind("keeper", "zkeeper", "m", ""));
    }
    if mods.contains('Y') {
        push(kind("fences", "yrail", "f", fence));
    }
    cat
}

/// The offset of a side of a tile where a piece on it stands.
fn side((tx, ty): (i32, i32), d: u32) -> (i32, i32) {
    let (x, y) = [(32, 0), (63, 32), (32, 63), (0, 32)][d as usize / 2];
    (64 * tx + x, 64 * ty + y)
}

/// A fence or tank wall on the side `d` (0, 2, 4, 6) of a tile.
fn piece(
    class: &'static str,
    name: &'static str,
    sub: &'static str,
    id: u32,
    at: ((i32, i32), u32),
) -> Thing {
    let mut body = format::scenery(106, id, "N");
    let ((x, y), d) = (side(at.0, at.1), at.1);
    for (at, n) in [(4, x), (8, y), (12, 0), (16, d as i32)] {
        body[at..at + 4].copy_from_slice(&n.to_le_bytes());
    }
    body.extend([5, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    if class == "tankwall" {
        body.extend([0, 0]);
    }
    (class, name, sub, body)
}

/// A body of a unit moved to the centre of a tile.
pub(super) fn unit_at(mut body: Vec<u8>, (tx, ty): (i32, i32)) -> Vec<u8> {
    let mark: Vec<u8> = [100i32, -5, 32]
        .iter()
        .flat_map(|n| n.to_le_bytes())
        .collect();
    let at = body.windows(12).position(|w| w == mark).unwrap();
    for (k, n) in [64 * tx + 32, 64 * ty + 32, 0].iter().enumerate() {
        body[at + 4 * k..at + 4 * k + 4].copy_from_slice(&n.to_le_bytes());
    }
    body
}

/// What the sides of the box of tiles `x0..=x1` and `y0..=y1` are made of: the pieces of a side
/// are given by `make` with the tile and the side, none for a side left out.
pub(super) fn ring(
    ids: &mut u32,
    (x0, y0, x1, y1): (i32, i32, i32, i32),
    make: impl Fn((i32, i32), u32) -> Option<(&'static str, &'static str, &'static str)>,
) -> Vec<Thing> {
    let mut out = Vec::new();
    for (x, y) in (x0..=x1).flat_map(|x| (y0..=y1).map(move |y| (x, y))) {
        let sides = [(0, y == y0), (2, x == x1), (4, y == y1), (6, x == x0)];
        for d in sides.iter().filter(|s| s.1).map(|s| s.0) {
            if let Some((class, name, sub)) = make((x, y), d) {
                out.push(piece(class, name, sub, *ids, ((x, y), d)));
                *ids += 1;
            }
        }
    }
    out
}

pub(super) const RAIL: (&str, &str, &str) = ("fences", "rail", "f");
pub(super) const GATE: (&str, &str, &str) = ("fences", "rail", "g");
pub(super) const ZRAIL: (&str, &str, &str) = ("fences", "zrail", "f");
const ZGATE: (&str, &str, &str) = ("fences", "zrail", "g");
pub(super) const YRAIL: (&str, &str, &str) = ("fences", "yrail", "f");
pub(super) const ZTANK: (&str, &str, &str) = ("tankwall", "ztank", "f");

/// The things of the zoo: the pens A and B side by side, separated by a fence of Zebras, B with a
/// gate of Zebras; C and D, separated by a fence of Zebras and closed by the game's own; the pen E
/// with one piece of Zebras and one of Yaks; the tank T of Zebras; a lion in A and one in C; a
/// keeper of Zebras. Nineteen pieces of Zebras and one of Yaks wait when the mods are off.
fn things() -> Vec<Thing> {
    things_with(false)
}

/// [`things`], with `split` the wall between C and D has its last piece from Yaks.
fn things_with(split: bool) -> Vec<Thing> {
    let mut id = 100;
    let mut all = Vec::new();
    // A (1..3, 1..3) and B (4..6, 1..3): the line between them is A's east side.
    all.extend(ring(&mut id, (1, 1, 3, 3), |t, d| match (t, d) {
        (_, 2) => Some(ZRAIL),
        ((2, 3), 4) => Some(GATE),
        _ => Some(RAIL),
    }));
    all.extend(ring(&mut id, (4, 1, 6, 3), |t, d| match (t, d) {
        (_, 6) => None,
        ((5, 3), 4) => Some(ZGATE),
        _ => Some(RAIL),
    }));
    // C (1..3, 5..7) and D (4..6, 5..7), closed by the game's fences all round.
    all.extend(ring(&mut id, (1, 5, 3, 7), |t, d| match (t, d) {
        ((3, 7), 2) if split => Some(YRAIL),
        (_, 2) => Some(ZRAIL),
        ((2, 7), 4) => Some(GATE),
        _ => Some(RAIL),
    }));
    all.extend(ring(&mut id, (4, 5, 6, 7), |t, d| match (t, d) {
        (_, 6) => None,
        ((5, 7), 4) => Some(GATE),
        _ => Some(RAIL),
    }));
    // E (8..10, 1..3).
    all.extend(ring(&mut id, (8, 1, 10, 3), |t, d| match (t, d) {
        ((9, 1), 0) => Some(ZRAIL),
        ((9, 3), 4) => Some(YRAIL),
        _ => Some(RAIL),
    }));
    // T (8..10, 5..7).
    all.extend(ring(&mut id, (8, 5, 10, 7), |_, _| Some(ZTANK)));
    for (id, tile) in [(300, (2, 2)), (301, (2, 6))] {
        let body = unit_at(format::unit(106, 387, id), tile);
        all.push(("animals", "lion", "m", body));
    }
    all.push((
        "keeper",
        "zkeeper",
        "m",
        unit_at(format::keeper_body(106), (12, 2)),
    ));
    all
}

/// The first tile of an exhibit, its gate tile and the side of the gate.
pub(super) type Place = ((i32, i32), ((i32, i32), i32));

/// The record of the exhibit `n`: the first tile, the gate and the name, with nine figures.
pub(super) fn record(
    n: u32,
    tile: (i32, i32),
    gate: ((i32, i32), i32),
    name: &str,
) -> (HabitatInfo, Place) {
    let words = |k: u32| (n * 10 + k) as f32;
    let mut stats = [0; 9];
    for (k, w) in stats.iter_mut().enumerate() {
        *w = if k < 6 {
            words(k as u32).to_bits()
        } else {
            n * 100 + k as u32
        };
    }
    let info = HabitatInfo {
        name: name.into(),
        stats,
        created: 130_000_000_000_000_000 + 1_000_000_000 * u64::from(n),
        viewing: 5 * u64::from(n),
        serviced: n,
    };
    (info, (tile, gate))
}

/// The file with the things and one record for each of the six exhibits.
pub(crate) fn bytes() -> Vec<u8> {
    bytes_of(&things())
}

/// [`bytes`] for these things.
pub(super) fn bytes_of(things: &[Thing]) -> Vec<u8> {
    let mut zoo = Zoo::parse(&format::file(106, 14, 12, &[], things)).unwrap();
    zoo.tiles.iter_mut().for_each(|t| {
        *t = Tile {
            elevation: 0,
            shape: 0,
            terrain: 0,
            edges: 0,
        }
    });
    zoo.entrance = (0, 0);
    // The keeper of Zebras is assigned to Gamma, by the tile inside its gate.
    for e in zoo.entities.iter_mut().filter(|e| e.class == "keeper") {
        e.common.as_mut().unwrap().staff.as_mut().unwrap().tiles = vec![[2, 7]];
    }
    let none = ((-1, -1), -1);
    let records = [
        record(1, (1, 1), ((2, 3), 4), "Alpha"),
        record(2, (4, 1), ((5, 3), 4), "Beta"),
        record(3, (1, 5), ((2, 7), 4), "Gamma"),
        record(4, (4, 5), ((5, 7), 4), "Delta"),
        record(5, (8, 1), none, "Epsilon"),
        record(6, (8, 5), none, "Reef"),
    ];
    for (info, (tile, gate)) in records {
        zoo.habitat_tiles.push(tile);
        zoo.habitat_gates.push(gate);
        zoo.habitat_info.push(info);
    }
    zoo.tanks.push(Tank {
        tile: (8, 5),
        gate: (-1, -1),
        height: 5,
        level: 4,
        salt: true,
        purity: 77,
        filled: true,
        target: true,
    });
    zoo.write(&Money::default()).unwrap()
}

/// The zoo of `bytes` with the types `cat`, and what missing mods left put back.
pub(super) fn open(bytes: &[u8], cat: &Catalogue) -> Zoo {
    let mut zoo = Zoo::parse_in(bytes, cat).unwrap();
    zoo.bring_back(cat, true);
    zoo
}

pub(super) fn world(zoo: Zoo, cat: &Catalogue) -> World {
    World::with_language(
        zoo,
        |e| crate::render::shape_of(cat, e),
        Language::shipped(),
    )
}

/// The file the world saves, as the Enhanced version writes it.
pub(super) fn save(world: &World, cat: &Catalogue) -> Vec<u8> {
    let mut zoo = world.saved(knows(cat));
    world.finish_save(&mut zoo, cat);
    let extra = Extra {
        keep: zoo.carried.keep.clone(),
        ..Extra::default()
    };
    zoo.save(&Money::default(), Profile::Enhanced, &extra)
        .unwrap()
}

/// What an exhibit holds of what the file stores: name, gate piece, statistics, tank values.
pub(super) type Shown = (String, Option<u32>, Vec<u32>, Option<(u32, u32, bool, u32)>);

pub(super) fn exhibits(world: &World) -> Vec<Shown> {
    let mut all: Vec<Shown> = (world.exhibits().list().iter())
        .map(|e| {
            let s = &e.stats;
            let stats = [s.donations, s.upkeep].into_iter().flatten();
            let figures = stats
                .map(f32::to_bits)
                .chain(s.count)
                .chain([s.created.map_or(0, |d| d.to_file_time()) as u32]);
            let tank = e.tank.map(|t| (t.height, t.level, t.salt, t.purity));
            (e.name.clone(), e.gate, figures.collect(), tank)
        })
        .collect();
    all.sort();
    all
}

/// The class, subtype, id and place of each entity of the list.
fn rows(zoo: &Zoo) -> Vec<(String, String, u32, i32, i32)> {
    let row = |e: &Entity| {
        let c = e.common.as_ref().unwrap();
        (e.class.clone(), e.subtype.clone(), c.id, c.x, c.y)
    };
    zoo.entities.iter().map(row).collect()
}

pub(super) fn name_of(world: &World, tile: (i32, i32)) -> Option<String> {
    let region = world.exhibits().region(world.tile_index(tile.0, tile.1)?)?;
    Some(world.exhibits().get(region)?.name.clone())
}

#[test]
fn the_exhibits_of_a_zoo_with_fences_of_a_missing_mod_come_back_as_they_were() {
    let (with, without) = (cat("ZY"), cat(""));
    let file = bytes();
    let original = open(&file, &with);
    let first = world(original.clone(), &with);
    let names: Vec<_> = exhibits(&first).iter().map(|e| e.0.clone()).collect();
    assert_eq!(
        names,
        ["Alpha", "Beta", "Delta", "Epsilon", "Gamma", "Reef"]
    );
    // Without the mods: 21 pieces and a keeper are kept and Gamma and Delta run together.
    let zoo = open(&file, &without);
    assert_eq!(zoo.carried.keep.records.len(), 22);
    assert_eq!(zoo.missing.lost(), 0);
    let mut live = world(zoo, &without);
    assert_eq!(live.exhibits().list().len(), 1, "Gamma and Delta in one");
    let kept = live.zoo.carried.keep.exhibits.len();
    assert_eq!(kept, 6, "each record has no exhibit or shares one");
    // Saved and read again several times: the same bytes are kept, the exhibit stays one.
    let mut bytes = save(&live, &without);
    let section = Zoo::addition(&bytes).unwrap().keep.unwrap().encode();
    for _ in 0..10 {
        live = world(open(&bytes, &without), &without);
        assert_eq!(live.zoo.carried.keep.exhibits.len(), kept);
        bytes = save(&live, &without);
        assert_eq!(
            Zoo::addition(&bytes).unwrap().keep.unwrap().encode(),
            section
        );
    }
    // With the mods back: the same exhibits, names, statistics, gates and tank as the file read
    // with them, the same list, and the lions where they stood.
    let zoo = open(&bytes, &with);
    assert_eq!(
        zoo.carried.back,
        Back {
            back: 22,
            no_room: 0
        }
    );
    assert_eq!(rows(&zoo), rows(&original));
    let back = world(zoo, &with);
    assert_eq!(exhibits(&back), exhibits(&first));
    assert_eq!(name_of(&back, (2, 2)).as_deref(), Some("Alpha"));
    assert_eq!(name_of(&back, (2, 6)).as_deref(), Some("Gamma"));
    assert!(back.zoo.carried.keep.is_empty() && back.zoo.carried.keep.exhibits.is_empty());
    // And that saved again keeps nothing.
    assert!(Zoo::addition(&save(&back, &with)).unwrap().keep.is_none());
}

#[test]
fn two_exhibits_that_ran_together_get_their_own_back_and_a_gate_piece_is_a_gate() {
    let (with, without) = (cat("ZY"), cat(""));
    let zoo = open(&bytes(), &without);
    let live = world(zoo, &without);
    let zoo = open(&save(&live, &without), &with);
    let back = world(zoo, &with);
    let by_name = |n: &str| exhibits(&back).into_iter().find(|e| e.0 == n).unwrap();
    // Gamma and Delta have their own figures again, and the gate of Beta is the piece of Zebras.
    let (gamma, delta) = (by_name("Gamma"), by_name("Delta"));
    assert_ne!(gamma.2, delta.2);
    assert_eq!(gamma.2[0], 31f32.to_bits());
    assert_eq!(delta.2[0], 41f32.to_bits());
    let gate = back
        .zoo
        .entities
        .iter()
        .find(|e| e.type_name == "zrail" && e.subtype == "g");
    assert_eq!(
        by_name("Beta").1,
        gate.map(|g| g.common.as_ref().unwrap().id)
    );
}

#[test]
fn a_tank_closes_again_with_its_water_and_a_new_schedule() {
    let (with, without) = (cat("ZY"), cat(""));
    let file = bytes();
    let live = world(open(&file, &without), &without);
    assert!(live.exhibits().list().iter().all(|e| e.tank.is_none()));
    let back = world(open(&save(&live, &without), &with), &with);
    let reef = (back.exhibits().list().iter())
        .find(|e| e.name == "Reef")
        .unwrap();
    let tank = reef.tank.unwrap();
    assert_eq!(
        (tank.height, tank.level, tank.salt, tank.purity),
        (5, 4, true, 77)
    );
    assert!(tank.show);
    let infos: Vec<_> = back.zoo.shows.infos.iter().flatten().collect();
    assert!(infos.len() == 1 && infos[0].schedule.is_empty());
    // The record that was kept holds no show.
    let kept = &live.zoo.carried.keep.exhibits;
    let shows: Vec<_> = kept
        .iter()
        .filter_map(|e| exhibit::read(e))
        .map(|r| r.0.4.is_some())
        .collect();
    assert!(shows.len() == 6 && shows.iter().all(|s| !s));
}

#[test]
fn a_mod_back_in_part_gives_back_what_it_closes_and_keeps_the_rest() {
    let (with, without, part) = (cat("ZY"), cat(""), cat("Z"));
    let live = world(open(&bytes(), &without), &without);
    let saved = save(&live, &without);
    let zoo = open(&saved, &part);
    // Zebras has 20 pieces and the keeper; the fence of Yaks still waits, with the record of its pen.
    assert_eq!(
        zoo.carried.back,
        Back {
            back: 21,
            no_room: 0
        }
    );
    let back = world(zoo, &part);
    let names: Vec<_> = exhibits(&back).iter().map(|e| e.0.clone()).collect();
    assert_eq!(names, ["Alpha", "Beta", "Delta", "Gamma", "Reef"]);
    assert_eq!(back.zoo.carried.keep.records.len(), 1);
    assert_eq!(back.zoo.carried.keep.exhibits.len(), 1);
    // Saved with the rest of the mods back in turn, the pen is closed with its own record.
    let again = save(&back, &part);
    let last = world(open(&again, &with), &with);
    assert_eq!(
        exhibits(&last),
        exhibits(&world(open(&bytes(), &with), &with))
    );
    assert!(last.zoo.carried.keep.exhibits.is_empty());
}

#[test]
fn a_fence_built_on_the_slot_since_wins_and_the_piece_is_lost() {
    let (with, without) = (cat("ZY"), cat(""));
    let mut zoo = open(&bytes(), &without);
    // The first piece between Alpha and Beta, at the tile (3, 1) on its east side.
    let (x, y) = side((3, 1), 2);
    let mut live = crate::unit::testing::entity("fences", "rail", 9000, (x, y), 2);
    live.subtype = "f".into();
    zoo.entities.push(live);
    let saved = save(&world(zoo, &without), &without);
    let zoo = open(&saved, &with);
    assert_eq!(
        zoo.carried.back,
        Back {
            back: 21,
            no_room: 1
        }
    );
    let back = world(zoo, &with);
    assert_eq!(
        back.zoo
            .entities
            .iter()
            .filter(|e| e.type_name == "zrail")
            .count(),
        7
    );
    let names: Vec<_> = exhibits(&back).iter().map(|e| e.0.clone()).collect();
    assert!(names.contains(&"Alpha".to_string()) && names.contains(&"Beta".to_string()));
}

#[test]
fn a_record_that_no_returned_piece_bounds_stays_kept() {
    // Opened with the mods, the pieces of the file are the file's own: nothing is kept or given.
    let with = cat("ZY");
    let back = world(open(&bytes(), &with), &with);
    assert!(back.zoo.carried.keep.is_empty() && back.zoo.carried.keep.exhibits.is_empty());
    // A record kept for a pen that no piece of a returned mod closes stays where it is.
    let without = cat("");
    let mut live = world(open(&bytes(), &without), &without);
    let stray = exhibit::make(
        ((1, 5), ((2, 7), 4)),
        &record(9, (1, 5), ((2, 7), 4), "Stray").0,
        None,
        1033,
    );
    let mut keep = std::mem::take(&mut live.zoo.carried.keep);
    keep.push_exhibit(&stray.unwrap());
    live.zoo.carried.keep = keep;
    let again = save(&live, &without);
    // No piece came back: the record of Gamma's pen waits with the others, one more than before.
    let other = world(open(&again, &without), &without);
    assert_eq!(other.zoo.carried.keep.exhibits.len(), 7);
}

/// The size of the file without its addition.
pub(super) fn plain_len(world: &World, cat: &Catalogue) -> usize {
    let mut zoo = world.saved(knows(cat));
    world.finish_save(&mut zoo, cat);
    zoo.write(&Money::default()).unwrap().len()
}

/// The addition of a save that keeps the fences, cut at every offset and with each byte changed:
/// it loads the same zoo, the whole of what was kept or nothing of it, and never panics.
#[test]
fn a_cut_or_changed_section_with_exhibit_records_costs_nothing_and_never_panics() {
    let (with, without) = (cat("ZY"), cat(""));
    let live = world(open(&bytes(), &without), &without);
    let saved = save(&live, &without);
    let start = plain_len(&live, &without);
    let full = rows(&open(&saved, &without));
    let check = |bytes: &[u8], make_world: bool| {
        let zoo = open(bytes, &without);
        assert_eq!(rows(&zoo), full);
        let n = zoo.carried.keep.records.len();
        assert!(n == 0 || n == 22, "{n} records");
        let back = open(bytes, &with);
        assert!(back.entities.len() == full.len() || back.entities.len() == full.len() + 22);
        // A world is made of what is left, with its exhibits.
        if make_world {
            let _ = world(zoo, &without);
        }
    };
    for cut in start..saved.len() {
        check(&saved[..cut], cut % 97 == 0);
    }
    for at in start..saved.len() {
        let mut changed = saved.clone();
        changed[at] ^= 0x5a;
        check(&changed, at % 97 == 0);
    }
    // The content itself, with no check to hide it: cut at every offset and changed in every byte.
    let content = live.zoo.carried.keep.encode();
    for cut in 0..content.len() {
        let read = Keep::decode(&content[..cut]);
        assert!(read.is_none_or(|(k, _)| k.records.len() <= 22), "cut {cut}");
    }
    for at in 0..content.len() {
        let mut changed = content.clone();
        changed[at] ^= 0xa5;
        // The locale of a record is changed in the flips too; whatever is read stays bounded.
        let read = Keep::decode(&changed);
        assert!(read.is_none_or(|(k, _)| k.exhibits.len() <= 6), "flip {at}");
    }
}

#[test]
fn a_section_with_no_exhibit_record_ends_with_the_records() {
    let without = cat("");
    let live = world(open(&bytes(), &without), &without);
    let mut old = live.zoo.carried.keep.clone();
    old.exhibits.clear();
    let content = old.encode();
    let (keep, out) = Keep::decode(&content).unwrap();
    assert_eq!((keep.records.len(), keep.exhibits.len(), out), (22, 0, 0));
    assert_eq!(Keep::default().encode(), 0u32.to_le_bytes());
    assert_eq!(keep.encode(), content);
    let counted = [&content[..], &[0; 12]].concat();
    assert_eq!(Keep::decode(&counted).unwrap().0.records, keep.records);
    // And such a section is kept as it is until something comes back: the zoo has its records.
    assert_eq!(
        Keep::decode(&live.zoo.carried.keep.encode())
            .unwrap()
            .0
            .exhibits
            .len(),
        6
    );
}

#[test]
fn hostile_counts_and_records_of_exhibits_cost_nothing() {
    let without = cat("");
    let live = world(open(&bytes(), &without), &without);
    let keep = &live.zoo.carried.keep;
    let records = Keep {
        records: keep.records.clone(),
        ..Keep::default()
    }
    .encode();
    // Four billion records of no bytes, and a record with a show, which is not ours.
    let mut hostile = records.clone();
    hostile.extend(u32::MAX.to_le_bytes());
    assert!(Keep::decode(&hostile).is_none());
    let info = record(9, (1, 5), ((2, 7), 4), "Stray").0;
    let mut one = exhibit::make(((1, 5), ((2, 7), 4)), &info, None, 1033).unwrap();
    let mut shown = records.clone();
    shown.extend(1u32.to_le_bytes());
    *one.last_mut().unwrap() = 1;
    shown.extend(&one);
    assert!(Keep::decode(&shown).is_none());
    // A record of a name past 4096 bytes, and a count the bytes do not back.
    let mut long = records.clone();
    long.extend(1u32.to_le_bytes());
    long.extend([0; 12]);
    long.extend(5000u32.to_le_bytes());
    assert!(Keep::decode(&long).is_none());
    // Records without a piece that waits for them are dropped.
    let bare = Keep {
        exhibits: keep.exhibits.clone(),
        ..Keep::default()
    };
    assert!(Keep::decode(&bare.encode()).unwrap().0.exhibits.is_empty());
}

#[test]
fn a_keeper_of_the_mod_is_assigned_again_by_the_gate_tile() {
    let (with, without) = (cat("ZY"), cat(""));
    let live = world(open(&bytes(), &without), &without);
    let mut back = world(open(&save(&live, &without), &with), &with);
    let mut sim = Sim::new(b"");
    sim.set_seed(1);
    sim.start_game(back.zoo.tiles.len(), Clocks::default());
    sim.load(&mut back, &with);
    let keeper = (back.zoo.entities.iter())
        .find(|e| e.class == "keeper")
        .unwrap();
    let id = keeper.common.as_ref().unwrap().id;
    let Part::Staff(staff) = &back.units.get(id).unwrap().part else {
        panic!("not staff");
    };
    let named: Vec<_> = (staff.assigned.iter())
        .filter_map(|&x| back.exhibits().get(x))
        .map(|e| e.name.clone())
        .collect();
    assert_eq!(named, ["Gamma"]);
}

#[test]
fn a_wall_of_two_mods_keeps_both_records_while_a_piece_waits() {
    let (with, without, part) = (cat("ZY"), cat(""), cat("Z"));
    let file = bytes_of(&things_with(true));
    let full = exhibits(&world(open(&file, &with), &with));
    let live = world(open(&file, &without), &without);
    // Gamma and Delta run together; with only Zebras back the last piece of their wall waits, they
    // still do, and the two records stay kept.
    let middle = world(open(&save(&live, &without), &part), &part);
    assert_eq!(name_of(&middle, (2, 6)), name_of(&middle, (5, 6)));
    // Gamma, Delta and Epsilon (the fence of Yaks) are kept, the others are given.
    assert_eq!(middle.zoo.carried.keep.exhibits.len(), 3);
    let last = world(open(&save(&middle, &part), &with), &with);
    assert_eq!(exhibits(&last), full);
    assert!(last.zoo.carried.keep.exhibits.is_empty());
}

/// The kept exhibit records of `live`, written again in the code page of `locale` with this name.
fn rewritten(live: &mut World, locale: u32, name: &str) {
    let mut keep = std::mem::take(&mut live.zoo.carried.keep);
    for e in keep.take_exhibits() {
        let ((tile, place, tank, mut info, _), _, _) = exhibit::read(&e).unwrap();
        info.name = name.into();
        let record = exhibit::make((tile, place), &info, tank.as_ref(), locale).unwrap();
        assert!(keep.push_exhibit(&record));
    }
    live.zoo.carried.keep = keep;
}

#[test]
fn an_exhibit_record_has_the_locale_of_its_file() {
    let info = record(9, (1, 5), ((2, 7), 4), "ライオン").0;
    let one = exhibit::make(((1, 5), ((2, 7), 4)), &info, None, 1041).unwrap();
    assert_eq!(one[..4], 1041u32.to_le_bytes());
    let (read, locale, len) = exhibit::read(&one).unwrap();
    assert_eq!(
        (read.3.name.as_str(), locale, len),
        ("ライオン", 1041, one.len())
    );
    // Read in another code page the name would not be the same.
    let mut other = one.clone();
    other[..4].copy_from_slice(&1033u32.to_le_bytes());
    assert_ne!(exhibit::read(&other).unwrap().0.3.name, "ライオン");
    assert!(exhibit::read(&one[..3]).is_none());
    // The locale is part of the record, so of the bytes the section holds, with the room of an open
    // area.
    let mut keep = Keep::default();
    assert!(keep.push_exhibit(&one) && keep.bytes == one.len() + 12);
}

#[test]
fn a_record_of_another_language_gives_the_default_name_and_one_of_this_language_its_own() {
    let (with, without) = (cat("ZY"), cat(""));
    let mut live = world(open(&bytes(), &without), &without);
    rewritten(&mut live, 1041, "ライオン");
    let saved = save(&live, &without);
    let kept = Zoo::addition(&saved).unwrap().keep.unwrap();
    assert_eq!(kept.exhibits.len(), 6);
    assert!(
        kept.exhibits
            .iter()
            .all(|e| e[..4] == 1041u32.to_le_bytes())
    );
    // The file is in the running language and its records are not: the exhibits are named as for
    // a file of another language, and no name is garbled.
    let back = world(open(&saved, &with), &with);
    let names: Vec<_> = exhibits(&back).iter().map(|e| e.0.clone()).collect();
    assert_eq!(names.len(), 6);
    assert!(names.iter().all(|n| n.is_ascii()), "{names:?}");
    assert!(names.iter().all(|n| !["Alpha", "Reef"].contains(&&n[..])));
    assert!(
        names.iter().any(|n| n.starts_with("Show Tank")),
        "{names:?}"
    );
    // A record of the running language keeps its name, though the file is in another one.
    let mut live = world(open(&bytes(), &without), &without);
    rewritten(&mut live, 1033, "Lion");
    let mut zoo = open(&save(&live, &without), &with);
    zoo.locale = 1041;
    let back = world(zoo, &with);
    assert!(exhibits(&back).iter().all(|e| e.0 == "Lion"));
}
