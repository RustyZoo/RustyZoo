//! The staff assignments to exhibits a missing mod opened, and the people inside when the fences
//! come back, on three pens in a row, a pen of the game alone and a tank.

use super::fence_tests::*;
use crate::entity::Catalogue;
use crate::money::Money;
use crate::profile::Profile;
use crate::sim::Sim;
use crate::staff::assign::{Outcome, assign, clear_habitat, unassign};
use crate::unit::Part;
use crate::world::World;
use crate::zoo::keep::{Keep, Parked, exhibit};
use crate::zoo::{Clocks, Common, Entity, Extra, Zoo, fresh};
use std::collections::BTreeSet;
use std::sync::OnceLock;

/// The types of the game and of the mods `mods` (see [`cat`](super::fence_tests::cat)), with the
/// game's own staff and guests.
fn types(mods: &str) -> Catalogue {
    let mut all = cat(mods);
    let mut keeper = kind("keeper", "zookeeper", "m", "");
    keeper.name_id = 9500;
    all.push(keeper);
    let diver = "[Characteristics/Integers]\ncUnderwater=1\n";
    all.push(kind("keeper", "diver", "m", diver));
    all.push(kind("tour", "guide", "m", ""));
    for (letter, name) in [("V", "vrail"), ("X", "xrail"), ("W", "wrail")] {
        if mods.contains(letter) {
            all.push(kind("fences", name, "f", "[HabitatFence]\n"));
            all.push(kind("fences", name, "g", "[HabitatFence]\n"));
        }
    }
    all.push(kind("guests", "man", "m", ""));
    all
}

/// The pens One (1..3, 1..3), Two (4..6, 1..3) and Three (7..9, 1..3), Free (1..3, 5..7) and the
/// tank Reef (8..10, 5..7), and what the walls that matter are made of; the rest and the gates are the
/// game's.
#[derive(Clone, Copy)]
struct Make {
    /// Two pieces of the north side of One.
    north: [Piece; 2],
    /// The walls between One and Two and between Two and Three.
    walls: [Piece; 2],
    /// Whether One can have a gate; if not, its outer sides are all of the fence of Yaks, which
    /// has none.
    gate: bool,
}

