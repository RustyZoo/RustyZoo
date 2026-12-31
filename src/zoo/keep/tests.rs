//! What missing mods leave in a zoo, on small mods that the tests write themselves.

use super::*;
use crate::fixtures::TempDir;
use crate::mods;
use crate::money::Money;
use crate::profile::Profile;
use crate::vfs::Vfs;

/// A definition file with a footprint of `fp` half tiles.
fn def(fp: i32) -> Vec<u8> {
    format!("[Characteristics/Integers]\ncNameID = 5000\ncFootprintX = {fp}\ncFootprintY = {fp}\n")
        .into_bytes()
}

/// A type `name` of the registry `prefix` and section `section` in the folder `at`.
fn kind(dir: &TempDir, at: &str, (prefix, section): (&str, &str), name: &str, fp: i32) {
    dir.write(
        &format!("{at}{prefix}_{name}.cfg"),
        format!("[{section}]\n{name} = {section}/{name}.cfg\n").as_bytes(),
    );
    dir.write(&format!("{at}{section}/{name}.cfg"), &def(fp));
}

const FOOD: (&str, &str) = ("food", "food");
const PATH: (&str, &str) = ("paths", "paths");
const BUILDING: (&str, &str) = ("bldg", "building");

/// The game has the food `old`, the path `walk` and the building `shed`; Zebras adds the food
/// `zeb` (2 by 2), the path `zpath` and the building `zshed`; Other adds the food `oth`.
struct Install {
    game: TempDir,
    folder: TempDir,
}

impl Install {
    fn new() -> Install {
        let game = TempDir::new("keep-game");
        game.write("zoo.ini", b"[resource]\npath=.\n");
        kind(&game, "", FOOD, "old", 1);
        kind(&game, "", PATH, "walk", 1);
        kind(&game, "", BUILDING, "shed", 2);
        let folder = TempDir::new("keep-mods");
        kind(&folder, "Zebras/", FOOD, "zeb", 2);
        kind(&folder, "Zebras/", PATH, "zpath", 1);
        kind(&folder, "Zebras/", BUILDING, "zshed", 2);
        kind(&folder, "Other/", FOOD, "oth", 1);
        Install { game, folder }
    }

    /// The types with the mods `on` (names separated by `|`).
    fn cat(&self, on: &str) -> Catalogue {
        let all = ["Zebras", "Other"];
        let mut saved: Vec<String> = on
            .split('|')
            .filter(|m| !m.is_empty())
            .map(|m| format!("+{m}"))
            .collect();
        saved.extend(
            all.iter()
                .filter(|m| !on.split('|').any(|o| o == **m))
                .map(|m| format!("-{m}")),
        );
        let list = mods::list(
            &self.folder.0,
            &mods::parse(&saved.join("|")),
            &mut Vec::new(),
        );
        let vfs = Vfs::open_with(&self.game.0, &mods::enabled(&list)).unwrap();
        Catalogue::load(&vfs).unwrap()
    }
}

/// The record of a thing of `class`, `name` and `subtype`, its id and the tile (column, row) whose
/// centre it stands on; a building has its figures after the entity base.
fn thing(
    class: &'static str,
    name: &'static str,
    id: u32,
    (tx, ty): (i32, i32),
) -> (&'static str, &'static str, &'static str, Vec<u8>) {
    let mut body = crate::zoo::tests::scenery(106, id, "N");
    for (at, n) in [(4, 64 * tx + 32), (8, 64 * ty + 32), (12, 0)] {
        body[at..at + 4].copy_from_slice(&n.to_le_bytes());
    }
    if class == "building" {
        // Users now 1, guests since, income since, price, one user (unit 3, slot 0), fill,
        // income last and this month, guests last and this month, built (8 bytes), upkeep,
        // upgrade, members.
        let words = [1u32, 5, 6, 7, 1, 3, 0, 9, 10, 11, 12, 13, 14, 15, 16, 17, 0];
        words.iter().for_each(|w| body.extend(w.to_le_bytes()));
    }
    (class, class, name, body)
}

