//! The staff assignments to exhibits a missing mod opened, and the people inside when the fences
//! come back, on three pens in a row, a pen of the game alone and a tank.

use super::fence_tests::*;
use crate::entity::Catalogue;
use crate::money::Money;
use crate::profile::Profile;
use crate::sim::Sim;
use crate::staff::assign::{Outcome, assign, unassign};
use crate::unit::Part;
use crate::world::World;
use crate::zoo::keep::{Keep, Parked, exhibit};
use crate::zoo::{Clocks, Extra, Zoo, fresh};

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
    for (m, n) in [("V", "vrail"), ("X", "xrail"), ("W", "wrail")] {
        for sub in ["f", "g"] {
            if mods.contains(m) {
                all.push(kind("fences", n, sub, "[HabitatFence]\n"));
            }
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
    assert_eq!(parked(&off).len(), 4);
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
    // The keeper is of Zebras; the fence of Yaks, once open to the grounds and once shared.
    for make in [
        Make {
            north: [YRAIL; 2],
            ..PLAIN
        },
        Make {
            walls: [YRAIL, RAIL],
            ..PLAIN
        },
    ] {
        let zoo = file(make, &[(40, ("keeper", "zkeeper"), (12, 9), vec![ONE])]);
        let off = play(&zoo, "");
        assert!(off.find(40).is_none() && parked(&off).is_empty());
        let off = saved(&off, "");
        for way in [["ZY", "ZY"], ["Z", "ZY"], ["Y", "ZY"]] {
            let first = play(&off, way[0]);
            let waits = way[0] == "Z";
            assert_eq!(parked(&first), &[(40, ONE)][usize::from(!waits)..]);
            let back = play(&saved(&first, way[0]), way[1]);
            assert_eq!(list(&back, 40), ["1"], "{way:?}");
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
    // At the centre of the tile, at rest, and on the lists of the map.
    let place = back.find(50).unwrap();
    let c = back.zoo.entities[place].common.as_ref().unwrap();
    assert_eq!((c.x, c.y, c.z), (2 * 64 + 32, 32, 0));
    assert_eq!(
        c.unit.as_ref().unwrap().target.goal,
        fresh::unit_new(None).target.goal
    );
    assert!(
        back.units_on(back.tile_index(2, 0).unwrap())
            .any(|e| e == place)
    );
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
    let whole = live.zoo.carried.keep.clone();
    assert_eq!(whole.parked, [(40, ONE), (41, TWO)]);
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
            assert!(keep.parked.len() <= 2, "flip {at}");
            // The bytes of the exhibit records and the assignments: a world is made of them.
            if at >= records && (at % 7 == 0 || at + 28 > content.len()) {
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
    let end = content.len() - 4;
    // No count of assignments at all, a count the bytes do not back, and one too many or too few.
    assert!(Keep::decode(&content[..end]).is_none());
    for count in [1, 2, 0x1000_0000, u32::MAX] {
        let one = [&content[..end], &count.to_le_bytes(), &[0xff; 12]].concat();
        assert_eq!(Keep::decode(&one).is_some(), count == 1, "{count}");
        assert!(Keep::decode(&one[..one.len() - 1]).is_none());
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
    // The bound counts them: as many as it holds, and the section is never longer.
    let mut full = keep.clone();
    while full.push_parked((40, ONE)) {}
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
    bare.take_exhibits();
    let read = Keep::decode(&bare.encode()).unwrap().0;
    assert!(read.parked.is_empty() && exhibit::read(&[]).is_none());
}

mod rev;
