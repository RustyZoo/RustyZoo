//! The last steps into a building (goals 11.3.4): 0x66 ends on the tile before the entrance tile,
//! 0x67 walks the last tile, and every start of the chain is forced.

use super::*;

/// The tile of the entrance the guest holds.
fn entrance(w: &World) -> (i32, i32) {
    let (x, y) = guest(w).entrance;
    (x.div_euclid(64), y.div_euclid(64))
}

fn tile(w: &World) -> (i32, i32) {
    let c = spot(w);
    (c.0.div_euclid(64), c.1.div_euclid(64))
}

fn distance(a: (i32, i32), b: (i32, i32)) -> i32 {
    (a.0 - b.0).abs().max((a.1 - b.1).abs())
}

/// One step at a time until the task is `t`; at most 600 steps.
fn until_task(s: &mut Sim, cat: &Catalogue, w: &mut World, money: &mut Money, t: u8) {
    for _ in 0..600 {
        if task(w) == t {
            return;
        }
        run(s, cat, w, money, 1, "never");
    }
    panic!("task {t} not reached, at {}", task(w));
}

/// A guest that comes to rest (need `energy`), four tiles from a free bench: its walk is cut at once.
fn resting() -> (Catalogue, World) {
    let (cat, mut w) = (types(), zoo_of(Some("bench")));
    if let Part::Guest(g) = &mut w.units.get_mut(1).unwrap().part {
        (g.countdowns, g.saw_animal) = ([1000; 11], 1000);
    }
    with_cx(&cat, &mut w, |cx| cx.seek("energy"));
    (cat, w)
}

#[test]
fn the_walk_to_a_bench_ends_a_tile_short_and_the_last_tile_is_walked_on_its_own() {
    let ((cat, mut w), mut money) = (resting(), Money::default());
    let mut s = game();
    until_task(&mut s, &cat, &mut w, &mut money, GO);
    let door = entrance(&w);
    until_task(&mut s, &cat, &mut w, &mut money, ENTRANCE);
    // 0x66 ended on the tile before the entrance tile.
    assert_eq!(distance(tile(&w), door), 1, "{:?} {door:?}", tile(&w));
    // 0x67 lasts until the guest is on the entrance tile, then 0x68 starts.
    until_task(&mut s, &cat, &mut w, &mut money, ENTER_BUILDING);
    assert_eq!(tile(&w), door);
    // The guest moves within a few steps of the 0x68 decide.
    let from = spot(&w);
    run(&mut s, &cat, &mut w, &mut money, 6, "never");
    assert_ne!((spot(&w).0, spot(&w).1), (from.0, from.1));
}

#[test]
fn a_guest_on_the_entrance_tile_is_done_with_both_walks_at_once_and_enters_without_waiting() {
    let (cat, mut w, mut money) = (types(), zoo_with(true), Money::default());
    let mut s = game();
    holding(&mut w);
    // Find the entrance, then stand on it.
    until_task(&mut s, &cat, &mut w, &mut money, GO);
    let door = entrance(&w);
    let at = w.find(1).unwrap();
    w.place_unit(at, (door.0 * 64 + 32, door.1 * 64 + 32, 0), 0);
    let mut seen = vec![];
    for _ in 0..40 {
        run(&mut s, &cat, &mut w, &mut money, 1, "never");
        if seen.last() != Some(&task(&w)) {
            seen.push(task(&w));
        }
        if task(&w) == ENTER_BUILDING {
            break;
        }
    }
    assert_eq!(seen.last(), Some(&ENTER_BUILDING), "{seen:?}");
    let from = spot(&w);
    run(&mut s, &cat, &mut w, &mut money, 6, "never");
    assert_ne!((spot(&w).0, spot(&w).1), (from.0, from.1));
}

#[test]
fn a_bench_taken_while_the_guest_walks_refuses_it_before_the_entrance_tile_and_sends_nobody_out() {
    let ((cat, mut w), mut money) = (resting(), Money::default());
    let mut s = game();
    until_task(&mut s, &cat, &mut w, &mut money, GO);
    let door = entrance(&w);
    // Another guest sits in the only seat.
    let kind = with_cx(&cat, &mut w, |cx| cx.building(9).unwrap().1);
    let live = w.units.buildings.entry(9);
    live.or_insert_with(|| crate::building::Live::new(&kind))
        .users
        .push((2, 0, 0));
    for _ in 0..600 {
        assert_ne!(task(&w), EXIT_BUILDING);
        if task(&w) != GO {
            break;
        }
        run(&mut s, &cat, &mut w, &mut money, 1, "never");
    }
    assert_ne!(task(&w), GO);
    assert!(thoughts(&w).contains(&10243), "{:?}", thoughts(&w));
    assert_eq!(distance(tile(&w), door), 1, "{:?} {door:?}", tile(&w));
    run(&mut s, &cat, &mut w, &mut money, 20, "never");
    assert_ne!(task(&w), EXIT_BUILDING);
}

/// Starts a `bWalk` that cannot be interrupted.
fn busy(cx: &mut Cx) {
    let mut rng = Rng::default();
    let env = crate::goal::Env {
        data: cx.data,
        unit: &cx.world.zoo.entities[0],
        rng: &mut rng,
    };
    let (anim, runner) = (&mut cx.unit.animation, &mut cx.unit.runner);
    assert!(runner.start(anim, &env, "bWalk", false, false, true));
}

#[test]
fn every_start_of_the_building_chain_replaces_a_set_that_cannot_be_interrupted() {
    let (cat, mut w) = (types(), zoo_with(true));
    // 0x68 and 0x67 decide, then 0x69: the walk replaces a running `bWalk` that is not
    // interruptible.
    for step in 0..3 {
        with_cx(&cat, &mut w, |cx| {
            cx.clear_goal();
            cx.set_task([ENTRANCE, ENTER_BUILDING, EXIT_BUILDING][step], 1, 9, None);
            cx.guest().unwrap().building = 9;
            cx.guest().unwrap().slot = 0;
            cx.guest().unwrap().entrance = (5 * 64 + 16, 4 * 64 + 16);
            busy(cx);
            match step {
                0 => cx.entrance_decide(),
                1 => cx.enter_decide(),
                _ => cx.exit_decide(),
            }
            assert!(
                cx.record().target.tile.is_some(),
                "step {step}: the walk was refused"
            );
        });
    }
}

#[test]
fn an_eater_is_in_the_entrance_walk_within_two_updates_at_its_starting_tile_and_walks_the_whole_way()
 {
    let (cat, mut w, mut money) = (types(), zoo_with(true), Money::default());
    let mut s = game();
    holding(&mut w);
    with_cx(&cat, &mut w, |cx| cx.set_task(crate::goal::EAT, 4, 0, None));
    let start = tile(&w);
    let mut seen = vec![];
    for _ in 0..30 {
        run(&mut s, &cat, &mut w, &mut money, 1, "never");
        if seen.last() != Some(&task(&w)) {
            seen.push(task(&w));
        }
        if task(&w) == ENTRANCE {
            break;
        }
    }
    assert_eq!(seen.last(), Some(&ENTRANCE), "{seen:?}");
    assert_eq!(tile(&w), start);
    // The last walk goes to the entrance tile itself, in one piece.
    until_task(&mut s, &cat, &mut w, &mut money, ENTER_BUILDING);
    assert_eq!(tile(&w), entrance(&w));
}
