//! What the game itself put down on the place of a missing mod's thing (litter, dung, food) gives way
//! when the mod is back; what the player built, rubble and waiting crates do not.

use super::fence_tests::{kind, open, world};
use super::tests::{list, saved};
use super::*;
use crate::entity::EntityType;
use crate::zoo::{AnimalRecord, UnitBlock, fresh};

type Names = (&'static str, &'static str, &'static str);

const LITTER: Names = ("objects", "other", "trash");
const DUNG: Names = ("objects", "other", "poo");
const BIG_DUNG: Names = ("objects", "other", "dinopoo");
const FOOD: Names = ("food", "meat", "");
const BENCH: Names = ("objects", "other", "bench");
/// Of the mod Z: a building of 2 by 2 half tiles, a path, a fence and a food.
const HUT: Names = ("building", "building", "hut");
const TRAIL: Names = ("paths", "paths", "trail");
const RAIL: Names = ("fences", "zrail", "f");
const LEAVES: Names = ("food", "leaves", "");

/// The types of the game, and those of the mod with `on`.
fn types(on: bool) -> Catalogue {
    let mut cat = Catalogue::default();
    let mut add = |(class, name, sub): Names, fp: i32| {
        cat.push(EntityType {
            footprint: [fp, fp, 1],
            ..kind(class, name, sub, "")
        });
    };
    for names in [LITTER, DUNG, BIG_DUNG, FOOD, BENCH] {
        add(names, 1);
    }
    add(("rubble", "rubble", "heap"), 1);
    add(("paths", "paths", "walk"), 1);
    add(("animals", "lion", "m"), 1);
    add(("keeper", "hand", "m"), 1);
    add(("guests", "man", "m"), 1);
    if on {
        add(HUT, 2);
        add(TRAIL, 1);
        add(RAIL, 1);
        add(LEAVES, 1);
    }
    cat
}

/// A thing at a point of the map, in units of 64 a tile.
fn thing((class, name, sub): Names, id: u32, (x, y): (i32, i32)) -> Entity {
    let unit = matches!(class, "animals" | "guests" | "keeper");
    Entity {
        class: class.into(),
        type_name: name.into(),
        subtype: sub.into(),
        body_size: None,
        common: Some(Common {
            x,
            y,
            id,
            unit: unit.then(|| Box::new(fresh::unit_new(None))),
            animal: (class == "animals").then(Default::default),
            guest: (class == "guests").then(|| Box::new(fresh::guest_new(50, 0))),
            staff: (class == "keeper").then(Default::default),
            fence: (class == "fences").then(Default::default),
            building: (class == "building").then(|| fresh::building_new(1.0, 0)),
            rubble: (class == "rubble").then(Default::default),
            ..Common::default()
        }),
    }
}

/// The quarters of the tile (3, 3), which the hut covers.
const QUARTERS: [(i32, i32); 4] = [(208, 208), (240, 208), (208, 240), (240, 240)];

/// The middle of a tile.
fn centre((x, y): (i32, i32)) -> (i32, i32) {
    (64 * x + 32, 64 * y + 32)
}

/// The file with the hut (11), the trail (12), the fence (13) on the north side of its tile and the
/// leaves (14) of the mod, saved without it after `since` was put down.
fn without(since: &[Entity]) -> Vec<u8> {
    let mut zoo = Zoo::parse(&crate::zoo::tests::file(106, 14, 12, &[], &[])).unwrap();
    let hut = thing(HUT, 11, centre((3, 3)));
    let fence = thing(RAIL, 13, (64 * 7 + 32, 64 * 5));
    zoo.entities = vec![
        thing(("paths", "paths", "walk"), 10, centre((8, 8))),
        hut,
        thing(TRAIL, 12, centre((5, 5))),
        fence,
        thing(LEAVES, 14, centre((9, 2))),
    ];
    let mut zoo = open(&saved(&zoo), &types(false));
    assert_eq!(zoo.carried.keep.records.len(), 4);
    zoo.entities.extend_from_slice(since);
    saved(&zoo)
}

/// The zoo with the mod back.
fn back(since: &[Entity]) -> Zoo {
    open(&without(since), &types(true))
}

fn ids(zoo: &Zoo) -> Vec<u32> {
    let mut ids: Vec<u32> = list(zoo).iter().map(|row| row.2).collect();
    ids.sort_unstable();
    ids
}

/// The records put back, the ones without room and the piles that gave way.
fn counts(zoo: &Zoo) -> (u32, u32, u32) {
    let c = &zoo.carried;
    (c.back.back, c.back.no_room, c.gave_way)
}

/// Litter, dung and food on three quarters of the hut's place.
fn piles() -> Vec<Entity> {
    let kinds = [LITTER, DUNG, FOOD].into_iter().zip(QUARTERS).zip(9000..);
    kinds
        .map(|((names, at), id)| thing(names, id, at))
        .collect()
}

#[test]
fn litter_dung_and_food_on_the_place_of_a_building_go_when_it_comes_back() {
    let zoo = back(&piles());
    assert_eq!(ids(&zoo), [10, 11, 12, 13, 14]);
    assert_eq!(counts(&zoo), (4, 0, 3));
    let said = {
        let mut lost = crate::zoo::Missing::default();
        lost.carry(&zoo);
        lost.keep_line("z").unwrap()
    };
    assert_eq!(
        said,
        "rustyzoo: z: missing mods left: back 4, piles gave way 3"
    );
    // The big dung goes too; a pile beside the hut stays.
    let dung = thing(BIG_DUNG, 9000, QUARTERS[3]);
    let zoo = back(&[dung, thing(LITTER, 9001, (272, 208))]);
    assert_eq!(ids(&zoo), [10, 11, 12, 13, 14, 9001]);
    assert_eq!(counts(&zoo), (4, 0, 1));
    // The hut stands in the world too.
    let live = world(back(&piles()), &types(true));
    let at = live.zoo.entities.iter().position(|e| e.subtype == "hut");
    assert_eq!(live.quadrant(live.tile_index(3, 3).unwrap(), 0), at);
}

#[test]
fn a_bench_of_the_player_on_another_quarter_keeps_the_place_and_the_piles_stay() {
    let mut since = piles();
    since.push(thing(BENCH, 9003, QUARTERS[3]));
    let zoo = back(&since);
    assert_eq!(ids(&zoo), [10, 12, 13, 14, 9000, 9001, 9002, 9003]);
    assert_eq!(counts(&zoo), (3, 1, 0));
}

/// A lion that waits in its crate, which holds 2 by 2 quadrants.
fn crate_at(id: u32, at: (i32, i32)) -> Entity {
    let mut lion = thing(("animals", "lion", "m"), id, at);
    let c = lion.common.as_mut().unwrap();
    c.animal = Some(Box::new(AnimalRecord {
        crated: true,
        ..Default::default()
    }));
    c.unit = Some(Box::new(UnitBlock {
        b11: 1,
        ..fresh::unit_new(None)
    }));
    lion
}

#[test]
fn rubble_keeps_the_place_and_a_waiting_crate_does_not() {
    let rubble = ("rubble", "rubble", "heap");
    let litter = thing(LITTER, 9000, QUARTERS[0]);
    let zoo = back(&[thing(rubble, 9003, QUARTERS[3]), litter.clone()]);
    assert_eq!(ids(&zoo), [10, 12, 13, 14, 9000, 9003]);
    assert_eq!(counts(&zoo), (3, 1, 0));
    // A crate on the hut's place and one on the trail's.
    let crates = [(9003, (3, 3)), (9004, (5, 5))].map(|(id, t)| crate_at(id, centre(t)));
    let zoo = back(&[&crates[..], &[litter]].concat());
    assert_eq!(ids(&zoo), [10, 11, 12, 13, 14, 9003, 9004]);
    assert_eq!(counts(&zoo), (4, 0, 1));
}

#[test]
fn a_crate_of_the_mod_has_no_room_where_the_player_built() {
    let (mut on, off) = (types(true), types(false));
    let lion = ("animals", "white", "m");
    on.push(kind(lion.0, lion.1, lion.2, ""));
    let mut zoo = Zoo::parse(&crate::zoo::tests::file(106, 14, 12, &[], &[])).unwrap();
    let mut mine = crate_at(11, centre((3, 3)));
    mine.type_name = lion.1.into();
    zoo.entities = vec![mine];
    let kept = saved(&open(&saved(&zoo), &off));
    let with = |since: Option<Entity>| {
        let mut zoo = open(&kept, &off);
        zoo.entities.extend(since);
        let zoo = open(&saved(&zoo), &on);
        (ids(&zoo), counts(&zoo))
    };
    assert_eq!(with(None), (vec![11], (1, 0, 0)));
    let bench = thing(BENCH, 9000, QUARTERS[1]);
    assert_eq!(with(Some(bench)), (vec![9000], (0, 1, 0)));
}

#[test]
fn a_path_comes_back_under_the_piles_and_a_fence_beside_them() {
    let since = [
        thing(LITTER, 9000, centre((5, 5))),
        thing(DUNG, 9001, (64 * 5 + 16, 64 * 5 + 16)),
        thing(LITTER, 9002, (64 * 7 + 32, 64 * 5 + 16)),
        thing(DUNG, 9003, (64 * 7 + 32, 64 * 4 + 48)),
    ];
    let zoo = back(&since);
    assert_eq!(ids(&zoo), [10, 11, 12, 13, 14, 9000, 9001, 9002, 9003]);
    assert_eq!(counts(&zoo), (4, 0, 0));
}

#[test]
fn people_and_animals_on_the_place_stay() {
    let mut since = piles();
    for (n, names) in [
        ("guests", "man", "m"),
        ("keeper", "hand", "m"),
        ("animals", "lion", "m"),
    ]
    .into_iter()
    .enumerate()
    {
        since.push(thing(names, 9010 + n as u32, centre((3, 3))));
    }
    let zoo = back(&since);
    assert_eq!(ids(&zoo), [10, 11, 12, 13, 14, 9010, 9011, 9012]);
    assert_eq!(counts(&zoo), (4, 0, 3));
}

#[test]
fn a_kept_pile_takes_the_place_of_a_pile_and_gives_way_to_a_later_record() {
    // The leaves of the mod come back on the litter of today.
    let zoo = back(&[thing(LITTER, 9000, centre((9, 2)))]);
    assert_eq!(ids(&zoo), [10, 11, 12, 13, 14]);
    assert_eq!(counts(&zoo), (4, 0, 1));
    // The same record twice, then the hut on them: only the last to come stands.
    let mut zoo = Zoo::parse_in(&without(&[]), &types(true)).unwrap();
    let mut records = std::mem::take(&mut zoo.carried.keep.records);
    let mut leaves = records.pop().unwrap();
    leaves.body[4..8].copy_from_slice(&208i32.to_le_bytes());
    leaves.body[8..12].copy_from_slice(&208i32.to_le_bytes());
    let hut = records.swap_remove(0);
    zoo.carried.keep.records = vec![leaves.clone(), leaves.clone(), hut.clone()];
    let mut other = zoo.clone();
    zoo.bring_back(&types(true), true);
    assert_eq!((ids(&zoo), counts(&zoo)), (vec![10, 11], (1, 0, 2)));
    // After the hut there is no room for them.
    other.carried.keep.records = vec![hut, leaves];
    other.bring_back(&types(true), true);
    assert_eq!((ids(&other), counts(&other)), (vec![10, 11], (1, 1, 0)));
}

#[test]
fn piles_stay_in_the_original_and_in_a_zoo_with_nothing_missing() {
    let bytes = without(&piles());
    let mut zoo = Zoo::parse_in(&bytes, &types(true)).unwrap();
    zoo.bring_back(&types(true), false);
    assert_eq!(ids(&zoo), [10, 9000, 9001, 9002]);
    // Two piles on one quarter, which no zoo has, are not touched with nothing to bring back.
    let since = [piles(), piles()].concat();
    let mut zoo = open(&without(&[]), &types(true));
    zoo.entities.extend(since);
    let bytes = saved(&zoo);
    let again = open(&bytes, &types(true));
    assert_eq!((list(&again), counts(&again)), (list(&zoo), (0, 0, 0)));
}

#[test]
fn many_piles_and_many_records_on_one_place_cost_little() {
    let mut zoo = Zoo::parse_in(&without(&[]), &types(true)).unwrap();
    let records = std::mem::take(&mut zoo.carried.keep.records);
    let (hut, leaves) = (&records[0], &records[3]);
    let kept = std::iter::repeat_n(leaves.clone(), 10_000);
    zoo.carried.keep.records = kept
        .chain(std::iter::repeat_n(hut.clone(), 5_000))
        .collect();
    zoo.entities = std::iter::repeat_n(piles(), 10_000).flatten().collect();
    let start = std::time::Instant::now();
    zoo.bring_back_say(&types(true), true, &mut |_| ());
    // The last leaves, the first hut, and none of the piles under it.
    assert_eq!(counts(&zoo), (2, 4_999, 9_999 + 30_000));
    assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
}