type Things<'a> = &'a [(&'static str, &'static str, &'static str, Vec<u8>)];

fn file(things: Things) -> Vec<u8> {
    crate::zoo::tests::file(106, 8, 8, &[], things)
}

/// What a list holds of its entities that the load decides: the names, the id and the place.
type Row = (String, String, u32, i32, i32);

pub(super) fn list(zoo: &Zoo) -> Vec<Row> {
    let of = |e: &Entity| {
        let c = e.common.as_ref().unwrap();
        (e.class.clone(), e.subtype.clone(), c.id, c.x, c.y)
    };
    zoo.entities.iter().map(of).collect()
}

/// A file saved by the Enhanced version, with what its zoo keeps.
pub(super) fn saved(zoo: &Zoo) -> Vec<u8> {
    let extra = crate::zoo::Extra {
        keep: zoo.carried.keep.clone(),
        ..Default::default()
    };
    zoo.save(&Money::default(), Profile::Enhanced, &extra)
        .unwrap()
}

/// The zoo of `bytes` read with `cat`, with what missing mods left put back when `back`.
fn open(bytes: &[u8], cat: &Catalogue, back: bool) -> Zoo {
    let mut zoo = Zoo::parse_in(bytes, cat).unwrap();
    if back {
        zoo.bring_back(cat, true);
    }
    zoo
}

fn zeb_zoo() -> Vec<u8> {
    file(&[
        thing("food", "old", 10, (1, 1)),
        thing("food", "zeb", 11, (3, 3)),
        thing("paths", "zpath", 12, (5, 5)),
        thing("building", "zshed", 13, (6, 2)),
        thing("paths", "walk", 14, (1, 5)),
        thing("food", "zeb", 15, (3, 6)),
    ])
}

#[test]
fn what_a_missing_mod_left_comes_back_with_the_mod_as_if_it_had_never_gone() {
    let install = Install::new();
    let (with, without) = (install.cat("Zebras"), install.cat(""));
    let original = open(&zeb_zoo(), &with, true);
    assert_eq!(original.entities.len(), 6);
    // Without the mod: four records are gone from the list and kept for the save.
    let mut zoo = open(&zeb_zoo(), &without, true);
    assert_eq!(list(&zoo).iter().map(|e| e.2).collect::<Vec<_>>(), [10, 14]);
    assert_eq!((zoo.carried.keep.records.len(), zoo.missing.kept()), (4, 4));
    // Saved and read again without the mod: the same four are kept, and nothing is told twice.
    let mut bytes = saved(&zoo);
    let first = zoo.carried.keep.encode();
    for _ in 0..10 {
        zoo = open(&bytes, &without, true);
        assert_eq!(zoo.missing.kept(), 0);
        assert_eq!(zoo.carried.keep.records.len(), 4);
        // The id counter of the file grows with each load, as in the original; what is kept does not.
        let again = saved(&zoo);
        let (a, b) = (
            Zoo::addition(&again).unwrap(),
            Zoo::addition(&bytes).unwrap(),
        );
        assert_eq!(
            a.keep, b.keep,
            "ten saves without the mod keep the same bytes"
        );
        assert_eq!(a.keep.unwrap().encode(), first);
        bytes = again;
    }
    // With the mod back, the list is the one the file had, ids and order included.
    let back = open(&bytes, &with, true);
    assert_eq!(list(&back), list(&original));
    assert_eq!(
        back.carried.back,
        Back {
            back: 4,
            no_room: 0
        }
    );
    assert!(back.carried.keep.is_empty());
    // And that saved again keeps nothing.
    assert!(Zoo::addition(&saved(&back)).unwrap().keep.is_none());
}

#[test]
fn a_zoo_with_no_mod_missing_is_written_as_it_was() {
    let install = Install::new();
    let with = install.cat("Zebras");
    let zoo = open(&zeb_zoo(), &with, true);
    let bytes = saved(&zoo);
    assert!(Zoo::addition(&bytes).unwrap().keep.is_none());
    let plain = zoo
        .save(&Money::default(), Profile::Enhanced, &Default::default())
        .unwrap();
    assert_eq!(bytes, plain);
}

#[test]
fn only_the_enhanced_version_writes_and_brings_back() {
    let install = Install::new();
    let (with, without) = (install.cat("Zebras"), install.cat(""));
    let zoo = open(&zeb_zoo(), &without, true);
    let extra = crate::zoo::Extra {
        keep: zoo.carried.keep.clone(),
        ..Default::default()
    };
    let original = zoo
        .save(&Money::default(), Profile::Faithful, &extra)
        .unwrap();
    assert!(Zoo::addition(&original).unwrap().keep.is_none());
    // A file with kept records, read by the Original: nothing comes back, and the records count
    // as missing things, the mod being on or not.
    let kept = saved(&zoo);
    for cat in [&with, &without] {
        let mut zoo = Zoo::parse_in(&kept, cat).unwrap();
        zoo.bring_back(cat, false);
        assert_eq!(zoo.entities.len(), 2);
        assert!(zoo.carried.keep.is_empty());
        assert_eq!((zoo.missing.records(), zoo.missing.kept()), (4, 0));
    }
}

#[test]
fn guests_birds_and_rubble_are_not_kept_and_say_only_a_log() {
    let install = Install::new();
    let without = install.cat("");
    let zoo = open(
        &file(&[
            thing("guests", "gst", 20, (1, 1)),
            thing("ambient", "bird", 21, (2, 2)),
            thing("rubble", "rub", 22, (3, 3)),
            thing("animals", "zlion", 23, (4, 4)),
            ("food", "food", "zeb", vec![]),
        ]),
        &without,
        true,
    );
    // The animal's body is not one an animal has (a scenery body): nothing decodes.
    assert!(zoo.carried.keep.is_empty());
    assert_eq!((zoo.missing.records(), zoo.missing.lost()), (5, 2));
}

/// A thing made in play after the file was saved: an id above the file's counter.
fn built(class: &str, sub: &str, id: u32, (tx, ty): (i32, i32)) -> Entity {
    Entity {
        class: class.into(),
        type_name: class.into(),
        subtype: sub.into(),
        body_size: None,
        common: Some(Common {
            x: 64 * tx + 32,
            y: 64 * ty + 32,
            id,
            rotation: 2,
            ..Common::default()
        }),
    }
}

/// The ids of the list after the mod is back, with `since` made while it was missing.
fn after(since: Vec<Entity>) -> (Vec<u32>, Back) {
    let install = Install::new();
    let (with, without) = (install.cat("Zebras"), install.cat(""));
    let mut zoo = open(&zeb_zoo(), &without, true);
    zoo.entities.extend(since);
    let bytes = saved(&zoo);
    let back = open(&bytes, &with, true);
    (
        back.entities
            .iter()
            .map(|e| e.common.as_ref().unwrap().id)
            .collect(),
        back.carried.back,
    )
}

#[test]
fn what_was_built_on_the_place_wins_and_the_record_is_lost() {
    // Nothing built: all four come back.
    let (_, back) = after(vec![]);
    assert_eq!(
        back,
        Back {
            back: 4,
            no_room: 0
        }
    );
    // A shed on a quadrant of the 2 by 2 zebra food at (3, 3): the zebra food is lost, the rest stays.
    let (ids, back) = after(vec![built("building", "shed", 9000, (3, 3))]);
    assert_eq!(
        back,
        Back {
            back: 3,
            no_room: 1
        }
    );
    assert!(ids.contains(&9000) && !ids.contains(&11), "{ids:?}");
    // A path where a kept path was, and an object over a kept path: both of the paths are lost.
    let (ids, back) = after(vec![built("paths", "walk", 9001, (5, 5))]);
    assert_eq!(back.no_room, 1);
    assert!(ids.contains(&9001) && !ids.contains(&12));
    let (ids, back) = after(vec![built("building", "shed", 9002, (5, 5))]);
    assert_eq!(back.no_room, 1);
    assert!(ids.contains(&9002) && !ids.contains(&12));
    // A path made since under the 2 by 2 food at (3, 6): the food is lost.
    let (ids, back) = after(vec![built("paths", "walk", 9003, (3, 6))]);
    assert_eq!(back.no_room, 1);
    assert!(ids.contains(&9003) && !ids.contains(&15));
    // A fence slot or an unrelated tile: nothing is lost.
    let (_, back) = after(vec![built("building", "shed", 9004, (7, 7))]);
    assert_eq!(
        back,
        Back {
            back: 4,
            no_room: 0
        }
    );
}

#[test]
fn a_record_goes_after_its_neighbour_or_before_the_first_greater_id_or_at_the_end() {
    let install = Install::new();
    let (with, without) = (install.cat("Zebras"), install.cat(""));
    let order = |sell: &[u32], add: Vec<Entity>| {
        let mut zoo = open(&zeb_zoo(), &without, true);
        zoo.entities
            .retain(|e| !sell.contains(&e.common.as_ref().unwrap().id));
        zoo.entities.extend(add);
        let back = open(&saved(&zoo), &with, true);
        back.entities
            .iter()
            .map(|e| e.common.as_ref().unwrap().id)
            .collect::<Vec<_>>()
    };
    // The neighbours are there: the file's own order.
    assert_eq!(order(&[], vec![]), [10, 11, 12, 13, 14, 15]);
    // The first of the file is sold: the record that followed it is put after nothing, at the top.
    assert_eq!(order(&[10], vec![]), [11, 12, 13, 14, 15]);
    // The neighbour of 15 (the path 14) is sold and an entity with a greater id was made: before it.
    assert_eq!(
        order(&[14], vec![built("food", "old", 9000, (7, 7))]),
        [10, 11, 12, 13, 15, 9000]
    );
    // Sold and nothing greater: at the end.
    assert_eq!(order(&[14], vec![]), [10, 11, 12, 13, 15]);
}

#[test]
fn a_record_whose_id_is_taken_gets_the_next_one_of_the_counter() {
    let install = Install::new();
    let (with, without) = (install.cat("Zebras"), install.cat(""));
    let mut zoo = open(&zeb_zoo(), &without, true);
    // A thing made since took the id of a kept record.
    zoo.entities.push(built("food", "old", 11, (7, 7)));
    let counter = zoo.id_counter;
    let back = open(&saved(&zoo), &with, true);
    let ids: Vec<u32> = back
        .entities
        .iter()
        .map(|e| e.common.as_ref().unwrap().id)
        .collect();
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), ids.len(), "{ids:?}");
    assert!(ids.iter().any(|&i| i > counter), "{ids:?} {counter}");
}

