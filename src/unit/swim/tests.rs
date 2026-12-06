//! The units in a tank on a synthetic tank: 4 by 3 tiles from (2, 2), the floor at level 0, the
//! walls 5 high and the water at level 4, so the surface is at height 64.

use super::*;
use crate::path::{Finder, Mover, Settings};
use crate::sim::Sim;
use crate::unit::testing::{Walker, tank_world};
use crate::zoo::Clocks;

const WIDE: i32 = 12;

fn tile((x, y): (i32, i32)) -> usize {
    (y * WIDE + x) as usize
}

fn height(w: &World, id: u32) -> i32 {
    w.zoo.entities[w.find(id).unwrap()]
        .common
        .as_ref()
        .unwrap()
        .z
}

/// A unit that lives in tanks, `depth` being its `cDepth`; typed, so its flags stay.
fn fish(w: &mut World, id: u32, depth: i32, edit: impl FnOnce(&mut Unit)) {
    let u = w.units.get_mut(id).unwrap();
    (u.typed, u.mover.underwater, u.mover.depth) = (true, true, depth);
    edit(u);
}

fn checked(w: &mut World, id: u32) -> (u8, u32) {
    let at = w.find(id).unwrap();
    let mut unit = std::mem::replace(w.units.get_mut(id).unwrap(), Unit::new(id, Kind::Animal));
    check(&mut unit, w, at);
    let mode = w.zoo.entities[at].common.as_ref().unwrap().movement_mode;
    let tank = unit.tank;
    *w.units.get_mut(id).unwrap() = unit;
    (tank, mode)
}

/// A type with the animations `names`, each of one frame.
struct Names(&'static [&'static str]);

impl crate::behaviour::Data for Names {
    fn set(&self, _: &crate::zoo::Entity, _: &str) -> Option<&[crate::behaviour::Call]> {
        None
    }
    fn ambient(&self, _: &crate::zoo::Entity, _: usize) -> &[crate::behaviour::Row] {
        &[]
    }
    fn timing(&self, _: &crate::zoo::Entity, name: &str) -> Option<crate::behaviour::Timing> {
        self.0.contains(&name).then_some(crate::behaviour::Timing {
            count: 1,
            delay: 100,
        })
    }
    fn number(&self, _: &crate::zoo::Entity, number: &crate::behaviour::Number) -> i32 {
        // Every type of the tests lives in tanks.
        i32::from(
            matches!(number, crate::behaviour::Number::Characteristic(k) if k == "cUnderwater"),
        )
    }
    fn sound(&self, _: &crate::zoo::Entity, _: &str) -> Option<crate::behaviour::Heard> {
        None
    }
}

const ALL: Names = Names(&["idle", "surfidle", "subidle", "egg_idle", "box_idle"]);

/// The name the unit shows once the player has taken its base.
fn shown(unit: &mut Unit, names: &Names) -> String {
    let entity = crate::unit::testing::entity("animals", "fish", 1, (0, 0), 0);
    unit.animation
        .advance(0, &|n| crate::behaviour::Data::timing(names, &entity, n));
    unit.animation.name.clone()
}

#[test]
fn the_stop_the_reset_and_the_play_calls_read_one_idle_choice() {
    // Behaviours 5.10.1 point 5.
    let mut w = tank_world(5, 4, &[(1, (3, 3), 32)]);
    fish(&mut w, 1, 1, |_| ());
    let at = w.find(1).unwrap();
    let mut unit = std::mem::replace(w.units.get_mut(1).unwrap(), Unit::new(1, Kind::Animal));
    unit.tank = 3;
    assert_eq!(idle_pick(&unit, &w, &ALL, at), Some("surfidle"));
    // The mode idle falls back to the plain idle; none when the type has no idle at all.
    assert_eq!(idle_pick(&unit, &w, &Names(&["idle"]), at), Some("idle"));
    assert_eq!(idle_pick(&unit, &w, &Names(&[]), at), None);
    let Part::Animal(a) = &mut unit.part else {
        panic!("not an animal");
    };
    a.crated = true;
    assert_eq!(idle_pick(&unit, &w, &ALL, at), Some("box_idle"));
    // The egg or the crate has no fallback.
    assert_eq!(idle_pick(&unit, &w, &Names(&["idle"]), at), None);
    let Part::Animal(a) = &mut unit.part else {
        panic!("not an animal");
    };
    (a.crated, a.egg) = (false, true);
    assert_eq!(idle_pick(&unit, &w, &ALL, at), Some("egg_idle"));
    // The stop installs it as the base, without a view or a clear.
    movement::idle(&mut unit, &w, &ALL, at);
    assert_eq!(shown(&mut unit, &ALL), "egg_idle");
}

