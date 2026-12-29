//! The mods a save names, on small mods that the tests write themselves.

use super::*;
use crate::fixtures::TempDir;
use crate::mods;
use crate::vfs::Vfs;

/// A food type `sub` of the folder `at` (a prefix of its paths): its registry and its definition.
fn food(dir: &TempDir, at: &str, sub: &str) {
    dir.write(
        &format!("{at}food_{sub}.cfg"),
        format!("[food]\n{sub} = food/{sub}.cfg\n").as_bytes(),
    );
    dir.write(
        &format!("{at}food/{sub}.cfg"),
        b"[Characteristics/Integers]\ncNameID = 5000\n",
    );
}

/// The terrain types `from` to `to` in the file `terrain/<file>` of the folder `at`.
fn ground(dir: &TempDir, at: &str, file: &str, from: u32, to: u32) {
    let cfg: String = (from..=to).map(|n| format!("[g{n}]\ntype={n}\n")).collect();
    dir.write(&format!("{at}terrain/{file}"), cfg.as_bytes());
}

/// The game: the food `old`, and the grounds 0 to 9.
fn game() -> TempDir {
    let install = TempDir::new("owned-game");
    install.write("zoo.ini", b"[resource]\npath=.\n");
    install.write("maps/own.scn", b"[goals]\n");
    food(&install, "", "old");
    ground(&install, "", "tilete.cfg", 0, 9);
    install
}

/// The mods: Zebras makes the food `zeb`, Other the food `oth`, Pics only replaces a file of the
/// game, Grounds adds the grounds 10 to 17, Goals brings a scenario file.
fn mods_folder() -> TempDir {
    let dir = TempDir::new("owned-mods");
    food(&dir, "Zebras/", "zeb");
    food(&dir, "Other/", "oth");
    dir.write(
        "Pics/food/old.cfg",
        b"[Characteristics/Integers]\ncNameID = 5001\n",
    );
    ground(&dir, "Grounds/", "tilete9.cfg", 10, 17);
    dir.write("Goals/maps/mod.scn", b"[goals]\n");
    dir
}

/// A zoo of 8 by 8 tiles with the grounds 0 to 17 and one entity of each type of `food`.
fn zoo(food: &[&str]) -> Zoo {
    let ents: Vec<_> = food
        .iter()
        .map(|sub| ("food", "food", *sub, vec![0u8; 8]))
        .collect();
    Zoo::parse(&crate::zoo::tests::file(106, 8, 8, &[], &ents)).unwrap()
}

/// What a save of `zoo` names, with the mods `on` (names separated by `|`, in order) on and the
/// others off.
fn named(zoo: &Zoo, on: &str, goals: Option<Goals>) -> Vec<String> {
    let (game, folder) = (game(), mods_folder());
    let all = ["Zebras", "Other", "Pics", "Grounds", "Goals"];
    let off = all.iter().filter(|m| !on.split('|').any(|o| o == **m));
    let off: Vec<String> = off.map(|m| format!("-{m}")).collect();
    let saved: Vec<String> = on.split('|').map(|m| format!("+{m}")).collect();
    let saved = [saved, off].concat().join("|");
    let list = mods::list(&folder.0, &mods::parse(&saved), &mut Vec::new());
    let vfs = Vfs::open_with(&game.0, &mods::enabled(&list)).unwrap();
    let cat = Catalogue::load(&vfs).unwrap();
    let types = terrain::types(&vfs);
    let names: Vec<String> = vfs.mod_names().map(str::to_string).collect();
    let owner = |file: &str| vfs.mod_owner(file);
    let mods = Installed {
        names: &names,
        owner: &owner,
    };
    extra(zoo, &cat, &types, &mods, goals).mods
}

#[test]
fn a_zoo_names_the_mod_that_owns_a_type_of_it_and_no_other() {
    // Another mod that is on, and one that only replaces a file of the game, are not named.
    let on = "Zebras|Other|Pics";
    assert_eq!(named(&zoo(&["zeb", "old"]), on, None), ["Zebras"]);
    assert_eq!(named(&zoo(&["old"]), on, None), Vec::<String>::new());
    assert_eq!(named(&zoo(&["oth", "zeb"]), on, None), ["Zebras", "Other"]);
    assert_eq!(named(&zoo(&["zeb", "zeb", "zeb"]), on, None), ["Zebras"]);
    // Off: it owns nothing now.
    assert!(named(&zoo(&["zeb"]), "Other", None).is_empty());
}

#[test]
fn the_names_come_in_the_order_of_the_page_and_a_name_twice_counts_once() {
    let on = "Other|Zebras";
    assert_eq!(named(&zoo(&["zeb", "oth"]), on, None), ["Other", "Zebras"]);
}

