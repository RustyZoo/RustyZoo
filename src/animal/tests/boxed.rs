//! The crate's own check (unit placing 9.2) and a crate's ambient choice (behaviours 6.4).

use super::life::Life;
use super::*;
use crate::behaviour::NoData;
use crate::exhibit::Tank;

/// Zebra 500 crated in the first pen and zebra 700 crated on the grounds after the first step,
/// with `edit` applied then, run for 20 s: the log from the crating on, and the world.
fn crates(data: &Life, edit: impl Fn(&mut World)) -> (Vec<String>, World) {
    let (cat, mut world) = (
        zebras(),
        pens_with(|n, x0| match n {
            0 => vec![
                entity("animals", "f", (x0, 2), 0, 500),
                entity("animals", "f", (4, 6), 0, 700),
            ],
            _ => Vec::new(),
        }),
    );
    let mut sim = Sim::new(b"");
    sim.set_seed(1);
    sim.start_game(64, Clocks::default());
    sim.load(&mut world, &cat);
    let mut log = Vec::new();
    for n in 0..20_000 / 67 {
        sim.step_with(data, &cat, &mut world, 67, |_, _, _| {});
        log.extend(world.units.take_animal_lines());
        log.extend(world.units.take_lines());
        if n == 0 {
            log.clear();
            for id in [500, 700] {
                if let Part::Animal(a) = &mut world.units.get_mut(id).unwrap().part {
                    a.crated = true;
                }
            }
            edit(&mut world);
        }
    }
    (log, world)
}

fn crated(world: &World, id: u32) -> bool {
    matches!(&world.units.get(id).unwrap().part, Part::Animal(a) if a.crated)
}

#[test]
fn a_crate_opens_in_an_exhibit_and_rattles_on_the_grounds_by_chance() {
    let data = Life::new().with("bRattle", "fPlay(idle)");
    let rattles = |chance: i32| {
        let (log, world) = crates(&data, |w| w.units.class.rattle = chance);
        assert!(log.iter().any(|l| l == "open 500"), "{chance}");
        assert!(!log.iter().any(|l| l == "open 700"), "{chance}");
        assert!(!crated(&world, 500) && crated(&world, 700));
        log.iter().any(|l| l == "set 700 bRattle")
    };
    assert_eq!(
        [0, -5, i32::MIN, 100, i32::MAX].map(rattles),
        [false, false, false, true, true]
    );
}

#[test]
fn a_crate_opens_in_a_tank_only_with_water() {
    let opens = |filled: bool, level: u32| {
        let (log, _) = crates(&Life::new(), |w| {
            let x = w.exhibits().region(2 * SIZE as usize + 1).unwrap();
            let tank = Tank {
                show: false,
                height: 0,
                level,
                salt: false,
                target: false,
                purity: 100,
                filled,
                platform: (-1, -1),
            };
            w.exhibits_mut().get_mut(x).unwrap().tank = Some(tank);
        });
        log.iter().any(|l| l == "open 500")
    };
    assert_eq!(
        [opens(true, 1), opens(true, 0), opens(false, 3)],
        [true, false, false]
    );
}

#[test]
fn a_crate_chooses_no_ambient_set() {
    let (log, _) = crates(&Life::new().idling(), |_| {});
    assert!(!log.iter().any(|l| l == "set 700 bIdle"));
    // Once open, the animal in the pen chooses again.
    assert!(log.iter().any(|l| l == "set 500 bIdle"));
}

#[test]
fn the_rattle_chance_is_the_class_key_or_ten() {
    let rattle = |v: Option<i32>| {
        let int = |key: &str, fallback| match (key, v) {
            ("cRattleChance", Some(v)) => v,
            _ => fallback,
        };
        Class::read(&int).rattle
    };
    assert_eq!(
        [None, Some(0), Some(-5), Some(i32::MAX)].map(rattle),
        [10, 0, -5, i32::MAX]
    );
}

/// Where the entity `id` stands.
fn spot(world: &World, id: u32) -> (i32, i32) {
    let c = world.zoo.entities[world.find(id).unwrap()]
        .common
        .as_ref()
        .unwrap();
    (c.x, c.y)
}

#[test]
fn an_opened_crate_snaps_to_the_quarter_tile_centre() {
    let (_, world) = crates(&Life::new(), |w| {
        let at = w.find(500).unwrap();
        let c = w.zoo.entities[at].common.as_mut().unwrap();
        (c.x, c.y) = (c.x.div_euclid(64) * 64 + 41, c.y.div_euclid(64) * 64 + 9);
    });
    assert!(!crated(&world, 500));
    let (x, y) = spot(&world, 500);
    assert_eq!((x.rem_euclid(64), y.rem_euclid(64)), (48, 16));
}

