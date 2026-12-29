//! The names of the mods a saved zoo uses: written at a save, told in the box when they are off.

use std::cell::RefCell;

use super::super::start_tests::with_game_mods;
use super::*;
use crate::fixtures::TempDir;

/// The mods folder with `Zebras`, a mod that makes the food `zeb`.
fn zebras() -> (TempDir, Vec<PathBuf>) {
    let dir = TempDir::new("names-mods");
    dir.write("Zebras/food_zeb.cfg", b"[food]\nzeb = food/zeb.cfg\n");
    dir.write(
        "Zebras/food/zeb.cfg",
        b"[Characteristics/Integers]\ncNameID = 5000\n",
    );
    let path = dir.0.join("Zebras");
    (dir, vec![path])
}

/// A map of four tiles (the grounds 0 to 3) with one zebra food record.
fn zoo_of_zebras() -> Vec<u8> {
    let ents = [(
        "food",
        "food",
        "zeb",
        crate::zoo::tests::scenery(106, 7, "Zebra"),
    )];
    crate::zoo::tests::file(106, 2, 2, &[], &ents)
}

/// The terrain types 0 to `last`, so that the grounds after it are no type's.
fn ground(last: u32) -> Vec<(&'static str, Vec<u8>)> {
    let cfg: String = (0..=last).map(|n| format!("[g{n}]\ntype={n}\n")).collect();
    vec![("terrain/tilete.cfg", cfg.into_bytes())]
}

fn today() -> Option<String> {
    Some("2026-12-28 10.30".to_string())
}

/// The file the game saves from `bytes` opened as a zoo of the player's, with the mods `mods`.
fn saved_from(
    bytes: &[u8],
    mods: &[PathBuf],
    last_ground: u32,
    say: bool,
) -> (Vec<u8>, Vec<String>) {
    let out = RefCell::new((Vec::new(), Vec::new()));
    with_game_mods(
        "names-save",
        "",
        0,
        &ground(last_ground),
        (None, mods),
        false,
        |app, files| {
            app.pass(0, &[]);
            if say {
                app.tell_missing(today);
            }
            let path = files.0.join("My zoo.zoo");
            fs::write(&path, bytes).unwrap();
            assert!(app.load_saved(path.to_str().unwrap()));
            let boxes = app.menu_events.iter().filter(|e| e.starts_with("message"));
            out.borrow_mut().1 = boxes.cloned().collect();
            let other = files.0.join("Other.zoo");
            app.save_game(other.to_str().unwrap());
            out.borrow_mut().0 = fs::read(other).unwrap();
        },
    );
    out.into_inner()
}

fn mods_of(file: &[u8]) -> Option<Vec<String>> {
    Zoo::addition(file).unwrap().mods
}

#[test]
fn a_save_names_the_mod_that_owns_a_type_of_the_zoo_and_the_box_names_it_when_it_is_off() {
    let (_keep, on) = zebras();
    let (file, boxes) = saved_from(&zoo_of_zebras(), &on, 17, true);
    assert_eq!(mods_of(&file), Some(vec!["Zebras".to_string()]));
    assert!(boxes.is_empty(), "nothing is missing: {boxes:?}");
    // The same file, the mod off: the box names it, with one thing.
    let (again, boxes) = saved_from(&file, &[], 17, true);
    let fr = {
        let install = crate::fixtures::Install::new("names-fr", &[]);
        crate::bugreport::french(&install.0)
    };
    let zebras = ["Zebras".to_string()];
    assert_eq!(boxes, [format!("message {}", box_text(1, &zebras, fr))]);
    assert!(boxes[0].contains("Zebras"));
    // Saved without it: the record is gone and so is the name; the zoo needs no mod now.
    assert_eq!(mods_of(&again), None);
}

#[test]
fn the_name_survives_a_second_save_while_a_ground_no_type_has_is_left() {
    let (_keep, on) = zebras();
    let (file, _) = saved_from(&zoo_of_zebras(), &on, 17, false);
    // The grounds 0 to 2 exist here, the tile of the ground 3 has none: the name stays.
    let (again, _) = saved_from(&file, &[], 2, false);
    assert_eq!(mods_of(&again), Some(vec!["Zebras".to_string()]));
    let (third, _) = saved_from(&again, &[], 2, false);
    assert_eq!(mods_of(&third), mods_of(&again));
    // The same file with every ground known: nothing of a missing mod is left.
    let (gone, _) = saved_from(&file, &[], 17, false);
    assert_eq!(mods_of(&gone), None);
    // With the mod back on, it is named again for what it owns.
    let (back, _) = saved_from(&third, &on, 2, false);
    assert_eq!(mods_of(&back), None);
}

