//! What the player is told when a missing mod left things in the zoo, and what comes back.

use std::cell::RefCell;

use super::super::start_tests::with_game_mods;
use super::tests::{kept_box, lost_box};
use super::*;
use crate::fixtures::TempDir;
use crate::profile::Profile;

fn zebras() -> (TempDir, Vec<PathBuf>) {
    let dir = TempDir::new("keep-mods");
    dir.write("Zebras/food_zeb.cfg", b"[food]\nzeb = food/zeb.cfg\n");
    dir.write(
        "Zebras/food/zeb.cfg",
        b"[Characteristics/Integers]\ncNameID = 5000\n",
    );
    let path = dir.0.join("Zebras");
    (dir, vec![path])
}

/// A map of four tiles with `n` zebra food records, each on a tile of its own.
fn zoo_of_zebras(n: u32) -> Vec<u8> {
    let at = |i: u32| {
        let mut body = crate::zoo::tests::scenery(106, 7 + i, "Zebra");
        body[4..8].copy_from_slice(&(64 * (i as i32 % 8) + 32).to_le_bytes());
        body[8..12].copy_from_slice(&96i32.to_le_bytes());
        ("food", "food", "zeb", body)
    };
    let ents: Vec<_> = (0..n).map(at).collect();
    crate::zoo::tests::file(106, 8, 8, &[], &ents)
}

fn today() -> Option<String> {
    Some("2026-12-29 10.30".to_string())
}

/// What one run of the game with the mods `mods` and the profile `profile` did with `bytes`: what
/// it told (boxes and lines, as the log has them), the zoo it saved over the same file, the
/// folder's files, and the list of ids it held.
struct Run {
    told: Vec<String>,
    saved: Vec<u8>,
    files: Vec<String>,
    ids: Vec<u32>,
}

fn run(bytes: &[u8], mods: &[PathBuf], profile: Profile) -> Run {
    let out = RefCell::new(None);
    with_game_mods("keep", "", 0, &[], (None, mods), false, |app, install| {
        app.pass(0, &[]);
        app.profile(profile);
        app.tell_missing(today);
        let path = install.0.join("My zoo.zoo");
        std::fs::write(&path, bytes).unwrap();
        assert!(app.load_saved(path.to_str().unwrap()));
        let told: Vec<String> = (app.menu_events.iter())
            .filter(|e| e.starts_with("message ") || e.starts_with("line "))
            .cloned()
            .collect();
        let ids = (app.game.as_ref().unwrap().world.zoo.entities.iter())
            .filter_map(|e| e.common.as_ref().map(|c| c.id))
            .collect();
        app.save_game(path.to_str().unwrap());
        let mut files: Vec<String> = std::fs::read_dir(&install.0)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains('('))
            .collect();
        files.sort();
        *out.borrow_mut() = Some(Run {
            told,
            saved: std::fs::read(&path).unwrap(),
            files,
            ids,
        });
    });
    out.into_inner().unwrap()
}

#[test]
fn the_kept_box_says_what_is_kept_and_comes_back_in_both_languages() {
    let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let two = names(&["Zebras", "Tanks"]);
    assert_eq!(
        kept_box(118, &two, true),
        "Il manque Zebras et 1 autre mod : 118 éléments sont gardés et reviendront avec eux."
    );
    assert_eq!(
        kept_box(118, &two, false),
        "Zebras and 1 other mod are missing: 118 things are kept and will come back with them."
    );
    let seven = names(&["Zebras", "b", "c", "d", "e", "f", "g"]);
    assert_eq!(
        kept_box(53, &seven, false),
        "Zebras and 6 other mods are missing: 53 things are kept and will come back with them."
    );
    assert_eq!(
        kept_box(53, &seven, true),
        "Il manque Zebras et 6 autres mods : 53 éléments sont gardés et reviendront avec eux."
    );
    assert_eq!(
        kept_box(1, &seven, false),
        "Zebras and 6 other mods are missing: 1 thing is kept and will come back with them."
    );
    assert_eq!(
        kept_box(1, &seven, true),
        "Il manque Zebras et 6 autres mods : 1 élément est gardé et reviendra avec eux."
    );
    let one = names(&["Zebras"]);
    assert_eq!(
        kept_box(118, &one, true),
        "Il manque Zebras : 118 éléments de ce zoo sont gardés et reviendront avec le mod."
    );
    assert_eq!(
        kept_box(1, &one, false),
        "Zebras is missing: 1 thing in this zoo is kept and will come back with the mod."
    );
    assert_eq!(
        kept_box(1, &one, true),
        "Il manque Zebras : 1 élément de ce zoo est gardé et reviendra avec le mod."
    );
    assert_eq!(
        kept_box(118, &[], false),
        "The mods for 118 things in this zoo are missing. \
         They are kept and will come back with the mods."
    );
    assert_eq!(
        kept_box(118, &[], true),
        "Il manque les mods de 118 éléments de ce zoo. \
         Ils sont gardés et reviendront avec les mods."
    );
    assert_eq!(
        kept_box(1, &[], false),
        "The mod for 1 thing in this zoo is missing. It is kept and will come back with the mod."
    );
    assert_eq!(
        kept_box(1, &[], true),
        "Il manque le mod d'un élément de ce zoo. Il est gardé et reviendra avec le mod."
    );
}

