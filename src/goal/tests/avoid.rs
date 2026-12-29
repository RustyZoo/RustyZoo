//! Fright and the avoid task on a 20 by 20 map: a path along y = 10 with the guest on it at
//! (10, 10), a keeper at (10, 12), a pen of fences round (2, 2) to (4, 4) and one animal.

use super::*;
use crate::animal::Animal;
use crate::entity::EntityType;
use crate::fixtures;
use crate::guest::Guest;
use crate::unit::Staff;

const GUEST: u32 = 1;
const KEEPER: u32 = 2;
const BEAST: u32 = 50;

fn ty(class: &'static str, name: &str, sub: &str, id: i32, text: &str) -> EntityType {
    EntityType {
        name_id: id,
        ..fixtures::ty(class, name, sub, text)
    }
}

/// A lion eats men, a trex keepers; the man's keys take `man` in addition.
fn cat(man: &str) -> Catalogue {
    let mut cat = Catalogue::default();
    let guest = format!("[Global]\nDefaultSubtype=man\n[man/Characteristics/Integers]\n{man}\n");
    cat.push(ty("guests", "man", "", 9503, &guest));
    let lion = "[m/Characteristics/Integers]\ncPrey=9503\n";
    cat.push(ty("animals", "lion", "m", 5006, lion));
    let trex = "[m/Characteristics/Integers]\ncPrey=9500\n";
    cat.push(ty("animals", "trex", "m", 7001, trex));
    cat.push(ty(
        "keeper",
        "keeper",
        "m",
        9500,
        "[m/Characteristics/Integers]\n",
    ));
    cat
}

/// The map with the animal of type `kind` at `beast`, loose when `escaped`, and the guest at
/// `guest`; every countdown far from firing.
fn zoo(kind: &str, beast: (i32, i32), escaped: bool, guest: (i32, i32)) -> World {
    pen(kind, beast, escaped, guest, false)
}

/// [`zoo`] with a tank in place of the land exhibit when `tank`.
fn pen(kind: &str, beast: (i32, i32), escaped: bool, guest: (i32, i32), tank: bool) -> World {
    let mut w = world((20, 20), |_, e| {
        for i in 0..3 {
            for (tile, d) in [
                ((2 + i, 2), 0),
                ((2 + i, 4), 4),
                ((2, 2 + i), 6),
                ((4, 2 + i), 2),
            ] {
                let id = 100 + e.len() as u32;
                if tank {
                    let side = [(32, 0), (63, 32), (32, 63), (0, 32)][d as usize / 2];
                    let at = (tile.0 * 64 + side.0, tile.1 * 64 + side.1);
                    e.push(entity("tankwall", "iron", id, at, d));
                } else {
                    e.push(entity("fences", "", id, centre(tile), d));
                }
            }
        }
        for x in 0..20 {
            e.push(entity("paths", "stone", 300 + x as u32, centre((x, 10)), 0));
        }
        e.push(entity("guests", "man", GUEST, centre(guest), 0));
        let mut keeper = entity("keeper", "keeper", KEEPER, centre((10, 12)), 0);
        keeper.subtype = "m".into();
        e.push(keeper);
        let mut a = entity("animals", kind, BEAST, centre(beast), 0);
        a.subtype = "m".into();
        e.push(a);
    });
    w.units.get_mut(BEAST).unwrap().part = Part::Animal(Animal {
        escaped,
        ..Animal::default()
    });
    if escaped {
        w.units.escapes.push(BEAST);
    }
    w.units.get_mut(GUEST).unwrap().part = Part::Guest(Guest {
        countdowns: [1000; 11],
        saw_animal: 1000,
        ..Guest::default()
    });
    w.units.get_mut(KEEPER).unwrap().part = Part::Staff(Staff {
        chase: 1000,
        ..Staff::default()
    });
    w
}