#[test]
fn a_mod_back_in_part_brings_back_its_own_and_keeps_the_rest() {
    let install = Install::new();
    let file = file(&[
        thing("food", "zeb", 11, (3, 3)),
        thing("food", "oth", 12, (5, 5)),
    ]);
    let kept = saved(&open(&file, &install.cat(""), true));
    let part = open(&kept, &install.cat("Other"), true);
    assert_eq!(list(&part).iter().map(|e| e.2).collect::<Vec<_>>(), [12]);
    assert_eq!(
        part.carried.back,
        Back {
            back: 1,
            no_room: 0
        }
    );
    assert_eq!(part.carried.keep.records.len(), 1);
    // The record that stayed is the one nobody has: it is saved again, and comes back later.
    let again = saved(&part);
    let all = open(&again, &install.cat("Zebras|Other"), true);
    assert_eq!(list(&all).iter().map(|e| e.2).collect::<Vec<_>>(), [11, 12]);
}

#[test]
fn a_body_that_no_longer_fits_its_type_is_lost_with_a_log_line_and_nothing_else() {
    let install = Install::new();
    let with = install.cat("Zebras");
    let mut zoo = open(&zeb_zoo(), &install.cat(""), true);
    let bad = Left {
        names: ["food", "food", "zeb"].map(|n| n.as_bytes().to_vec()),
        locale: 1033,
        counter: 7777,
        neighbour: 0,
        id: 99,
        body: vec![1, 2, 3],
    };
    zoo.carried.keep.records.push(bad);
    zoo.bring_back(&with, true);
    assert_eq!(
        zoo.carried.back,
        Back {
            back: 4,
            no_room: 1
        }
    );
    assert!(zoo.carried.keep.is_empty());
}