#[test]
fn the_message_lines_say_what_waits_what_came_back_and_what_is_lost() {
    assert_eq!(
        waiting_text(3, false),
        "3 things are waiting for a missing mod."
    );
    assert_eq!(
        waiting_text(1, false),
        "1 thing is waiting for a missing mod."
    );
    assert_eq!(
        waiting_text(3, true),
        "3 éléments attendent un mod manquant."
    );
    assert_eq!(waiting_text(1, true), "1 élément attend un mod manquant.");
    assert_eq!(
        back_text(3, 0, 0, false),
        "3 things came back with their mods."
    );
    assert_eq!(back_text(1, 0, 0, false), "1 thing came back with its mod.");
    assert_eq!(
        back_text(3, 0, 0, true),
        "3 éléments sont revenus avec leurs mods."
    );
    assert_eq!(
        back_text(1, 0, 0, true),
        "1 élément est revenu avec son mod."
    );
    assert_eq!(
        back_text(3, 2, 0, false),
        "3 things came back with their mods. 2 more had no room left."
    );
    assert_eq!(
        back_text(3, 2, 0, true),
        "3 éléments sont revenus avec leurs mods. 2 autres n'avaient plus de place."
    );
    assert_eq!(
        back_text(3, 1, 0, false),
        "3 things came back with their mods. 1 more had no room left."
    );
    assert_eq!(
        back_text(3, 1, 0, true),
        "3 éléments sont revenus avec leurs mods. 1 autre n'avait plus de place."
    );
    // Some still wait for another mod.
    assert_eq!(
        back_text(41, 0, 12, false),
        "41 things came back. 12 are still waiting for a missing mod."
    );
    assert_eq!(
        back_text(41, 0, 12, true),
        "41 éléments sont revenus. 12 attendent encore un mod manquant."
    );
    assert_eq!(
        back_text(1, 0, 1, false),
        "1 thing came back. 1 is still waiting for a missing mod."
    );
    assert_eq!(
        back_text(1, 0, 1, true),
        "1 élément est revenu. 1 attend encore un mod manquant."
    );
    assert_eq!(
        back_text(41, 2, 12, false),
        "41 things came back. 2 more had no room left. 12 are still waiting for a missing mod."
    );
    assert_eq!(
        back_text(0, 2, 1, true),
        "2 éléments n'avaient plus de place. 1 attend encore un mod manquant."
    );
    // None came back and some found no room: only that.
    assert_eq!(back_text(0, 2, 0, false), "2 things had no room left.");
    assert_eq!(back_text(0, 1, 0, false), "1 thing had no room left.");
    assert_eq!(
        back_text(0, 2, 0, true),
        "2 éléments n'avaient plus de place."
    );
    assert_eq!(back_text(0, 1, 0, true), "1 élément n'avait plus de place.");
    assert_eq!(
        damaged_text(false),
        "The things kept from missing mods are damaged and lost."
    );
    assert_eq!(
        damaged_text(true),
        "Les éléments gardés des mods manquants sont abîmés et perdus."
    );
}

