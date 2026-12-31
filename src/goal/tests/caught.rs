//! The end of the catch of a guest (animals 21.7): its caught set ends with `fShowPredator`, which
//! lets a man-eater eat the guest, lets the hunter go and frees the guest.

use super::chase::{ALLO, GUEST, animal, on_with, record, step, unit_of, zoo};
use super::*;
use crate::unit::{Hooks, Standard};

/// The catch sets of a guest and a hunter, the guest's ending with the call.
fn sets() -> Sets {
    let hold: &[&str] = &["fKeepControl()", "fKeepControl()"];
    Sets::new(&[
        ("bWalk", &["fWalk(0,0)"]),
        ("bCaughtGuest", hold),
        ("bCaughtBy", &["fPlay(a)", "fShowPredator()"]),
    ])
}

/// A `hunter` (`allo`, or `orca` that eats men) at (10, 10) catches the guest and keeps hold.
fn catch(hunter: &str) -> World {
    let mut w = zoo(&[(ALLO, hunter, (10, 10))]);
    w.units.get_mut(ALLO).unwrap().goal.record.target.id = GUEST;
    animal(&mut w, ALLO).prey = GUEST;
    on_with(sets(), &mut w, ALLO, &[], |cx| cx.hunt_complete());
    assert!(unit_of(&w, GUEST).held && unit_of(&w, ALLO).held);
    w
}

/// The guest's behaviour runs `n` steps; the ids asked to be removed.
fn run(w: &mut World, n: usize) -> Vec<u32> {
    let (cat, data) = (chase_cat(), sets());
    let (mut rng, events, mut removals) = (Rng::default(), Events::default(), Vec::new());
    let at = w.find(GUEST).unwrap();
    for _ in 0..n {
        let mut unit = w.units.get(GUEST).unwrap().clone();
        let mut ctx = Ctx {
            rng: &mut rng,
            events: &events,
            removals: &mut removals,
            step: 67,
            cat: &cat,
        };
        Standard { data: &data }.behaviour(&mut unit, w, &mut ctx, at);
        *w.units.get_mut(GUEST).unwrap() = unit;
    }
    removals
}

fn chase_cat() -> Catalogue {
    super::chase::cat()
}

#[test]
fn a_man_eater_eats_the_guest_at_the_end_of_its_caught_set_and_lets_go() {
    let mut w = catch("orca");
    assert!(run(&mut w, 1).is_empty(), "eaten at the end of the set, not at the catch");
    let removed = run(&mut w, 8);
    assert_eq!(removed, [GUEST]);
    let g = unit_of(&w, GUEST);
    assert!(!g.held && g.predator == 0);
    assert!(w.units.take_messages().is_empty(), "no message for a guest");
    let a = animal(&mut w, ALLO).clone();
    assert!(!unit_of(&w, ALLO).held && !a.caught_prey && a.prey == 0);
    assert_eq!(record(&w, ALLO).0, NONE);
}

#[test]
fn another_hunter_lets_the_guest_go_and_he_walks_again() {
    let mut w = catch("allo");
    assert!(run(&mut w, 8).is_empty(), "nobody eats him");
    let g = unit_of(&w, GUEST);
    assert!(!g.held && g.predator == 0);
    let a = animal(&mut w, ALLO).clone();
    assert!(!unit_of(&w, ALLO).held && !a.caught_prey && a.prey == 0);
    assert_eq!(record(&w, ALLO).0, NONE);
    // The ambient set of a guest replaces the ended one, and the next goal update ends the avoid.
    w.units.get_mut(GUEST).unwrap().runner = Default::default();
    step(&mut w, GUEST);
    assert_ne!(record(&w, GUEST).0, AVOID);
    assert!(matches!(&unit_of(&w, GUEST).part, Part::Guest(g) if g.leave));
    on_with(sets(), &mut w, GUEST, &[], |cx| {
        cx.unit.destination = Some((12 * 64, 12 * 64, 0));
        assert!(cx.start_walk(false, false, false));
    });
}

#[test]
fn a_hunter_gone_before_the_end_of_the_set_still_frees_the_guest() {
    let mut w = catch("orca");
    w.units.get_mut(GUEST).unwrap().predator = 77;
    assert!(run(&mut w, 8).is_empty());
    assert!(!unit_of(&w, GUEST).held);
}