type Piece = (&'static str, &'static str, &'static str);

const PLAIN: Make = Make {
    north: [RAIL; 2],
    walls: [RAIL; 2],
    gate: true,
};
/// The mod opens One to the grounds.
const NORTH: Make = Make {
    north: [ZRAIL; 2],
    ..PLAIN
};
/// The mod has the wall One and Two share.
const SHARED: Make = Make {
    walls: [ZRAIL, RAIL],
    ..PLAIN
};

/// The tiles inside the gates of One, Two, Three and Free.
const GATES: [[i32; 2]; 4] = [[2, 3], [5, 3], [8, 3], [2, 7]];
const ONE: [i32; 2] = GATES[0];
const TWO: [i32; 2] = GATES[1];
const THREE: [i32; 2] = GATES[2];
const FREE: [i32; 2] = GATES[3];

/// A person of the zoo: the id, the type, the tile and the assignments.
type Person = (u32, (&'static str, &'static str), (i32, i32), Vec<[i32; 2]>);

const KEEPER: (&str, &str) = ("keeper", "zookeeper");

/// The file of the zoo with these people, saved when nothing was missing. The keeper of the mod
/// stands on the grounds, a lion in each pen but the tank.
fn file(make: Make, people: &[Person]) -> Vec<u8> {
    let mut id = 100;
    let mut all = Vec::new();
    for (n, x0) in [1, 4, 7].into_iter().enumerate() {
        all.extend(ring(&mut id, (x0, 1, x0 + 2, 3), |(x, _), d| {
            match (n, x - x0, d) {
                (0, _, 0 | 4 | 6) if !make.gate => Some(YRAIL),
                (0, 0..=1, 0) => Some(make.north[x as usize - 1]),
                (0 | 1, _, 2) => Some(make.walls[n]),
                (1 | 2, _, 6) => None,
                (_, 1, 4) => Some(GATE),
                _ => Some(RAIL),
            }
        }));
    }
    all.extend(ring(&mut id, (1, 5, 3, 7), |t, d| {
        Some(if (t, d) == ((2, 7), 4) { GATE } else { RAIL })
    }));
    all.extend(ring(&mut id, (8, 5, 10, 7), |_, _| Some(ZTANK)));
    for (n, tile) in [(2, 2), (5, 2), (8, 2), (2, 6)].into_iter().enumerate() {
        let body = unit_at(crate::zoo::tests::unit(106, 387, 300 + n as u32), tile);
        all.push(("animals", "lion", "m", body));
    }
    let keeper = crate::zoo::tests::keeper_body(106);
    all.push(("keeper", "zkeeper", "m", unit_at(keeper, (12, 2))));
    let mut zoo = Zoo::parse(&bytes_of(&all)).unwrap();
    let (side, none) = (4, ((-1, -1), -1));
    let gates = GATES.map(|[x, y]| ((x, y), side));
    let pens = [
        record(1, (1, 1), if make.gate { gates[0] } else { none }, "One"),
        record(2, (4, 1), gates[1], "Two"),
        record(3, (7, 1), gates[2], "Three"),
        record(4, (1, 5), gates[3], "Free"),
        record(6, (8, 5), none, "Reef"),
    ];
    zoo.habitat_tiles = pens.iter().map(|p| p.1.0).collect();
    zoo.habitat_gates = pens.iter().map(|p| p.1.1).collect();
    zoo.habitat_info = pens.into_iter().map(|p| p.0).collect();
    let mut of_mod = zoo.entities.pop().unwrap();
    of_mod
        .common
        .as_mut()
        .unwrap()
        .staff
        .as_mut()
        .unwrap()
        .tiles = Vec::new();
    for (id, (class, name), (tx, ty), tiles) in people {
        let mut e = of_mod.clone();
        (e.class, e.type_name) = (class.to_string(), name.to_string());
        let c = e.common.as_mut().unwrap();
        (c.id, c.x, c.y) = (*id, 64 * tx + 32, 64 * ty + 32);
        let mut staff = c.staff.take().unwrap();
        match *class {
            "guests" => {
                (c.raw, c.unit) = Default::default();
                c.guest = Some(Box::new(fresh::guest_new(50, 0)));
            }
            _ => {
                if *class != "keeper" {
                    (c.raw, staff.own) = Default::default();
                }
                staff.tiles = tiles.clone();
                c.staff = Some(staff);
            }
        }
        zoo.entities.push(e);
    }
    zoo.write(&Money::default()).unwrap()
}

/// The game with the zoo of the file, as Enhanced opens it with these mods on.
fn play(bytes: &[u8], mods: &str) -> World {
    play_zoo(open(bytes, &types(mods)), mods)
}

fn play_zoo(zoo: Zoo, mods: &str) -> World {
    let cat = types(mods);
    let mut live = world(zoo, &cat);
    let mut sim = Sim::new(b"");
    sim.set_seed(1);
    sim.start_game(live.zoo.tiles.len(), Clocks::default());
    sim.load(&mut live, &cat);
    live
}

/// The save of the world, as Enhanced writes it with these mods on.
fn saved(live: &World, mods: &str) -> Vec<u8> {
    save(live, &types(mods))
}

/// The pens (1 to 3, 4 for Free) the exhibits on the list of the staff member lie on, in the order
/// of the list; an open exhibit that lies on several gives them together.
fn list(live: &World, id: u32) -> Vec<String> {
    let Part::Staff(staff) = &live.units.get(id).unwrap().part else {
        panic!("not staff");
    };
    let on = |x: u32| {
        let pens = GATES.iter().zip(["1", "2", "3", "4"]);
        pens.filter(|([x0, y0], _)| {
            let t = live.tile_index(*x0, *y0).unwrap();
            live.exhibits().region(t) == Some(x)
        })
        .map(|p| p.1)
        .collect()
    };
    staff.assigned.iter().map(|&x| on(x)).collect()
}

fn parked(live: &World) -> &[Parked] {
    &live.zoo.carried.keep.parked
}

/// The exhibit on a tile.
fn on(live: &World, [x, y]: [i32; 2]) -> u32 {
    let t = live.tile_index(x, y).unwrap();
    live.exhibits().region(t).unwrap()
}

fn give(live: &mut World, id: u32, tile: [i32; 2], mods: &str) {
    let x = on(live, tile);
    assert_eq!(assign(live, &types(mods), id, x), Outcome::Assigned);
}

#[test]
fn a_keeper_whose_exhibit_opens_has_it_back_when_it_closes_again() {
    for (class, name) in [KEEPER, ("tour", "guide")] {
        let zoo = file(NORTH, &[(40, (class, name), (12, 9), vec![ONE])]);
        assert_eq!(list(&play(&zoo, "Z"), 40), ["1"]);
        let off = play(&zoo, "");
        assert_eq!(off.zoo.carried.opened, 2, "One and the tank");
        assert!(list(&off, 40).is_empty());
        assert_eq!(parked(&off), [(40, ONE)]);
        // Ten more loads and saves without the mod keep the same bytes, and open nothing more.
        let mut bytes = saved(&off, "");
        let section = Zoo::addition(&bytes).unwrap().keep.unwrap().encode();
        for _ in 0..10 {
            let off = play(&bytes, "");
            assert_eq!((list(&off, 40).len(), off.zoo.carried.opened), (0, 0));
            bytes = saved(&off, "");
            let keep = Zoo::addition(&bytes).unwrap().keep.unwrap();
            assert_eq!(keep.encode(), section);
        }
        let back = play(&bytes, "Z");
        assert_eq!(list(&back, 40), ["1"], "{class}");
        assert!(back.zoo.carried.keep == Keep::default());
        assert!(Zoo::addition(&saved(&back, "Z")).unwrap().keep.is_none());
    }
}

#[test]
fn a_keeper_with_another_exhibit_serves_only_that_one_meanwhile() {
    let zoo = file(NORTH, &[(40, KEEPER, (12, 9), vec![ONE, FREE])]);
    let off = play(&zoo, "");
    assert_eq!(list(&off, 40), ["4"]);
    assert_eq!(parked(&off), [(40, ONE)]);
    assert_eq!(list(&play(&saved(&off, ""), "Z"), 40), ["4", "1"]);
}

#[test]
fn two_exhibits_that_ran_together_go_back_each_to_its_keepers() {
    let people = [
        (40, KEEPER, (12, 9), vec![ONE]),
        (41, KEEPER, (12, 8), vec![TWO]),
        (42, KEEPER, (12, 7), vec![ONE, TWO]),
        (43, KEEPER, (12, 6), vec![FREE]),
    ];
    let zoo = file(SHARED, &people);
    let off = play(&zoo, "");
    for id in [40, 41, 42] {
        assert_eq!(list(&off, id), ["12"], "{id}");
    }
    assert_eq!(parked(&off), [(40, ONE), (41, TWO), (42, ONE), (42, TWO)]);
    // Once more without the mod: the list is the open area, which is not parked again.
    let off = play(&saved(&off, ""), "");
    assert_eq!((parked(&off).len(), off.zoo.carried.opened), (4, 0));
    let back = play(&saved(&off, ""), "Z");
    let lists = [40, 41, 42, 43].map(|id| list(&back, id).join(" "));
    assert_eq!(lists, ["1", "2", "1 2", "4"]);
}

#[test]
fn a_mod_back_in_part_leaves_the_assignment_waiting() {
    let make = Make {
        north: [ZRAIL, YRAIL],
        ..PLAIN
    };
    let off = play(&file(make, &[(40, KEEPER, (12, 9), vec![ONE])]), "");
    let part = play(&saved(&off, ""), "Z");
    assert!(list(&part, 40).is_empty());
    assert_eq!(parked(&part), [(40, ONE)]);
    let back = play(&saved(&part, "Z"), "ZY");
    assert_eq!(list(&back, 40), ["1"]);
}

#[test]
fn a_keeper_of_the_last_of_three_pens_keeps_to_the_part_that_is_still_open() {
    let make = Make {
        walls: [ZRAIL, YRAIL],
        ..PLAIN
    };
    let off = play(&file(make, &[(40, KEEPER, (12, 9), vec![THREE])]), "");
    assert_eq!(list(&off, 40), ["123"]);
    let part = play(&saved(&off, ""), "Z");
    assert_eq!(list(&part, 40), ["23"]);
    assert_eq!(parked(&part), [(40, THREE)]);
    let back = play(&saved(&part, "Z"), "ZY");
    assert_eq!(list(&back, 40), ["3"]);
}

#[test]
fn an_exhibit_closed_by_one_mod_and_opened_by_another_at_the_same_load_still_waits() {
    let make = Make {
        north: [ZRAIL; 2],
        walls: [YRAIL; 2],
        ..PLAIN
    };
    let people = [
        (40, KEEPER, (12, 9), vec![ONE]),
        (41, KEEPER, (12, 8), vec![TWO]),
    ];
    let zoo = file(make, &people);
    let full = exhibits(&play(&zoo, "ZY"));
    let first = play(&zoo, "Y");
    assert_eq!(
        (list(&first, 40).len(), list(&first, 41)),
        (0, vec!["2".into()])
    );
    // The north is back, the walls are gone: the three are one, and the record of each waits.
    let second = play(&saved(&first, "Y"), "Z");
    assert_eq!(
        (list(&second, 40), list(&second, 41)),
        (vec!["123".into()], vec!["123".into()])
    );
    assert_eq!(parked(&second), [(40, ONE), (41, TWO)]);
    let back = play(&saved(&second, "Z"), "ZY");
    assert_eq!(
        (list(&back, 40), list(&back, 41)),
        (vec!["1".into()], vec!["2".into()])
    );
    assert_eq!(exhibits(&back), full);
}

#[test]
fn an_exhibit_given_meanwhile_is_added_to_the_ones_that_wait() {
    let mut off = play(&file(NORTH, &[(40, KEEPER, (12, 9), vec![ONE])]), "");
    give(&mut off, 40, FREE, "");
    assert_eq!(list(&off, 40), ["4"]);
    assert_eq!(parked(&off), [(40, ONE)]);
    assert_eq!(list(&play(&saved(&off, ""), "Z"), 40), ["4", "1"]);
}

#[test]
fn the_open_exhibit_given_meanwhile_gives_each_of_the_exhibits_it_lies_on() {
    // One is open to the grounds and Two runs together with Three.
    let make = Make {
        north: [ZRAIL; 2],
        walls: [RAIL, ZRAIL],
        ..PLAIN
    };
    let people = [
        (40, KEEPER, (12, 9), vec![]),
        (41, KEEPER, (12, 8), vec![ONE]),
    ];
    let mut off = play(&file(make, &people), "");
    for id in [40, 41] {
        give(&mut off, id, TWO, "");
        assert_eq!(list(&off, id), ["23"]);
        // Given again: nothing changes.
        let before = parked(&off).to_vec();
        give(&mut off, id, THREE, "");
        assert_eq!(list(&off, id), ["23"]);
        assert_eq!(parked(&off), before);
        // The game takes it off his list and it is given again: parked once.
        let x = on(&off, TWO);
        clear_habitat(&mut off, x);
        give(&mut off, id, TWO, "");
        assert_eq!(parked(&off), before);
    }
    let back = play(&saved(&off, ""), "Z");
    assert_eq!(list(&back, 40), ["2", "3"]);
    assert_eq!(list(&back, 41), ["1", "2", "3"]);
}

#[test]
fn an_exhibit_taken_off_the_list_meanwhile_does_not_come_back() {
    let people = [
        (40, KEEPER, (12, 9), vec![ONE, TWO, FREE]),
        (41, KEEPER, (12, 8), vec![TWO]),
    ];
    for row in [Some(0), None] {
        let mut off = play(&file(SHARED, &people), "");
        // A row that does not exist takes nothing off, so nothing is dropped.
        unassign(&mut off, 40, Some(9));
        assert_eq!(parked(&off).len(), 3);
        unassign(&mut off, 40, row);
        assert_eq!(parked(&off), [(41, TWO)]);
        let back = play(&saved(&off, ""), "Z");
        let left: &[&str] = if row.is_some() { &["4"] } else { &[] };
        assert_eq!(list(&back, 40), left);
        assert_eq!(list(&back, 41), ["2"]);
    }
}

#[test]
fn the_assignment_of_a_member_who_is_dismissed_goes_with_him() {
    let people = [
        (40, KEEPER, (12, 9), vec![ONE]),
        (41, KEEPER, (12, 8), vec![ONE]),
    ];
    let mut off = play(&file(NORTH, &people), "");
    assert!(off.remove(40));
    let bytes = saved(&off, "");
    let again = play(&bytes, "");
    assert_eq!(parked(&again), [(41, ONE)]);
    let kept = Zoo::addition(&saved(&again, "")).unwrap().keep.unwrap();
    assert_eq!(kept.parked, [(41, ONE)]);
    let back = play(&bytes, "Z");
    assert!(back.find(40).is_none());
    assert_eq!(list(&back, 41), ["1"]);
}

#[test]
fn a_keeper_and_a_fence_of_missing_mods_find_each_other_whatever_comes_back_first() {
    // The keeper is of Zebras; the fence of Yaks, once open to the grounds and once shared. His gate
    // is then the one of the open area or not.
    let open = Make {
        north: [YRAIL; 2],
        ..PLAIN
    };
    let shared = Make {
        walls: [YRAIL, RAIL],
        ..PLAIN
    };
    for (make, own, pen) in [(open, ONE, "1"), (shared, ONE, "1"), (shared, TWO, "2")] {
        let zoo = file(make, &[(40, ("keeper", "zkeeper"), (12, 9), vec![own])]);
        let off = play(&zoo, "");
        assert!(off.find(40).is_none() && parked(&off).is_empty());
        let off = saved(&off, "");
        for way in [["ZY", "ZY"], ["Z", "ZY"], ["Y", "ZY"]] {
            let first = play(&off, way[0]);
            let waits = way[0] == "Z";
            assert_eq!(parked(&first), &[(40, own)][usize::from(!waits)..]);
            let back = play(&saved(&first, way[0]), way[1]);
            assert_eq!(list(&back, 40), [pen], "{way:?}");
            assert!(parked(&back).is_empty());
        }
    }
}

#[test]
fn an_assignment_waits_with_a_member_who_is_kept_himself() {
    // The keeper of Zebras is there without the fence of Yaks, then goes too.
    let make = Make {
        north: [YRAIL; 2],
        ..PLAIN
    };
    let zoo = file(make, &[(40, ("keeper", "zkeeper"), (12, 9), vec![ONE])]);
    let first = play(&zoo, "Z");
    assert_eq!(parked(&first), [(40, ONE)]);
    let second = play(&saved(&first, "Z"), "");
    assert_eq!(parked(&second), [(40, ONE)]);
    let back = play(&saved(&second, ""), "ZY");
    assert_eq!(list(&back, 40), ["1"]);
    // He served the open area when he went: that is no exhibit of his own when he is back.
    let make = Make {
        walls: [YRAIL, RAIL],
        ..PLAIN
    };
    let zoo = file(make, &[(40, ("keeper", "zkeeper"), (12, 9), vec![ONE])]);
    let mut live = play(&zoo, "Z");
    for mods in ["", "Z"] {
        live = play(&saved(&live, if mods.is_empty() { "Z" } else { "" }), mods);
        assert_eq!(parked(&live), [(40, ONE)]);
    }
    assert_eq!(list(&live, 40), ["12"]);
    assert_eq!(list(&play(&saved(&live, "Z"), "ZY"), 40), ["1"]);
    // Nor when the gate of the open area is moved while he is away.
    let first = saved(&play(&zoo, "Z"), "Z");
    for nth in 0..12 {
        let mut off = play(&first, "");
        let x = on(&off, ONE);
        move_gate(&mut off, x, nth);
        assert_eq!(list(&play(&saved(&off, ""), "ZY"), 40), ["1"], "{nth}");
    }
}

#[test]
fn a_piece_lost_on_the_way_back_ends_the_wait_and_one_built_since_closes_the_exhibit() {
    let off = saved(
        &play(&file(NORTH, &[(40, KEEPER, (12, 9), vec![ONE])]), ""),
        "",
    );
    let with = types("Z");
    let first_piece = |zoo: &Zoo| {
        let records = &zoo.carried.keep.records;
        (records.iter())
            .position(|l| l.names[1] == b"zrail")
            .unwrap()
    };
    // The body of one piece no longer fits its type: One stays open, and nothing waits any more.
    let mut zoo = Zoo::parse_in(&off, &with).unwrap();
    let at = first_piece(&zoo);
    zoo.carried.keep.records[at].body.pop();
    zoo.bring_back(&with, true);
    let back = play_zoo(zoo, "Z");
    assert_eq!(back.zoo.carried.back.no_room, 1);
    assert!(list(&back, 40).is_empty() && parked(&back).is_empty());
    // A fence of the player stands on that side: One closes with it.
    let mut zoo = Zoo::parse_in(&off, &with).unwrap();
    let own = zoo
        .entities
        .iter()
        .find(|e| e.type_name == "rail" && e.subtype == "f");
    let mut own = own.unwrap().clone();
    let c = own.common.as_mut().unwrap();
    (c.id, c.x, c.y, c.rotation) = (9000, 64 + 32, 64, 0);
    zoo.entities.push(own);
    zoo.bring_back(&with, true);
    let back = play_zoo(zoo, "Z");
    assert_eq!(back.zoo.carried.back.no_room, 1);
    assert_eq!(list(&back, 40), ["1"]);
}

#[test]
fn the_original_drops_the_assignment_and_keeps_nothing() {
    let zoo = file(SHARED, &[(40, KEEPER, (12, 9), vec![ONE])]);
    let without = types("");
    let mut read = Zoo::parse_in(&zoo, &without).unwrap();
    read.bring_back(&without, false);
    let off = play_zoo(read, "");
    assert_eq!(list(&off, 40), ["12"]);
    assert_eq!(off.zoo.carried.opened, 0);
    assert!(off.zoo.carried.keep == Keep::default());
    // Nor does it read what an Enhanced save kept.
    let mut read = Zoo::parse_in(&saved(&play(&zoo, ""), ""), &types("Z")).unwrap();
    read.bring_back(&types("Z"), false);
    let back = play_zoo(read, "Z");
    assert_eq!(list(&back, 40), ["12"]);
}

#[test]
fn a_zoo_with_nothing_missing_is_written_byte_for_byte_as_without_what_is_kept() {
    let people = [
        (40, KEEPER, (12, 9), vec![ONE, FREE]),
        (50, ("guests", "man"), (2, 2), vec![]),
    ];
    let zoo = file(SHARED, &people);
    let cat = types("ZY");
    let live = play(&zoo, "ZY");
    let mut out = live.saved(crate::zoo::knows(&cat));
    live.finish_save(&mut out, &cat);
    let plain = out
        .save(&Money::default(), Profile::Enhanced, &Extra::default())
        .unwrap();
    assert!(plain == saved(&live, "ZY"));
}

/// The tile a person stands on.
fn at(live: &World, id: u32) -> (i32, i32) {
    let at = live.find(id).unwrap();
    let c = live.zoo.entities[at].common.as_ref().unwrap();
    (c.x.div_euclid(64), c.y.div_euclid(64))
}

const MAN: (&str, &str) = ("guests", "man");

#[test]
fn people_in_a_land_exhibit_that_closes_are_not_moved_and_without_a_gate_they_go_out() {
    let people = [
        (50, MAN, (2, 1), vec![]),
        (40, KEEPER, (3, 3), vec![]),
        (51, MAN, (2, 6), vec![]),
        (52, MAN, (5, 2), vec![]),
    ];
    let places = |live: &World| [50, 40, 51, 52].map(|id| at(live, id));
    let was = people.each_ref().map(|p| p.2);
    let back = play(&saved(&play(&file(NORTH, &people), ""), ""), "Z");
    assert_eq!(places(&back), was);
    // With no gate: the nearest tile of the grounds, the lowest row then the lowest column first;
    // nobody of another exhibit, and nobody at a load where no piece came back.
    let closed = Make {
        gate: false,
        ..PLAIN
    };
    let zoo = file(closed, &people);
    assert_eq!(places(&play(&zoo, "Y")), was);
    let off = play(&zoo, "");
    assert_eq!(places(&off), was);
    let back = play(&saved(&off, ""), "Y");
    assert_eq!(places(&back), [(2, 0), (3, 4), was[2], was[3]]);
    // At the centre of the tile, and on the lists of the map.
    let place = back.find(50).unwrap();
    let c = back.zoo.entities[place].common.as_ref().unwrap();
    assert_eq!((c.x, c.y, c.z), (2 * 64 + 32, 32, 0));
    assert!(
        back.units_on(back.tile_index(2, 0).unwrap())
            .any(|e| e == place)
    );
    // At rest: who is put out starts again, who is not goes on with what he did.
    let mut zoo = open(&saved(&off, ""), &types("Y"));
    let goal = |zoo: &mut Zoo, id: u32, set: Option<i32>| {
        let ours = |c: &&mut Common| c.id == id;
        let c = (zoo.entities.iter_mut()).filter_map(|e| e.common.as_mut());
        let unit = c.filter(ours).last().unwrap().unit.as_mut().unwrap();
        if let Some(goal) = set {
            unit.target.goal = goal;
        }
        unit.target.goal
    };
    for id in [50, 51] {
        goal(&mut zoo, id, Some(3));
    }
    let mut live = world(zoo, &types("Y"));
    live.let_people_out(&types("Y"));
    let rest = fresh::unit_new(None).target.goal;
    assert_eq!([50, 51].map(|id| goal(&mut live.zoo, id, None)), [rest, 3]);
}

#[test]
fn people_in_a_tank_that_closes_go_out_but_for_a_diver_and_a_user_of_a_building() {
    let people = [
        (50, MAN, (9, 6), vec![]),
        (51, MAN, (9, 6), vec![]),
        (40, KEEPER, (8, 6), vec![]),
        (41, ("keeper", "diver"), (9, 5), vec![]),
        (42, ("helicopter", "heli"), (9, 7), vec![]),
    ];
    let bytes = saved(&play(&file(PLAIN, &people), ""), "");
    let tank_of = |live: &World| live.tank_at(live.tile_index(9, 6).unwrap());
    let places = |live: &World| [50, 51, 40, 41].map(|id| at(live, id));
    // A tank whose wall has no gate: the nearest tile of the grounds.
    let back = play(&bytes, "Z");
    assert!(tank_of(&back).is_some());
    assert_eq!(places(&back), [(9, 4), (9, 4), (7, 6), (9, 5)]);
    // One that has a gate: the tile outside it. Man 51 is in a building, a helicopter flies.
    let with = |cat: &mut Catalogue| {
        let wall = "[TankFence]\n[Characteristics/Integers]\ncIsShowFence=1\n";
        cat.push(kind("tankwall", "ztank", "g", wall));
        cat.push(kind("building", "hut", "b", ""));
        cat.push(kind("helicopter", "heli", "m", ""));
    };
    let mut cat = types("Z");
    with(&mut cat);
    let mut zoo = open(&bytes, &cat);
    let mut hut = crate::unit::testing::entity("building", "hut", 60, (13 * 64, 64), 0);
    hut.subtype = "b".into();
    let mut record = fresh::building_new(1.0, 0);
    record.users.push((51, 0));
    hut.common.as_mut().unwrap().building = Some(record);
    zoo.entities.push(hut);
    let mut live = world(zoo, &cat);
    let tank = tank_of(&live).unwrap();
    let (_, outside) = crate::staff::service::gate_tiles(&live, tank).unwrap();
    live.let_people_out(&cat);
    let out = ((outside % 14) as i32, (outside / 14) as i32);
    assert!(out != (9, 4) && live.exhibits().region(outside) != Some(tank));
    assert_eq!(places(&live), [out, (9, 6), out, (9, 5)]);
    assert_eq!(at(&live, 42), (9, 7));
}

#[test]
fn an_animal_is_free_again_when_its_catcher_is_put_out_or_comes_back() {
    // Keeper 40 is shut in a pen with no gate and put out; 41 stands outside; the keeper of Zebras
    // comes back himself. Each was after a lion of his own.
    let closed = Make {
        gate: false,
        ..PLAIN
    };
    let people = [
        (40, KEEPER, (3, 3), vec![]),
        (41, KEEPER, (12, 9), vec![]),
        (42, ("keeper", "zkeeper"), (12, 8), vec![]),
    ];
    let off = saved(&play(&file(closed, &people), ""), "");
    let cat = types("ZY");
    let mut zoo = Zoo::parse_in(&off, &cat).unwrap();
    for (lion, keeper) in [(300, 40), (301, 41), (302, 42)] {
        for e in &mut zoo.entities {
            let c = e.common.as_mut().unwrap();
            if c.id == lion {
                c.animal.as_mut().unwrap().claim = keeper;
            }
            if c.id == keeper {
                c.staff.as_mut().unwrap().captured = lion;
            }
        }
    }
    zoo.bring_back(&cat, true);
    let live = play_zoo(zoo, "ZY");
    let claim = |id| match &live.units.get(id).unwrap().part {
        Part::Animal(a) => a.claim,
        _ => panic!("no animal"),
    };
    let captured = |id| match &live.units.get(id).unwrap().part {
        Part::Staff(s) => s.captured,
        _ => panic!("not staff"),
    };
    assert_ne!(at(&live, 40), (3, 3));
    assert_eq!([300, 301, 302].map(claim), [0, 41, 0]);
    assert_eq!([40, 41, 42].map(captured), [0, 301, 0]);
}

#[test]
fn people_are_put_out_where_they_can_stand() {
    // Everyone stands behind the north side of a pen with no gate: (2, 0) is the nearest tile, then
    // (1, 0) and (3, 0).
    let closed = Make {
        gate: false,
        ..PLAIN
    };
    let worker = ("maint", "worker");
    let people = [
        (50, MAN, (2, 1), vec![]),
        (40, KEEPER, (2, 1), vec![]),
        (41, worker, (2, 1), vec![]),
        (42, ("tour", "guide"), (2, 1), vec![]),
    ];
    let with = |mods: &str| {
        let mut cat = types(mods);
        cat.push(kind("maint", "worker", "m", ""));
        let mut hut = kind("building", "hut", "b", "");
        hut.footprint = [2, 2, 1];
        cat.push(hut);
        cat
    };
    let bytes = file(closed, &people);
    let places = |zoo: Zoo, water: &[(usize, usize)]| {
        let off = world(zoo, &with(""));
        let mut live = world(open(&save(&off, &with("")), &with("Y")), &with("Y"));
        live.set_water(vec![false, true]);
        for &(x, y) in water {
            live.zoo.tiles[y * 14 + x].terrain = 1;
        }
        live.let_people_out(&with("Y"));
        [50, 40, 41, 42].map(|id| at(&live, id))
    };
    let zoo = || open(&bytes, &with(""));
    assert_eq!(places(zoo(), &[]), [(2, 0); 4]);
    // Water.
    assert_eq!(places(zoo(), &[(2, 0)]), [(1, 0); 4]);
    assert_eq!(places(zoo(), &[(2, 0), (1, 0)]), [(3, 0); 4]);
    // A building that fills the tile.
    let mut built = zoo();
    let mut hut = crate::unit::testing::entity("building", "hut", 60, (2 * 64 + 32, 32), 0);
    hut.subtype = "b".into();
    hut.common.as_mut().unwrap().building = Some(fresh::building_new(1.0, 0));
    built.entities.push(hut);
    assert_eq!(places(built, &[]), [(1, 0); 4]);
}

/// The types with a building `hut`, a path `trail` and a tree when `on`, and with a big lion whose
/// box is of 4 by 4 quadrants.
fn yard(on: bool) -> Catalogue {
    let mut cat = types("ZY");
    cat.push(kind("objects", "tree", "t", ""));
    let ini = "[Characteristics/Integers]\ncBoxFootprintX=4\ncBoxFootprintY=4\n";
    cat.push(kind("animals", "big", "m", ini));
    if on {
        let mut hut = kind("building", "hut", "b", "");
        hut.footprint = [2, 2, 1];
        cat.push(hut);
        cat.push(kind("paths", "trail", "p", ""));
    }
    cat
}

/// A thing at a point of the map.
fn put(class: &str, name: &str, sub: &str, id: u32, (x, y): (i32, i32)) -> Entity {
    let mut e = crate::unit::testing::entity(class, name, id, (x, y), 0);
    e.subtype = sub.into();
    if class == "building" {
        e.common.as_mut().unwrap().building = Some(fresh::building_new(1.0, 0));
    }
    e
}

/// The middle of a tile.
fn centre((x, y): (i32, i32)) -> (i32, i32) {
    (64 * x + 32, 64 * y + 32)
}

/// The game with the zoo, loaded with its generator seeded.
fn started(zoo: Zoo, cat: &Catalogue) -> (World, Sim) {
    let mut live = world(zoo, cat);
    let mut sim = Sim::new(b"");
    sim.set_seed(1);
    sim.start_game(live.zoo.tiles.len(), Clocks::default());
    sim.load(&mut live, cat);
    (live, sim)
}

/// The file saved without the mod after its thing `of_mod` (60) was gone, `edit` was done to the zoo
/// and the lions `crates` (300 to 303; the species and the point) were put in crates.
fn crates_on(
    of_mod: Entity,
    crates: &[(u32, &str, (i32, i32))],
    edit: impl FnOnce(&mut Zoo),
) -> Vec<u8> {
    let (on, off) = (yard(true), yard(false));
    let mut zoo = open(&file(PLAIN, &[]), &on);
    zoo.entities.push(of_mod);
    let mut zoo = open(&save(&world(zoo, &on), &on), &off);
    assert_eq!(zoo.carried.keep.records.len(), 1);
    for &(id, species, point) in crates {
        let ours = |e: &&mut Entity| e.common.as_ref().is_some_and(|c| c.id == id);
        let e = zoo.entities.iter_mut().find(ours).unwrap();
        e.type_name = species.into();
        let c = e.common.as_mut().unwrap();
        (c.x, c.y) = point;
        let a = c.animal.as_mut().unwrap();
        (a.crated, a.life) = (true, Some(9999));
        c.unit.as_mut().unwrap().b11 = 1;
    }
    edit(&mut zoo);
    save(&started(zoo, &off).0, &off)
}

/// The things that hold the four quarters of a tile.
fn holders(live: &World, (x, y): (i32, i32)) -> [Option<u32>; 4] {
    let t = live.tile_index(x, y).unwrap();
    [0, 1, 2, 3].map(|q| {
        let e = &live.zoo.entities[live.quadrant(t, q)?];
        e.common.as_ref().map(|c| c.id)
    })
}

fn hut_at(tile: (i32, i32)) -> Entity {
    put("building", "hut", "b", 60, centre(tile))
}

fn run_steps(live: &mut World, sim: &mut Sim, steps: usize) {
    let (cat, data) = (yard(true), &crate::behaviour::NoData);
    for _ in 0..steps {
        sim.step_game(data, &cat, live, &mut Money::default(), 67, |_, _, _| {});
    }
}

/// Two crates wait where a building of the mod stood, a third beside it. The building comes back
/// and would hide them: they go to the nearest free tiles, and everything can be used as before.
#[test]
fn the_crates_a_building_covers_when_it_comes_back_go_beside_it() {
    let on = yard(true);
    let crates = [(300, 6), (301, 6), (302, 7)].map(|(id, x)| (id, "lion", centre((x, 9))));
    let mut bytes = crates_on(hut_at((6, 9)), &crates, |_| ());
    // Loaded, saved and loaded again: nothing moves any more.
    let mut last = None;
    for _ in 0..2 {
        let (live, sim) = started(open(&bytes, &on), &on);
        assert_eq!(
            [300, 301, 302].map(|id| at(&live, id)),
            [(6, 8), (5, 9), (7, 9)]
        );
        assert_eq!(holders(&live, (6, 9)), [Some(60); 4]);
        bytes = save(&live, &on);
        last = Some((live, sim));
    }
    let (mut live, mut sim) = last.unwrap();
    run_steps(&mut live, &mut sim, 100);
    assert_eq!(holders(&live, (6, 8)), [Some(300); 4]);
    assert_eq!(holders(&live, (5, 9)), [Some(301); 4]);
    // Its crate opens in a pen, and the tile it waited on is free.
    let data = &crate::behaviour::NoData;
    crate::place::unit::pick_up(&mut live, &on, 300, 0).unwrap();
    let point = (2 * 64 + 32, 6 * 64 + 32, 0);
    assert!(crate::place::unit::put_down(&mut live, 300, point, 0, data));
    run_steps(&mut live, &mut sim, 100);
    let crated = |live: &World, id| match &live.units.get(id).unwrap().part {
        Part::Animal(a) => a.crated,
        _ => panic!("no animal"),
    };
    assert_eq!([300, 301].map(|id| crated(&live, id)), [false, true]);
    assert_eq!(holders(&live, (6, 8)), [None; 4]);
    // The building is sold: its place is free, the other crate keeps its own.
    assert!(live.remove(60));
    assert_eq!(holders(&live, (6, 9)), [None; 4]);
    assert_eq!(holders(&live, (5, 9)), [Some(301); 4]);
}

/// The things on the map after the mod is back on that file.
fn mod_back(bytes: &[u8]) -> World {
    let zoo = open(bytes, &yard(true));
    assert_eq!((zoo.carried.back.back, zoo.carried.back.no_room), (1, 0));
    started(zoo, &yard(true)).0
}

#[test]
fn a_crate_stays_on_a_path_that_comes_back_and_where_no_tile_is_free() {
    let crates = [300, 301].map(|id| (id, "lion", centre((6, 9))));
    let trail = put("paths", "trail", "p", 60, centre((6, 9)));
    let live = mod_back(&crates_on(trail, &crates, |_| ()));
    assert_eq!([300, 301].map(|id| at(&live, id)), [(6, 9); 2]);
    assert!(live.path(live.tile_index(6, 9).unwrap()).is_some());
    // Every tile is on a slope.
    let live = mod_back(&crates_on(hut_at((6, 9)), &crates, |zoo| {
        zoo.tiles.iter_mut().for_each(|t| t.shape = 1);
    }));
    assert_eq!([300, 301].map(|id| at(&live, id)), [(6, 9); 2]);
    assert_eq!(holders(&live, (6, 9)), [Some(60); 4]);
}

#[test]
fn a_big_crate_goes_where_all_the_tiles_of_its_box_are_free() {
    // The boxes around the corner (7, 9) lie on the hut at (6, 9).
    let corner = |x: i32, y: i32| (64 * x, 64 * y);
    let crates = [(300, "big", corner(7, 9)), (301, "big", corner(7, 9))];
    let place = |live: &World, id| {
        let at = live.find(id).unwrap();
        let c = live.zoo.entities[at].common.as_ref().unwrap();
        (c.x, c.y)
    };
    let look = |edit: &dyn Fn(&mut Zoo)| {
        let live = mod_back(&crates_on(hut_at((6, 9)), &crates, edit));
        // The two boxes, of four tiles each, share nothing with each other nor with the hut.
        let mut seen = BTreeSet::new();
        for id in [300, 301] {
            let (x, y) = place(&live, id);
            assert_eq!((x % 64, y % 64), (0, 0), "a corner of four tiles");
            for (i, j) in [(1, 1), (0, 1), (1, 0), (0, 0)] {
                let tile = (x / 64 - i, y / 64 - j);
                let t = live.tile_index(tile.0, tile.1).unwrap();
                assert!(seen.insert(tile) && tile != (6, 9), "{tile:?}");
                assert!(live.zoo.tiles[t].shape == 0, "{tile:?}");
                assert!(!holders(&live, tile).contains(&Some(61)), "{tile:?}");
            }
        }
        live
    };
    // The distance is that of the first tile of the box, here (8, 9) and (6, 10).
    let live = look(&|_| ());
    let first = [place(&live, 300), place(&live, 301)];
    assert_eq!(first, [corner(9, 10), corner(7, 11)]);
    // A tree on one tile of the first place, a slope or a step on one of it: another place.
    let tree = put("objects", "tree", "t", 61, centre((9, 10)));
    let trees = look(&|zoo| zoo.entities.push(tree.clone()));
    assert_ne!(place(&trees, 300), first[0]);
    let slope = look(&|zoo| zoo.tiles[10 * 14 + 9].shape = 1);
    assert_ne!(place(&slope, 300), first[0]);
    let step = look(&|zoo| zoo.tiles[10 * 14 + 9].elevation = 1);
    assert_ne!(place(&step, 300), first[0]);
    // The box holds its sixteen quarters once the crate checks its place.
    let bytes = crates_on(hut_at((6, 9)), &crates, |_| ());
    let (mut live, mut sim) = started(open(&bytes, &yard(true)), &yard(true));
    run_steps(&mut live, &mut sim, 100);
    assert_eq!(
        [300, 301].map(|id| live.held(live.find(id).unwrap())),
        [16; 2]
    );
    assert_eq!(live.held(live.find(60).unwrap()), 4);
}

/// The addition of a save with parked assignments, cut at every offset and with each byte changed:
/// it loads the same zoo, the whole of what was kept or nothing of it, and never panics.
#[test]
fn a_cut_or_changed_section_with_assignments_costs_nothing_and_never_panics() {
    let people = [
        (40, KEEPER, (12, 9), vec![ONE, FREE]),
        (41, KEEPER, (12, 8), vec![TWO]),
    ];
    let without = types("");
    let live = play(&file(SHARED, &people), "");
    let bytes = saved(&live, "");
    let start = plain_len(&live, &without);
    let whole = Zoo::addition(&bytes).unwrap().keep.unwrap();
    assert_eq!(whole.parked, [(40, ONE), (41, TWO)]);
    assert_eq!(whole.open, [(0, TWO)]);
    let check = |bytes: &[u8], play_it: bool| {
        let keep = open(bytes, &without).carried.keep;
        assert!(keep == whole || keep == Keep::default());
        if play_it {
            assert_eq!(list(&play(bytes, "Z"), 40).len(), 2);
        }
    };
    check(&bytes, true);
    for cut in start..bytes.len() {
        check(&bytes[..cut], cut % 97 == 0);
    }
    for at in start..bytes.len() {
        let mut changed = bytes.clone();
        changed[at] ^= 0x5a;
        check(&changed, at % 97 == 0);
    }
    // The content itself, with no check to hide it. Whatever is read of a changed one opens.
    let content = whole.encode();
    let records = Keep {
        records: whole.records.clone(),
        ..Keep::default()
    }
    .encode()
    .len();
    for cut in 0..content.len() {
        let read = Keep::decode(&content[..cut]);
        assert!(read.is_none() || cut == records, "cut {cut}");
    }
    for at in 0..content.len() {
        for flip in [0xa5, 0x01, 0x80] {
            let mut changed = content.clone();
            changed[at] ^= flip;
            let Some((keep, _)) = Keep::decode(&changed) else {
                continue;
            };
            assert!(keep.parked.len() <= 2 && keep.open.len() <= 1, "flip {at}");
            // The bytes of the exhibit records, the assignments and the open area: a world is made of them.
            if at >= records && (at % 7 == 0 || at + 44 > content.len()) {
                let mut zoo = Zoo::parse_in(&bytes, &types("Z")).unwrap();
                zoo.carried.keep = keep;
                zoo.bring_back(&types("Z"), true);
                let _ = play_zoo(zoo, "Z");
            }
        }
    }
}

#[test]
fn hostile_counts_and_assignments_cost_nothing() {
    let live = play(&file(SHARED, &[(40, KEEPER, (12, 9), vec![ONE])]), "");
    let mut keep = live.zoo.carried.keep.clone();
    keep.take_parked();
    let content = keep.encode();
    // The assignments and the open areas: no count at all, a count the bytes do not back, and one
    // too many or too few.
    let end = content.len() - 8;
    for (list, after) in [(end, &[0; 4][..]), (end + 4, &[])] {
        assert!(Keep::decode(&content[..list]).is_none());
        for count in [1, 2, 0x1000_0000, u32::MAX] {
            let head = [&content[..list], &count.to_le_bytes(), &[0xff; 12]].concat();
            let one = [&head, after].concat();
            assert_eq!(Keep::decode(&one).is_some(), count == 1, "{count}");
            assert!(Keep::decode(&one[..one.len() - 1]).is_none());
        }
    }
    // Tiles off the map, ids of nobody, of an animal, of a fence, the same one many times.
    let mut odd = keep.clone();
    for id in [0, 40, 100, 300, u32::MAX] {
        for tile in [[i32::MIN, i32::MAX], [-1, 0], [0, 0], [14, 12], ONE, ONE] {
            assert!(odd.push_parked((id, tile)));
        }
    }
    for mods in ["", "Z"] {
        let mut zoo = open(&saved(&live, ""), &types(mods));
        zoo.carried.keep.take_parked();
        for &p in &odd.parked {
            zoo.carried.keep.push_parked(p);
        }
        let live = play_zoo(zoo, mods);
        assert_eq!(list(&live, 40), [if mods == "Z" { "1" } else { "12" }]);
        assert!(parked(&live).iter().all(|p| p.0 == 40));
    }
    // Open areas at places the file has no record for, with gates off the map or of another
    // exhibit, the same one many times: the first record is the one of the open area.
    let mut zoo = open(&saved(&live, ""), &types("Z"));
    let open_too = &mut zoo.carried.keep.open;
    open_too.extend(
        [
            (u32::MAX, [i32::MIN; 2]),
            (99, [-1; 2]),
            (99, FREE),
            (0, TWO),
        ]
        .repeat(9),
    );
    assert_eq!(list(&play_zoo(zoo, "Z"), 40), ["1"]);
    // The bound counts them, with room for an open area for each exhibit record: as many as it
    // holds, and the section is never longer.
    let mut full = keep.clone();
    while full.push_parked((40, ONE)) {}
    full.open = vec![(0, TWO); full.exhibits.len()];
    let len = full.encode().len();
    assert!(len <= super::BOUND && len + 12 > super::BOUND, "{len}");
    let (read, left_out) = Keep::decode(&full.encode()).unwrap();
    assert!(read == full && left_out == 0);
    // And a zoo with all of them opens.
    let mut zoo = open(&saved(&live, ""), &types("Z"));
    zoo.carried.keep = full;
    assert_eq!(list(&play_zoo(zoo, "Z"), 40), ["1"]);
    // An assignment with no exhibit record is not written, nor one with no piece that waits.
    let mut bare = keep.clone();
    bare.push_parked((40, ONE));
    bare.open.push((0, TWO));
    bare.take_exhibits();
    let read = Keep::decode(&bare.encode()).unwrap().0;
    assert!(read.parked.is_empty() && read.open.is_empty() && exhibit::read(&[]).is_none());
}

/// What each fence piece that can be of a mod is made of: the walls One-Two and Two-Three, the
/// north sides of the three pens, their gates and the north side of Free; 0 is the game, 1 to 4 the
/// mods Z, V, X and W.
type Parts = [usize; 9];

/// The pens of [`file`] without the tank, made of `parts`, with the [`keepers`]. The first
/// tile of each pen is the one `first` gives, as any tile of an exhibit can be.
fn file_of_parts(parts: &Parts, first: [(i32, i32); 4]) -> Vec<u8> {
    // The zoo the people come from is the same for all.
    static FROM: OnceLock<Vec<u8>> = OnceLock::new();
    let of = |part: usize, sub| {
        (
            "fences",
            ["rail", "zrail", "vrail", "xrail", "wrail"][part],
            sub,
        )
    };
    let mut id = 100;
    let mut all = Vec::new();
    for (n, x0) in [1, 4, 7].into_iter().enumerate() {
        all.extend(ring(&mut id, (x0, 1, x0 + 2, 3), |(x, _), d| {
            match (n, x - x0, d) {
                (0 | 1, _, 2) => Some(of(parts[n], "f")),
                (1 | 2, _, 6) => None,
                (_, _, 0) => Some(of(parts[2 + n], "f")),
                (_, 1, 4) => Some(of(parts[5 + n], "g")),
                _ => Some(RAIL),
            }
        }));
    }
    all.extend(ring(&mut id, (1, 5, 3, 7), |t, d| match (t, d) {
        ((2, 7), 4) => Some(GATE),
        (_, 0) => Some(of(parts[8], "f")),
        _ => Some(RAIL),
    }));
    let mut zoo = Zoo::parse(&bytes_of(&all)).unwrap();
    let from = Zoo::parse(FROM.get_or_init(|| file(PLAIN, &keepers()))).unwrap();
    let ours = |id: u32| (300..304).contains(&id) || (40..47).contains(&id);
    let more = (from.entities.into_iter()).filter(|e| ours(e.common.as_ref().unwrap().id));
    zoo.entities.extend(more);
    (zoo.habitat_tiles, zoo.tanks) = (first.to_vec(), Vec::new());
    zoo.habitat_gates = from.habitat_gates[..4].to_vec();
    zoo.habitat_info = from.habitat_info[..4].to_vec();
    zoo.write(&Money::default()).unwrap()
}

/// The mods of [`Parts`], in their order.
const MODS: &str = "ZVXW";
/// The first tiles of the pens as the other files of these tests have them.
const FIRST: [(i32, i32); 4] = [(1, 1), (4, 1), (7, 1), (1, 5)];

/// The people of the zoo of parts: a keeper of each pen, two with two of them, one with none.
fn keepers() -> Vec<Person> {
    let all = [
        vec![ONE],
        vec![TWO],
        vec![THREE],
        vec![FREE],
        vec![ONE, THREE],
        vec![TWO, FREE],
    ];
    let all = all.into_iter().chain([vec![]]);
    (40..)
        .zip(all)
        .map(|(id, tiles)| (id, KEEPER, (12, 9), tiles))
        .collect()
}

/// [`list`] for each of the keepers, sorted.
fn lists(live: &World) -> Vec<Vec<String>> {
    let sorted = |id| {
        let mut list = list(live, id);
        list.sort();
        list
    };
    (40..47).map(sorted).collect()
}

#[test]
fn mods_that_leave_and_come_back_one_after_the_other_change_nothing() {
    // One and Two share a wall of Z; the north of One is of X, and in the second its gate of V.
    let shared = [1, 0, 3, 0, 0, 0, 0, 0, 0];
    let gated = [1, 0, 3, 0, 0, 2, 0, 0, 0];
    // The wall of One and Two is of X, the one of Two and Three of Z.
    let row = [3, 1, 0, 0, 0, 0, 0, 0, 0];
    for (parts, steps) in [
        (shared, vec!["X", ""]),
        (shared, vec![""]),
        (shared, vec!["Z", "X"]),
        (shared, vec!["X", "", "Z"]),
        (shared, vec!["X", "", "X"]),
        (gated, vec!["XV", "X", ""]),
        (gated, vec!["X", "", "Z"]),
        (row, vec!["Z", "X"]),
    ] {
        let mut bytes = file_of_parts(&parts, FIRST);
        let full = play(&bytes, MODS);
        let mut lone = Vec::new();
        for mods in &steps {
            let live = play(&bytes, mods);
            lone = list(&live, 40);
            bytes = saved(&live, mods);
        }
        // The keeper of One has it alone as soon as it is closed.
        assert!(parts != row || lone == ["1"], "{lone:?}");
        let back = play(&bytes, MODS);
        assert_eq!(lists(&back), lists(&full), "{steps:?}");
        assert_eq!(exhibits(&back), exhibits(&full), "{steps:?}");
        // And so does the save after it.
        let next = play(&saved(&back, MODS), MODS);
        assert_eq!(lists(&next), lists(&full), "{steps:?}");
        assert_eq!(exhibits(&next), exhibits(&full), "{steps:?}");
    }
}

#[test]
fn an_exhibit_the_player_closed_meanwhile_is_an_open_area() {
    let people = [
        (40, KEEPER, (12, 9), vec![ONE]),
        (41, KEEPER, (12, 8), vec![]),
    ];
    let make = Make {
        walls: [RAIL, YRAIL],
        ..NORTH
    };
    let zoo = file(make, &people);
    let full = exhibits(&play(&zoo, "ZY"));
    let off = saved(&play(&zoo, ""), "");
    // The player builds on the other side of the line: One closes, and it is given to a keeper.
    let mut zoo = open(&off, &types(""));
    let rail = |e: &&Entity| e.type_name == "rail" && e.subtype == "f";
    let rail = zoo.entities.iter().find(rail).unwrap().clone();
    for x in [1, 2] {
        let mut own = rail.clone();
        let c = own.common.as_mut().unwrap();
        (c.id, c.x, c.y, c.rotation) = (9000 + x as u32, 64 * x + 32, 63, 4);
        zoo.entities.push(own);
    }
    zoo.id_counter = 9100;
    let mut off = play_zoo(zoo, "");
    let x = on(&off, ONE);
    move_gate(&mut off, x, 0);
    give(&mut off, 41, ONE, "");
    for _ in 0..2 {
        off = play(&saved(&off, ""), "");
        assert_eq!(off.zoo.carried.opened, 0);
        assert_eq!(off.zoo.carried.keep.exhibits.len(), 4);
        assert_eq!(parked(&off), [(40, ONE), (41, [1, 1])]);
        assert_eq!(
            (list(&off, 40).len(), list(&off, 41)),
            (0, vec!["1".into()])
        );
    }
    // A fence elsewhere that comes back changes nothing for them.
    let part = play(&saved(&off, ""), "Y");
    assert_eq!([40, 41].map(|id| list(&part, id).join(" ")), ["", "1"]);
    let back = play(&saved(&part, "Y"), "ZY");
    assert_eq!([40, 41].map(|id| list(&back, id).join(" ")), ["1", "1"]);
    assert_eq!(exhibits(&back), full);
}

/// Another piece of the exhibit `x` on the edge of the grounds, the `nth`, becomes its gate.
fn move_gate(live: &mut World, x: u32, nth: usize) {
    let on = |t: Option<usize>| live.exhibits().region(t?);
    let edge = |at: &usize| {
        let slot = live
            .slot(*at)
            .filter(|_| live.zoo.entities[*at].class == "fences");
        slot.is_some_and(|(t, d)| {
            on(Some(t)) == Some(x) && on(live.neighbour(t, d)) == Some(crate::exhibit::GROUNDS)
        })
    };
    let pieces: Vec<usize> = (0..live.zoo.entities.len()).filter(edge).collect();
    let piece = pieces[nth % pieces.len()];
    let id = live.zoo.entities[piece].common.as_ref().unwrap().id;
    live.set_gate(x, id);
}

#[test]
fn an_open_area_whose_gate_is_moved_and_that_opens_to_the_grounds_is_still_one() {
    // The wall of One and Two is of Z, the north of Two of V.
    let bytes = file_of_parts(&[1, 0, 0, 2, 0, 0, 0, 0, 0], FIRST);
    let full = play(&bytes, MODS);
    for nth in 0..12 {
        let mut off = play(&bytes, "V");
        assert_eq!(off.zoo.carried.opened, 2);
        let x = on(&off, ONE);
        move_gate(&mut off, x, nth);
        // The area opens too: that is told, and it is no third exhibit that waits.
        let open = play(&saved(&off, "V"), "");
        assert_eq!(open.zoo.carried.opened, 1);
        assert_eq!(open.zoo.carried.keep.exhibits.len(), 2);
        assert_eq!(parked(&open), parked(&off));
        let next = play(&saved(&open, ""), "");
        assert_eq!(next.zoo.carried.opened, 0);
        let back = play(&saved(&next, ""), MODS);
        assert_eq!(lists(&back), lists(&full), "{nth}");
        assert_eq!(exhibits(&back), exhibits(&full), "{nth}");
    }
}

/// A small generator, for the same runs every time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) % n as u64) as usize
    }
}