#[test]
fn a_zoo_opened_without_its_mod_keeps_it_and_the_mod_brings_it_back() {
    let (_keep, on) = zebras();
    let fr = {
        let install = crate::fixtures::Install::new("keep-fr", &[]);
        crate::bugreport::french(&install.0)
    };
    // With the mod: nothing is told, three records are in the list.
    let first = run(&zoo_of_zebras(3), &on, Profile::Enhanced);
    assert!(
        first.told.is_empty() && first.ids == [7, 8, 9],
        "{:?}",
        first.told
    );
    // Without it: the box says they are kept, with the name, and the old file is copied.
    let gone = run(&first.saved, &[], Profile::Enhanced);
    let zebras = ["Zebras".to_string()];
    assert_eq!(gone.told, [format!("message {}", kept_box(3, &zebras, fr))]);
    assert!(gone.ids.is_empty());
    assert_eq!(gone.files.len(), 1, "{:?}", gone.files);
    // The save keeps them. Opened with the mod again, they are back where they were.
    let again = run(&gone.saved, &[], Profile::Enhanced);
    assert_eq!(again.told, [format!("line {}", waiting_text(3, fr))]);
    let back = run(&gone.saved, &on, Profile::Enhanced);
    assert_eq!(back.told, [format!("line {}", back_text(3, 0, 0, fr))]);
    assert_eq!(back.ids, [7, 8, 9]);
    // And that is saved as plain records: nothing is kept any more.
    assert!(Zoo::addition(&back.saved).unwrap().keep.is_none());
}

#[test]
fn what_still_waits_is_said_when_a_part_is_back() {
    let (_keep, on) = zebras();
    let thing = |id: u32, name: &'static str| {
        let mut body = crate::zoo::tests::scenery(106, id, "Z");
        body[4..8].copy_from_slice(&(64 * (id as i32 - 6) + 32).to_le_bytes());
        body[8..12].copy_from_slice(&96i32.to_le_bytes());
        ("food", "food", name, body)
    };
    let things = [thing(7, "zeb"), thing(8, "oth"), thing(9, "zeb")];
    let bytes = crate::zoo::tests::file(106, 8, 8, &[], &things);
    let fr = {
        let install = crate::fixtures::Install::new("keep-fr", &[]);
        crate::bugreport::french(&install.0)
    };
    let gone = run(&bytes, &[], Profile::Enhanced);
    let back = run(&gone.saved, &on, Profile::Enhanced);
    assert_eq!(back.told, [format!("line {}", back_text(2, 0, 1, fr))]);
    assert_eq!(back.ids, [7, 9]);
    // What this load skips itself is in the box, not on the line.
    let first = run(&bytes, &on, Profile::Enhanced);
    assert_eq!(first.told, [format!("message {}", kept_box(1, &[], fr))]);
}

#[test]
fn the_player_is_told_of_the_animals_once_when_exhibits_open() {
    let bytes = crate::zoo::keep::fence_tests::bytes();
    let first = run(&bytes, &[], Profile::Enhanced);
    let fr = {
        let install = crate::fixtures::Install::new("keep-fr", &[]);
        crate::bugreport::french(&install.0)
    };
    let line = format!("line {}", escape_text(fr));
    let n = Zoo::addition(&first.saved)
        .unwrap()
        .keep
        .unwrap()
        .records
        .len();
    let kept = format!("message {}", kept_box(n as u32, &[], fr));
    assert_eq!(first.told, [kept, line.clone()]);
    // The same after the box of what is lost.
    let mut other = bytes.clone();
    let at = other.windows(6).position(|w| w == b"fences").unwrap();
    other[at] = b'x';
    let seen = run(&other, &[], Profile::Enhanced);
    assert_eq!(
        seen.told,
        [format!("message {}", lost_box(1, &[], fr)), line]
    );
    // They opened at that load: the next one says only what waits.
    let again = run(&first.saved, &[], Profile::Enhanced);
    assert_eq!(again.told.len(), 1, "{:?}", again.told);
    assert!(!again.told[0].contains(escape_text(fr)));
    // The Original keeps no exhibit, and says what is lost.
    let original = run(&bytes, &[], Profile::Faithful);
    assert_eq!(original.told.len(), 1);
}

