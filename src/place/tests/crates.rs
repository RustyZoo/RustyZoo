//! A waiting crate holds its quadrants (unit placing 9.2.1): what building, shaping and the
//! bulldozer see of it.

use super::*;
use crate::terrain::{Habit, Type};
use crate::unit::Part;

const BENCH: usize = 1;
const PATH: usize = 2;
const IRON: usize = 11;
const BOUNCY: usize = 16;
const WIDTH: i32 = 24;

/// The catalogue of these tests with a zebra and a swimming otter.
fn cat() -> Catalogue {
    let mut cat = catalogue();
    for name in ["zebra", "trex", "otter", "ox", "hare"] {
        cat.push(ty("animals", name, "", [1, 1, 1]));
    }
    cat
}

fn crate_shape(e: &Entity) -> Option<Shape> {
    let base = shape(e)?;
    let own = |footprint, forms| Shape {
        footprint,
        forms: Some(forms),
        ..base
    };
    Some(match e.type_name.as_str() {
        "zebra" | "otter" => own((1, 2), [(2, 2), (2, 2)]),
        "trex" => own((1, 1), [(2, 2), (4, 4)]),
        "ox" => own((1, 4), [(2, 2), (2, 2)]),
        // A species whose type says `walkable`: others walk through it, until it is crated.
        "hare" => Shape {
            walkable: (true, true),
            ..own((1, 1), [(2, 2), (2, 2)])
        },
        _ => base,
    })
}

fn animal(name: &str, id: u32, x: i32, y: i32) -> Entity {
    let mut e = entity("animals", name, x, y, 4);
    e.common.as_mut().unwrap().id = id;
    e
}

/// A flat 24 by 24 map; the tiles `wet` are water.
fn field(entities: Vec<Entity>, wet: &[(i32, i32)]) -> World {
    let flat = Tile {
        elevation: 0,
        shape: 0,
        terrain: 0,
        edges: 0,
    };
    let mut tiles = vec![flat; (WIDTH * WIDTH) as usize];
    for &(x, y) in wet {
        tiles[(y * WIDTH + x) as usize].terrain = 1;
    }
    let zoo = Zoo {
        width: WIDTH as u32,
        height: WIDTH as u32,
        id_counter: 1000,
        tiles,
        entities,
        ..Default::default()
    };
    let mut w = World::new(zoo, crate_shape);
    w.set_water(vec![false, true]);
    w
}

/// The animal `id` is crated where it stands (a swimmer when it is an otter).
fn crate_up(w: &mut World, id: u32) -> usize {
    let at = w.find(id).unwrap();
    let unit = w.units.get_mut(id).unwrap();
    unit.mover.swims = w.zoo.entities[at].type_name == "otter";
    if let Part::Animal(a) = &mut unit.part {
        a.crated = true;
    }
    at
}

/// The crate `id` is crated, holds the flag and takes its quadrants where it fits, as a drop does.
fn hold(w: &mut World, id: u32) -> usize {
    let at = crate_up(w, id);
    w.set_crate_flag(at, true);
    crate::animal::boxed::retake(w, id);
    at
}

fn tile(x: i32, y: i32) -> usize {
    (y * WIDTH + x) as usize
}

/// The pending object of the type for a point of tile (`x`, `y`).
fn on(w: &World, ty: usize, (x, y): (i32, i32)) -> Pending {
    at(
        w,
        &cat(),
        ty,
        0,
        i64::from(x * 64 + 20),
        i64::from(y * 64 + 10),
    )
    .unwrap()
}