/// Gives the animal at `at` the egg and crate footprints of its type, as the game's shapes do.
fn with_forms(world: &mut World, cat: &Catalogue, at: usize) {
    let mut shape = world.shape(at).unwrap();
    shape.forms = cat.find("animals", b"zebra", b"f").map(|t| t.forms());
    world.retype(at, "f", shape);
}

#[test]
fn snapping_takes_the_crate_footprint_while_crated() {
    let cat = zebras_with("cBoxFootprintX=4\ncBoxFootprintY=2", "");
    let mut world = pens_with(|n, x0| match n {
        0 => vec![entity("animals", "f", (x0, 2), 0, 500)],
        _ => Vec::new(),
    });
    let mut sim = Sim::new(b"");
    sim.start_game(64, Clocks::default());
    sim.load(&mut world, &cat);
    let at = world.find(500).unwrap();
    with_forms(&mut world, &cat, at);
    let mut snapped = |crated: bool| {
        let c = world.zoo.entities[at].common.as_mut().unwrap();
        (c.x, c.y) = (c.x.div_euclid(64) * 64 + 41, c.y.div_euclid(64) * 64 + 9);
        if let Part::Animal(a) = &mut world.units.get_mut(500).unwrap().part {
            a.crated = crated;
        }
        crate::animal::boxed::snap(&mut world, at);
        let (x, y) = spot(&world, 500);
        (x.rem_euclid(64), y.rem_euclid(64))
    };
    assert_eq!([snapped(true), snapped(false)], [(0, 32), (48, 16)]);
}

#[test]
fn an_opened_crate_snaps_with_its_footprint_turned_by_the_facing() {
    let cat = zebras_with(
        "cBoxFootprintX=4\ncBoxFootprintY=2\ncEggFootprintX=1\ncEggFootprintY=2",
        "",
    );
    let mut world = pens_with(|n, x0| match n {
        0 => vec![entity("animals", "f", (x0, 2), 0, 500)],
        _ => Vec::new(),
    });
    let mut sim = Sim::new(b"");
    sim.start_game(64, Clocks::default());
    sim.load(&mut world, &cat);
    let at = world.find(500).unwrap();
    with_forms(&mut world, &cat, at);
    let mut snapped = |crated: bool, rotation: u32| {
        let c = world.zoo.entities[at].common.as_mut().unwrap();
        (c.x, c.y) = (c.x.div_euclid(64) * 64 + 41, c.y.div_euclid(64) * 64 + 9);
        c.rotation = rotation;
        if let Part::Animal(a) = &mut world.units.get_mut(500).unwrap().part {
            (a.crated, a.egg) = (crated, !crated);
        }
        crate::animal::boxed::snap(&mut world, at);
        let (x, y) = spot(&world, 500);
        (x.rem_euclid(64), y.rem_euclid(64))
    };
    let egg = [0, 1, 2, 3, 4].map(|r| snapped(false, r));
    assert_eq!(egg, [(48, 32), (32, 16), (32, 16), (32, 16), (48, 32)]);
    assert_eq!([snapped(true, 0), snapped(true, 1)], [(0, 32), (32, 0)]);
}

#[test]
fn the_claim_and_the_dart_are_saved_with_the_animal_and_the_crate_drops_them() {
    let (k, class) = (keys(), Class::default());
    for (claim, tranq) in [(0, false), (7, true), (u32::MAX, false), (1, true)] {
        let saved = AnimalRecord {
            claim,
            tranq,
            ..record()
        };
        let mut a = animal();
        a.restore(&saved, &k, &class);
        assert_eq!((a.claim, a.tranq), (claim, tranq));
        let back = a.record(record());
        assert_eq!((back.claim, back.tranq), (claim, tranq));
    }
    let mut a = Animal {
        escaped: true,
        claim: 7,
        tranq: true,
        ..animal()
    };
    crate::animal::boxed::crate_up(&mut a);
    assert!(a.crated && !a.escaped && !a.tranq && a.claim == 0);
}

#[test]
fn a_loaded_crate_shows_its_own_picture_and_an_open_animal_its_idle_one() {
    let (cat, mut world) = (
        zebras(),
        pens_with(|n, x0| match n {
            0 => vec![
                entity("animals", "f", (x0, 2), 0, 500),
                entity("animals", "f", (4, 6), 0, 700),
            ],
            _ => Vec::new(),
        }),
    );
    let at = world.find(500).unwrap();
    world.zoo.entities[at].common.as_mut().unwrap().animal = Some(Box::new(AnimalRecord {
        crated: true,
        ..record()
    }));
    let mut sim = Sim::new(b"");
    sim.set_seed(1);
    sim.start_game(64, Clocks::default());
    sim.load(&mut world, &cat);
    for _ in 0..3 {
        sim.step_with(&Life::new().idling(), &cat, &mut world, 67, |_, _, _| {});
    }
    let name = |id| world.units.get(id).unwrap().animation.name.clone();
    assert_eq!((name(500), name(700)), ("box_idle".into(), "idle".into()));
}

