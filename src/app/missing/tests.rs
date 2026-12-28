//! The box of a zoo read without all its content, and the copy of its old file.

use super::super::start_tests::with_game;
use super::*;

fn missing(parts: &[(&str, u32)]) -> Missing {
    let mut m = Missing::default();
    for (class, n) in parts {
        for i in 0..*n {
            m.add(class, &format!("t{i}"), "");
        }
    }
    m
}

#[test]
fn the_box_gives_the_count_the_first_three_kinds_and_what_to_do() {
    let m = missing(&[("animals", 7), ("building", 5), ("fences", 106)]);
    assert_eq!(
        box_text(&m, false, true),
        "This zoo uses mods that are not here. 118 things are missing: 7 animals, 5 buildings \
         and 106 fences. Put the mods back before you save, or they are lost. \
         The old file will be kept as a copy."
    );
    assert_eq!(
        box_text(&m, true, true),
        "Ce zoo utilise des mods qui ne sont pas là. Il manque 118 éléments : 7 animaux, \
         5 bâtiments et 106 clôtures. Remettez les mods avant de sauvegarder, sinon ils sont \
         perdus. L'ancien fichier sera gardé en copie."
    );
}

#[test]
fn more_than_three_kinds_end_with_and_more_and_one_thing_is_singular() {
    let m = missing(&[
        ("animals", 7),
        ("building", 5),
        ("objects", 2),
        ("fences", 106),
        ("paths", 1),
    ]);
    let text = box_text(&m, false, false);
    assert_eq!(
        text,
        "This zoo uses mods that are not here. 121 things are missing: 7 animals, 5 buildings, \
         2 scenery items and more. Put the mods back before you save, or they are lost."
    );
    assert!(box_text(&m, true, false).contains("2 éléments de décor et d'autres. Remettez"));
    let one = missing(&[("animals", 1)]);
    assert_eq!(
        box_text(&one, false, true),
        "This zoo uses a mod that is not here. 1 thing is missing: 1 animal. \
         Put the mod back before you save, or it is lost. The old file will be kept as a copy."
    );
    assert_eq!(
        box_text(&one, true, true),
        "Ce zoo utilise un mod qui n'est pas là. Il manque 1 élément : 1 animal. \
         Remettez le mod avant de sauvegarder, sinon il est perdu. \
         L'ancien fichier sera gardé en copie."
    );
    let two = missing(&[("guests", 2), ("keeper", 1)]);
    assert!(box_text(&two, false, false).contains("2 guests and 1 staff member."));
    assert!(box_text(&two, true, false).contains("2 visiteurs et 1 employé."));
}

#[test]
fn ground_tiles_are_the_last_kind_of_the_box() {
    let mut m = missing(&[("animals", 1)]);
    m.add_ground(
        &[crate::zoo::Tile {
            elevation: 0,
            shape: 0,
            terrain: 9,
            edges: 0,
        }; 2],
        |_| false,
    );
    assert!(
        box_text(&m, false, false).contains("3 things are missing: 1 animal and 2 ground tiles.")
    );
    assert!(
        box_text(&m, true, false)
            .contains("Il manque 3 éléments : 1 animal et 2 cases de terrain.")
    );
}