#[test]
fn a_ground_a_mod_defines_names_it_only_while_a_tile_has_it() {
    let on = "Grounds|Zebras";
    assert_eq!(named(&zoo(&[]), on, None), ["Grounds"]);
    // The grounds 0 to 3 only: nothing of the mod.
    let small = Zoo::parse(&crate::zoo::tests::file(106, 2, 2, &[], &[])).unwrap();
    assert!(named(&small, on, None).is_empty());
}

#[test]
fn a_goal_file_and_the_scenario_file_name_their_mod_when_it_is_the_one_served() {
    let goals = |files: &[&str]| {
        Some(Goals {
            files: files.iter().map(|f| f.to_string()).collect(),
            words: Vec::new(),
            parked: Vec::new(),
        })
    };
    let small = Zoo::parse(&crate::zoo::tests::file(106, 2, 2, &[], &[])).unwrap();
    let on = "Goals|Pics";
    assert_eq!(
        named(&small, on, goals(&["maps/mod.scn", "maps/own.scn"])),
        ["Goals"]
    );
    assert!(named(&small, on, goals(&["maps/own.scn"])).is_empty());
    assert!(named(&small, "Pics", goals(&["maps/mod.scn"])).is_empty());
}

#[test]
fn a_name_of_the_file_that_is_not_on_stays_while_a_ground_no_type_has_is_left() {
    let mut z = zoo(&[]);
    z.carried.mods = vec![
        "Zebras".into(),
        "Gone".into(),
        "Gone".into(),
        "Grounds".into(),
    ];
    // The grounds 10 to 17 are in the zoo and the mod that has them is off: ground is left.
    assert_eq!(named(&z, "Zebras", None), ["Gone", "Grounds"]);
    // With the mod on there is none left: the names of the file are dropped.
    assert_eq!(named(&z, "Zebras|Grounds", None), ["Grounds"]);
    // A zoo whose tiles are all of known grounds carries nothing.
    let mut small = Zoo::parse(&crate::zoo::tests::file(106, 2, 2, &[], &[])).unwrap();
    small.carried.mods = z.carried.mods.clone();
    assert!(named(&small, "Zebras", None).is_empty());
}

#[test]
fn a_name_of_the_file_that_is_not_on_stays_while_a_parked_goal_is_left() {
    let goals = |parked: Vec<(u32, String, u32)>| {
        Some(Goals {
            files: vec!["maps/own.scn".into()],
            words: Vec::new(),
            parked,
        })
    };
    let mut small = Zoo::parse(&crate::zoo::tests::file(106, 2, 2, &[], &[])).unwrap();
    small.carried.mods = vec!["Gone".into()];
    // Nothing of the missing mod is left but a goal state parked for it.
    assert!(named(&small, "Zebras", goals(Vec::new())).is_empty());
    assert!(named(&small, "Zebras", None).is_empty());
    assert_eq!(
        named(&small, "Zebras", goals(vec![(1, "n1".into(), 4)])),
        ["Gone"]
    );
}

#[test]
fn with_no_mod_on_and_no_name_to_carry_nothing_is_looked_at() {
    let z = zoo(&["old"]);
    let looked = std::cell::Cell::new(0);
    let owner = |_: &str| {
        looked.set(looked.get() + 1);
        None
    };
    let mods = Installed {
        names: &[],
        owner: &owner,
    };
    let (game, folder) = (game(), mods_folder());
    let vfs = Vfs::open_with(&game.0, &[]).unwrap();
    let cat = Catalogue::load(&vfs).unwrap();
    let got = extra(&z, &cat, &terrain::types(&vfs), &mods, None);
    assert!(got.mods.is_empty() && got.goals.is_none());
    assert_eq!(looked.get(), 0);
    drop(folder);
}

#[test]
fn the_names_a_file_lists_that_are_not_on_are_found_once_each_in_order() {
    let list = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let got = absent(&list(&["B", "A", "B", "C", "A"]), &list(&["A"]));
    assert_eq!(got, ["B", "C"]);
    assert!(absent(&[], &list(&["A"])).is_empty());
}

#[test]
fn a_run_with_no_window_names_the_same_mods_as_the_game() {
    let (game, folder) = (game(), mods_folder());
    let list = mods::list(
        &folder.0,
        &mods::parse("+Zebras|+Other|+Pics|-Grounds|-Goals"),
        &mut Vec::new(),
    );
    let vfs = Vfs::open_with(&game.0, &mods::enabled(&list)).unwrap();
    let cat = Catalogue::load(&vfs).unwrap();
    let owned = Owned::of(&vfs, &cat, &terrain::types(&vfs));
    assert_eq!(owned.extra(&zoo(&["zeb", "old"]), &cat).mods, ["Zebras"]);
    assert_eq!(owned.extra(&zoo(&["old"]), &cat).mods, Vec::<String>::new());
}