#[test]
fn a_darted_animal_chooses_no_ambient_set() {
    let (log, _) = crates(&Life::new().idling(), |w| {
        // The crate at 700 is open and darted instead.
        if let Part::Animal(a) = &mut w.units.get_mut(700).unwrap().part {
            (a.crated, a.tranq) = (false, true);
        }
    });
    assert!(!log.iter().any(|l| l == "set 700 bIdle"));
    assert!(log.iter().any(|l| l == "set 500 bIdle"));
}

/// A flat 24 by 24 field of zebras (plain footprint 1 x 2, crate 2 x 2) with the entities `at`
/// gives, the crate 500 (`crated`) waiting where the worked cases of unit placing 9.2.1 put it.
fn field(entities: Vec<Entity>) -> World {
    let flat = Tile {
        elevation: 0,
        shape: 0,
        terrain: 0,
        edges: 0,
    };
    let zoo = Zoo {
        width: 24,
        height: 24,
        id_counter: 10_000,
        tiles: vec![flat; 24 * 24],
        entities,
        ..Default::default()
    };
    World::new(zoo, field_shape)
}

fn field_shape(e: &Entity) -> Option<Shape> {
    shape(e).map(|s| Shape {
        footprint: (1, 2),
        forms: (e.class == "animals").then_some([(2, 2), (2, 2)]),
        ..s
    })
}

/// A zebra crate at the point `(x, y)` that checks at its second status tick.
fn crate_at(x: i32, y: i32, id: u32) -> Entity {
    let mut e = entity("animals", "f", (0, 0), 0, id);
    let c = e.common.as_mut().unwrap();
    (c.x, c.y) = (x, y);
    c.animal = Some(Box::new(AnimalRecord {
        crated: true,
        boxed: Class::default().boxed - 1,
        ..record()
    }));
    e
}

/// Steps the world by 67 ms until `ticks` status lines of the animal 500 were told; whether the
/// crate holds quadrants after each of them.
fn holds_after(world: &mut World, ticks: usize) -> Vec<bool> {
    let (cat, mut sim) = (zebras(), Sim::new(b""));
    sim.set_seed(1);
    sim.start_game(64, Clocks::default());
    sim.load(world, &cat);
    let at = world.find(500).unwrap();
    let mut seen = Vec::new();
    for _ in 0..500 {
        sim.step_with(&Life::new(), &cat, world, 67, |_, _, _| {});
        for l in world.units.take_animal_lines() {
            if l.starts_with("status 500 ") {
                seen.push(world.holds(at));
            }
        }
        if seen.len() >= ticks {
            break;
        }
    }
    seen
}

#[test]
fn a_crate_takes_its_tile_at_its_second_status_tick_unless_a_unit_stands_in_its_way() {
    let tile = world_tile(10, 20);
    let free = |world: &World| (0..4).all(|q| world.quadrant(tile, q).is_none());
    let mut world = field(vec![crate_at(672, 1312, 500)]);
    assert!(free(&world));
    assert_eq!(holds_after(&mut world, 3), [false, true, true]);
    let at = world.find(500).unwrap();
    assert!((0..4).all(|q| world.quadrant(tile, q) == Some(at)));
    assert!(world.units_on(tile).next().is_none());
    assert!(world.crate_flag(at), "the flag is saved with the unit");
    // Another unit whose rectangle meets the crate's keeps it a unit, and it tries again.
    let mut other = entity("animals", "f", (0, 0), 0, 501);
    let c = other.common.as_mut().unwrap();
    (c.x, c.y) = (680, 1320);
    let mut world = field(vec![crate_at(672, 1312, 500), other]);
    assert_eq!(holds_after(&mut world, 4), [false; 4]);
    assert!(free(&world) && world.units_on(tile).count() == 2);
}

fn world_tile(tx: i32, ty: i32) -> usize {
    (ty * 24 + tx) as usize
}