#[test]
fn the_scenario_message_names_the_file_and_a_mod() {
    assert_eq!(
        scenario_text("s/x.scn", false),
        "This zoo needs the file s/x.scn, which is not here. A mod is probably missing."
    );
    assert_eq!(
        scenario_text("s/x.scn", true),
        "Ce zoo a besoin du fichier s/x.scn, qui n'est pas là. Il manque probablement un mod."
    );
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rustyzoo-missing-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_copy_is_named_after_the_day_and_never_written_over_a_file() {
    let dir = folder("copy");
    let old = dir.join("My zoo.zoo");
    fs::write(&old, b"old").unwrap();
    let first = keep_copy(&old, "before", "2026-12-28").unwrap().unwrap();
    assert_eq!(first, dir.join("My zoo (before 2026-12-28).zoo"));
    assert_eq!(fs::read(&first).unwrap(), b"old");
    // The same bytes under that name: it is the copy already, nothing is written.
    assert_eq!(
        keep_copy(&old, "before", "2026-12-28").unwrap().unwrap(),
        first
    );
    // Other bytes there: the copy is a new file, and the one that was there is untouched.
    fs::write(&old, b"newer").unwrap();
    let second = keep_copy(&old, "before", "2026-12-28").unwrap().unwrap();
    assert_eq!(second, dir.join("My zoo (before 2026-12-28 2).zoo"));
    assert_eq!(
        (fs::read(&first).unwrap(), fs::read(&second).unwrap()),
        (b"old".to_vec(), b"newer".to_vec())
    );
    // Another day, another word.
    let other = keep_copy(&old, "avant", "2027-01-02").unwrap().unwrap();
    assert_eq!(other, dir.join("My zoo (avant 2027-01-02).zoo"));
    assert_eq!(fs::read(&old).unwrap(), b"newer");
    // A zoo that is gone has nothing to keep; a long name is cut so the copy still has a name.
    assert_eq!(
        keep_copy(&dir.join("gone.zoo"), "before", "2026-12-28"),
        Ok(None)
    );
    let long = dir.join(format!("{}.zoo", "n".repeat(250)));
    fs::write(&long, b"x").unwrap();
    let copy = keep_copy(&long, "before", "2026-12-28").unwrap().unwrap();
    assert!(copy.file_name().unwrap().len() < 200 && copy.is_file());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_copy_that_cannot_be_made_is_an_error_and_the_hundredth_of_a_day_too() {
    let dir = folder("fail");
    // A folder is not a file to copy.
    assert!(keep_copy(&dir.join("."), "before", "2026-12-28").is_err());
    let old = dir.join("z.zoo");
    fs::write(&old, b"old").unwrap();
    for n in 1..=COPIES {
        let tag = if n == 1 {
            String::new()
        } else {
            format!(" {n}")
        };
        fs::write(
            dir.join(format!("z (before 2026-12-28{tag}).zoo")),
            format!("other {n}"),
        )
        .unwrap();
    }
    assert!(keep_copy(&old, "before", "2026-12-28").is_err());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), COPIES as usize + 1);
    fs::remove_dir_all(&dir).unwrap();
}

/// The ground types the test maps use, and the menu over an install that has them.
fn with_menu(name: &str, body: impl FnOnce(&mut App, &crate::fixtures::Install)) {
    let cfg: String = (0..18).map(|n| format!("[g{n}]\ntype={n}\n")).collect();
    let more = [("terrain/tilete.cfg", cfg.into_bytes())];
    with_game(name, "", &more, None, body);
}

/// A map with one record of a type nobody has.
fn lost_zoo() -> Vec<u8> {
    let ents = [("animals", "zqlion", "male", vec![0u8; 8])];
    crate::zoo::tests::file(106, 2, 2, &[], &ents)
}

fn today() -> Option<String> {
    Some("2026-12-28 10.30".to_string())
}

#[test]
fn a_zoo_read_without_its_content_is_copied_before_the_first_save_over_it() {
    with_menu("lost-copy", |app, files| {
        app.pass(0, &[]);
        let path = files.0.join("My zoo.zoo");
        fs::write(&path, lost_zoo()).unwrap();
        assert!(app.load_saved(path.to_str().unwrap()));
        // No player here: no box, one line on the standard error, and the file is kept.
        assert!(!app.menu_events.iter().any(|e| e.starts_with("message")));
        assert_eq!(app.notes.old.as_deref(), Some(path.as_path()));
        app.tell_missing(today);
        let word = if crate::bugreport::french(app.renderer.vfs().root()) {
            "avant"
        } else {
            "before"
        };
        let copy = files.0.join(format!("My zoo ({word} 2026-12-28).zoo"));
        // A save under another name needs no copy and leaves the file to keep.
        app.save_game(files.0.join("Other.zoo").to_str().unwrap());
        assert!(!copy.exists() && app.notes.old.is_some());
        app.save_game(path.to_str().unwrap());
        assert_eq!(fs::read(&copy).unwrap(), lost_zoo());
        assert_ne!(fs::read(&path).unwrap(), lost_zoo());
        assert!(app.notes.old.is_none());
        // The second save is the file's own: no other copy.
        app.save_game(path.to_str().unwrap());
        let copies = fs::read_dir(&files.0).unwrap().flatten();
        assert_eq!(
            copies
                .filter(|e| e.file_name().to_string_lossy().contains('('))
                .count(),
            1
        );
    });
}