fn sets() -> Sets {
    Sets::new(&[
        ("bWalk", &["fWalk(0,0)"]),
        ("bRunFromPredator", &["fWalk(0,0)"]),
    ])
}

/// Runs `f` on the goal context of unit `id` with the types of `cat`; `removed` asked to go.
fn with<R>(
    w: &mut World,
    cat: &Catalogue,
    id: u32,
    removed: &[u32],
    f: impl FnOnce(&mut Cx) -> R,
) -> R {
    with_data(w, cat, id, removed, &sets(), f)
}

fn with_data<R>(
    w: &mut World,
    cat: &Catalogue,
    id: u32,
    removed: &[u32],
    data: &Sets,
    f: impl FnOnce(&mut Cx) -> R,
) -> R {
    let mut u = w.units.get(id).unwrap().clone();
    let at = w.find(id).unwrap();
    let (mut rng, events, mut removals) = (Rng::default(), Events::default(), removed.to_vec());
    let mut ctx = Ctx {
        rng: &mut rng,
        events: &events,
        removals: &mut removals,
        step: 67,
        cat,
    };
    let mut cx = Cx {
        unit: &mut u,
        world: w,
        ctx: &mut ctx,
        at,
        data,
    };
    let r = f(&mut cx);
    *w.units.get_mut(id).unwrap() = u;
    r
}

/// The status checks of unit `id`.
fn checks(w: &mut World, cat: &Catalogue, id: u32) {
    with(w, cat, id, &[], |cx| {
        let (unit, world, at) = (&mut *cx.unit, &mut *cx.world, cx.at);
        crate::guest::checks(unit, world, cx.ctx, at, cx.data);
        crate::staff::checks(unit, world, cx.ctx, at, cx.data);
    });
}

fn guest(w: &mut World) -> &mut Guest {
    match &mut w.units.get_mut(GUEST).unwrap().part {
        Part::Guest(g) => g,
        _ => unreachable!(),
    }
}

/// The guest's chase countdown fires at its next status tick.
fn chase_due(w: &mut World) {
    guest(w).countdowns[6] = 0;
}

#[test]
fn a_guest_that_sees_a_loose_man_eater_is_afraid_and_thinks_of_it() {
    let cat = cat("");
    let mut w = zoo("lion", (13, 10), true, (10, 10));
    chase_due(&mut w);
    guest(&mut w).leave = true;
    checks(&mut w, &cat, GUEST);
    let u = w.units.get(GUEST).unwrap();
    assert!(u.afraid && u.frightened);
    // The leave flag goes, happiness falls by the built-in -20 and the saw-animal countdown restarts.
    let g = guest(&mut w).clone();
    assert_eq!((g.leave, g.pending[0], g.saw_animal), (false, -20, 19));
    let t = w.units.thoughts.of(GUEST)[0];
    assert_eq!((t.text, t.object), (10245, Some(BEAST)));
    // None in sight: the frightened flag goes down, the afraid one stays.
    let mut w2 = zoo("lion", (16, 10), true, (10, 10));
    w2.units.get_mut(GUEST).unwrap().frightened = true;
    chase_due(&mut w2);
    checks(&mut w2, &cat, GUEST);
    assert!(!w2.units.get(GUEST).unwrap().frightened);
    // An avoiding guest does not look.
    let mut w3 = zoo("lion", (13, 10), true, (10, 10));
    w3.units.get_mut(GUEST).unwrap().goal.record.task = AVOID;
    chase_due(&mut w3);
    checks(&mut w3, &cat, GUEST);
    assert!(!w3.units.get(GUEST).unwrap().frightened);
}