#[test]
fn a_held_crate_refuses_objects_over_its_quadrants_but_not_paths() {
    // Worked case 1: a zebra crate at (672, 1312) holds the four quadrants of tile (10, 20).
    let mut w = field(vec![animal("zebra", 1, 672, 1312)], &[]);
    let free = on(&w, BOUNCY, (10, 20));
    assert_eq!(
        free.verdict,
        Verdict::Valid,
        "a walkable object stands over a unit"
    );
    let at = hold(&mut w, 1);
    assert!(w.holds(at) && (0..4).all(|q| w.quadrant(tile(10, 20), q) == Some(at)));
    for ty in [BOUNCY, BENCH] {
        let p = on(&w, ty, (10, 20));
        assert_eq!(
            (p.verdict, p.message),
            (Verdict::Invalid, Some(IN_THE_WAY)),
            "{ty}"
        );
        assert_eq!(p.blocking, [at], "the crate is tinted: {ty}");
    }
    assert_eq!(on(&w, PATH, (10, 20)).verdict, Verdict::Valid);
    assert_eq!(on(&w, BOUNCY, (11, 20)).verdict, Verdict::Valid);
}

#[test]
fn a_held_big_crate_refuses_fences_across_it_and_its_tiles_move_as_one() {
    // Worked case 2: a 4 x 4 crate at the corner (640, 1344) holds the tiles (9..10, 20..21).
    let mut w = field(vec![animal("trex", 2, 640, 1344)], &[]);
    let line = |w: &World, tx| fence_at(w, &cat(), false, IRON, tx, 20, 2).verdict;
    assert_eq!(
        line(&w, 9),
        Verdict::Valid,
        "a unit lets the fence be placed"
    );
    let at = hold(&mut w, 2);
    assert_eq!(w.held(at), 16);
    assert_eq!(
        line(&w, 9),
        Verdict::Invalid,
        "the line between the two tiles"
    );
    assert_eq!(line(&w, 8), Verdict::Valid, "a line beside the crate");
    let tiles = [tile(9, 20), tile(10, 20), tile(9, 21), tile(10, 21)];
    assert!(tiles.iter().all(|&t| w.sized(t) && w.big(t)));
    assert_eq!(w.carried(tiles[0]), tiles, "they carry the ground along");
    w.free_crate(at);
    assert!(tiles.iter().all(|&t| !w.sized(t) && !w.big(t)));
    assert_eq!(w.carried(tiles[0]), Vec::<usize>::new());
}

#[test]
fn land_into_water_is_refused_under_a_held_crate_unless_its_species_swims() {
    let types = [
        Type {
            kind: 0,
            cost: 0.0,
            water: false,
            icon: String::new(),
            help: 0,
            listed: true,
            file: String::new(),
        },
        Type {
            kind: 1,
            cost: 0.0,
            water: true,
            icon: String::new(),
            help: 0,
            listed: true,
            file: String::new(),
        },
    ];
    // The otter lives in water alone, the zebra on land.
    let habits = |e: &Entity| Habit {
        swims: e.type_name == "otter",
        only_swims: e.type_name == "otter",
    };
    let accepts = |w: &World, t, kind| crate::terrain::accepts(w, &habits, &types, t, kind);
    let mut w = field(
        vec![
            animal("zebra", 1, 672, 1312),
            animal("otter", 2, 15 * 64 + 32, 1312),
            animal("otter", 3, 17 * 64 + 32, 1312),
        ],
        &[(17, 20)],
    );
    let (zebra, land, wet) = (tile(10, 20), tile(15, 20), tile(17, 20));
    // A unit on the tile is in the way of both changes.
    assert!(!accepts(&w, zebra, 1) && !accepts(&w, land, 1) && !accepts(&w, wet, 0));
    for id in [1, 2, 3] {
        let at = hold(&mut w, id);
        assert!(w.holds(at), "{id}");
    }
    assert!(!accepts(&w, zebra, 1), "a zebra's crate cannot swim");
    assert!(accepts(&w, land, 1), "an otter's crate can");
    assert!(accepts(&w, wet, 0), "no crate lives in water alone");
}

#[test]
fn the_bulldozer_ignores_a_held_crate() {
    let mut w = field(
        vec![
            animal("zebra", 1, 672, 1312),
            entity("objects", "tree", 16, 16, 0),
        ],
        &[],
    );
    hold(&mut w, 1);
    let rows = crate::place::bulldozer::area(&w, (9, 19), (11, 21), |_| false);
    assert!(rows.is_empty(), "{rows:?}");
}