#[test]
fn a_stop_in_a_filled_tank_shows_the_surface_idle_or_the_plain_one() {
    let mut w = tank_world(5, 4, &[(1, (3, 3), 32)]);
    fish(&mut w, 1, 1, |_| ());
    let at = w.find(1).unwrap();
    let mut unit = std::mem::replace(w.units.get_mut(1).unwrap(), Unit::new(1, Kind::Animal));
    unit.tank = 3;
    movement::idle(&mut unit, &w, &ALL, at);
    assert_eq!(shown(&mut unit, &ALL), "surfidle");
    let none = Names(&["idle"]);
    movement::idle(&mut unit, &w, &none, at);
    assert_eq!(shown(&mut unit, &none), "idle");
}

#[test]
fn the_add_resets_the_idle_outside_a_tank_and_in_one_only_when_the_mode_changes() {
    // Behaviours 5.10.1 point 2.
    let mut w = tank_world(5, 4, &[(1, (3, 3), 32), (2, (8, 6), 0), (3, (3, 3), 32)]);
    (1..=3).for_each(|id| fish(&mut w, id, 1, |_| ()));
    let shows = |w: &mut World, id: u32| {
        let at = w.find(id).unwrap();
        let mut unit = std::mem::replace(w.units.get_mut(id).unwrap(), Unit::new(id, Kind::Animal));
        added(&mut unit, w, &ALL, at);
        (shown(&mut unit, &ALL), unit.tank)
    };
    // Filled tank: the mode goes 0 to 4 and the reset shows the underwater idle at once.
    assert_eq!(shows(&mut w, 1), ("subidle".to_string(), 4));
    // Outside the tank the reset is the idle of mode 0.
    assert_eq!(shows(&mut w, 2), ("idle".to_string(), 0));
    // A moving unit keeps its move animation.
    let mut mover = std::mem::replace(w.units.get_mut(3).unwrap(), Unit::new(3, Kind::Animal));
    (mover.moving, mover.tank) = (true, 0);
    mover.animation.base_to("box_idle");
    let at = w.find(3).unwrap();
    added(&mut mover, &mut w, &ALL, at);
    assert_eq!(shown(&mut mover, &ALL), "box_idle");
    // A dry tank leaves the mode at 0: the base it had stays, nothing is cleared.
    let mut dry = tank_world(5, 0, &[(1, (3, 3), 40)]);
    fish(&mut dry, 1, 1, |_| ());
    let at = dry.find(1).unwrap();
    let mut unit = std::mem::replace(dry.units.get_mut(1).unwrap(), Unit::new(1, Kind::Animal));
    unit.animation.base_to("box_idle");
    added(&mut unit, &mut dry, &ALL, at);
    assert_eq!((shown(&mut unit, &ALL), unit.tank), ("box_idle".into(), 0));
}

#[test]
fn a_load_gives_each_unit_its_idle_before_any_step() {
    // Behaviours 5.10.1 point 3: the tank mode is not saved.
    let mut w = tank_world(5, 4, &[(1, (3, 3), 32), (2, (8, 6), 0)]);
    (1..=2).for_each(|id| fish(&mut w, id, 1, |_| ()));
    crate::unit::resume::settle(&mut w, &ALL);
    for (id, name) in [(1, "subidle"), (2, "idle")] {
        let mut unit = std::mem::replace(w.units.get_mut(id).unwrap(), Unit::new(id, Kind::Animal));
        assert_eq!(shown(&mut unit, &ALL), name, "unit {id}");
    }
}