/// A zebra that was in the middle of everything: a claim, a prey, a predator, a show, a seat, a
/// walk, a bite, a path, a call, and the values that are its own.
fn busy() -> Entity {
    let body = crate::zoo::tests::unit(106, 387, 40);
    let mut common = decode(b"animals", &body, 1033).unwrap();
    let a = common.animal.as_mut().unwrap();
    **a = crate::zoo::AnimalRecord {
        claim: 77,
        prey: 78,
        playing: true,
        caught_prey: true,
        tranq: true,
        rampage_target: true,
        drinking: true,
        thirsty: true,
        eating: true,
        sleeping: true,
        escape: Some(crate::zoo::Escape {
            a: [1, 2],
            b: [3, 4],
            kind: 1,
            reached: 1,
            across: 1,
            broken: 1,
        }),
        escaped: true,
        crated: true,
        rampaging: true,
        rampage: 9,
        hunger: 33,
        health: 44,
        female: true,
        ..(**a).clone()
    };
    common.staff = Some(Box::new(crate::zoo::StaffRecord {
        work: 5,
        chase: 6,
        tiles: vec![[1, 1]],
        members: vec![7, 8],
        leg: true,
        captured: 79,
        ..Default::default()
    }));
    let mut u = crate::zoo::UnitBlock {
        b1: 1,
        w1: 80,
        b2: 1,
        p1: [64, 64, 0],
        building: [3, 3],
        w2: 5,
        w3: 6,
        p2: [1, 2, 3],
        slot: 2,
        need: 3,
        w4: 9,
        flags: [(1, 12), (1, 13)],
        b5: 1,
        b6: 1,
        b7: 1,
        b8: 1,
        w5: 120,
        b9: 1,
        w9: 1,
        w6: 11,
        w7: 12,
        w8: 13,
        b10: 1,
        limited: 3,
        b11: 1,
        short: 55,
        pending: "bWalk".into(),
        records: vec![[1, 2, 0]],
        move_kind: 3,
        move_data: vec![1; 33],
        text: "t".into(),
        ..Default::default()
    };
    u.target.goal = 5;
    u.target.target = [64, 64, 0];
    u.target.active = 5;
    common.unit = Some(Box::new(u));
    Entity {
        class: "animals".into(),
        type_name: "zebra".into(),
        subtype: String::new(),
        body_size: None,
        common: Some(common),
    }
}

