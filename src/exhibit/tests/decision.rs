//! The show decision of a tank made in play (shows 31.1, 31.2): the show info and its id, the wall
//! morph, the links to the plain tanks and the grandstand pass, on flat synthetic ground.

use super::tank::{put_wall, ring, tank_shape, tanks, wall};
use super::*;
use crate::config::Config;
use crate::entity::{Catalogue, EntityType};
use crate::show::{Move, info_of};
use crate::zoo::{Show, ShowInfo};
use std::sync::Arc;

/// Closes the square of tiles `x0..=x1` by `y0..=y1` with pieces of `class`, one by one.
pub(super) fn build(
    world: &mut World,
    class: &'static str,
    (x0, y0, x1, y1): (i32, i32, i32, i32),
) {
    world.begin();
    for (class, p) in ring(class, x0, y0, x1, y1) {
        put_wall(world, class, p);
    }
}

pub(super) fn id_at(world: &World, x: usize, y: usize) -> u32 {
    world.tank_at(y * SIZE as usize + x).unwrap()
}

fn info(world: &World, x: usize, y: usize) -> Option<&ShowInfo> {
    info_of(world, id_at(world, x, y))
}

fn ids(world: &World) -> Vec<u16> {
    let mut ids: Vec<u16> = world
        .zoo
        .shows
        .infos
        .iter()
        .flatten()
        .map(|i| i.id)
        .collect();
    ids.sort_unstable();
    ids
}

#[test]
fn a_show_tank_built_in_play_spends_two_show_ids_and_holds_the_second() {
    // 31.1 points 2 and 6, 31.2 step 0 and points 1 and 6: the temporary exhibit draws the first.
    let bench = [("bench", 3 * 64 + 16, 3 * 64 + 16)];
    let mut world = tanks(&[], &bench, &[]);
    world.units.ai_ticks = 500;
    build(&mut world, "show", (0, 0, 1, 1));
    let first = info(&world, 0, 0).unwrap();
    assert_eq!((first.id, first.frequency, first.next), (1002, 90, 590));
    assert_eq!(
        (first.index, first.schedule.len(), first.records.len()),
        (0, 0, 0)
    );
    assert!(first.events.is_empty() && first.show == Show::default());
    assert_eq!(
        (first.upkeep, first.receipts, first.attendance),
        ([0; 3], [0; 3], [0; 3])
    );
    build(&mut world, "show", (3, 0, 4, 1));
    assert_eq!(info(&world, 3, 0).unwrap().id, 1004);
    // The third has a bench in it: the question is open and the info is there already.
    build(&mut world, "show", (2, 3, 3, 4));
    assert_eq!(info(&world, 2, 3).unwrap().id, 1006);
    let declined = id_at(&world, 2, 3);
    world.decline_tank(declined);
    assert_eq!(
        ids(&world),
        [1002, 1004],
        "the declined tank takes its info away"
    );
    // Its two numbers are not given back.
    build(&mut world, "show", (5, 5, 6, 6));
    assert_eq!(info(&world, 5, 5).unwrap().id, 1008);
    // A plain tank has none and spends none.
    build(&mut world, "tank", (0, 3, 1, 4));
    assert!(info(&world, 0, 3).is_none() && ids(&world).len() == 3);
    assert_eq!(world.zoo.shows.next_show, 1008);
}

#[test]
fn a_tank_that_already_has_a_show_info_keeps_it_through_a_decision_and_its_new_half_gets_its_own() {
    // 31.1 point 3 and 31.2 point 11: a show tank cut in two.
    let mut world = tanks(&[], &[], &[]);
    build(&mut world, "show", (2, 2, 5, 2));
    let n = crate::show::info_slot(&world, id_at(&world, 2, 2)).unwrap();
    world.zoo.shows.infos[n].as_mut().unwrap().frequency = 45;
    put_wall(&mut world, "show", (3, 2, 2));
    let (a, b) = (info(&world, 2, 2).unwrap(), info(&world, 5, 2).unwrap());
    let (kept, new) = if a.id == 1002 { (a, b) } else { (b, a) };
    assert_eq!(
        (kept.id, kept.frequency),
        (1002, 45),
        "the old info is kept"
    );
    // One draw for the new half (O27).
    assert_eq!((new.id, new.frequency), (1003, 90));
}