#[test]
fn in_an_exhibit_the_thought_is_about_no_animal_and_the_change_is_the_types() {
    for (key, change) in [
        ("", -20),
        ("cEscapedAnimalChange=0", 0),
        ("cEscapedAnimalChange=-5000", -5000),
        ("cEscapedAnimalChange=2147483647", i32::MAX),
    ] {
        let mut w = zoo("lion", (4, 4), false, (2, 2));
        chase_due(&mut w);
        guest(&mut w).pending[0] = 5;
        checks(&mut w, &cat(key), GUEST);
        assert_eq!(guest(&mut w).pending[0], change.saturating_add(5), "{key}");
        let t = w.units.thoughts.of(GUEST)[0];
        assert_eq!((t.text, t.object), (10248, None));
    }
}

#[test]
fn an_afraid_guest_calms_down_when_nothing_is_loose_and_walks_on() {
    let cat = cat("");
    // On the grounds any loose animal keeps it afraid, a harmless one too.
    let mut w = zoo("trex", (19, 19), true, (10, 10));
    w.units.get_mut(GUEST).unwrap().afraid = true;
    guest(&mut w).saw_animal = 0;
    checks(&mut w, &cat, GUEST);
    assert!(w.units.get(GUEST).unwrap().afraid);
    assert_eq!(guest(&mut w).saw_animal, 19);
    let mut w = zoo("lion", (13, 10), false, (10, 10));
    let u = w.units.get_mut(GUEST).unwrap();
    (u.afraid, u.moving, u.destination) = (true, true, Some((200, 672, 0)));
    guest(&mut w).saw_animal = 0;
    checks(&mut w, &cat, GUEST);
    let u = w.units.get(GUEST).unwrap();
    assert!(!u.afraid);
    assert_eq!(u.runner.top(), Some("bWalk"));
}

#[test]
fn a_frightened_guest_avoids_its_predator_and_runs_away_from_it() {
    let cat = cat("");
    let mut w = zoo("lion", (13, 10), true, (10, 10));
    w.units.get_mut(GUEST).unwrap().frightened = true;
    guest(&mut w).leave = true;
    with(&mut w, &cat, GUEST, &[], |cx| {
        assert!(cx.fright_ladder(NONE));
        let r = cx.record().clone();
        assert_eq!((r.task, r.mode, r.target.id), (AVOID, 3, BEAST));
        assert_eq!(cx.unit.predator, BEAST);
        assert!(cx.unit.mover.emergency);
        // Away from the lion, west: the path tile on the ring of 7 at (3, 10).
        cx.avoid_decide();
        assert_eq!(cx.record().target.tile, Some(10 * 20 + 3));
        assert_eq!(cx.unit.runner.top(), Some("bRunFromPredator"));
        // Still in sight: the avoid goes on.
        cx.avoid_check_done();
        assert_eq!(cx.record().task, AVOID);
    });
    assert!(!guest(&mut w).leave);
    // The lion gone, the avoid ends and the guest leaves the zoo.
    with(&mut w, &cat, GUEST, &[BEAST], |cx| {
        cx.avoid_check_done();
        assert_eq!(cx.record().task, NONE);
        assert!(!cx.unit.frightened && cx.unit.predator == 0 && !cx.unit.mover.emergency);
    });
    assert!(guest(&mut w).leave);
    // With nothing in sight the flag goes down and nothing else happens.
    let mut w = zoo("lion", (13, 10), false, (10, 10));
    w.units.get_mut(GUEST).unwrap().frightened = true;
    with(&mut w, &cat, GUEST, &[], |cx| {
        assert!(cx.fright_ladder(NONE));
        assert!(!cx.unit.frightened && cx.record().task == NONE);
    });
}