#[test]
fn a_unit_that_comes_back_is_at_rest_and_keeps_only_what_is_its_own() {
    let mut entity = busy();
    let before = entity.common.clone().unwrap();
    put_right(&mut entity);
    let c = entity.common.unwrap();
    // The animal: nothing that names another thing, nothing under way.
    let mut rest = (*before.animal.clone().unwrap()).clone();
    (rest.claim, rest.prey, rest.escape) = (0, 0, None);
    for flag in [
        &mut rest.playing,
        &mut rest.caught_prey,
        &mut rest.tranq,
        &mut rest.rampage_target,
        &mut rest.drinking,
        &mut rest.thirsty,
        &mut rest.eating,
        &mut rest.sleeping,
    ] {
        *flag = false;
    }
    assert_eq!(**c.animal.as_ref().unwrap(), rest);
    // What it is itself stays.
    let a = c.animal.as_ref().unwrap();
    assert_eq!(
        (a.hunger, a.health, a.female, a.escaped),
        (33, 44, true, true)
    );
    assert_eq!((a.crated, a.rampaging, a.rampage), (true, true, 9));
    // The staff member: no capture, no group.
    let s = c.staff.as_ref().unwrap();
    assert_eq!((s.captured, s.members.len(), s.leg), (0, 0, false));
    assert_eq!((s.work, s.chase, s.tiles.clone()), (5, 6, vec![[1, 1]]));
    // The unit block: the values of a unit at rest, and its own cost, crate flag and speed.
    let new = crate::zoo::fresh::unit_new(None);
    let u = c.unit.as_ref().unwrap();
    let rest = crate::zoo::UnitBlock {
        w4: 9,
        b10: 1,
        w6: 11,
        w7: 12,
        w8: 13,
        limited: 3,
        b11: 1,
        short: 55,
        ..new
    };
    assert_eq!(**u, rest);
}

#[test]
fn a_hostile_file_costs_a_few_log_lines_and_a_count() {
    let install = Install::new();
    let with = install.cat("Zebras");
    let mut zoo = open(&zeb_zoo(), &install.cat(""), true);
    let bad = |id: u32| Left {
        names: ["food", "food", "zeb"].map(|n| n.as_bytes().to_vec()),
        locale: 1033,
        counter: 7777,
        neighbour: 0,
        id,
        body: vec![1, 2, 3],
    };
    zoo.carried.keep.records.extend((100..5100).map(bad));
    let mut lines = Vec::new();
    zoo.bring_back_say(&with, true, &mut |l| lines.push(l));
    assert_eq!(zoo.carried.back.no_room, 5000);
    assert_eq!(lines.len(), 4, "{lines:?}");
    assert!(lines[3].contains("5000"), "{lines:?}");
    // A few lost records say only their own lines.
    let mut zoo = open(&zeb_zoo(), &install.cat(""), true);
    zoo.carried.keep.records.extend((100..102).map(bad));
    let mut lines = Vec::new();
    zoo.bring_back_say(&with, true, &mut |l| lines.push(l));
    assert_eq!(lines.len(), 2, "{lines:?}");
}

