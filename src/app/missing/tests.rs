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

/// The box of `n` things with room for every name, lost by a save.
pub(super) fn lost_box(n: u32, names: &[String], fr: bool) -> String {
    let told = Told {
        n,
        kept: false,
        opened: false,
        names,
        fr,
    };
    box_text(told, &mut |_| true).0
}

/// [`lost_box`] for `n` things that are kept.
pub(super) fn kept_box(n: u32, names: &[String], fr: bool) -> String {
    let told = Told {
        n,
        kept: true,
        opened: false,
        names,
        fr,
    };
    box_text(told, &mut |_| true).0
}

#[test]
fn the_box_gives_the_count_and_what_to_do_and_nothing_else() {
    let m = missing(&[("animals", 7), ("building", 5), ("fences", 106)]);
    assert_eq!(
        lost_box(m.records(), &[], false),
        "The mods for 118 things in this zoo are missing. \
         If you save without them, those things will be lost."
    );
    assert_eq!(
        lost_box(m.records(), &[], true),
        "Il manque les mods de 118 éléments de ce zoo. \
         Si vous sauvegardez sans eux, ces éléments seront perdus."
    );
    // One thing is singular; ground tiles count as things.
    let one = missing(&[("animals", 1)]);
    assert_eq!(
        lost_box(one.records(), &[], false),
        "The mod for 1 thing in this zoo is missing. \
         If you save without it, that thing will be lost."
    );
    assert_eq!(
        lost_box(one.records(), &[], true),
        "Il manque le mod d'un élément de ce zoo. \
         Si vous sauvegardez sans lui, cet élément sera perdu."
    );
}

#[test]
fn the_message_line_names_the_copy() {
    assert_eq!(
        kept_text("My zoo (before 2026-12-28)", false),
        "The old zoo is kept as My zoo (before 2026-12-28)."
    );
    assert_eq!(
        kept_text("Mon zoo (avant 2026-12-28)", true),
        "L'ancien zoo est gardé sous le nom Mon zoo (avant 2026-12-28)."
    );
}