#[test]
fn a_tank_that_fails_the_show_test_loses_its_show_info_and_so_does_a_deleted_one() {
    // 31.1 point 5 and 31.5 point 1.
    let mut world = tanks(&[], &[], &[]);
    build(&mut world, "show", (2, 2, 3, 3));
    build(&mut world, "show", (5, 5, 6, 6));
    assert_eq!(ids(&world), [1002, 1004]);
    // A plain wall in the first: the lines no longer all pass.
    let piece = at(&world, 2, 2, 0);
    let plain = tank_shape(&Entity {
        class: "tank".into(),
        ..entity("tank", 2, 2, 0)
    });
    let mut wall = entity("tank", 2, 2, 0);
    wall.subtype = "f".into();
    world.swap(piece, wall, plain).unwrap();
    assert!(
        id_at(&world, 2, 2) > 0
            && !world
                .tank_at(2 * 8 + 2)
                .and_then(|t| world.tank(t))
                .unwrap()
                .show
    );
    assert_eq!(ids(&world), [1004]);
    // The second is opened to the grounds: it is gone, and its info with it.
    let line = at(&world, 5, 5, 0);
    assert!(world.remove(line));
    assert!(ids(&world).is_empty());
}

#[test]
fn the_plain_copy_of_a_wall_on_a_shared_line_becomes_a_show_wall_and_is_not_sold() {
    // 31.1 point 4.2: a show tank against a plain tank.
    let mut world = tanks(&[], &[], &[]);
    build(&mut world, "tank", (1, 2, 2, 3));
    world.begin();
    let mut pieces = ring("show", 3, 2, 4, 3);
    pieces.retain(|&(_, p)| !(p.0 == 3 && p.2 == 6));
    for (class, p) in pieces {
        put_wall(&mut world, class, p);
    }
    let show = id_at(&world, 3, 2);
    let class = |x: i32, y: i32, d: usize| {
        let t = world.tile_index(x, y).unwrap();
        world.zoo.entities[world.edge(t, d).unwrap()].class.clone()
    };
    assert_eq!(class(3, 2, 6), "show", "the copy is a show wall");
    assert_eq!(class(3, 3, 6), "show");
    assert_eq!(class(2, 2, 2), "tank", "the plain tank keeps its wall");
    assert!(world.refused(show).is_empty(), "nothing is sold");
    assert!(world.tank(show).unwrap().show);
}

fn dolphin() -> Catalogue {
    let text = "[Global]\nDefaultSubtype=m\n[m/tricks]\ntrick=tail\n[m/tricks/tail]\nid=11209\ntype=0\n\
        name=Tricktailwalk\ncomplexity=2\nsatisfaction=3\nsatisfactiondelta=3\nminimumdepth=0\n\
        defaultavailable=1\nkeeperpretrick=bTrickStart\n";
    let mut cat = Catalogue::default();
    cat.push(EntityType {
        class: "animals",
        type_name: b"dolphin".to_vec(),
        subtype: Vec::new(),
        file: None,
        config: Some(Arc::new(Config::parse(text.as_bytes()).unwrap())),
        name_id: 5402,
        footprint: [2, 2, 1],
        height: 0,
    });
    cat
}