#[test]
fn opening_frees_the_quadrants_and_lowers_the_flag() {
    let (_, world) = crates(&Life::new(), |w| {
        // The crate of the pen, dropped there, holds its quadrants (unit placing 9.2.1 point 4.7).
        let at = w.find(500).unwrap();
        // Already on the quarter centre the opening snaps to, so only the opening frees it.
        let c = w.zoo.entities[at].common.as_mut().unwrap();
        (c.x, c.y) = (c.x.div_euclid(64) * 64 + 48, c.y.div_euclid(64) * 64 + 16);
        let (x, y) = (c.x, c.y);
        w.place_unit(at, (x, y, 0), 0);
        assert!(w.hold_crate(at));
        assert!(w.holds(at) && w.crate_flag(at));
    });
    let at = world.find(500).unwrap();
    assert!(!crated(&world, 500));
    assert!(!world.holds(at) && !world.crate_flag(at));
    let c = world.zoo.entities[at].common.as_ref().unwrap();
    let t = world
        .tile_index(c.x.div_euclid(64), c.y.div_euclid(64))
        .unwrap();
    assert!(world.units_on(t).any(|u| u == at));
    assert!((0..4).all(|q| world.quadrant(t, q).is_none()));
}

#[test]
fn a_crate_picked_up_frees_its_tile_and_takes_the_one_it_is_dropped_on_at_once() {
    let cat = zebras();
    let mut world = field(vec![crate_at(672, 1312, 500)]);
    holds_after(&mut world, 2);
    let at = world.find(500).unwrap();
    let (old, new) = (world_tile(10, 20), world_tile(12, 20));
    assert!(world.holds(at));
    let carry = crate::place::unit::pick_up(&mut world, &cat, 500, 0).unwrap();
    assert!(
        !world.holds(at) && world.crate_flag(at),
        "the flag stays while carried"
    );
    assert!(world.is_empty(old) && world.units_on(old).next().is_none());
    // The drop takes the new tile before any tick; a drop where it does not fit leaves it a unit.
    let put = |world: &mut World, x| {
        crate::place::unit::put_down(world, 500, (x, 1312, 0), carry.facing, &NoData)
    };
    assert!(put(&mut world, 800));
    assert!(world.holds(at) && !world.is_empty(new) && world.is_empty(old));
    assert!((0..4).all(|q| world.quadrant(new, q) == Some(at)));
    // It is saved with the flag and takes its tile again when the zoo is loaded.
    let mut zoo = world.saved(|_| true);
    world.finish_save(&mut zoo, &cat);
    let back = World::new(zoo, field_shape);
    let at = back.find(500).unwrap();
    assert!(back.holds(at) && !back.is_empty(new));
    // Picked up again and dropped on another unit's place, it stays a unit and the flag falls.
    crate::place::unit::pick_up(&mut world, &cat, 500, 0).unwrap();
    let mut other = entity("animals", "f", (0, 0), 0, 501);
    let c = other.common.as_mut().unwrap();
    (c.x, c.y) = (1000, 1312);
    world.add(other, world.shape(at)).unwrap();
    assert!(put(&mut world, 1000));
    let at = world.find(500).unwrap();
    assert!(!world.holds(at) && !world.crate_flag(at));
}

fn sloped_field(entities: Vec<Entity>, uneven_tile: usize) -> World {
    let mut tiles = vec![
        Tile {
            elevation: 0,
            shape: 0,
            terrain: 0,
            edges: 0
        };
        24 * 24
    ];
    tiles[uneven_tile].shape = 1;
    let zoo = Zoo {
        width: 24,
        height: 24,
        id_counter: 10_000,
        tiles,
        entities,
        ..Default::default()
    };
    World::new(zoo, |e: &Entity| {
        shape(e).map(|s| Shape {
            footprint: (1, 2),
            forms: (e.class == "animals").then_some([(2, 2), (2, 2)]),
            ..s
        })
    })
}

#[test]
fn flatness_is_read_on_the_tiles_of_the_plain_footprint() {
    // Plain 1 x 2 on tile (10, 20) only; the 2 x 2 box also spans the sloped tile (11, 20).
    let mut e = entity("animals", "f", (0, 0), 0, 500);
    let c = e.common.as_mut().unwrap();
    (c.x, c.y) = (700, 1312);
    c.animal = Some(Box::new(AnimalRecord {
        crated: true,
        boxed: Class::default().boxed - 1,
        ..record()
    }));
    let mut world = sloped_field(vec![e], 20 * 24 + 11);
    let (cat, mut sim) = (zebras(), Sim::new(b""));
    sim.set_seed(1);
    sim.start_game(64, Clocks::default());
    sim.load(&mut world, &cat);
    for _ in 0..300 {
        sim.step_with(&Life::new(), &cat, &mut world, 67, |_, _, _| {});
    }
    let at = world.find(500).unwrap();
    assert!((0..4).any(|q| world.quadrant(20 * 24 + 10, q) == Some(at)));
}