#[test]
fn the_records_over_the_bound_are_not_held_while_the_file_is_read() {
    let install = Install::new();
    let without = install.cat("");
    // About 6 MiB of food of a mod that is off.
    let food: Vec<_> = (0..60_000u32)
        .map(|i| thing("food", "zeb", 1000 + i, ((i % 8) as i32, 0)))
        .collect();
    let bytes = file(&food);
    assert!(bytes.len() > BOUND);
    let bytes_of = |s: &str| s.chars().map(|c| c as u8).collect::<Vec<u8>>();
    let find = |class: &str, name: &str, sub: &str| {
        let ty = without.find(class, &bytes_of(name), &bytes_of(sub));
        ty.map(|ty| ty.class)
    };
    let (zoo, ..) = Zoo::parse_to_end(&bytes, false, Some(&find)).unwrap();
    let held = &zoo.carried.keep;
    assert!(held.records.len() < 60_000 && !held.records.is_empty());
    assert!(held.encode().len() <= BOUND);
}

#[test]
fn a_kept_record_is_not_taken_from_a_file_of_another_version() {
    let install = Install::new();
    let without = install.cat("");
    let kept = saved(&open(&zeb_zoo(), &without, true));
    // The version word of the file is 105: nothing in the addition is ours to read.
    let mut old = kept.clone();
    old[4..8].copy_from_slice(&105u32.to_le_bytes());
    let zoo = Zoo::parse_in(&old, &without).unwrap();
    assert!(zoo.carried.keep.is_empty() && zoo.carried.lost);
}

#[test]
fn the_records_over_the_bound_are_lost_and_counted_as_lost() {
    let mut keep = Keep::default();
    let record = |n: u32| Left {
        names: [b"food".to_vec(), b"food".to_vec(), b"zeb".to_vec()],
        locale: 1033,
        counter: 1,
        neighbour: 0,
        id: n,
        body: vec![0; 1024 * 1024],
    };
    let fits: Vec<bool> = (0..6).map(|n| keep.push(record(n))).collect();
    assert_eq!(fits, [true, true, true, false, false, false]);
    assert!(keep.encode().len() <= BOUND);
    // Small ones fill it to the last byte it has, and the section is never over its bound.
    let small = |n: u32| Left {
        body: vec![0; 3],
        ..record(n)
    };
    while keep.push(small(9)) {}
    assert!(keep.encode().len() <= BOUND && keep.encode().len() + 64 > BOUND);
}

/// The addition of a save that keeps four records, its zoo and where the addition starts.
fn kept_file() -> (Vec<u8>, usize, Vec<Row>) {
    let install = Install::new();
    let without = install.cat("");
    let zoo = open(&zeb_zoo(), &without, true);
    let bytes = saved(&zoo);
    let plain = zoo.write(&Money::default()).unwrap();
    (bytes, plain.len(), list(&zoo))
}

#[test]
fn a_file_cut_at_every_offset_or_changed_in_every_byte_of_its_addition_loads_the_same_zoo() {
    let install = Install::new();
    let (with, without) = (install.cat("Zebras"), install.cat(""));
    let (bytes, start, live) = kept_file();
    assert!(Zoo::addition(&bytes).unwrap().keep.is_some());
    for cut in start..bytes.len() {
        let zoo = open(&bytes[..cut], &without, true);
        assert_eq!(list(&zoo), live, "cut at {cut}");
        // What is read is the whole of what was kept or nothing of it.
        let n = zoo.carried.keep.records.len();
        assert!(n == 0 || n == 4, "{n} records at {cut}");
        let back = open(&bytes[..cut], &with, true);
        assert!(back.entities.len() == 2 || back.entities.len() == 6);
    }
    for at in start..bytes.len() {
        let mut changed = bytes.clone();
        changed[at] ^= 0x5a;
        let zoo = open(&changed, &without, true);
        assert_eq!(list(&zoo), live, "byte {at}");
        let n = zoo.carried.keep.records.len();
        assert!(n == 0 || n == 4, "{n} records at {at}");
    }
}