#[test]
fn a_loaded_crate_takes_its_quadrants_by_the_slot_test_alone() {
    let loaded = |flag: Option<u8>, crated: bool, blocker: bool| {
        let mut e = animal("zebra", 1, 672, 1312);
        let c = e.common.as_mut().unwrap();
        c.animal = Some(Box::new(crate::zoo::AnimalRecord {
            crated,
            ..Default::default()
        }));
        c.unit = flag.map(|b11| {
            Box::new(crate::zoo::UnitBlock {
                b11,
                ..Default::default()
            })
        });
        let mut entities = vec![e];
        if blocker {
            entities.push(entity("objects", "tree", 672 - 16, 1312 - 16, 0));
        }
        let w = field(entities, &[]);
        let at = w.find(1).unwrap();
        (w.holds(at), w.crate_flag(at))
    };
    // Missing, 0, 1, 2 and the largest byte: any value but 0 is the flag.
    let held = [None, Some(0), Some(1), Some(2), Some(u8::MAX)].map(|f| loaded(f, true, false).0);
    assert_eq!(held, [false, false, true, true, true]);
    // The flag of an animal that is not crated is not read.
    assert_eq!(loaded(Some(1), false, false), (false, true));
    // A quadrant held already keeps it a unit, and the flag is lowered.
    assert_eq!(loaded(Some(1), true, true), (false, false));
}

#[test]
fn the_tiles_of_a_held_crate_count_as_occupied_in_the_zoo_status() {
    let mut cat = cat();
    cat.push(ty(
        "objects",
        "gem",
        "[EstheticBonus]\nv=9503\nv=8\n",
        [1, 1, 1],
    ));
    let mut w = field(
        vec![
            entity("objects", "gem", 16, 16, 0),
            animal("zebra", 1, 672, 1312),
            animal("trex", 2, 960, 1344),
        ],
        &[],
    );
    let esthetics = |w: &World| crate::status::zoo::Sums::of(w, &cat, 0.0, 0).esthetics;
    assert_eq!(esthetics(&w), 8.0, "one tile holds the gem");
    hold(&mut w, 1);
    assert_eq!(
        esthetics(&w),
        4.0,
        "a 2 x 2 crate at a tile centre adds 1 tile"
    );
    hold(&mut w, 2);
    assert_eq!(esthetics(&w), 8.0 / 6.0, "a 4 x 4 crate at a corner adds 4");
}

#[test]
fn the_smart_fence_rule_reads_the_plain_rectangle_of_a_held_crate() {
    // An ox (plain 1 x 4) in its 2 x 2 crate: the rule reads the quarter (32.., 32..) of its tile.
    let mut w = field(vec![animal("ox", 1, 672, 1312)], &[]);
    crate_up(&mut w, 1);
    let side = |w: &World, smart| fence_at(w, &cat(), smart, IRON, 10, 20, 0).verdict;
    assert_eq!(
        side(&w, true),
        Verdict::Valid,
        "a unit of 2 x 2 refuses nothing"
    );
    hold(&mut w, 1);
    assert_eq!(side(&w, true), Verdict::Invalid);
    assert_eq!(
        side(&w, false),
        Verdict::Valid,
        "only the smart test reads it"
    );
}

#[test]
fn a_held_crate_lets_nobody_through_whatever_its_type_says() {
    let mut w = field(vec![animal("hare", 1, 672, 1312)], &[]);
    let at = w.find(1).unwrap();
    let walk = |w: &World| w.shape(at).unwrap().walkable;
    assert_eq!(walk(&w), (true, true));
    hold(&mut w, 1);
    assert!(w.holds(at));
    assert_eq!(walk(&w), (false, false));
    w.free_crate(at);
    assert_eq!(walk(&w), (true, true));
}

#[test]
fn smart_fence_unit_part_ignores_a_held_crate() {
    let mut w = field(vec![animal("trex", 2, 640, 1344)], &[]);
    let at = hold(&mut w, 2);
    assert!(w.holds(at));
    assert_eq!(
        fence_at(&w, &cat(), true, IRON, 11, 21, 2).verdict,
        Verdict::Valid
    );
}