#[test]
fn a_zoo_that_lacks_nothing_is_saved_with_no_copy_and_a_new_game_forgets_the_old_file() {
    with_menu("lost-none", |app, files| {
        app.pass(0, &[]);
        let path = files.0.join("saved.zoo");
        assert!(app.load_saved(path.to_str().unwrap()));
        assert!(app.notes.old.is_none());
        let lost = files.0.join("lost.zoo");
        fs::write(&lost, lost_zoo()).unwrap();
        assert!(app.load_saved(lost.to_str().unwrap()));
        assert!(app.notes.old.is_some());
        assert!(app.load_saved(path.to_str().unwrap()));
        assert!(app.notes.old.is_none());
    });
}

#[test]
fn a_player_is_told_in_a_box_and_a_copy_that_fails_stops_the_save() {
    with_menu("lost-box", |app, files| {
        app.pass(0, &[]);
        app.tell_missing(today);
        let path = files.0.join("My zoo.zoo");
        fs::write(&path, lost_zoo()).unwrap();
        assert!(app.load_saved(path.to_str().unwrap()));
        let fr = crate::bugreport::french(app.renderer.vfs().root());
        let mut lost = Missing::default();
        lost.add("animals", "zqlion", "male");
        let told = format!("message {}", box_text(&lost, fr, true));
        assert!(app.menu_events.contains(&told), "{:?}", app.menu_events);
        // Every copy of the day taken by another file: nothing is written over the old one.
        let word = if fr { "avant" } else { "before" };
        for n in 1..=COPIES {
            let tag = if n == 1 {
                String::new()
            } else {
                format!(" {n}")
            };
            fs::write(
                files.0.join(format!("My zoo ({word} 2026-12-28{tag}).zoo")),
                [n as u8],
            )
            .unwrap();
        }
        let before = fs::read(&path).unwrap();
        app.menu_events.clear();
        app.write_named(&files.0, &path, None);
        assert_eq!(fs::read(&path).unwrap(), before);
        let text = (if fr { NO_COPY.1 } else { NO_COPY.0 }).to_string();
        assert_eq!(app.menu_events, [format!("message {text}")]);
        assert!(app.notes.old.is_some());
        // The same zoo saved under another name goes through.
        app.write_named(&files.0, &files.0.join("Another.zoo"), None);
        assert!(files.0.join("Another.zoo").is_file());
    });
}

#[test]
fn tiles_of_a_ground_no_terrain_type_has_are_counted_only_when_the_install_has_types() {
    let zoo = Zoo::parse(&lost_zoo()).unwrap();
    let cfg = |n: u32| -> Vec<u8> {
        (0..n)
            .map(|n| format!("[g{n}]\ntype={n}\n"))
            .collect::<String>()
            .into_bytes()
    };
    // The test map's four tiles are the grounds 0 to 3.
    for (types, ground) in [(3, 1), (4, 0)] {
        let more = [("terrain/tilete.cfg", cfg(types))];
        with_game("lost-ground", "", &more, None, |app, _| {
            let lost = Missing::of(&zoo, app.renderer.vfs());
            assert_eq!(lost.ground_tiles(), ground, "{types} types");
        });
    }
}

#[test]
fn an_install_with_no_terrain_types_counts_no_ground() {
    let zoo = Zoo::parse(&lost_zoo()).unwrap();
    let install = crate::fixtures::Install::new("lost-no-ground", &[]);
    let vfs = crate::vfs::Vfs::open(&install.0).unwrap();
    assert_eq!(Missing::of(&zoo, &vfs).ground_tiles(), 0);
}