#[test]
fn a_damaged_section_is_told_a_cut_one_too_and_a_later_layout_is_ignored() {
    let without = Install::new().cat("");
    let (bytes, start, _) = kept_file();
    let whole = open(&bytes, &without, true);
    assert!(!whole.carried.lost && !whole.carried.later);
    let mut changed = bytes.clone();
    *changed.last_mut().unwrap() ^= 1;
    assert!(open(&changed, &without, true).carried.lost);
    assert!(open(&bytes[..bytes.len() - 3], &without, true).carried.lost);
    // A later layout number: nothing of the addition is read, and it is said.
    let mut later = bytes.clone();
    later[start + 8..start + 12].copy_from_slice(&2u32.to_le_bytes());
    let zoo = open(&later, &without, true);
    assert!(zoo.carried.later && zoo.carried.keep.is_empty());
}

#[test]
fn counts_that_the_bytes_do_not_back_cost_nothing_and_neighbours_in_a_ring_end() {
    // Four billion records of no bytes.
    assert!(Keep::decode(&u32::MAX.to_le_bytes()).is_none());
    // A string longer than the section.
    let mut hostile = 1u32.to_le_bytes().to_vec();
    hostile.extend(u32::MAX.to_le_bytes());
    assert!(Keep::decode(&hostile).is_none());
    // Records that name each other as neighbours still end, and each comes back once.
    let install = Install::new();
    let with = install.cat("Zebras");
    let mut zoo = open(&file(&[]), &with, true);
    let body = thing("food", "zeb", 50, (1, 1)).3;
    let record = |id: u32, neighbour: u32| {
        let at = (id as i32 - 50) * 2 + 1;
        let mut body = body.clone();
        body[4..8].copy_from_slice(&(64 * at + 32).to_le_bytes());
        body[20..24].copy_from_slice(&id.to_le_bytes());
        Left::of([b"food", b"food", b"zeb"], (1033, 7777, neighbour), &body).unwrap()
    };
    zoo.carried.keep.records = vec![record(50, 51), record(51, 50), record(52, 52)];
    zoo.bring_back(&with, true);
    assert_eq!(
        zoo.carried.back,
        Back {
            back: 3,
            no_room: 0
        }
    );
    assert_eq!(zoo.entities.len(), 3);
}

/// The animal `zebra` of the mod at `at`, with the unit block of a fresh body.
fn zebra(id: u32, (tx, ty): (i32, i32)) -> (&'static str, &'static str, &'static str, Vec<u8>) {
    let mut body = crate::zoo::tests::unit(106, 387, id);
    let mark: Vec<u8> = [100i32, -5, 32]
        .iter()
        .flat_map(|n| n.to_le_bytes())
        .collect();
    let at = body.windows(12).position(|w| w == mark).unwrap();
    for (k, n) in [64 * tx + 32, 64 * ty + 32, 0].iter().enumerate() {
        body[at + 4 * k..at + 4 * k + 4].copy_from_slice(&n.to_le_bytes());
    }
    ("animals", "zebra", "", body)
}

fn with_animals() -> Install {
    let install = Install::new();
    install.folder.write(
        "Zebras/animal_zebra.cfg",
        b"[animals]\nzebra = animals/zebra.cfg\n",
    );
    install.folder.write(
        "Zebras/animals/zebra.cfg",
        b"[m]\n[Characteristics/Integers]\ncNameID = 5\ncFootprintX = 2\ncFootprintY = 2\n\
          cBoxFootprintX = 3\ncBoxFootprintY = 3\n",
    );
    install
}

