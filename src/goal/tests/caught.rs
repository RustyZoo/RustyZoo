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
        ("bCaughtByallom", &["fPlay(a)", "fShowPredator()"]),
        ("bCaughtByorcam", &["fPlay(a)", "fShowPredator()"]),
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
    assert!(
        run(&mut w, 1).is_empty(),
        "eaten at the end of the set, not at the catch"
    );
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

/// The world saved and loaded again, its units as a load makes them.
fn reloaded(w: &mut World) -> World {
    for id in [ALLO, GUEST] {
        w.units.get_mut(id).unwrap().started = true;
    }
    let cat = chase_cat();
    let mut zoo = w.saved(|_| true);
    w.finish_save(&mut zoo, &cat);
    // The test has no files: the remaining calls the game would write are the last one.
    let c = (zoo.entities.iter_mut())
        .filter_map(|e| e.common.as_mut())
        .find(|c| c.id == GUEST);
    if let Some(level) = c.and_then(|c| c.unit.as_mut()?.behaviour.levels.first_mut()) {
        level.list_b = vec!["fShowPredator()".into()];
    }
    let mut back = World::new(zoo, crate::unit::testing::shape);
    back.units.get_mut(ALLO).unwrap().part = Part::Animal(crate::animal::Animal::default());
    back.units.get_mut(GUEST).unwrap().part = Part::Guest(crate::guest::Guest::default());
    crate::unit::resume::load(&mut back, 100);
    back.units.ai_ticks = 100;
    back
}

#[test]
fn a_catch_saved_in_the_middle_still_ends_after_the_load() {
    // A man-eater eats the guest, another hunter lets him go and he leaves.
    for (hunter, eaten) in [("orca", true), ("allo", false)] {
        let mut w = catch(hunter);
        assert!(run(&mut w, 1).is_empty());
        let mut back = reloaded(&mut w);
        let g = unit_of(&back, GUEST);
        assert!(g.held && g.caught && g.predator == ALLO, "{hunter}");
        assert_eq!(
            g.runner.top(),
            Some(if hunter == "orca" {
                "bCaughtByorcam"
            } else {
                "bCaughtByallom"
            }),
            "{hunter}"
        );
        let removed = run(&mut back, 8);
        assert_eq!(removed == [GUEST], eaten, "{hunter}");
        assert!(!unit_of(&back, GUEST).held, "{hunter}");
        assert_eq!(unit_of(&back, GUEST).predator, 0, "{hunter}");
    }
}

#[test]
fn a_guest_saved_held_with_no_caught_set_running_is_let_go_at_the_load() {
    // Animals 21.7 point 11: a save of an engine that never lowered the flag.
    let mut w = zoo(&[(ALLO, "allo", (10, 10))]);
    w.units.get_mut(GUEST).unwrap().held = true;
    w.units.get_mut(GUEST).unwrap().caught = true;
    assert!(!unit_of(&reloaded(&mut w), GUEST).held);
}

#[test]
fn the_leave_goal_lowers_the_held_flag_in_its_init_and_its_decide() {
    // Goals 11.6: what frees a guest left held on land.
    for decide in [false, true] {
        let mut w = zoo(&[(ALLO, "allo", (10, 10))]);
        w.units.get_mut(GUEST).unwrap().held = true;
        on_with(sets(), &mut w, GUEST, &[], |cx| match decide {
            true => cx.leave_decide(),
            false => _ = cx.leave_init(),
        });
        assert!(!unit_of(&w, GUEST).held, "{decide}");
    }
}

#[test]
fn a_guest_is_caught_by_the_set_named_after_the_type_and_subtype_of_its_hunter() {
    // Animals 20.3 point 6: the orca has its own set, the others fall back to the lion's (the test of the catch).
    let mut w = zoo(&[(ALLO, "orca", (10, 10))]);
    w.units.get_mut(ALLO).unwrap().goal.record.target.id = GUEST;
    animal(&mut w, ALLO).prey = GUEST;
    on_with(sets(), &mut w, ALLO, &[], |cx| cx.hunt_complete());
    assert_eq!(unit_of(&w, GUEST).runner.top(), Some("bCaughtByorcam"));
}