/// A plain tank at (1..2, 2..3) on ground `plain` high, holding a dolphin, and a show tank built
/// against its east side: the two tanks.
fn dolphin_tanks(plain: i32) -> (World, Catalogue, u32, u32) {
    let high: Vec<(usize, i32)> = [(1, 2), (2, 2), (1, 3), (2, 3)]
        .map(|(x, y)| (y * SIZE as usize + x, plain))
        .into();
    let mut world = tanks(&[], &[], &high);
    build(&mut world, "tank", (1, 2, 2, 3));
    let mut e = entity("animals", 1, 2, 0);
    e.type_name = "dolphin".into();
    let animal = world.add(e.clone(), tank_shape(&e)).unwrap();
    world.take_moves();
    world.begin();
    let mut pieces = ring("show", 3, 2, 4, 3);
    pieces.retain(|&(_, p)| !(p.0 == 3 && p.2 == 6));
    for (class, p) in pieces {
        put_wall(&mut world, class, p);
    }
    let show = id_at(&world, 3, 2);
    (world, dolphin(), animal, show)
}

#[test]
fn a_show_tank_built_against_a_filled_plain_tank_is_linked_and_takes_its_dolphins_in() {
    // 31.2 point 12 (the portal flag is another issue) and point 10.
    let (mut world, cat, animal, show) = dolphin_tanks(0);
    let plain = id_at(&world, 1, 2);
    assert_eq!(world.exhibits().get(show).unwrap().show_near, [plain]);
    assert_eq!(world.exhibits().get(plain).unwrap().show_near, [show]);
    // Nothing but the link made a record: the units of the plain tank join with the next step.
    let n = crate::show::info_slot(&world, show).unwrap();
    assert!(
        world.zoo.shows.infos[n]
            .as_ref()
            .unwrap()
            .records
            .is_empty()
    );
    crate::show::settle(&mut world, &cat);
    let info = world.zoo.shows.infos[n].as_ref().unwrap();
    assert_eq!(info.schedule, [5402]);
    let record = info.record(5402).unwrap();
    assert_eq!(record.units, [animal]);
    assert!(
        world
            .zoo
            .shows
            .scripts
            .iter()
            .any(|s| s.id == record.script && s.items.len() == 1)
    );
    // The plain tank on ground one step higher: its walls end one step above: no link.
    let (world, _, _, show) = dolphin_tanks(1);
    assert!(world.exhibits().get(show).unwrap().show_near.is_empty());
}

#[test]
fn the_grandstands_take_the_show_id_with_the_last_decision_and_not_before() {
    // 31.2 points 1 and 9: the pass is noted when the name is answered, not when the info is made.
    let bench = [("bench", 3 * 64 + 16, 3 * 64 + 16)];
    let mut world = tanks(&[], &bench, &[]);
    let mut pieces = ring("show", 2, 3, 3, 4);
    let last = pieces.pop().unwrap();
    world.begin();
    world.take_moves();
    for (class, p) in pieces {
        put_wall(&mut world, class, p);
    }
    let e = wall(last.0, last.1);
    world.add(e.clone(), tank_shape(&e)).unwrap();
    let asked = world.take_moves();
    assert!(
        !asked.contains(&Move::Associate),
        "the question is open: {asked:?}"
    );
    assert!(info(&world, 2, 3).is_some());
    let id = id_at(&world, 2, 3);
    world.accept_tank(id);
    assert!(
        !world.take_moves().contains(&Move::Associate),
        "the name is open"
    );
    world.give_gate(id);
    assert!(world.take_moves().contains(&Move::Associate));
}

#[test]
fn the_counter_of_a_loaded_zoo_moves_up_by_two_for_each_of_its_show_tanks() {
    // 31.6 point 5: the load made two fresh ids for each (31.2 step 0), the stored info replaced one.
    let mut pieces = ring("show", 2, 2, 3, 3);
    pieces.extend(ring("show", 5, 5, 6, 6));
    pieces.extend(ring("tank", 0, 5, 1, 6));
    let mut world = tanks(&pieces, &[], &[]);
    assert_eq!(world.zoo.shows.next_show, 1004);
    // The file holds no info: each show tank keeps the fresh one of its second making (O25).
    assert_eq!(ids(&world), [1002, 1004]);
    build(&mut world, "show", (0, 0, 1, 1));
    assert_eq!(info(&world, 0, 0).unwrap().id, 1006);
}