#[test]
fn a_zoo_with_no_mod_in_it_names_none_and_a_foreign_name_of_the_file_is_not_trusted() {
    let (file, _) = saved_from(&lost_zoo(), &[], 17, false);
    assert_eq!(mods_of(&file), None);
    // A file whose list holds a name the player has on but that owns nothing of the zoo.
    let (_keep, on) = zebras();
    let mut zoo = Zoo::parse(&lost_zoo()).unwrap();
    zoo.carried.mods = vec!["Zebras".into()];
    let bytes = zoo.save(
        &Money::default(),
        crate::profile::Profile::Faithful,
        &crate::zoo::Extra {
            mods: zoo.carried.mods.clone(),
            goals: None,
        },
    );
    let (file, _) = saved_from(&bytes.unwrap(), &on, 17, false);
    assert_eq!(mods_of(&file), None);
}

fn lost_zoo() -> Vec<u8> {
    let ents = [("animals", "zqlion", "male", vec![0u8; 8])];
    crate::zoo::tests::file(106, 2, 2, &[], &ents)
}

#[test]
fn a_missing_scenario_file_names_the_mods_the_file_lists_when_there_are_any() {
    let more = [("s/ok.scn", b"[start]\n".to_vec())];
    with_game_mods("names-scn", "", 0, &more, (None, &[]), false, |app, _| {
        app.pass(0, &[]);
        let fr = crate::bugreport::french(app.renderer.vfs().root());
        let zoo = |mods: &[&str]| {
            let bytes = crate::zoo::tests::naming(
                crate::zoo::tests::file(106, 2, 2, &[], &[]),
                Some("s/none.scn"),
            );
            let mut zoo = Zoo::parse(&bytes).unwrap();
            zoo.carried.mods = mods.iter().map(|m| m.to_string()).collect();
            zoo
        };
        for mods in [vec![], vec!["Zebras"], vec!["Zebras", "Tanks", "A", "B"]] {
            let names: Vec<String> = mods.iter().map(|m| m.to_string()).collect();
            let want = scenario_text("s/none.scn", &names, fr);
            let got = app.open_zoo(zoo(&mods), Money::default(), true);
            assert_eq!(got, Err(want));
        }
    });
}

#[test]
fn the_goal_states_of_a_saved_zoo_follow_the_goals_by_name_when_a_goal_file_appears() {
    let goal = |name: &str| format!("[{name}]\nrulea=99\narga=0\nvalue=1\n");
    let list = |names: &[&str]| {
        let list: String = names.iter().map(|n| format!("goal={n}\n")).collect();
        let secs: String = names.iter().map(|n| goal(n)).collect();
        format!("[goals]\n{list}{secs}")
    };
    let more = [
        (
            "s/g.scn",
            format!("[start]\nextragoals=s/g_.scn\n{}", list(&["a"])).into_bytes(),
        ),
        ("s/g_b.scn", list(&["b1"]).into_bytes()),
        // A mod's file that sorts before the one of the game.
        ("s/g_a.scn", list(&["n1", "n2"]).into_bytes()),
    ];
    with_game_mods("names-goals", "", 0, &more, (None, &[]), false, |app, _| {
        app.pass(0, &[]);
        let zoo = |goals: Option<crate::zoo::Goals>| {
            let bytes = crate::zoo::tests::naming(
                crate::zoo::tests::file(106, 2, 2, &[], &[]),
                Some("s/g.scn"),
            );
            let mut zoo = Zoo::parse(&bytes).unwrap();
            // The file was saved when only `s/g_b.scn` was there: timer, a, b1.
            zoo.set_scenario("s/g.scn", &[0, 1, 3]);
            zoo.carried.goals = goals;
            zoo
        };
        let saved = crate::zoo::Goals {
            files: vec!["s/g.scn".into(), "s/g_b.scn".into()],
            words: vec![(0, String::new()), (0, "a".into()), (1, "b1".into())],
        };
        let states = |app: &App| app.sim.scenario().map(|s| s.states());
        app.open_zoo(zoo(Some(saved.clone())), Money::default(), true)
            .unwrap();
        assert_eq!(states(app), Some(vec![0, 1, 0, 0, 3]));
        // Without the names, or with names that do not fit, the states go by position.
        app.open_zoo(zoo(None), Money::default(), true).unwrap();
        assert_eq!(states(app), Some(vec![0, 1, 3, 0, 0]));
        let mut short = saved.clone();
        short.words.pop();
        app.open_zoo(zoo(Some(short)), Money::default(), true)
            .unwrap();
        assert_eq!(states(app), Some(vec![0, 1, 3, 0, 0]));
        // The save of that game names its goals as they are now.
        let bytes = app.saved_bytes().unwrap();
        let read = Zoo::addition(&bytes).unwrap().goals.unwrap();
        assert_eq!(read.files, ["s/g.scn", "s/g_a.scn", "s/g_b.scn"]);
        let names: Vec<_> = read.words.iter().map(|(f, n)| (*f, n.as_str())).collect();
        assert_eq!(names, [(0, ""), (0, "a"), (1, "n1"), (1, "n2"), (2, "b1")]);
    });
}