#[test]
fn a_frightened_guest_dropped_in_water_runs_with_the_water_set() {
    let cat = cat("");
    let mut w = zoo("lion", (13, 10), true, (10, 10));
    w.set_water(vec![false, true]);
    w.zoo.tiles[10 * 20 + 10].terrain = 1;
    w.units.get_mut(GUEST).unwrap().frightened = true;
    let data = Sets::new(&[
        ("bWalk", &["fWalk(0,0)"]),
        ("bRunFromPredator", &["fPlaySetTerrain(bLand,bWater)"]),
        ("bLand", &["fPlay(walk)"]),
        ("bWater", &["fPlay(a)"]),
    ]);
    with_data(&mut w, &cat, GUEST, &[], &data, |cx| {
        assert!(!cx.unit.mover.swims && cx.unit.tank == 0);
        assert!(
            crate::unit::swim::wet(cx.world, cx.at) && cx.world.tank_at(10 * 20 + 10).is_none()
        );
        assert!(cx.fright_ladder(NONE));
        cx.avoid_decide();
        assert_eq!(cx.unit.runner.top(), Some("bRunFromPredator"));
        // The unit's turn: the nesting call reads the tile, then the set runs.
        crate::unit::swim::nesting(cx.unit, cx.world, cx.at);
        let (unit, mut rng) = (&cx.world.zoo.entities[cx.at], Rng::default());
        let mut env = crate::behaviour::Env {
            data: cx.data,
            unit,
            rng: &mut rng,
        };
        for _ in 0..3 {
            let timing = |n: &str| cx.data.timing(unit, n);
            cx.unit.animation.advance(100, &timing);
            cx.unit
                .runner
                .step(&mut cx.unit.animation, &mut env, Some(0));
        }
        assert_eq!(cx.unit.animation.name, "a");
    });
}

#[test]
fn a_guest_that_fled_into_a_tank_leaves_it_at_the_end_of_a_leg() {
    let cat = cat("");
    let mut w = pen("lion", (4, 4), false, (3, 3), true);
    assert!(w.tank_at(3 * 20 + 3).is_some());
    with(&mut w, &cat, GUEST, &[], |cx| {
        cx.set_task(AVOID, 3, BEAST, Some(3 * 20 + 3));
        cx.unit.predator = BEAST;
        cx.avoid_check_done();
        assert_eq!(cx.record().task, EXIT_TANK);
        assert_eq!(cx.world.units.thoughts.of(GUEST)[0].text, 10568);
    });
}

#[test]
fn a_guest_that_fled_into_a_land_exhibit_carries_on_at_the_end_of_a_leg() {
    let cat = cat("");
    let mut w = zoo("lion", (4, 4), false, (3, 3));
    assert!(w.tank_at(3 * 20 + 3).is_none() && w.exhibits().list().len() == 1);
    with(&mut w, &cat, GUEST, &[], |cx| {
        cx.set_task(AVOID, 3, BEAST, Some(3 * 20 + 3));
        cx.unit.predator = BEAST;
        cx.avoid_check_done();
        assert_ne!(cx.record().task, EXIT_TANK);
        assert!(cx.world.units.thoughts.of(GUEST).is_empty());
    });
}

#[test]
fn the_flee_path_with_a_radius_of_zero_negative_or_huge() {
    for radius in [Some(0), Some(-7), Some(i32::MAX), None] {
        let mut cat = cat("");
        cat.predator_radius = radius;
        let mut w = zoo("lion", (13, 10), true, (10, 10));
        with(&mut w, &cat, GUEST, &[], |cx| {
            cx.set_task(AVOID, 3, BEAST, None);
            cx.avoid_decide();
            // Below a ring of 1 the guest walks at random; the walk always finds a place here.
            assert!(cx.record().target.tile.is_some(), "{radius:?}");
        });
    }
}