#[test]
fn the_tank_left_by_a_merge_keeps_one_show_info_or_none_and_notes_the_pass() {
    // 31.2 point 11: two show tanks merge into one with one info; a show tank and a plain one
    // merge into a plain one. Either way the decision ends with the grandstand pass.
    let line = |world: &World, x: i32, y: i32, d: usize| {
        let t = world.tile_index(x, y).unwrap();
        let e = world.edge(t, d).unwrap();
        world.zoo.entities[e].common.as_ref().unwrap().id
    };
    let mut pieces = ring("show", 2, 2, 5, 2);
    let last = pieces.pop().unwrap();
    let mut world = tanks(&pieces, &[], &[]);
    put_wall(&mut world, last.0, last.1);
    put_wall(&mut world, "show", (3, 2, 2));
    assert_eq!(ids(&world).len(), 2);
    let (a, b) = (line(&world, 3, 2, 2), line(&world, 4, 2, 6));
    world.begin();
    world.take_moves();
    world.remove(a);
    world.remove(b);
    assert_eq!(world.exhibits().list().len(), 1);
    assert_eq!(ids(&world).len(), 1, "one info is left");
    assert!(world.take_moves().contains(&Move::Associate), "show, show");

    let mut world = tanks(&[], &[], &[]);
    build(&mut world, "tank", (1, 2, 2, 2));
    world.begin();
    let mut pieces = ring("show", 3, 2, 4, 2);
    pieces.retain(|&(_, p)| !(p.0 == 3 && p.2 == 6));
    for (class, p) in pieces {
        put_wall(&mut world, class, p);
    }
    assert_eq!(ids(&world).len(), 1);
    let (a, b) = (line(&world, 2, 2, 2), line(&world, 3, 2, 6));
    world.begin();
    world.take_moves();
    world.remove(a);
    world.remove(b);
    assert_eq!(world.exhibits().list().len(), 1);
    assert!(ids(&world).is_empty(), "no info is left");
    assert!(world.take_moves().contains(&Move::Associate), "show, plain");
}

/// The tile the save writes for the record that holds the show info of `world`.
fn saved_tile(world: &World) -> (i32, i32) {
    let zoo = world.saved(|_| true);
    let n = (0..zoo.habitat_tiles.len()).find(|&n| zoo.shows.info(n).is_some());
    zoo.habitat_tiles[n.unwrap()]
}

#[test]
fn a_split_leaves_the_show_info_with_the_half_that_keeps_the_tank() {
    // 31.8 points 3, 8 and 10: the info stays with the old tank, which here keeps the side away
    // from the tile its record was made with.
    let mut world = tanks(&[], &[], &[]);
    build(&mut world, "show", (2, 2, 5, 2));
    let old = id_at(&world, 2, 2);
    put_wall(&mut world, "show", (3, 2, 2));
    assert_eq!(id_at(&world, 5, 2), old, "the old tank keeps the far side");
    assert_eq!(info_of(&world, old).unwrap().id, 1002);
    let new = id_at(&world, 2, 2);
    assert_ne!(info_of(&world, new).unwrap().id, 1002);
    // The save writes a first tile of the tank that holds the info.
    let (x, y) = saved_tile(&world);
    assert_eq!(id_at(&world, x as usize, y as usize), old);
}

#[test]
fn a_save_writes_the_current_first_tile_of_the_merged_tank() {
    // 31.8 points 2 and 5: the survivor keeps its info; the record names the tank's first tile as
    // it is when saved.
    let mut world = tanks(&[], &[], &[]);
    build(&mut world, "show", (2, 2, 5, 2));
    put_wall(&mut world, "show", (3, 2, 2));
    let a = world
        .tile_index(3, 2)
        .and_then(|t| world.edge(t, 2))
        .unwrap();
    let b = world
        .tile_index(4, 2)
        .and_then(|t| world.edge(t, 6))
        .unwrap();
    let (a, b) = (
        world.zoo.entities[a].common.as_ref().unwrap().id,
        world.zoo.entities[b].common.as_ref().unwrap().id,
    );
    world.begin();
    world.remove(a);
    world.remove(b);
    assert_eq!(world.exhibits().list().len(), 1);
    let tank = world.exhibits().list()[0].clone();
    assert_eq!(ids(&world).len(), 1);
    let (x, y) = saved_tile(&world);
    assert_eq!((y as usize) * SIZE as usize + x as usize, tank.order[0]);
}