#[test]
fn the_tank_position_check_keeps_a_unit_between_the_floor_and_the_surface() {
    let mut w = tank_world(
        5,
        4,
        &[
            (1, (3, 3), 32),
            (2, (3, 3), 80),
            (3, (3, 3), 16),
            (4, (8, 6), 0),
        ],
    );
    (1..=4).for_each(|id| fish(&mut w, id, 1, |_| ()));
    w.units.get_mut(3).unwrap().mover.surface = true;
    // Under water the height is kept; above the surface, or for a surface species, it is the surface.
    assert_eq!((checked(&mut w, 1), height(&w, 1)), ((4, 3), 32));
    assert_eq!((checked(&mut w, 2), height(&w, 2)), ((3, 3), 64));
    assert_eq!((checked(&mut w, 3), height(&w, 3)), ((3, 3), 64));
    // Out of the tank: the ground (kind 2), dry; a species that lives only under water stays so.
    assert_eq!(checked(&mut w, 4), (0, 2));
    w.units.get_mut(4).unwrap().mover.only_underwater = true;
    assert_eq!(checked(&mut w, 4), (4, 2));
    // A tank with absurd numbers in it does not overflow.
    let mut wild = tank_world(5, 4, &[(1, (3, 3), i32::MAX)]);
    let id = wild.tank_at(tile((3, 3))).unwrap();
    let tank = wild
        .exhibits_mut()
        .get_mut(id)
        .unwrap()
        .tank
        .as_mut()
        .unwrap();
    (tank.height, tank.level) = (u32::MAX, u32::MAX);
    fish(&mut wild, 1, 1, |_| ());
    assert_eq!(checked(&mut wild, 1).1, 3);
    // A dry tank holds a unit on the floor, in mode 0.
    let mut dry = tank_world(5, 0, &[(1, (3, 3), 40)]);
    fish(&mut dry, 1, 1, |_| ());
    assert_eq!((checked(&mut dry, 1), height(&dry, 1)), ((0, 3), 0));
    // The mode change goes level and asks for the animation again.
    assert!(w.units.get(1).unwrap().flip);
}

