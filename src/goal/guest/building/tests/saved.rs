//! A guest saved on its way into a building goes on into the same building and slot after the load
//! (guest buildings 4.3).

use super::*;
use crate::zoo::{UnitBlock, Zoo};

/// A stand with two slots of one place each: the entrance of `near` is below it, on the guest's
/// side, the one of `far` above it.
const TWO: &str = "[Characteristics/Integers]\ncCapacity=2\ncTimeInside=3\n\
    cUserStaysOutside=0\n[Satisfies]\nbuilding\nfood\n[slots]\nname=near\nname=far\n\
    [near]\nslotpos=0\nslotpos=0\nentrpos=0\nentrpos=48\nexitpos=0\nexitpos=48\ncapacity=1\n\
    [far]\nslotpos=0\nslotpos=0\nentrpos=0\nentrpos=-48\nexitpos=0\nexitpos=-48\ncapacity=1\n";

/// The zoo saved while guest 1 is in the task `at` on its way to the slot `far` of stand 7. That
/// slot is not the one it would choose now: the near one, taken when it chose, is free again.
fn saved_in(at: u8) -> (Catalogue, Zoo) {
    let (cat, mut w, mut money) = (types_with(TWO), zoo(), Money::default());
    w.zoo.version = 106;
    hungry(&mut w);
    let kind = with_cx(&cat, &mut w, |cx| cx.building(7).unwrap().1);
    let mut live = crate::building::Live::new(&kind);
    live.users.push((99, 0, 0));
    w.units.buildings.insert(7, live);
    with_cx(&cat, &mut w, |cx| cx.seek("food"));
    let mut s = game();
    until(&mut s, &cat, &mut w, &mut money, 900, |w| task(w) == at);
    // Under way: the walk of the task has started.
    run(&mut s, &cat, &mut w, &mut money, 3, "never");
    assert_eq!((task(&w), guest(&w).slot), (at, 1));
    w.units.buildings.get_mut(&7).unwrap().users.clear();
    let mut zoo = w.saved(|_| true);
    w.finish_save(&mut zoo, &cat);
    (cat, zoo)
}

fn block(zoo: &mut Zoo) -> &mut UnitBlock {
    let mut all = zoo.entities.iter_mut().filter_map(|e| e.common.as_mut());
    let c = all.find(|c| c.id == 1).unwrap();
    c.unit.as_mut().unwrap()
}

fn load(cat: &Catalogue, zoo: Zoo) -> (World, Sim) {
    let mut w = world_with((1, 1), |z| *z = zoo);
    let mut s = game_at(100);
    s.load(&mut w, cat);
    // The checks of other needs are far from firing.
    if let Part::Guest(g) = &mut w.units.get_mut(1).unwrap().part {
        (g.countdowns, g.saw_animal) = ([1000; 11], 1000);
    }
    (w, s)
}

const ON_THE_WAY: [u8; 3] = [GO, ENTRANCE, ENTER_BUILDING];

#[test]
fn a_guest_saved_on_its_way_in_takes_the_saved_slot_without_a_new_choice() {
    for at in ON_THE_WAY {
        let (cat, mut zoo) = saved_in(at);
        // The tile of the stand, the point inside it, the entrance at its height, the need `food`.
        let b = block(&mut zoo);
        assert_eq!((b.building, b.w2, b.w3), ([5, 5], 32, 32), "{at}");
        assert_eq!((b.p2, b.slot, b.need), ([352, 304, 0], 1, 7), "{at}");
        let (mut w, mut s) = load(&cat, zoo);
        let mut money = Money::default();
        let mut log = Vec::new();
        for _ in 0..900 {
            let g = guest(&w);
            assert_eq!((g.building, g.slot, g.need), (7, 1, Some("food")), "{at}");
            assert!(
                task(&w) >= at && crate::goal::BUILDING.contains(&task(&w)),
                "{at}"
            );
            log = run(&mut s, &cat, &mut w, &mut money, 1, "use");
            if !log.is_empty() {
                break;
            }
        }
        assert_eq!(log, ["use 7 1"], "{at}");
        let users = &w.units.buildings[&7].users;
        assert_eq!((users.len(), users[0].1), (1, 1), "{at}");
    }
}