#[test]
fn a_keeper_sees_a_beast_that_preys_on_keepers_and_avoids_it() {
    let cat = cat("");
    let mut w = zoo("trex", (12, 12), true, (10, 10));
    let due = |w: &mut World| {
        if let Part::Staff(s) = &mut w.units.get_mut(KEEPER).unwrap().part {
            s.chase = 0;
        }
    };
    due(&mut w);
    checks(&mut w, &cat, KEEPER);
    assert!(w.units.get(KEEPER).unwrap().frightened);
    // The counter restarts at `cChaseCheck` - 1 (2 when the type has none).
    assert!(matches!(&w.units.get(KEEPER).unwrap().part, Part::Staff(s) if s.chase == 1));
    with(&mut w, &cat, KEEPER, &[], |cx| {
        cx.keeper_ladder(DUTIES, false);
        let r = cx.record().clone();
        assert_eq!(
            (r.task, r.mode, r.target.id, cx.unit.predator),
            (AVOID, 3, BEAST, BEAST)
        );
        assert!(!cx.unit.frightened);
    });
    // A lion does not frighten him.
    let mut w = zoo("lion", (12, 12), true, (10, 10));
    due(&mut w);
    checks(&mut w, &cat, KEEPER);
    assert!(!w.units.get(KEEPER).unwrap().frightened);
}

#[test]
fn the_staff_chase_counter_restarts_at_the_types_period() {
    for (key, next) in [
        ("", 1),
        ("cChaseCheck=0", -1),
        ("cChaseCheck=-5", -6),
        ("cChaseCheck=99999999999", i32::MAX - 1),
    ] {
        let mut cat = Catalogue::default();
        let keeper = format!("[m/Characteristics/Integers]\n{key}\n");
        cat.push(ty("keeper", "keeper", "m", 9500, &keeper));
        let mut w = zoo("lion", (12, 12), true, (10, 10));
        if let Part::Staff(s) = &mut w.units.get_mut(KEEPER).unwrap().part {
            s.chase = 0;
        }
        checks(&mut w, &cat, KEEPER);
        let chase = match &w.units.get(KEEPER).unwrap().part {
            Part::Staff(s) => s.chase,
            _ => unreachable!(),
        };
        assert_eq!(chase, next, "{key}");
    }
}

#[test]
fn a_frightened_guest_does_not_take_the_leave_task_and_an_afraid_one_runs_out() {
    let cat = cat("");
    let mut w = zoo("lion", (19, 19), false, (10, 10));
    let u = w.units.get_mut(GUEST).unwrap();
    (u.afraid, u.frightened) = (true, true);
    guest(&mut w).leave = true;
    with(&mut w, &cat, GUEST, &[], |cx| {
        assert!(!cx.leave_ladder());
        cx.unit.frightened = false;
        assert!(cx.leave_ladder());
        assert_eq!(cx.record().task, LEAVE);
        assert!(cx.leave_init());
        cx.unit.frightened = true;
        cx.leave_decide();
        assert!(!cx.unit.frightened && cx.unit.mover.emergency);
        assert_eq!(cx.unit.runner.top(), Some("bRunFromPredator"));
    });
    assert_eq!(w.units.thoughts.of(GUEST)[0].text, 10247);
}

#[test]
fn an_afraid_guest_looks_for_the_way_out_at_the_normal_cost() {
    let cat = cat("");
    // The entrance ends a path that bends: at the normal cost the way follows it, at the
    // emergency cost the grass would be cut across.
    let road = [
        (10, 10),
        (11, 10),
        (12, 10),
        (13, 10),
        (14, 10),
        (14, 9),
        (14, 8),
        (14, 7),
    ];
    let out = |entrance: (u32, u32)| {
        let mut w = zoo("lion", (19, 19), false, (10, 10));
        for (i, t) in road.iter().enumerate().skip(1) {
            w.zoo
                .entities
                .push(entity("paths", "stone", 400 + i as u32, centre(*t), 0));
        }
        w.zoo.entrance = entrance;
        w.units.get_mut(GUEST).unwrap().afraid = true;
        guest(&mut w).leave = true;
        w
    };
    let mut w = out((14, 7));
    with(&mut w, &cat, GUEST, &[], |cx| {
        cx.unit.mover.emergency = true;
        cx.leave_decide();
        let on_road = |t: &usize| road.contains(&((*t % 20) as i32, (*t / 20) as i32));
        assert!(!cx.unit.path.is_empty() && cx.unit.path.iter().all(on_road));
        // Then the guest runs at the emergency cost.
        assert!(cx.unit.mover.emergency);
        assert_eq!(cx.unit.runner.top(), Some("bRunFromPredator"));
    });
    // Without an entrance nothing is written.
    let mut w = out((u32::MAX, u32::MAX));
    with(&mut w, &cat, GUEST, &[], |cx| {
        cx.unit.mover.emergency = false;
        cx.leave_decide();
        assert!(!cx.unit.mover.emergency);
    });
}