#[test]
fn the_scenario_message_names_the_file_and_a_mod() {
    assert_eq!(
        scenario_text("s/x.scn", &[], false),
        "This zoo needs the file s/x.scn, which is not here. A mod is probably missing."
    );
    assert_eq!(
        scenario_text("s/x.scn", &[], true),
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
        let told = format!("message {}", lost_box(lost.records(), &[], fr));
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

#[test]
fn a_map_of_the_games_own_files_gets_no_box_and_no_copy_and_neither_does_its_save() {
    with_menu("lost-shipped", |app, files| {
        app.pass(0, &[]);
        app.tell_missing(today);
        let path = files.0.join("map.zoo");
        fs::write(&path, lost_zoo()).unwrap();
        let (zoo, money) = Zoo::parse_money_in(&lost_zoo(), app.renderer.catalogue()).unwrap();
        let mut start = Start::load(path.to_str().unwrap());
        start.scenario = Some("scn/x".to_string());
        assert!(app.open(&start, Ok((zoo, money))));
        assert!(!app.menu_events.iter().any(|e| e.starts_with("message")));
        assert!(app.notes.old.is_none());
        // What it saves holds only what was loaded: the load of that save tells nothing.
        let saved = files.0.join("saved game.zoo");
        app.save_game(saved.to_str().unwrap());
        assert!(app.load_saved(saved.to_str().unwrap()));
        assert!(!app.menu_events.iter().any(|e| e.starts_with("message")));
        assert!(app.notes.old.is_none());
        // The same file, opened as a saved game of the player's, does tell.
        assert!(app.load_saved(path.to_str().unwrap()));
        assert!(
            app.menu_events.iter().any(|e| {
                e.starts_with("message The mod") || e.starts_with("message Il manque")
            })
        );
    });
}

/// The question box of the install in `dir`, as a run builds it, at 800 by 600.
pub(super) fn question_box(dir: &std::ffi::OsStr) -> crate::ui::interface::Interface {
    use crate::ui::layout::{Tree, installed_expansions};
    let vfs = crate::vfs::Vfs::open(Path::new(dir)).unwrap();
    let tables = crate::strings::StringTables::open(vfs.root()).unwrap();
    let mut tree = Tree::load(&vfs, "ui/gamescrn.lyt", installed_expansions(&vfs));
    let mut fonts = crate::text::Fonts::default();
    tree.resolve(800, 600, |font| {
        let (face, points) = font.map_or(("Arial", "8"), |(face, points)| {
            let string = |n: i32| u32::try_from(n).map_or("", |n| tables.string(n));
            (string(face), string(points))
        });
        fonts.get(face, points).line_height()
    });
    assert_eq!(tree.failure, None);
    crate::ui::interface::Interface::new(tree, Box::new(tables))
}

/// Names that are the worst for the box: the widest letters and the thinnest.
fn worst_names() -> Vec<String> {
    let mut names: Vec<String> = ["W", "M", "m", "A", "e", "i", "é", "0", "W ", "i "]
        .iter()
        .map(|letter| letter.repeat(100))
        .collect();
    names.push("Zebras".to_string());
    names
}

/// Each text of the box, in English and in French, with a count of up to six digits, of up to 99
/// other mods and with the sentence of the escape, shows whole in the question box of the game at
/// 800 by 600: its scroll bar has nothing to scroll. Checked on the install of `ZT_DATA_DIR` and on the one of `ZT_DATA_DIR_FR`
/// when it is set.
#[test]
#[ignore = "needs the game: set ZT_DATA_DIR to the install folder"]
fn the_texts_of_the_box_fit_it_without_scrolling() {
    let dirs = ["ZT_DATA_DIR", "ZT_DATA_DIR_FR"].map(std::env::var_os);
    assert!(dirs[0].is_some(), "ZT_DATA_DIR is not set");
    for dir in dirs.iter().flatten() {
        let mut ui = question_box(dir);
        for name in worst_names() {
            for (mods, n) in [0, 1, 2, 10, 11, 100]
                .into_iter()
                .flat_map(|m| [1, 2, 118, 999_999].map(|n| (m, n)))
            {
                for bits in 0..8 {
                    let names = vec![name.clone(); mods];
                    let told = Told {
                        n,
                        kept: bits & 1 == 0,
                        opened: bits & 2 == 0,
                        names: &names,
                        fr: bits & 4 == 0,
                    };
                    let mut fits = |t: &str| ui.text_fits(QUESTION + 6, &to_cp1252(t));
                    let (text, left) = box_text(told, &mut fits);
                    let what = format!("{told:?}: {text}");
                    assert!(ui.ask(QUESTION, &to_cp1252(&text), Buttons::OK), "{what}");
                    assert_eq!(ui.text_scrolls(QUESTION + 6), Some(false), "{what}");
                    // Without the sentence there is always room for the widest name.
                    let shown = text.matches(name.chars().next().unwrap()).count();
                    let least = if told.opened && !left { 1 } else { 6 };
                    assert!(mods == 0 || name == "Zebras" || shown >= least, "{what}");
                    assert!(told.opened || !left);
                }
            }
            for fr in [false, true] {
                for mods in [0, 1, 2, 12, 100_000] {
                    let names = vec![name.clone(); mods];
                    let text = scenario_text("freeform/unlock15a.scn", &names, fr);
                    assert!(ui.ask(QUESTION, &to_cp1252(&text), Buttons::OK));
                    assert_eq!(ui.text_scrolls(QUESTION + 6), Some(false), "{text}");
                }
            }
        }
        // The message line shows two lines: what came back, what found no room and what waits.
        assert!(ui.text(7001).is_none() && ui.tree.find(7001).is_some());
        for fr in [false, true] {
            for (back, no_room, wait) in [(999, 99, 999), (0, 999, 999), (999_999, 0, 999_999)] {
                let text = back_text(back, no_room, wait, fr);
                assert!(ui.text_fits(7001, &to_cp1252(&text)), "{text}");
            }
        }
    }
}

#[test]
fn the_box_names_the_first_missing_mod_and_counts_the_others() {
    let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let text = |n, v: &[&str], fr| lost_box(n, &names(v), fr);
    // One name, one thing: singular forms.
    assert_eq!(
        text(1, &["Zebras"], true),
        "Il manque Zebras : 1 élément de ce zoo sera perdu si vous sauvegardez."
    );
    assert_eq!(
        text(1, &["Zebras"], false),
        "Zebras is missing: 1 thing in this zoo will be lost if you save."
    );
    assert_eq!(
        text(118, &["Zebras", "Tanks"], true),
        "Il manque Zebras et 1 autre mod : 118 éléments de ce zoo seront perdus si vous sauvegardez."
    );
    assert_eq!(
        text(118, &["Zebras", "Tanks"], false),
        "Zebras and 1 other mod are missing: 118 things in this zoo will be lost if you save."
    );
    assert_eq!(
        text(5, &["A", "B", "C"], false),
        "A and 2 other mods are missing: 5 things in this zoo will be lost if you save."
    );
    assert_eq!(
        text(5, &["A", "B", "C"], true),
        "Il manque A et 2 autres mods : 5 éléments de ce zoo seront perdus si vous sauvegardez."
    );
    // No name: the text of before.
    assert!(text(2, &[], false).starts_with("The mods for 2 things"));
    // A name with a control character or spaces around it is cleaned.
    assert!(text(3, &["  A\u{7}B \n"], false).starts_with("A B is missing"));
}

#[test]
fn a_long_name_is_cut_where_the_box_is_full() {
    let told = |name: &[String], room: usize| {
        let told = Told {
            n: 3,
            kept: true,
            opened: false,
            names: name,
            fr: false,
        };
        box_text(told, &mut |t| t.chars().count() <= room).0
    };
    let long = [format!("{}é{}", "Z".repeat(20), "Z".repeat(4000))];
    let whole = "Zebras is missing: 3 things in this zoo are kept and will come back with the mod.";
    let zebras = ["Zebras".to_string()];
    assert_eq!(told(&zebras, whole.len()), whole);
    // One place less: the end of the name goes, and as little of it as does.
    assert_eq!(
        told(&zebras, whole.len() - 1),
        whole.replace("Zebras", "Ze...")
    );
    for room in 100..200 {
        let text = told(&long, room);
        assert_eq!(text.chars().count(), room, "{text}");
        assert!(text.contains("... is missing"));
    }
    // The sentence of the escape goes on the message line when it leaves no room for the name.
    let room = whole.len() + 1 + escape_text(false).len();
    let mut opened = Told {
        n: 3,
        kept: true,
        opened: true,
        names: &zebras,
        fr: false,
    };
    for (room, name, left) in [
        (room, "Zebras", false),
        (room - 2, "Z...", false),
        (room - 3, "Zebras", true),
    ] {
        let (text, still) = box_text(opened, &mut |t| t.chars().count() <= room);
        assert!(text.starts_with(&format!("{name} is missing")), "{text}");
        assert_eq!((text.ends_with(escape_text(false)), still), (!left, left));
    }
    opened.opened = false;
    assert!(!box_text(opened, &mut |_| true).1);
    // No room at all: the box scrolls, with the whole name.
    assert_eq!(told(&zebras, 0), whole);
    assert_eq!(told(&[String::new()], 0), whole.replace("Zebras", ""));
}

#[test]
fn the_scenario_message_names_the_mods_when_the_file_lists_them() {
    let one = ["Zebras".to_string()];
    assert_eq!(
        scenario_text("s/x.scn", &one, false),
        "This zoo needs the file s/x.scn, which is not here. Missing: Zebras."
    );
    assert_eq!(
        scenario_text("s/x.scn", &one, true),
        "Ce zoo a besoin du fichier s/x.scn, qui n'est pas là. Il manque : Zebras."
    );
    // One name, then how many more, so that the message always fits.
    let two = [
        "Zebras".to_string(),
        "Tanks".to_string(),
        "Pens".to_string(),
    ];
    assert_eq!(
        scenario_text("s/x.scn", &two, false),
        "This zoo needs the file s/x.scn, which is not here. Missing: Zebras and 2 more."
    );
    assert_eq!(
        scenario_text("s/x.scn", &two, true),
        "Ce zoo a besoin du fichier s/x.scn, qui n'est pas là. Il manque : Zebras et 2 autres."
    );
}

#[test]
fn a_ground_no_type_has_is_logged_but_tells_nothing_and_keeps_nothing() {
    let cfg: String = (0..3).map(|n| format!("[g{n}]\ntype={n}\n")).collect();
    let more = [("terrain/tilete.cfg", cfg.into_bytes())];
    with_game("lost-ground-only", "", &more, None, |app, files| {
        app.pass(0, &[]);
        app.tell_missing(today);
        let path = files.0.join("My zoo.zoo");
        // The test map has a tile of the ground 3, which this install does not know.
        fs::write(&path, crate::zoo::tests::file(106, 2, 2, &[], &[])).unwrap();
        assert!(app.load_saved(path.to_str().unwrap()));
        assert!(!app.menu_events.iter().any(|e| e.starts_with("message")));
        assert!(app.notes.old.is_none());
    });
}