#[test]
fn a_saved_slot_taken_before_the_guest_arrives_refuses_it_as_in_play() {
    for at in ON_THE_WAY {
        let (cat, zoo) = saved_in(at);
        let (mut w, mut s) = load(&cat, zoo);
        let live = w.units.buildings.get_mut(&7).unwrap();
        live.users.push((99, 1, 1_000_000));
        let mut money = Money::default();
        until(&mut s, &cat, &mut w, &mut money, 900, |w| {
            !crate::goal::BUILDING.contains(&task(w))
        });
        let g = guest(&w);
        assert_eq!((g.building, g.slot, g.need), (0, NO_SLOT, None), "{at}");
        assert!(thoughts(&w).contains(&CROWDED), "{at}");
        assert_eq!(w.units.buildings[&7].users.len(), 1, "{at}");
    }
}

#[test]
fn a_guest_whose_building_is_gone_ends_its_goal_or_is_stopped_at_the_load() {
    for at in ON_THE_WAY {
        let (cat, mut zoo) = saved_in(at);
        let gone = |e: &Entity| e.common.as_ref().is_some_and(|c| c.id == 7);
        zoo.entities.retain(|e| !gone(e));
        let (mut w, mut s) = load(&cat, zoo);
        let u = w.units.get(1).unwrap();
        assert!(!u.hidden, "{at}");
        // Only a guest entering is stopped by the load.
        let stopped = task(&w) == 0 && !u.runner.running() && u.path.is_empty();
        assert_eq!(stopped, at == ENTER_BUILDING);
        let mut money = Money::default();
        until(&mut s, &cat, &mut w, &mut money, 900, |w| {
            !crate::goal::BUILDING.contains(&task(w))
        });
        assert_eq!((guest(&w).building, guest(&w).need), (0, None), "{at}");
    }
}

#[test]
fn a_file_with_the_right_id_and_a_stale_tile_sends_the_guest_to_no_other_building() {
    // An engine before this one wrote the target id, but the tile, point, entrance and need the
    // file was loaded with: here the restroom's, or none.
    for (tile, need) in [([5, 8], 0), ([5, 8], 7), ([-1, -1], 255), ([-1, -1], 7)] {
        for at in ON_THE_WAY {
            let (cat, mut zoo) = saved_in(at);
            let b = block(&mut zoo);
            assert_eq!(b.target.words[0], 7);
            (b.building, b.need, b.p2) = (tile, need, [352, 592, 0]);
            let (mut w, mut s) = load(&cat, zoo);
            // It is not stopped as with a building that is gone: its goal ends by itself.
            assert_eq!(task(&w), at, "{tile:?}");
            assert_eq!((guest(&w).building, guest(&w).need), (0, None));
            let (mut money, mut log) = (Money::default(), Vec::new());
            for _ in 0..900 {
                if !crate::goal::BUILDING.contains(&task(&w)) {
                    break;
                }
                log.extend(run(&mut s, &cat, &mut w, &mut money, 1, "use"));
            }
            assert!(!crate::goal::BUILDING.contains(&task(&w)), "{at} {tile:?}");
            assert!(log.is_empty(), "{at} {tile:?} {log:?}");
        }
    }
}

#[test]
fn a_user_keeps_its_need_over_a_load_and_its_building_over_a_stale_tile() {
    let (cat, zoo) = saved_in(ENTER_BUILDING);
    let (mut w, mut s) = load(&cat, zoo);
    let mut money = Money::default();
    until(&mut s, &cat, &mut w, &mut money, 900, |w| task(w) == USE);
    let mut zoo = w.saved(|_| true);
    w.finish_save(&mut zoo, &cat);
    for (tile, need) in [([5, 5], Some("food")), ([5, 8], None), ([-1, -1], None)] {
        let mut zoo = zoo.clone();
        block(&mut zoo).building = tile;
        let (w, _) = load(&cat, zoo);
        let g = guest(&w);
        assert_eq!((g.building, g.slot, g.need), (7, 1, need), "{tile:?}");
        assert_eq!((task(&w), w.units.buildings[&7].users.len()), (USE, 1));
    }
}