#[test]
fn a_frightened_guest_in_a_tank_is_calmed_and_sent_out() {
    let cat = cat("");
    let mut w = pen("lion", (4, 4), true, (3, 3), true);
    w.units.get_mut(GUEST).unwrap().frightened = true;
    with(&mut w, &cat, GUEST, &[], |cx| {
        assert!(cx.exit_ladder());
        assert!(!cx.unit.frightened);
        assert_eq!(cx.record().task, 127);
    });
}

#[test]
fn a_frightened_guest_in_a_land_exhibit_avoids_its_predator_and_is_not_sent_out() {
    let cat = cat("");
    let mut w = zoo("lion", (4, 4), true, (3, 3));
    w.units.get_mut(GUEST).unwrap().frightened = true;
    with(&mut w, &cat, GUEST, &[], |cx| {
        assert!(!cx.exit_ladder());
        assert!(cx.fright_ladder(NONE));
        assert_eq!(cx.record().task, AVOID);
        assert!(cx.unit.frightened);
        assert!(cx.world.units.thoughts.of(GUEST).is_empty());
    });
}

#[test]
fn a_keeper_leaves_a_tank_but_not_a_land_exhibit_as_before() {
    let cat = cat("");
    for (tank, exits) in [(true, true), (false, false)] {
        let mut w = pen("lion", (4, 4), false, (10, 10), tank);
        let at = w.find(KEEPER).unwrap();
        let c = w.zoo.entities[at].common.as_mut().unwrap();
        (c.x, c.y) = centre((3, 3));
        with(&mut w, &cat, KEEPER, &[], |cx| {
            cx.keeper_ladder(NONE, false);
            assert_eq!(cx.record().task == EXIT_TANK, exits, "tank {tank}");
        });
    }
}

#[test]
fn a_guest_dropped_in_a_tank_stops_everything_before_exiting() {
    let cat = cat("");
    let mut w = pen("lion", (4, 4), true, (3, 3), true);
    let u = w.units.get_mut(GUEST).unwrap();
    u.path = vec![23, 24];
    (u.speed, u.moving, u.walking) = (3, true, true);
    u.runner.queue("bPending", true, true);
    u.goal.record.task = 100;
    u.mover.emergency = true;
    with(&mut w, &cat, GUEST, &[], |cx| {
        assert!(cx.exit_ladder());
        assert!(cx.unit.path.is_empty());
        assert_eq!(
            (cx.unit.speed, cx.unit.moving, cx.unit.walking),
            (0, false, false)
        );
        assert_eq!(cx.unit.runner.queued(), None);
        assert!(!cx.unit.mover.emergency);
        assert_eq!(cx.record().task, 127);
    });
}

#[test]
fn the_flee_ring_is_32_bit_arithmetic() {
    let mut cat = cat("");
    let run = |cat: &Catalogue, lion: i32| {
        let mut w = zoo("lion", (lion, 10), true, (10, 10));
        w.units.get_mut(GUEST).unwrap().frightened = true;
        with(&mut w, cat, GUEST, &[], |cx| {
            assert!(cx.fright_ladder(NONE));
            assert_eq!(cx.record().task, AVOID);
            cx.avoid_decide();
            cx.record().target.tile
        })
    };
    assert_eq!(run(&cat, 13), Some(10 * 20 + 3));
    // A radius of i32::MAX - 1 sees a lion next door (4 > 1) but its ring R wraps to a negative
    // one: no ring holds a tile and the guest walks at random.
    cat.predator_radius = Some(i32::MAX - 1);
    assert_eq!(run(&cat, 11), Some(10 * 20 + 7));
    // So does a negative ring.
    cat.predator_radius = Some(-5);
    assert_eq!(run(&cat, 13), Some(10 * 20 + 7));
}