/// The plain tank on columns 1 and 2, rows 2 to 5, holds a dolphin at row 2 and one at row 5; a
/// show tank on rows 2 and 3 (`low`: 4 and 5) is built against it and takes both in.
fn two_dolphins(fixes: bool, low: bool) -> (World, Catalogue, [u32; 2], u32) {
    let mut world = tanks(&[], &[], &[]);
    build(&mut world, "tank", (1, 2, 2, 5));
    let mut animals = [0; 2];
    for (n, row) in [2, 5].into_iter().enumerate() {
        let mut e = entity("animals", 1, row, 0);
        e.type_name = "dolphin".into();
        animals[n] = world.add(e.clone(), tank_shape(&e)).unwrap();
    }
    world.take_moves();
    world.begin();
    let top = if low { 4 } else { 2 };
    let mut pieces = ring("show", 3, top, 4, top + 1);
    pieces.retain(|&(_, p)| !(p.0 == 3 && p.2 == 6));
    for (class, p) in pieces {
        put_wall(&mut world, class, p);
    }
    let (cat, show) = (dolphin(), id_at(&world, 3, top as usize));
    crate::show::settle(&mut world, &cat);
    world.fixes = fixes;
    (world, cat, animals, show)
}

/// The dolphins of the show tank's list.
fn listed(world: &World, show: u32) -> Vec<u32> {
    let info = info_of(world, show).unwrap();
    info.record(5402).map_or(Vec::new(), |r| r.units.clone())
}

#[test]
fn a_plain_tank_deleted_next_to_a_show_tank_leaves_its_animals_in_the_show() {
    // 31.5 point 5 (O24), the faithful build, issue 1147.
    let (mut world, cat, animals, show) = two_dolphins(false, false);
    assert_eq!(listed(&world, show), animals);
    let west = at(&world, 1, 2, 6);
    assert!(world.remove(west));
    crate::show::settle(&mut world, &cat);
    assert_eq!(listed(&world, show), animals);
}

#[test]
fn with_the_fixes_a_plain_tank_deleted_next_to_a_show_tank_takes_its_animals_out_of_the_show() {
    let (mut world, cat, animals, show) = two_dolphins(true, false);
    let west = at(&world, 1, 2, 6);
    assert!(world.remove(west));
    crate::show::settle(&mut world, &cat);
    assert!(listed(&world, show).is_empty(), "{animals:?}");
}

/// The plain tank is cut between rows 3 and 4: the dolphin of row 2 is on the side far from the
/// show tank (rows 4 and 5).
fn cut(fixes: bool) -> Vec<u32> {
    let (mut world, cat, animals, show) = two_dolphins(fixes, true);
    world.begin();
    put_wall(&mut world, "tank", (1, 3, 4));
    put_wall(&mut world, "tank", (2, 3, 4));
    crate::show::settle(&mut world, &cat);
    let list = listed(&world, show);
    assert!(list.contains(&animals[1]), "{list:?}");
    list.into_iter().filter(|u| *u == animals[0]).collect()
}

#[test]
fn the_animals_of_a_split_plain_tank_stay_in_the_show_in_the_faithful_build() {
    assert_eq!(cut(false).len(), 1);
}

#[test]
fn with_the_fixes_the_animals_of_the_half_of_a_split_plain_tank_far_from_the_show_leave_it() {
    assert!(cut(true).is_empty());
}