/// One zoo of random parts, opened a few times with random mods on and saved, while the player
/// gives and takes exhibits and moves the gates of open areas; with all the mods back each keeper has what he had, what was given to
/// him and nothing else, and each exhibit its own record.
fn random_run(seed: u64) {
    let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mods = 1 + dice.roll(4);
    let parts: Parts = std::array::from_fn(|_| match dice.roll(5) {
        0..=2 => 0,
        _ => 1 + dice.roll(mods),
    });
    let first = FIRST.map(|(x, y)| (x + dice.roll(3) as i32, y + dice.roll(3) as i32));
    let mut bytes = file_of_parts(&parts, first);
    let full = play(&bytes, MODS);
    let mut want: Vec<BTreeSet<usize>> = [
        vec![1],
        vec![2],
        vec![3],
        vec![4],
        vec![1, 3],
        vec![2, 4],
        vec![],
    ]
    .map(BTreeSet::from_iter)
    .to_vec();
    let mut told = format!("seed {seed}: {parts:?} {first:?}");
    for _ in 0..1 + dice.roll(4) {
        let on: String = (MODS[..mods].chars())
            .filter(|_| dice.roll(2) == 0)
            .collect();
        let mut live = play(&bytes, &on);
        told += &format!(" {on:?}");
        let (who, pen) = (dice.roll(7), dice.roll(4));
        let x = on_exhibit(&live, GATES[pen]);
        match (dice.roll(4), x) {
            (0, _) => {
                told += &format!(" -{who}");
                // Nothing is dropped for him while his list is empty.
                if !list(&live, 40 + who as u32).is_empty() {
                    want[who].clear();
                }
                unassign(&mut live, 40 + who as u32, None);
            }
            (1, Some(x)) => {
                told += &format!(" +{who}:{}", pen + 1);
                // An exhibit he serves already changes nothing.
                let under = |p: &usize| on_exhibit(&live, GATES[*p]) == Some(x);
                let pens: Vec<usize> = (0..4).filter(under).map(|p| p + 1).collect();
                let name: String = pens.iter().map(usize::to_string).collect();
                if !list(&live, 40 + who as u32).contains(&name) {
                    want[who].extend(pens);
                }
                give(&mut live, 40 + who as u32, GATES[pen], &on);
            }
            (2, Some(x)) if is_open(&live, x) => {
                told += &format!(" gate {}", pen + 1);
                move_gate(&mut live, x, dice.roll(100));
            }
            _ => {}
        }
        let once: BTreeSet<_> = parked(&live).iter().collect();
        assert_eq!(once.len(), parked(&live).len(), "{told}");
        bytes = saved(&live, &on);
    }
    let back = play(&bytes, MODS);
    let want: Vec<Vec<String>> = (want.iter())
        .map(|pens| pens.iter().map(usize::to_string).collect())
        .collect();
    assert_eq!(lists(&back), want, "{told}");
    assert_eq!(exhibits(&back), exhibits(&full), "{told}");
    assert!(back.zoo.carried.keep == Keep::default(), "{told}");
}

/// Whether an exhibit lies over a kept record.
fn is_open(live: &World, x: u32) -> bool {
    let mut kept = live.zoo.carried.keep.exhibits.iter();
    kept.any(|b| {
        let (tx, ty) = exhibit::read(b).unwrap().0.0;
        on(live, [tx, ty]) == x
    })
}

/// The exhibit on a tile, if one is closed there.
fn on_exhibit(live: &World, tile: [i32; 2]) -> Option<u32> {
    let x = on(live, tile);
    live.exhibits().get(x).map(|_| x)
}

/// Random runs with fixed seeds; `KEEP_RUNS` asks for more of them.
#[test]
fn whatever_mods_leave_and_come_back_each_keeper_ends_with_his_exhibits() {
    let runs = std::env::var("KEEP_RUNS").ok().and_then(|n| n.parse().ok());
    let runs: u64 = runs.unwrap_or(200);
    std::thread::scope(|s| {
        for n in 0..4 {
            s.spawn(move || (n..runs).step_by(4).for_each(random_run));
        }
    });
}
