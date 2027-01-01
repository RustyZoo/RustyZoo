//! What a guest meets on its way: a building it takes while on the very tile of its entrance, where
//! the walk it was on ends (pathfinding 3.1 point 4, guest buildings 6.2 point 3), and litter, which
//! it walks over (pathfinding 4.3).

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
fn a_guest_that_passes_the_door_of_a_restroom_it_needs_finishes_its_walk_first() {
    let cat = types();
    let (mut w, mut s, mut money) = passing(&cat, "restroom");
    if let Part::Guest(g) = &mut w.units.get_mut(1).unwrap().part {
        g.values[BATHROOM] = 80;
    }
    with_cx(&cat, &mut w, |cx| cx.seek("bathroom"));
    // The target is stored and the walk to the exhibit goes on past the door (guests 6.4).
    assert_eq!((task(&w), guest(&w).building), (HABITAT, 12));
    run(&mut s, &cat, &mut w, &mut money, 3, "never");
    assert_eq!(task(&w), HABITAT);
    assert_ne!(tile(&w), (5, 6));
    // At the exhibit the ladder sends it back to the restroom.
    let log = run(&mut s, &cat, &mut w, &mut money, 600, "use");
    assert_eq!(log, ["use 12 1"]);
    assert_eq!(tile(&w), (5, 5));
}

/// Guest 1 at (2, 6) in a zoo with no building, and litter of a type with the integers `ini` in
/// the four quarters of each tile around it.
fn in_litter(ini: &str) -> (Catalogue, World) {
    let mut cat = Catalogue::default();
    cat.push(ty("guests", "man", MAN));
    cat.push(EntityType {
        subtype: b"trash".to_vec(),
        footprint: [1, 1, 1],
        ..ty(
            "objects",
            "other",
            &format!("[Characteristics/Integers]\n{ini}"),
        )
    });
    let mut w = littered(false);
    // A guest drops each piece where it stands, then goes back.
    for (dx, dy) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (dx, dy))) {
        for q in 0..4 {
            if (dx, dy) == (0, 0) {
                continue;
            }
            let at = w.find(1).unwrap();
            let c = w.zoo.entities[at].common.as_mut().unwrap();
            (c.x, c.y) = (
                (2 + dx) * 64 + 16 + q % 2 * 32,
                (6 + dy) * 64 + 16 + q / 2 * 32,
            );
            let dropped = crate::guest::litter::drop(&mut w, &cat, at, 1, &mut Rng::default());
            assert_eq!(dropped, Some(true));
        }
    }
    let at = w.find(1).unwrap();
    let c = w.zoo.entities[at].common.as_mut().unwrap();
    (c.x, c.y) = centre((2, 6));
    assert_eq!(pieces(&w), 32);
    (cat, w)
}

#[test]
fn a_guest_walks_over_the_litter_dropped_around_it() {
    let (cat, mut w) = in_litter("walkable=1\n");
    with_cx(&cat, &mut w, |cx| {
        assert!(cx.path_to(68, false) && cx.start_walk(false, false, true));
        cx.set_task(HABITAT, 0, 0, Some(68));
    });
    let (mut s, mut money) = (game(), Money::default());
    until(&mut s, &cat, &mut w, &mut money, 800, |w| tile(w) == (8, 6));
}

#[test]
fn a_dropped_piece_takes_its_place_as_a_loaded_one_does() {
    // The type says whether units walk through it (pathfinding 4.3); only 1 is yes.
    for (ini, open) in [
        ("walkable=1\n", true),
        ("", false),
        ("walkable=0\n", false),
        ("walkable=-1\n", false),
        ("walkable=2147483647\n", false),
    ] {
        let (cat, mut w) = in_litter(ini);
        assert_eq!(
            with_cx(&cat, &mut w, |cx| cx.path_to(68, false)),
            open,
            "{ini:?}"
        );
        let at = (w.zoo.entities.iter())
            .position(|e| e.subtype == "trash")
            .unwrap();
        let loaded = crate::render::shape_of(&cat, &w.zoo.entities[at]);
        assert_eq!(w.shape(at), loaded, "{ini:?}");
    }
}

/// A stand with two slots of one place each, the entrance of the first at (5, 6) and of the other
/// at (5, 4).
const TWO: &str = "[Characteristics/Integers]\ncCapacity=2\ncTimeInside=3\n[Satisfies]\nbuilding\n\
    food\n[slots]\nname=near\nname=far\n[near]\nslotpos=0\nslotpos=0\nentrpos=0\nentrpos=48\n\
    exitpos=0\nexitpos=48\ncapacity=1\n[far]\nslotpos=0\nslotpos=0\nentrpos=0\nentrpos=-48\n\
    exitpos=0\nexitpos=-48\ncapacity=1\n";

#[test]
fn a_guest_whose_slot_is_taken_on_the_way_finds_the_building_crowded_and_forgets_it() {
    // Guest buildings 6.9.5 point 2: the other slot is free, and is not taken. At the end of the
    // walk (0x66) and at the entrance (0x67).
    for arrived in [GO, ENTRANCE] {
        let (cat, mut w, mut money) = (types_with(TWO), zoo(), Money::default());
        let mut s = game();
        hungry(&mut w);
        with_cx(&cat, &mut w, |cx| cx.seek("food"));
        assert_eq!(guest(&w).slot, 0);
        until(&mut s, &cat, &mut w, &mut money, 600, |w| {
            tile(w) == (5, 6) || task(w) == ENTRANCE
        });
        with_cx(&cat, &mut w, |cx| {
            let kind = cx.building(7).unwrap().1;
            let live = cx.world.units.buildings.entry(7);
            live.or_insert_with(|| Live::new(&kind))
                .users
                .push((99, 0, 1_000_000));
            match arrived {
                GO => cx.building_arrived(),
                _ => cx.entrance_arrived(),
            }
        });
        let g = guest(&w);
        assert_eq!(
            (task(&w), g.building, g.slot, g.need),
            (0, 0, NO_SLOT, None)
        );
        assert!(w.units.get(1).unwrap().goal.wandered);
        assert_eq!(thoughts(&w)[0], CROWDED);
    }
}
