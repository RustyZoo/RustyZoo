//! A guest that walks somewhere takes a building whose entrance is the very tile it is on
//! (pathfinding 3.1 point 4, guest buildings 6.2 point 3): the walk it was on ends there.

use super::*;
use crate::goal::HABITAT;

/// Guest 1, with litter in hand, `steps` steps after it set out from (2, 6) to (8, 6), past the
/// entrance tile (5, 6) of the building 12 of type `name` at (5, 5).
fn walking(cat: &Catalogue, name: &str, steps: usize) -> (World, Sim, Money) {
    let mut w = world_with((10, 10), |zoo| {
        zoo.entities
            .push(entity("guests", "man", 1, centre((2, 6)), 0));
        zoo.entities
            .push(entity("building", name, 12, centre((5, 5)), 4));
    });
    if let Part::Guest(g) = &mut w.units.get_mut(1).unwrap().part {
        (g.countdowns, g.saw_animal) = ([1000; 11], 1000);
    }
    give_litter(&mut w);
    let (mut s, mut money) = (game(), Money::default());
    with_cx(cat, &mut w, |cx| {
        assert!(cx.path_to(68, false) && cx.start_walk(false, false, true));
        cx.set_task(HABITAT, 0, 0, Some(68));
    });
    run(&mut s, cat, &mut w, &mut money, steps, "never");
    (w, s, money)
}

/// The same at its last step on the entrance tile: the next one takes it to (6, 6).
fn passing(cat: &Catalogue, name: &str) -> (World, Sim, Money) {
    let steps = (1..600).find(|&n| tile(&walking(cat, name, n).0) == (6, 6));
    let game = walking(cat, name, steps.unwrap() - 1);
    assert_eq!(tile(&game.0), (5, 6));
    game
}

fn tile(w: &World) -> (i32, i32) {
    let at = w.find(1).unwrap();
    let c = w.zoo.entities[at].common.as_ref().unwrap();
    (c.x.div_euclid(64), c.y.div_euclid(64))
}

#[test]
fn a_guest_that_passes_the_entrance_of_a_trash_can_stops_and_uses_it() {
    let cat = types();
    let (mut w, mut s, mut money) = passing(&cat, "can");
    with_cx(&cat, &mut w, |cx| cx.seek_trash());
    let log = run(&mut s, &cat, &mut w, &mut money, 60, "use");
    assert_eq!(log, ["use 12 1"]);
    assert_eq!((tile(&w), guest(&w).items[4]), ((5, 6), None));
}

#[test]
fn a_guest_that_passes_the_door_of_a_restroom_it_needs_goes_in() {
    let cat = types();
    let (mut w, mut s, mut money) = passing(&cat, "restroom");
    if let Part::Guest(g) = &mut w.units.get_mut(1).unwrap().part {
        g.values[BATHROOM] = 80;
    }
    with_cx(&cat, &mut w, |cx| cx.seek("bathroom"));
    let log = run(&mut s, &cat, &mut w, &mut money, 200, "use");
    assert_eq!(log, ["use 12 1"]);
    assert_eq!(tile(&w), (5, 5));
}