#[test]
fn the_level_of_a_destination_follows_the_3d_target_within_the_water() {
    let w = tank_world(5, 4, &[(1, (3, 3), 32)]);
    fish(&mut { w }, 1, 0, |_| ());
    let w = tank_world(5, 4, &[(1, (3, 3), 32)]);
    let mut rng = Rng::default();
    let mut unit = Unit::new(1, Kind::Animal);
    unit.mover.depth = 2;
    // From level 3 (here), `cDepth` 2, the surface 4.
    let mut seen = |target, surface: bool| {
        (unit.target, unit.mover.surface) = (target, surface);
        (0..200)
            .map(|_| level_of(&unit, &w, &mut rng, tile((3, 3)), 3))
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(seen(Target::Floor, false), [2].into());
    assert_eq!(seen(Target::Level, false), [3].into());
    assert_eq!(seen(Target::Surface, false), [4].into());
    assert_eq!(seen(Target::None, true), [4].into());
    // A dive goes below the level it is at, a rise above it, a plain one anywhere in the water.
    assert_eq!(seen(Target::Dive, false), [2].into());
    assert_eq!(seen(Target::Rise, false), [4].into());
    assert_eq!(seen(Target::None, false), [2, 3, 4].into());
    // Out of a tank it is the floor of the tile.
    assert_eq!(level_of(&unit, &w, &mut rng, tile((9, 6)), 3), 0);
    // Any `cDepth` and any level it is at gives a level without a panic.
    for depth in [i32::MIN, -5, 0, 1000, i32::MAX] {
        for target in [Target::Dive, Target::Rise, Target::Floor, Target::None] {
            (unit.mover.depth, unit.target) = (depth, target);
            for here in [i32::MIN, 0, 4, i32::MAX] {
                level_of(&unit, &w, &mut rng, tile((3, 3)), here);
            }
        }
    }
}

#[test]
fn a_depth_deeper_than_the_water_gives_no_level_in_it() {
    let w = tank_world(5, 4, &[(1, (3, 3), 32)]);
    let (mut unit, mut rng) = (Unit::new(1, Kind::Animal), Rng::default());
    let mut level = |depth, target| {
        (unit.mover.depth, unit.target) = (depth, target);
        level_of(&unit, &w, &mut rng, tile((3, 3)), 2)
    };
    // The depth is the type's as it is: 6 is beyond the surface at 4 for everything but the
    // surface target, a negative one puts the floor target under the floor.
    assert_eq!(level(6, Target::Floor), 6);
    assert_eq!(level(6, Target::Level), 6);
    assert_eq!(level(6, Target::None), 6);
    assert_eq!(level(6, Target::Surface), 4);
    assert_eq!(level(6, Target::Rise), 6);
    assert_eq!(level(6, Target::Dive), 6);
    assert_eq!(level(-2, Target::Floor), -2);
    // A path to such a level is refused, so the walk's fallbacks run.
    let mut m = Mover::new(crate::path::Kind::Animal, Some(tile((2, 2))));
    (m.underwater, m.deep, m.levels) = (true, true, (2, 6));
    let mut finder = Finder::new(Settings::default());
    assert!(!finder.request(&w, &m, tile((5, 4)), false).ok);
}

#[test]
fn a_3d_segment_is_as_long_as_its_truncated_true_length() {
    let mut w = tank_world(5, 4, &[(1, (3, 3), 32)]);
    fish(&mut w, 1, 1, |u| {
        // A flat diagonal step to tile (4, 4), then one that also climbs: 90 and 91 units.
        u.path = vec![tile((3, 3)), tile((4, 4)), tile((4, 3))];
        u.levels = vec![2, 2, 3];
    });
    let at = w.find(1).unwrap();
    let start = (3 * 64 + 10, 3 * 64 + 10);
    w.place_unit(at, (start.0, start.1, 32), 0);
    let mut unit = std::mem::replace(w.units.get_mut(1).unwrap(), Unit::new(1, Kind::Animal));
    let mut moved = Vec::new();
    for _ in 0..7 {
        assert!(!progress(&mut unit, &mut w, 4, at));
        let c = w.zoo.entities[at].common.as_ref().unwrap();
        moved.push((c.x - start.0, c.y - start.1));
    }
    // Both axes gain 64 * 4k / 90 truncated: 2, 5, 8, 11, 14, 17, 19.
    assert_eq!(
        moved.iter().map(|m| m.0).collect::<Vec<_>>(),
        [2, 5, 8, 11, 14, 17, 19]
    );
    assert!(moved.iter().all(|m| m.0 == m.1));
    assert_eq!(unit.segment.map(|s| s.length), Some(90));
}

#[test]
fn a_swimmer_at_the_edge_of_its_tank_always_finds_somewhere_to_go() {
    // Whatever the tile it is on, its facing and the draws: a destination of its own tile at its
    // own level goes to the fallbacks, which take tank tiles and give them a level (movement 10.2).
    for tile_xy in [(2, 2), (3, 2), (5, 4), (4, 3)] {
        for facing in 0..8 {
            for seed in 0..12 {
                let mut w = tank_world(5, 4, &[(1, tile_xy, 32)]);
                fish(&mut w, 1, 1, |u| {
                    if let Part::Animal(a) = &mut u.part {
                        a.terrain = 2;
                    }
                });
                let at = w.find(1).unwrap();
                w.place_unit(at, (tile_xy.0 * 64 + 32, tile_xy.1 * 64 + 32, 32), facing);
                checked(&mut w, 1);
                let mut rng = Rng::default();
                rng.seed(seed);
                let mut unit =
                    std::mem::replace(w.units.get_mut(1).unwrap(), Unit::new(1, Kind::Animal));
                assert!(super::super::walk::random_walk(
                    &mut unit,
                    &mut w,
                    &crate::entity::Catalogue::default(),
                    &mut rng,
                    at
                ));
                let to = unit.path.last().copied();
                assert!(unit.path.len() > 1, "{tile_xy:?} {facing} {seed}");
                assert!(w.tank_at(to.unwrap()).is_some());
            }
        }
    }
}

/// Two swimmers for a minute at the pace of the spec: they stay in the water and in their tank,
/// and a second run gives the same state.
fn minute() -> (u64, Vec<String>) {
    let mut w = tank_world(5, 4, &[(1, (3, 3), 32), (2, (4, 3), 48)]);
    crate::goal::quiet(&mut w);
    for id in [1, 2] {
        fish(&mut w, id, 1, |u| {
            u.mover.swims = true;
            u.goal.record.task = crate::goal::RANDOM;
            if let Part::Animal(a) = &mut u.part {
                a.terrain = 2;
            }
        });
    }
    let mut s = Sim::new(b"");
    s.set_seed(1);
    s.start_game(1200, Clocks::default());
    let walker = Walker::new("fSwim(level,0)");
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..900 {
        for id in [1, 2] {
            let u = w.units.get(id).unwrap();
            if !u.walking && !u.runner.running() {
                walker.start(&mut w, id);
            }
        }
        s.step_with(&walker, &Default::default(), &mut w, 67, |_, _, _| {});
        for id in [1, 2] {
            let c = w.zoo.entities[w.find(id).unwrap()].common.as_ref().unwrap();
            let t = w
                .tile_index(c.x.div_euclid(64), c.y.div_euclid(64))
                .unwrap();
            assert!(w.tank_at(t).is_some(), "left the tank at {:?}", (c.x, c.y));
            assert!((0..=64).contains(&c.z) && c.movement_mode == 3, "{}", c.z);
            seen.insert((id, t, c.z.div_euclid(16)));
        }
    }
    let tiles = seen
        .iter()
        .map(|k| k.1)
        .collect::<std::collections::BTreeSet<_>>();
    assert!(
        tiles.len() > 4,
        "they swim around the tank: {}",
        tiles.len()
    );
    let depths = w
        .units
        .take_lines()
        .into_iter()
        .filter(|l| l.starts_with("depth "))
        .collect();
    (w.units.hash(), depths)
}

#[test]
fn two_swimmers_stay_in_the_water_for_a_minute_and_two_runs_agree() {
    let (a, depths) = minute();
    assert!(depths.len() > 10, "{}", depths.len());
    assert_eq!(a, minute().0);
}

#[test]
fn the_depth_search_changes_the_level_by_at_most_one_and_stays_in_the_water() {
    let w = tank_world(5, 4, &[(1, (3, 3), 0)]);
    let mut m = Mover::new(crate::path::Kind::Animal, Some(tile((2, 2))));
    (m.underwater, m.deep, m.levels) = (true, true, (0, 4));
    let mut finder = Finder::new(Settings::default());
    let reply = finder.request(&w, &m, tile((5, 4)), false);
    let (path, levels) = (reply.path.unwrap(), reply.levels);
    assert!(reply.ok && path.len() == levels.len() && path.len() > 3);
    assert_eq!((levels[0], levels[levels.len() - 1]), (0, 4));
    assert!(levels.windows(2).all(|l| (l[1] - l[0]).abs() <= 1));
    assert!(
        path.windows(2).all(|p| p[0] != p[1]),
        "never a level change alone"
    );
    assert!(
        path.iter().all(|&t| w.tank_at(t).is_some()) && levels.iter().all(|l| (0..=4).contains(l))
    );
    // A level above the water is refused, and a surface species goes along the surface.
    m.levels = (0, 5);
    assert!(!finder.request(&w, &m, tile((5, 4)), false).ok);
    (m.surface, m.levels) = (true, (4, 4));
    let reply = finder.request(&w, &m, tile((5, 4)), false);
    assert!(reply.ok && reply.levels.iter().all(|&l| l == 4));
}

#[test]
fn a_keeper_on_a_ladder_is_in_the_ladder_mode_and_kept_between_its_foot_and_its_top() {
    let mut w = tank_world(5, 4, &[]);
    let keeper = crate::unit::testing::entity("keeper", "keeper", 9, (0, 0), 0);
    let id = (w.add(keeper, Some(crate::unit::testing::keeper_shape()))).unwrap();
    let entities = w.zoo.entities.clone();
    w.units.sync(&entities);
    let place = move |w: &mut World, tile: (i32, i32), z: i32| {
        let at = w.find(id).unwrap();
        w.place_unit(at, (tile.0 * 64 + 32, tile.1 * 64 + 32, z), 0);
    };
    let job = move |w: &mut World, job: u8, target: Option<(i32, i32)>| {
        let u = w.units.get_mut(id).unwrap();
        u.goal.record.job = job;
        u.own_tile = target.map(tile);
    };
    // The gate of the tank is on the north side of (2, 2): the tile outside is (2, 1). The
    // outside ladder (jobs 20 and 21, the target tile in the tank) holds the height between the
    // ground and the top of the wall, 80, and leaves the move kind the job gave (the air, 1).
    let air = move |w: &mut World| {
        let at = w.find(id).unwrap();
        w.zoo.entities[at].common.as_mut().unwrap().movement_mode = 1;
    };
    job(&mut w, 20, Some((3, 3)));
    air(&mut w);
    place(&mut w, (2, 1), 30);
    assert_eq!((checked(&mut w, id), height(&w, id)), ((1, 1), 30));
    place(&mut w, (2, 1), 500);
    assert_eq!((checked(&mut w, id), height(&w, id)), ((1, 1), 80));
    // Without the job the tile is plain ground.
    job(&mut w, 0, Some((3, 3)));
    assert_eq!(checked(&mut w, id), (0, 2));
    // The inside ladder (jobs 28 and 29) is on the tile inside the gate, from the floor up.
    job(&mut w, 29, None);
    air(&mut w);
    place(&mut w, (2, 2), -20);
    assert_eq!((checked(&mut w, id), height(&w, id)), ((1, 1), 0));
    place(&mut w, (2, 2), 70);
    assert_eq!((checked(&mut w, id), height(&w, id)), ((1, 1), 70));
    // With no job a unit at the height of the wall is on the platform; lower it is in the water.
    job(&mut w, 0, None);
    place(&mut w, (2, 2), 80);
    assert_eq!((checked(&mut w, id), height(&w, id)), ((2, 3), 80));
    place(&mut w, (2, 2), 40);
    w.units.get_mut(id).unwrap().tank = 0;
    assert_eq!((checked(&mut w, id), height(&w, id)), ((4, 3), 40));
}

#[test]
fn a_3d_move_call_goes_on_with_one_path_entry() {
    let mut w = tank_world(5, 4, &[(1, (3, 3), 32)]);
    crate::unit::testing::still_water(&mut w);
    crate::goal::quiet(&mut w);
    fish(&mut w, 1, 1, |u| {
        u.mover.swims = true;
        u.path = vec![tile((4, 3))];
        u.levels = vec![2];
        u.destination = Some((4 * 64 + 32, 3 * 64 + 32, 32));
    });
    let mut s = Sim::new(b"");
    s.set_seed(1);
    s.start_game(1200, Clocks::default());
    let walker = Walker::new("fSwim(level,0)");
    walker.start(&mut w, 1);
    s.step_with(&walker, &Default::default(), &mut w, 67, |_, _, _| {});
    let u = w.units.get(1).unwrap();
    assert!(u.walking && !u.path.is_empty());
}

#[test]
fn a_swimmer_standing_in_water_chooses_from_the_water_table() {
    let mut w = tank_world(5, 4, &[(1, (3, 3), 0), (2, (8, 6), 0), (3, (3, 3), 0)]);
    w.set_water(vec![false, true]);
    w.zoo.tiles[tile((3, 3))].terrain = 1;
    // A polar bear: it swims, but does not dive. The third is one that does not swim.
    for id in [1, 2] {
        let u = w.units.get_mut(id).unwrap();
        (u.typed, u.mover.swims) = (true, true);
    }
    let place = |w: &World, id| {
        let unit = w.units.get(id).unwrap();
        place(unit, w, w.find(id).unwrap())
    };
    assert_eq!(place(&w, 1), Place::Water);
    assert_eq!(
        crate::behaviour::TABLES[Place::Water as usize],
        "AmbientAnimsWater"
    );
    assert_eq!(place(&w, 2), Place::Land, "on dry ground");
    assert_eq!(place(&w, 3), Place::Land, "a land animal in the water");
    // An egg swims not.
    let Part::Animal(a) = &mut w.units.get_mut(1).unwrap().part else {
        panic!("not an animal");
    };
    a.egg = true;
    assert_eq!(place(&w, 1), Place::Land);
}

fn animal(edit: impl FnOnce(&mut Unit, &mut crate::animal::Animal)) -> Unit {
    let mut unit = Unit::new(1, Kind::Animal);
    let mut a = crate::animal::Animal::default();
    edit(&mut unit, &mut a);
    unit.part = Part::Animal(a);
    unit
}

#[test]
fn the_idle_animation_of_a_unit_follows_the_order_of_its_states() {
    let names = |u: &Unit, wet| {
        let r = rest(u, wet);
        (r.forced, r.named)
    };
    // Land: the plain idle.
    assert_eq!(names(&animal(|_, _| ()), false), (None, "idle"));
    // The egg test first, then the crate, then the water, whatever the tank mode.
    let diver = |u: &mut Unit| (u.mover.swims, u.mover.underwater, u.tank) = (true, true, 4);
    let both = animal(|u, a| {
        diver(u);
        (a.egg, a.crated) = (true, true);
    });
    assert_eq!(names(&both, true).0, Some("egg_idle"));
    let crated = animal(|u, a| {
        diver(u);
        a.crated = true;
    });
    assert_eq!(names(&crated, true).0, Some("box_idle"));
    // A swimmer on water takes the water idle before the tank modes; an egg never swims.
    let swimmer = animal(|u, _| diver(u));
    assert_eq!(names(&swimmer, true), (Some("water_idle"), "subidle"));
    assert_eq!(names(&swimmer, false), (None, "subidle"));
    let land = animal(|u, _| (u.mover.swims, u.mover.underwater) = (false, false));
    assert_eq!(names(&land, true), (None, "idle"));
    // The tank modes, with the tank test.
    let tank = |mode, swims| {
        animal(|u, _| (u.mover.underwater, u.tank, u.mover.swims) = (true, mode, swims))
    };
    assert_eq!(names(&tank(3, false), true), (None, "surfidle"));
    assert_eq!(names(&tank(4, false), false), (None, "subidle"));
    assert_eq!(names(&tank(0, false), false), (None, "idle"));
    // An egg is not a diver: its tank mode names nothing.
    let egg = animal(|u, a| (u.mover.underwater, u.tank, a.egg) = (true, 4, true));
    assert_eq!(names(&egg, false), (Some("egg_idle"), "idle"));
    // Guests and staff swim too; a helicopter's idle name follows its flight.
    let mut guest = Unit::new(2, Kind::Guest);
    guest.mover.swims = true;
    assert_eq!(names(&guest, true), (Some("water_idle"), "idle"));
    let mut heli = Unit::new(3, Kind::Heli);
    let mut staff = crate::unit::Staff::default();
    heli.part = Part::Staff(staff.clone());
    assert_eq!(names(&heli, false), (None, "idle"));
    staff.heli.flying = true;
    heli.part = Part::Staff(staff);
    assert_eq!(names(&heli, false), (None, "level"));
}

#[test]
fn the_unit_hands_its_idle_animation_to_the_runner_before_each_run() {
    // Unit 1 stands on a water tile, unit 2 on dry ground.
    let mut w = tank_world(5, 4, &[(1, (3, 3), 32), (2, (8, 6), 0)]);
    w.set_water(vec![false, true]);
    w.zoo.tiles[tile((3, 3))].terrain = 1;
    let rested = |w: &mut World, id| {
        let at = w.find(id).unwrap();
        let mut unit = std::mem::replace(w.units.get_mut(id).unwrap(), Unit::new(id, Kind::Animal));
        nesting(&mut unit, w, at);
        let rest = unit.runner.rest;
        *w.units.get_mut(id).unwrap() = unit;
        (rest.forced, rest.named)
    };
    for id in [1, 2] {
        let u = w.units.get_mut(id).unwrap();
        (u.typed, u.mover.swims, u.tank) = (true, true, 0);
    }
    assert_eq!(rested(&mut w, 2), (None, "idle"));
    assert!(wet(&w, w.find(1).unwrap()));
    assert_eq!(rested(&mut w, 1), (Some("water_idle"), "idle"));
    let Part::Animal(a) = &mut w.units.get_mut(2).unwrap().part else {
        panic!("not an animal");
    };
    a.egg = true;
    assert_eq!(rested(&mut w, 2).0, Some("egg_idle"));
}

struct DeepData;

impl crate::behaviour::Data for DeepData {
    fn set(&self, e: &crate::zoo::Entity, n: &str) -> Option<&[crate::behaviour::Call]> {
        crate::behaviour::Data::set(&ALL, e, n)
    }
    fn ambient(&self, e: &crate::zoo::Entity, t: usize) -> &[crate::behaviour::Row] {
        crate::behaviour::Data::ambient(&ALL, e, t)
    }
    fn timing(&self, e: &crate::zoo::Entity, n: &str) -> Option<crate::behaviour::Timing> {
        crate::behaviour::Data::timing(&ALL, e, n)
    }
    fn number(&self, _: &crate::zoo::Entity, number: &crate::behaviour::Number) -> i32 {
        i32::from(
            matches!(number, crate::behaviour::Number::Characteristic(k) if k == "cUnderwater" || k == "cOnlyUnderwater"),
        )
    }
    fn sound(&self, _: &crate::zoo::Entity, _: &str) -> Option<crate::behaviour::Heard> {
        None
    }
}

#[test]
fn a_loaded_only_underwater_unit_outside_a_tank_resets_again_after_the_check() {
    // Behaviours 5.10.1 point 3.1: the check of the load puts it in mode 4 and resets it again.
    let mut w = tank_world(5, 4, &[(2, (8, 6), 0)]);
    crate::unit::resume::settle(&mut w, &DeepData);
    let mut unit = std::mem::replace(w.units.get_mut(2).unwrap(), Unit::new(2, Kind::Animal));
    assert_eq!(unit.tank, 4);
    assert_eq!(shown(&mut unit, &ALL), "subidle");
}

#[test]
fn a_crated_animal_in_a_dry_tank_shows_its_crate_after_the_stop() {
    // Unit placing 9.1 step 5: the stop of the crating installs the crate's idle whatever the add did.
    let mut w = tank_world(5, 0, &[(1, (3, 3), 40)]);
    fish(&mut w, 1, 1, |_| ());
    crate::animal::boxed::crate_in_place(&mut w, 1, &ALL);
    let mut unit = std::mem::replace(w.units.get_mut(1).unwrap(), Unit::new(1, Kind::Animal));
    assert_eq!(shown(&mut unit, &ALL), "box_idle");
}

fn crated(w: &World, id: u32) -> bool {
    matches!(&w.units.get(id).unwrap().part, Part::Animal(a) if a.crated)
}

#[test]
fn a_tank_that_goes_crates_its_only_underwater_animals_where_they_stand() {
    // Tank fauna 14.1: the wall (3, 2) goes with the tank; the fish 1 lives only under water, the
    // fish 2 does not, the fish 3 is out of the tank.
    let mut w = tank_world(5, 4, &[(1, (3, 3), 40), (2, (4, 3), 40), (3, (8, 5), 0)]);
    fish(&mut w, 1, 1, |u| u.mover.only_underwater = true);
    fish(&mut w, 2, 1, |_| ());
    fish(&mut w, 3, 1, |u| u.mover.only_underwater = true);
    let before = w.zoo.entities[w.find(1).unwrap()].common.clone().unwrap();
    assert!(w.remove(1032));
    assert!(w.tank_at(2 * 12 + 2).is_none(), "the tank went");
    Sim::new(b"").wet_changed(&mut w, &Default::default(), &ALL);
    assert!(crated(&w, 1));
    assert!(!crated(&w, 2) && !crated(&w, 3));
    let after = w.zoo.entities[w.find(1).unwrap()].common.as_ref().unwrap();
    let tile = |c: &crate::zoo::Common| (c.x.div_euclid(64), c.y.div_euclid(64));
    assert_eq!(tile(after), tile(&before), "crated where it stands");
}

#[test]
fn an_animal_of_a_tank_removed_at_the_step_start_is_crated_before_the_entities_run() {
    let mut w = tank_world(5, 4, &[(1, (3, 3), 40)]);
    fish(&mut w, 1, 1, |u| u.mover.only_underwater = true);
    assert!(w.remove(1032));
    let mut seen = None;
    Sim::new(b"").step(&mut w, 67, |w, _, _| _ = seen.get_or_insert(crated(w, 1)));
    assert_eq!(seen, Some(true));
}