#[test]
fn a_message_line_told_with_a_box_waits_for_it_to_close() {
    let shown = |app: &mut App| app.interface().unwrap().text(7001);
    with_game_mods("keep-line", "", 0, &[], (None, &[]), false, |app, _| {
        app.pass(0, &[]);
        let bytes = crate::zoo::tests::file(106, 8, 8, &[], &[]);
        let zoo = Zoo::parse(&bytes).unwrap();
        app.open_zoo(zoo, Money::default(), true).unwrap();
        app.say("box");
        app.tell_line("one");
        app.tell_line("two");
        app.pass(100, &[]);
        app.pass(200, &[]);
        assert_ne!(shown(app), Some(b"one".to_vec()));
        app.ui.as_mut().unwrap().answer(1);
        // Each is held for 8 s, in turn, while the zoo's own messages come.
        for now in 3..175 {
            app.pass(100 * now, &[]);
            let ui = app.ui.as_mut().unwrap();
            ui.message(format!("unhappy {now}").as_bytes(), 2);
            match now {
                5..80 => assert_eq!(shown(app), Some(b"one".to_vec()), "{now}"),
                85..160 => assert_eq!(shown(app), Some(b"two".to_vec()), "{now}"),
                _ => {}
            }
        }
        assert!(shown(app).unwrap().starts_with(b"unhappy"));
        assert!(app.notes.lines.is_empty());
        // With no box (the scenario of the test ended with one) it is said at once.
        app.ui.as_mut().unwrap().answer(1);
        app.tell_line("three");
        assert!(app.notes.lines.is_empty());
        // And a load forgets the lines of the zoo before.
        app.say("box");
        app.tell_line("four");
        let zoo = Zoo::parse(&bytes).unwrap();
        app.open_zoo(zoo, Money::default(), true).unwrap();
        assert!(app.notes.lines.is_empty());
    });
}

#[test]
fn the_original_keeps_nothing_says_lost_and_brings_nothing_back() {
    let (_keep, on) = zebras();
    let first = run(&zoo_of_zebras(3), &on, Profile::Enhanced);
    let gone = run(&first.saved, &[], Profile::Enhanced);
    let fr = {
        let install = crate::fixtures::Install::new("keep-fr", &[]);
        crate::bugreport::french(&install.0)
    };
    // The same file with the mod off, in Original: today's box, and the old file is copied.
    let zebras = ["Zebras".to_string()];
    let original = run(&first.saved, &[], Profile::Faithful);
    assert_eq!(
        original.told,
        [format!("message {}", lost_box(3, &zebras, fr))]
    );
    assert_eq!(original.files.len(), 1);
    assert!(Zoo::addition(&original.saved).unwrap().keep.is_none());
    // A file that holds kept records, opened by Original, counts as a zoo that lacks them: with
    // the mod on or off, and nothing comes back.
    for (mods, names) in [(&on[..], &[][..]), (&[][..], &zebras[..])] {
        let seen = run(&gone.saved, mods, Profile::Faithful);
        assert_eq!(seen.told, [format!("message {}", lost_box(3, names, fr))]);
        assert!(seen.ids.is_empty());
        assert_eq!(seen.files.len(), 1);
        assert!(Zoo::addition(&seen.saved).unwrap().keep.is_none());
    }
}

#[test]
fn a_damaged_section_is_told_on_the_message_line_and_the_old_file_is_copied() {
    let (_keep, on) = zebras();
    let first = run(&zoo_of_zebras(2), &on, Profile::Enhanced);
    let gone = run(&first.saved, &[], Profile::Enhanced);
    let mut cut = gone.saved.clone();
    cut.truncate(cut.len() - 5);
    let fr = {
        let install = crate::fixtures::Install::new("keep-fr", &[]);
        crate::bugreport::french(&install.0)
    };
    let seen = run(&cut, &on, Profile::Enhanced);
    assert_eq!(seen.told, [format!("line {}", damaged_text(fr))]);
    assert_eq!(seen.files.len(), 1);
    assert!(seen.ids.is_empty());
}

#[test]
fn what_would_really_be_lost_wins_the_box_over_what_is_kept() {
    // A record of a class that is not kept next to one that is.
    let bytes = crate::zoo::tests::file(
        106,
        8,
        8,
        &[],
        &[
            (
                "food",
                "food",
                "zeb",
                crate::zoo::tests::scenery(106, 7, "Z"),
            ),
            (
                "bogus",
                "bogus",
                "lost",
                crate::zoo::tests::scenery(106, 8, "F"),
            ),
        ],
    );
    let seen = run(&bytes, &[], Profile::Enhanced);
    let fr = {
        let install = crate::fixtures::Install::new("keep-fr", &[]);
        crate::bugreport::french(&install.0)
    };
    assert_eq!(seen.told, [format!("message {}", lost_box(1, &[], fr))]);
    // The kept one is in the save all the same.
    assert_eq!(
        Zoo::addition(&seen.saved)
            .unwrap()
            .keep
            .unwrap()
            .records
            .len(),
        1
    );
}