#[test]
fn a_caught_guest_in_a_building_task_avoids_with_the_emergency_cost_and_a_loaded_word_goes() {
    let cat = cat("");
    let mut w = zoo("lion", (13, 10), true, (10, 10));
    let u = w.units.get_mut(GUEST).unwrap();
    (u.caught, u.mover.word) = (true, Some(3));
    with(&mut w, &cat, GUEST, &[], |cx| {
        cx.set_task(ENTER_BUILDING, 3, 0, None);
        assert!(cx.caught_ladder(ENTER_BUILDING));
        let r = cx.record().clone();
        assert_eq!((r.task, r.mode, r.target.id), (AVOID, 3, BEAST));
        assert_eq!(cx.unit.predator, BEAST);
        assert!(cx.unit.mover.emergency && cx.unit.mover.word.is_none());
        assert_eq!(cx.unit.mover.cost_word(), cx.unit.mover.emergency_cost);
        // Already avoiding: nothing more.
        assert!(!cx.caught_ladder(AVOID));
    });
    // Not caught: nothing.
    let mut w = zoo("lion", (13, 10), true, (10, 10));
    with(&mut w, &cat, GUEST, &[], |cx| {
        assert!(!cx.caught_ladder(NONE))
    });
}

#[test]
fn stopping_everything_puts_back_the_cost_of_a_guest_over_a_loaded_word() {
    let mut w = zoo("lion", (13, 10), false, (10, 10));
    let u = w.units.get_mut(GUEST).unwrap();
    (u.mover.word, u.mover.emergency) = (Some(3), true);
    crate::goal::stop_all(u);
    assert_eq!((u.mover.word, u.mover.emergency), (None, false));
}

#[test]
fn pushing_a_guest_out_of_its_building_puts_back_the_cost_over_a_loaded_word() {
    let mut w = zoo("lion", (13, 10), false, (10, 10));
    let u = w.units.get_mut(GUEST).unwrap();
    (u.mover.word, u.mover.emergency) = (Some(3), true);
    crate::goal::stop_use(u);
    assert_eq!((u.mover.word, u.mover.emergency), (None, false));
}

#[test]
fn the_trash_check_costs_happiness_only_under_litter_in_the_enhanced_build() {
    // Guests 6.8, #318: two pieces lie on the guest's tile; the original always charges -10, the
    // enhanced build only from `cTrashInTileThreshold` pieces (shipped 4).
    for (key, charged) in [
        ("", false),
        ("cTrashInTileThreshold=3", false),
        ("cTrashInTileThreshold=2", true),
        ("cTrashInTileThreshold=1", true),
        ("cTrashInTileThreshold=0", true),
        ("cTrashInTileThreshold=-5", true),
        ("cTrashInTileThreshold=2147483647", false),
    ] {
        for fixes in [false, true] {
            let mut w = zoo("lion", (4, 4), false, (10, 10));
            w.fixes = fixes;
            for (id, (dx, dy)) in [(900, (16, 16)), (901, (48, 48))] {
                let mut piece = entity("objects", "other", id, (10 * 64 + dx, 10 * 64 + dy), 0);
                piece.subtype = "trash".into();
                let shape = crate::unit::testing::shape(&piece);
                assert!(w.add(piece, shape).is_some());
            }
            guest(&mut w).countdowns[7] = 0;
            checks(&mut w, &cat(key), GUEST);
            let want = if charged || !fixes { -10 } else { 0 };
            assert_eq!(guest(&mut w).pending[0], want, "{key} {fixes}");
        }
    }
}