#[test]
fn an_animal_comes_back_where_it_stood_with_its_goal_and_its_building_users_cleared() {
    let install = with_animals();
    let (with, without) = (install.cat("Zebras"), install.cat(""));
    let bytes = file(&[
        zebra(30, (2, 2)),
        thing("building", "zshed", 13, (6, 2)),
        thing("food", "old", 10, (1, 1)),
    ]);
    let original = open(&bytes, &with, true);
    let shed = original.entities[1]
        .common
        .as_ref()
        .unwrap()
        .building
        .clone()
        .unwrap();
    assert_eq!((shed.users.len(), shed.users_now), (1, 1));
    let zoo = open(&bytes, &without, true);
    assert_eq!(zoo.carried.keep.records.len(), 2);
    let back = open(&saved(&zoo), &with, true);
    assert_eq!(
        list(&back)
            .iter()
            .map(|e| (e.0.as_str(), e.2))
            .collect::<Vec<_>>(),
        [("animals", 30), ("building", 13), ("food", 10)]
    );
    let (animal, shed) = (
        back.entities[0].common.as_ref().unwrap(),
        back.entities[1].common.as_ref().unwrap(),
    );
    let before = original.entities[0].common.as_ref().unwrap();
    assert_eq!(
        (animal.x, animal.y, animal.z),
        (before.x, before.y, before.z)
    );
    let unit = animal.unit.as_ref().unwrap();
    assert_eq!(
        (
            unit.target.active,
            unit.target.active_sub,
            unit.pending_flag
        ),
        (-1, -1, 1)
    );
    assert_eq!(animal.animal, before.animal);
    let shed = shed.building.as_ref().unwrap();
    assert_eq!((shed.users.len(), shed.users_now, shed.price), (0, 0, 7));
    // Written again, the record is a record of the file: it reads back the same.
    let third = open(&saved(&back), &with, false);
    assert_eq!(list(&third), list(&back));
}

#[test]
fn a_waiting_crate_is_tested_like_an_object() {
    let install = with_animals();
    let with = install.cat("Zebras");
    let entity = |crated: bool| {
        let mut e = built("animals", "", 40, (3, 3));
        e.type_name = "zebra".into();
        let c = e.common.as_mut().unwrap();
        c.animal = Some(Box::new(crate::zoo::AnimalRecord {
            crated,
            ..Default::default()
        }));
        c.unit = Some(Box::new(crate::zoo::UnitBlock {
            b11: u8::from(crated),
            ..Default::default()
        }));
        e
    };
    let live = Zoo::parse_in(&file(&[thing("building", "shed", 1, (3, 3))]), &with).unwrap();
    let test = |e: &Entity| {
        let shape = shape_of(&with, e).unwrap();
        Standing::of(&live, &with).take(e, &shape, 7777, 0)
    };
    // The unit stands on a tile that something holds: a unit shares it.
    assert!(test(&entity(false)));
    // The crate of 3 by 3 half tiles takes the quadrants the shed holds: no room.
    assert!(!test(&entity(true)));
}

thread_local! {
    /// The steps made from a waiting neighbour to the one before it, in this thread.
    pub(super) static STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn a_long_chain_of_neighbours_that_wait_costs_once_for_all_the_records_that_end_on_it() {
    let install = Install::new();
    let cat = install.cat("Other");
    let mut zoo = Zoo::parse_in(&crate::zoo::tests::file(106, 200, 200, &[], &[]), &cat).unwrap();
    let record = |sub: &'static str, id: u32, neighbour: u32| {
        let (tx, ty) = ((id % 150) as i32, (id / 150 % 150) as i32);
        let mut body = thing("food", sub, id, (tx, ty)).3;
        body[20..24].copy_from_slice(&id.to_le_bytes());
        Left::of(
            [b"food", b"food", sub.as_bytes()],
            (1033, 7777, neighbour),
            &body,
        )
        .unwrap()
    };
    // 20,000 records of a mod that is off, each after the one before; then 20,000 of a mod that is
    // on, all after the last of the chain.
    let waiting = (1..=20_000).map(|i| record("zeb", 100_000 + i, 100_000 + i - 1));
    let back = (1..=20_000).map(|i| record("oth", i, 120_000));
    zoo.carried.keep.records = waiting.chain(back).collect();
    STEPS.set(0);
    zoo.bring_back(&cat, true);
    assert_eq!(
        zoo.carried.back,
        Back {
            back: 20_000,
            no_room: 0
        }
    );
    assert_eq!(zoo.carried.keep.records.len(), 20_000);
    // Each record of the chain is passed once, not once for each of the 20,000 that end on it.
    assert_eq!(STEPS.get(), 20_000);
}