/// The pictures of the box of kept things and of the message line when things came back, on the
/// game screen of the install `ZT_DATA_DIR_FR` at 800 by 600, each with a sharp crop enlarged by a
/// whole factor, written into `KEEP_PICTURES_OUT`.
#[test]
#[ignore = "needs the game and writes pictures: set ZT_DATA_DIR_FR and KEEP_PICTURES_OUT"]
fn the_pictures_of_the_kept_box_and_the_line() {
    use crate::render::MapRenderer;
    let (Some(data), Some(out)) = (
        std::env::var_os("ZT_DATA_DIR_FR"),
        std::env::var_os("KEEP_PICTURES_OUT"),
    ) else {
        return eprintln!("skipped: no KEEP_PICTURES_OUT folder to write into");
    };
    let out = PathBuf::from(out);
    fs::create_dir_all(&out).unwrap();
    let vfs = crate::vfs::Vfs::open(Path::new(&data)).unwrap();
    let cat = crate::entity::Catalogue::load(&vfs).unwrap();
    let (zoo, money) = Zoo::parse_money_in(&vfs.read("maps/lg_lake.zoo").unwrap(), &cat).unwrap();
    let mut app = App::new(
        MapRenderer::new(&vfs, &cat),
        zoo.clone(),
        crate::camera::Settings::default(),
        crate::timing::Timers::new(66, 16, 200),
        (800, 600),
    )
    .unwrap();
    app.set_interface(super::tests::question_box(data.as_os_str()));
    app.start_run(zoo, money, None, false);
    let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    // (name, what to show, the crop: x, y, width, height and the factor)
    type Crop = (usize, usize, usize, usize, usize);
    let cases: [(&str, String, bool, Crop); 4] = [
        (
            "box-fr",
            kept_box(118, &names(&["Zebras", "Tanks"]), true),
            true,
            (200, 200, 400, 200, 3),
        ),
        (
            "box-en",
            kept_box(118, &names(&["Zebras", "Tanks"]), false),
            true,
            (200, 200, 400, 200, 3),
        ),
        (
            "line-fr",
            back_text(3, 0, 0, true),
            false,
            (0, 0, 800, 40, 2),
        ),
        (
            "line-fr-room",
            back_text(3, 2, 0, true),
            false,
            (0, 0, 800, 40, 2),
        ),
    ];
    let mut now = 0;
    for (name, text, boxed, (x0, y0, w, h, k)) in cases {
        match boxed {
            true => app.say(&text),
            false => app.tell_line(&text),
        }
        let mut frame = None;
        for _ in 0..6 {
            now += 66;
            if let Some(f) = app.pass(now, &[]) {
                frame = Some(crate::Framebuffer {
                    width: f.width,
                    height: f.height,
                    pixels: f.pixels.clone(),
                });
            }
        }
        let frame = frame.expect("a picture");
        let file = fs::File::create(out.join(format!("keep-{name}.png"))).unwrap();
        crate::sprite::write_png(&frame, std::io::BufWriter::new(file)).unwrap();
        let mut crop = crate::Framebuffer::new((w * k) as u32, (h * k) as u32);
        for y in 0..h * k {
            for x in 0..w * k {
                let from = ((y0 + y / k) * 800 + x0 + x / k) * 4;
                let to = (y * w * k + x) * 4;
                crop.pixels[to..to + 4].copy_from_slice(&frame.pixels[from..from + 4]);
            }
        }
        let file = fs::File::create(out.join(format!("keep-{name}-x{k}.png"))).unwrap();
        crate::sprite::write_png(&crop, std::io::BufWriter::new(file)).unwrap();
        if boxed {
            app.pass(now + 66, &super::super::start_tests::click(400, 380));
        }
    }
}

/// What the goal files `s/g.scn` (the goal `a`) and, when `with`, `s/g_mod.scn` (`n1` and `n2`) do
/// with the saved zoo `bytes` (the first one is made when it is `None`, with the states of the
/// timer, `a`, `n1` and `n2` as `[0, 1, 3, 0]`): the states of the scenario and the file saved.
fn goals_run(with: bool, bytes: Option<&[u8]>, profile: Profile) -> (Vec<u32>, Vec<u8>) {
    let goal = |name: &str| format!("[{name}]\nrulea=99\narga=0\nvalue=1\n");
    let list = |names: &[&str]| {
        let list: String = names.iter().map(|n| format!("goal={n}\n")).collect();
        let secs: String = names.iter().map(|n| goal(n)).collect();
        format!("[goals]\n{list}{secs}")
    };
    let mut more = vec![(
        "s/g.scn",
        format!("[start]\nextragoals=s/g_.scn\n{}", list(&["a"])).into_bytes(),
    )];
    if with {
        more.push(("s/g_mod.scn", list(&["n1", "n2"]).into_bytes()));
    }
    let out = RefCell::new(None);
    with_game_mods("keep-goals", "", 0, &more, (None, &[]), false, |app, _| {
        app.pass(0, &[]);
        app.profile(profile);
        let zoo = match bytes {
            Some(bytes) => Zoo::parse(bytes).unwrap(),
            None => {
                let file = crate::zoo::tests::file(106, 2, 2, &[], &[]);
                let mut zoo =
                    Zoo::parse(&crate::zoo::tests::naming(file, Some("s/g.scn"))).unwrap();
                zoo.set_scenario("s/g.scn", &[0, 1, 3, 0]);
                zoo
            }
        };
        app.open_zoo(zoo, Money::default(), true).unwrap();
        let states = app.sim.scenario().map(|s| s.states()).unwrap();
        *out.borrow_mut() = Some((states, app.saved_bytes().unwrap()));
    });
    out.into_inner().unwrap()
}

#[test]
fn the_goal_a_missing_mod_had_done_stays_done_when_the_mod_is_back() {
    // With the mod: the saved states are the first run's (n1 has paid).
    let (states, first) = goals_run(true, None, Profile::Enhanced);
    assert_eq!(states, [0, 1, 3, 0]);
    // Without it: the goals of the game keep theirs, and n1's state is parked in the save.
    let (states, gone) = goals_run(false, Some(&first), Profile::Enhanced);
    assert_eq!(states, [0, 1]);
    let parked = Zoo::addition(&gone).unwrap().goals.unwrap().parked;
    assert_eq!(parked.len(), 1);
    assert_eq!(parked[0].1, "n1");
    // The mod is back: n1 is done again, and the next save parks nothing.
    let (states, back) = goals_run(true, Some(&gone), Profile::Enhanced);
    assert_eq!(states, [0, 1, 3, 0]);
    assert!(
        Zoo::addition(&back)
            .unwrap()
            .goals
            .unwrap()
            .parked
            .is_empty()
    );
    // The Original parks nothing and reads nothing: n1 starts again at 0.
    let (_, gone) = goals_run(false, Some(&first), Profile::Faithful);
    assert!(
        Zoo::addition(&gone)
            .unwrap()
            .goals
            .unwrap()
            .parked
            .is_empty()
    );
    let (states, _) = goals_run(true, Some(&gone), Profile::Faithful);
    assert_eq!(states, [0, 1, 0, 0]);
}

#[test]
fn a_missing_fence_is_kept_and_the_box_says_so_but_the_original_loses_it() {
    let mut body = crate::zoo::tests::scenery(106, 8, "F");
    body.extend([0; 16]);
    let bytes = crate::zoo::tests::file(106, 8, 8, &[], &[("fences", "fences", "lost", body)]);
    let fr = {
        let install = crate::fixtures::Install::new("keep-fr", &[]);
        crate::bugreport::french(&install.0)
    };
    let seen = run(&bytes, &[], Profile::Enhanced);
    assert_eq!(seen.told, [format!("message {}", kept_box(1, &[], fr))]);
    assert_eq!(
        Zoo::addition(&seen.saved)
            .unwrap()
            .keep
            .unwrap()
            .records
            .len(),
        1
    );
    let original = run(&bytes, &[], Profile::Faithful);
    assert_eq!(original.told, [format!("message {}", lost_box(1, &[], fr))]);
    assert!(Zoo::addition(&original.saved).unwrap().keep.is_none());
}
