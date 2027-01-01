//! The check of the mods, on small mods that the tests write themselves.

use super::*;
use crate::fixtures::{TempDir, streaming_zip};
use crate::mods;
use crate::pe::tests::library;

mod hints;

/// A definition file of a food type `name` with the name string `id`: a listed type with an
/// icon and the picture `idle` (its `.ani` is written by [`picture`]).
fn definition(id: i32, extra: &str) -> String {
    format!(
        "[Characteristics/Integers]\ncNameID = {id}\n[Member]\nfood\n[Icon]\nIcon = food/x/ic\n\
         [Animations]\nidle = idle\n{extra}"
    )
}

/// The `.ani` file of `food/<sub>/idle` and its one sprite file.
fn picture(dir: &TempDir, at: &str, sub: &str) {
    dir.write(
        &format!("{at}food/{sub}/idle/idle.ani"),
        format!("[animation]\ndir0=food\ndir1={sub}\nanimation=spr\n").as_bytes(),
    );
    dir.write(&format!("{at}food/{sub}/spr"), b"sprite");
}

/// A food type `sub` made by a registry of the mod folder `at` (a prefix of its paths), whose
/// definition is `text`, or the standard one with string `id`.
fn food(dir: &TempDir, at: &str, sub: &str, text: &str) {
    dir.write(
        &format!("{at}food_{sub}.cfg"),
        format!("[food]\n{sub} = food/{sub}.cfg\n").as_bytes(),
    );
    dir.write(&format!("{at}food/{sub}.cfg"), text.as_bytes());
}

/// The game: a base library with the string 5000, a goal pattern with two goal files, and one
/// food type `old` whose definition has no animation.
fn game() -> TempDir {
    let install = TempDir::new("mc-game");
    install.write("zoo.ini", b"[resource]\npath=.\n");
    let names: Vec<(u32, &str)> = (5000..5010).map(|id| (id, "Name")).collect();
    install.write("lang0.dll", &library(&names, &[]));
    install.write("maps/a.scn", b"[start]\nextragoals=freeform/unlock.scn\n");
    for name in ["unlock.scn", "unlock05.scn"] {
        install.write(&format!("freeform/{name}"), b"[goals]\n");
    }
    food(
        &install,
        "",
        "old",
        "[Characteristics/Integers]\ncNameID = 5000\n",
    );
    install
}

/// The mods of `mods` that are on, with the game, as the command opens them.
fn run(game: &TempDir, mods: &TempDir, saved: &str) -> Report {
    let mut warnings = Vec::new();
    let list = mods::list(&mods.0, &mods::parse(saved), &mut warnings);
    let on: Vec<mods::Mod> = list.into_iter().filter(|m| m.on).collect();
    let base = Vfs::open(&game.0).unwrap();
    let mut with = Vfs::open_with(&game.0, &mods::enabled(&on)).unwrap();
    with.apply_patches();
    check(&base, &with, &on, Mod::shown).unwrap()
}

fn lines(report: &Report) -> Vec<String> {
    report.findings.iter().map(ToString::to_string).collect()
}

/// A complete type that makes no finding: a registry, a definition, its pictures and its name.
fn good(dir: &TempDir, at: &str, sub: &str, id: i32) {
    food(dir, at, sub, &definition(id, ""));
    picture(dir, at, sub);
}

#[test]
fn a_clean_mod_and_a_replaced_game_file_are_no_finding_and_are_counted() {
    let (game, mods) = (game(), TempDir::new("mc-clean"));
    good(&mods, "Zebras/", "zeb", 5000);
    // The mod replaces a file of the game: normal, counted once for the mod.
    mods.write("Zebras/freeform/unlock.scn", b"[goals]\n");
    mods.write("Zebras/readme.txt", b"hello");
    let report = run(&game, &mods, "");
    assert!(report.findings.is_empty(), "{:?}", lines(&report));
    assert_eq!(report.mods.len(), 1);
    assert_eq!(
        (report.mods[0].name.as_str(), report.mods[0].replaces),
        ("Zebras", 1)
    );
}

#[test]
fn the_same_file_in_two_mods_says_which_wins_and_what_is_lost() {
    let (game, mods) = (game(), TempDir::new("mc-same"));
    for dir in ["A", "B"] {
        good(&mods, &format!("{dir}/"), "zeb", 5000);
        mods.write(&format!("{dir}/sounds/roar.wav"), b"w");
        // Notes that mods carry along clash with nothing.
        mods.write(&format!("{dir}/readme.txt"), b"hello");
    }
    // B's copies differ from A's, so that something is lost.
    mods.write("B/food_zeb.cfg", b"[food]\nzeb = food/zeb.cfg\n; B\n");
    mods.write("B/food/zeb.cfg", definition(5000, "; B\n").as_bytes());
    mods.write(
        "B/food/zeb/idle/idle.ani",
        b"[animation]\ndir0=food\ndir1=zeb\nanimation=spr\n; B\n",
    );
    mods.write("B/food/zeb/spr", b"other sprite");
    mods.write("B/sounds/roar.wav", b"other");
    let report = run(&game, &mods, "+B|+A");
    let got = lines(&report);
    assert_eq!(got.len(), 3, "{got:?}");
    assert!(got[0].contains("registry food_zeb.cfg"), "{got:?}");
    assert!(got[0].starts_with("B and A both have") && got[0].contains("only B's is used"));
    assert!(
        got[0].contains("types of the other mods do not exist"),
        "{got:?}"
    );
    assert!(got[1].contains("only B's version is used"), "{got:?}");
    assert!(
        got[1].contains("2 definition files (food/zeb.cfg"),
        "{got:?}"
    );
    assert!(
        got[2].contains("B's are used") && got[2].contains("sounds/roar.wav"),
        "{got:?}"
    );
    // The other order, and off: the winner changes or nothing clashes.
    assert!(lines(&run(&game, &mods, "+A|+B"))[0].contains("only A's is used"));
    assert!(run(&game, &mods, "+A|-B").findings.is_empty());
    assert!(report.findings.iter().all(|f| !f.is_error()));
}

#[test]
fn names_are_those_the_mods_page_shows() {
    let (game, mods) = (game(), TempDir::new("mc-shown"));
    mods.write("Tall Grass.ztd", b"not a zip");
    mods.write("Folder.ztd/a.cfg", b"x");
    let report = run(&game, &mods, "");
    let names: Vec<_> = report.mods.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["Folder.ztd", "Tall Grass"]);
    assert!(
        matches!(&report.findings[..], [Finding::Unusable { name, .. }] if name == "Tall Grass")
    );
    assert!(report.findings[0].is_error());
}

#[test]
fn added_things_without_a_name_say_the_language_library_is_missing() {
    let (game, mods) = (game(), TempDir::new("mc-names"));
    good(&mods, "NoLib/", "a", 7001);
    good(&mods, "WithLib/", "b", 7002);
    mods.write("WithLib/lang--b.dll", &library(&[(7002, "Bee")], &[]));
    // A type that borrows a name of the game has one.
    good(&mods, "Borrow/", "c", 5000);
    let report = run(&game, &mods, "");
    assert_eq!(
        report.findings,
        [Finding::NoName {
            name: "NoLib".into(),
            ids: vec![7001]
        }]
    );
    assert!(lines(&report)[0].contains("no language library holds 1 string number"));
    assert!(!report.findings[0].is_error());
}

#[test]
fn types_with_the_same_names_are_found_across_mods_and_in_one_mod() {
    let (game, mods) = (game(), TempDir::new("mc-types"));
    // The same three names in two mods, from registries of different names; a type that two
    // registries of one mod list with different files.
    food(&mods, "A/", "a", &definition(5000, ""));
    mods.write("A/food_a.cfg", b"[food]\ntwin = food/a.cfg\n");
    food(&mods, "B/", "b", &definition(5001, ""));
    mods.write("B/food_b.cfg", b"[food]\ntwin = food/b.cfg\n");
    mods.write("D/food_x.cfg", b"[food]\nsame = food/s1.cfg\n");
    mods.write("D/food_y.cfg", b"[food]\nsame = food/s2.cfg\n");
    mods.write("D/food/s1.cfg", definition(5002, "").as_bytes());
    mods.write("D/food/s2.cfg", definition(5003, "").as_bytes());
    let got = lines(&run(&game, &mods, "+A|+B|+D"));
    let same: Vec<_> = (got.iter())
        .filter(|l| l.contains("same class, type and subtype"))
        .collect();
    assert_eq!(same.len(), 2, "{got:?}");
    assert!(same[0].starts_with("A and B: 1 added type with the same class"));
    assert!(same[0].contains("food/food/twin"), "{got:?}");
    assert!(same[1].starts_with("D: 1 added type") && same[1].contains("only the first is used"));
}

#[test]
fn added_types_that_share_a_string_number_are_found() {
    let (game, mods) = (game(), TempDir::new("mc-ids"));
    good(&mods, "C/", "one", 5000);
    good(&mods, "C/", "two", 5000);
    good(&mods, "C/", "three", 5001);
    mods.write("C/lang--c.dll", &library(&[(5001, "Three")], &[]));
    let report = run(&game, &mods, "");
    assert_eq!(
        lines(&report),
        [
            "C: added types share a string number (food/food/one and food/food/two (5000)): \
          they show one name, and animals count as one species"
        ]
    );
}

#[test]
fn a_definition_that_lacks_what_the_game_needs_or_names_what_is_not_there() {
    let (game, mods) = (game(), TempDir::new("mc-broken"));
    // No animation section and no icon, though the panel lists it.
    let bare = "[Characteristics/Integers]\ncNameID = 5004\n[Member]\nfood\n";
    food(&mods, "M/", "bare", bare);
    // The animation file is missing.
    food(&mods, "M/", "nopic", &definition(5005, ""));
    // The animation is there and its sprite file is not.
    food(&mods, "M/", "nosprite", &definition(5006, ""));
    picture(&mods, "M/", "nosprite");
    std::fs::remove_file(mods.0.join("M/food/nosprite/spr")).unwrap();
    // A behaviour call nobody knows.
    let odd = "[BehaviorSet\\bOdd]\nf = nosuchoperation(1)\n";
    food(&mods, "M/", "badcall", &definition(5007, odd));
    picture(&mods, "M/", "badcall");
    // A picture path over 63 characters (breaks in the 2001 game only).
    let long = "x".repeat(64);
    let animated = format!(
        "[Characteristics/Integers]\ncNameID = 5008\n[Animations]\nidle = food/{long}.ani\n"
    );
    food(&mods, "M/", "longpath", &animated);
    let ani = b"[animation]\ndir0=food\ndir1=l\nanimation=spr\n";
    mods.write(&format!("M/food/{long}.ani"), ani);
    mods.write("M/food/l/spr", b"sprite");
    let report = run(&game, &mods, "");
    let problems: Vec<(String, bool)> = (report.findings.iter())
        .map(|f| match f {
            Finding::Broken { file, problem, .. } => {
                (format!("{file} {}", problem.kind()), f.is_error())
            }
            other => panic!("{other}"),
        })
        .collect();
    let expected = [
        ("food/badcall.cfg 3", true),
        ("food/bare.cfg 0", true),
        ("food/bare.cfg 1", true),
        ("food/longpath.cfg 5", false),
        ("food/nopic.cfg 2", false),
        ("food/nosprite.cfg 2", false),
    ];
    assert_eq!(problems, expected.map(|(a, b)| (a.to_string(), b)));
    let text = lines(&report).join("\n");
    assert!(text.contains("has no animation section: the original game crashes"));
    assert!(text.contains("has no icon but a panel lists it"));
    assert!(text.contains("1 behaviour call with an unknown operation"));
    assert!(text.contains("1 picture path over 63 characters"));
    assert!(text.contains("the 2001 game crashes on them, this game does not"));
}

#[test]
fn what_the_game_already_lacks_is_not_the_mods_fault() {
    let (game, mods) = (game(), TempDir::new("mc-old"));
    // The game's `old` has no animation; a mod that replaces its definition the same way adds
    // nothing, a new type without animation is found.
    mods.write(
        "R/food/old.cfg",
        b"[Characteristics/Integers]\ncNameID = 5000\n",
    );
    food(
        &mods,
        "R/",
        "new",
        "[Characteristics/Integers]\ncNameID = 5000\n",
    );
    let got = lines(&run(&game, &mods, ""));
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains("food/new.cfg") && got[0].contains("food/food/new has no animation"));
}

#[test]
fn a_goal_file_that_sorts_before_the_games_goal_files_is_found() {
    let (game, mods) = (game(), TempDir::new("mc-goals"));
    mods.write("G/freeform/unlock03.scn", b"[goals]\n");
    mods.write("G/freeform/unlock99.scn", b"[goals]\n");
    mods.write("G/freeform/other.scn", b"[goals]\n");
    let report = run(&game, &mods, "");
    assert_eq!(
        report.findings,
        [Finding::GoalOrder {
            name: "G".into(),
            file: "freeform/unlock03.scn".into(),
            scenarios: 1
        }]
    );
    assert!(!report.findings[0].is_error());
}

#[test]
fn no_mods_and_mods_that_are_off_are_nothing_to_check() {
    let (game, mods) = (game(), TempDir::new("mc-off"));
    good(&mods, "A/", "a", 5000);
    assert_eq!(run(&game, &mods, "-A"), Report::default());
    assert_eq!(
        run(&game, &TempDir::absent("mc-none"), ""),
        Report::default()
    );
}

/// An archive mod: a stored ZIP file with these members, written as `name` in `mods`.
fn archive(mods: &TempDir, name: &str, members: &[(&str, String)]) {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (member, text) in members {
        zip.start_file(*member, stored).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    mods.write(name, &zip.finish().unwrap().into_inner());
}

#[test]
fn archive_mods_are_looked_at_and_shown_without_their_ending() {
    let (game, mods) = (game(), TempDir::new("mc-zip"));
    let members = |id: i32| {
        [
            (
                "food_zeb.cfg",
                format!("[food]\nzeb = food/zeb.cfg\n; {id}\n"),
            ),
            ("food/zeb.cfg", definition(id, "")),
            (
                "food/zeb/idle/idle.ani",
                "[animation]\ndir0=food\ndir1=zeb\nanimation=spr\n".to_string(),
            ),
            ("food/zeb/spr", "sprite".to_string()),
        ]
    };
    archive(&mods, "Zebras.ztd", &members(5000));
    assert!(run(&game, &mods, "").findings.is_empty());
    archive(&mods, "Other.zip", &members(5001));
    let report = run(&game, &mods, "+Zebras.ztd|+Other.zip");
    assert!(lines(&report)[0].starts_with("Zebras and Other both have the registry"));
    assert_eq!(report.mods[0].files, 4);
}

#[test]
fn the_same_bytes_in_two_mods_change_nothing_and_three_mods_are_all() {
    let (game, mods) = (game(), TempDir::new("mc-bytes"));
    for dir in ["A", "B"] {
        good(&mods, &format!("{dir}/"), "zeb", 5000);
        mods.write(&format!("{dir}/sounds/roar.wav"), b"same");
    }
    // The same registry, definition and sounds byte for byte: nothing for the player to lose,
    // and the types they make are the same ones.
    assert!(run(&game, &mods, "").findings.is_empty());
    // One byte more in a definition: it is found again, with its types.
    mods.write("B/food/zeb.cfg", definition(5000, "; B\n").as_bytes());
    let got = lines(&run(&game, &mods, ""));
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].starts_with("A and B both have 1 definition file (food/zeb.cfg)"));
    // The same names from registries of different names are still found.
    food(&mods, "C/", "c", &definition(5001, ""));
    mods.write("C/food_c.cfg", b"[food]\nzeb = food/c.cfg\n");
    let got = lines(&run(&game, &mods, ""));
    assert!(
        got.iter()
            .any(|l| l.contains("same class, type and subtype")),
        "{got:?}"
    );
    // Three mods: "all", not "both".
    mods.write("C/food/zeb.cfg", definition(5000, "; C\n").as_bytes());
    mods.write("C/sounds/roar.wav", b"other");
    mods.write("B/sounds/roar.wav", b"other");
    let got = lines(&run(&game, &mods, ""));
    assert!(
        got.iter().any(|l| l.starts_with("A, B and C all have")),
        "{got:?}"
    );
    assert!(
        got.iter().all(|l| !l.contains("A, B and C both")),
        "{got:?}"
    );
}

#[test]
fn a_name_the_system_gives_apart_is_shown_composed_and_the_mod_is_still_used() {
    let (game, mods) = (game(), TempDir::new("mc-nfc"));
    archive(&mods, "Ze\u{301}bras.ztd", &[("a.txt", "x".to_string())]);
    mods.write("Tre\u{301}s.ztd", b"not a zip");
    let report = run(&game, &mods, "-Ze\u{301}bras.ztd");
    let names: Vec<_> = report.mods.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["Tr\u{e9}s"]);
    assert!(
        matches!(&report.findings[..], [Finding::Unusable { name, .. }] if name == "Tr\u{e9}s")
    );
    // The good one, on, is used whichever form the list holds.
    for saved in ["+Ze\u{301}bras.ztd", "+Z\u{e9}bras.ztd"] {
        let report = run(&game, &mods, saved);
        assert_eq!(report.mods[0].name, "Z\u{e9}bras", "{saved}");
        assert!(
            !report
                .findings
                .iter()
                .any(|f| matches!(f, Finding::Unusable { name, .. } if name == "Z\u{e9}bras"))
        );
    }
}

#[test]
fn what_cannot_be_read_in_a_mod_is_one_finding_that_names_the_files() {
    let (game, mods) = (game(), TempDir::new("mc-damaged"));
    // A folder with a good type, an archive that is none and a definition that is too long.
    good(&mods, "Zoo/", "zeb", 5000);
    mods.write("Zoo/more.ztd", b"not a zip");
    food(&mods, "Zoo/", "big", &" ".repeat(9 * 1024 * 1024));
    // Only an archive that is none: nothing of the mod can be used.
    mods.write("Half/pack.ZIP", b"PK");
    let report = run(&game, &mods, "+Half|+Zoo");
    assert_eq!(report.findings.len(), 2, "{:?}", lines(&report));
    assert!(matches!(&report.findings[0], Finding::Unusable { name, .. } if name == "Half"));
    let Finding::Damaged { name, files, .. } = &report.findings[1] else {
        panic!("{:?}", lines(&report));
    };
    assert_eq!(name, "Zoo");
    assert_eq!(files, &["more.ztd", "food/big.cfg"]);
    assert!(report.findings.iter().all(Finding::is_error));
    let text = &lines(&report)[1];
    assert!(text.starts_with("Zoo: 2 files cannot be read (more.ztd, food/big.cfg): "));
}

#[test]
fn a_mod_with_nothing_the_game_reads_is_empty_but_a_language_library_is_not() {
    let (game, mods) = (game(), TempDir::new("mc-empty"));
    archive(&mods, "Notes.ztd", &[("readme.txt", "hello".into())]);
    // A download copied as it is: the archive inside is never opened.
    archive(&mods, "Wrap.zip", &[("Zebras.ztd", "PK".into())]);
    std::fs::create_dir_all(mods.0.join("Folder")).unwrap();
    mods.write("Words/lang--w.dll", &library(&[(7002, "Bee")], &[]));
    let report = run(&game, &mods, "");
    let empty: Vec<&str> = (report.findings.iter())
        .map(|f| match f {
            Finding::Empty { name } => name.as_str(),
            other => panic!("{other}"),
        })
        .collect();
    assert_eq!(empty, ["Folder", "Notes", "Wrap"]);
    assert!(!report.findings[0].is_error());
    assert!(lines(&report)[0].contains("no file that the game reads"));
}

#[test]
fn a_type_that_lacks_every_picture_is_told_from_one_that_lacks_some() {
    let (game, mods) = (game(), TempDir::new("mc-all"));
    food(&mods, "M/", "gone", &definition(5005, ""));
    food(&mods, "M/", "some", &definition(5006, "walk = walk\n"));
    picture(&mods, "M/", "some");
    let report = run(&game, &mods, "");
    let missing: Vec<(usize, bool)> = (report.findings.iter())
        .map(|f| match f {
            Finding::Broken {
                problem: Problem::MissingPictures { count, all, .. },
                ..
            } => (*count, *all),
            other => panic!("{other}"),
        })
        .collect();
    assert_eq!(missing, [(1, true), (1, false)]);
}

#[test]
fn a_mod_with_only_patches_is_a_mod_like_any_other() {
    let (game, mods) = (game(), TempDir::new("mc-patch"));
    good(&game, "", "zeb", 5000);
    let patch = b"[Characteristics/Integers]\ncNameID = 5001\n";
    mods.write("A/food/zeb.cfg.patch", patch);
    // Two patches of one file that agree, or that change other keys, clash with nothing.
    mods.write("B/food/zeb.cfg.patch", patch);
    mods.write("C/food/zeb.cfg.patch", b"[Member]\ntoys\n");
    let report = run(&game, &mods, "");
    assert!(report.findings.is_empty(), "{:?}", lines(&report));
    let a = &report.mods[0];
    assert_eq!((a.files, a.replaces, a.patches), (1, 0, 1));
}

#[test]
fn patches_that_give_one_key_different_values_name_the_mod_that_wins() {
    let (game, mods) = (game(), TempDir::new("mc-patch-key"));
    let shop = "[Shop]\ncost = 0\nsame = 0\n";
    food(&game, "", "zeb", &definition(5000, shop));
    picture(&game, "", "zeb");
    let patch = |cost: &str| format!("[Shop]\ncost = {cost}\nsame = 1\n[Member]\nfood\n");
    for (name, cost) in [("A", "1"), ("B", "2"), ("C", "1\ncost = 2")] {
        let at = format!("{name}/food/zeb.cfg.patch");
        mods.write(&at, patch(cost).as_bytes());
    }
    let report = run(&game, &mods, "+B|+A|-C");
    assert_eq!(
        lines(&report),
        ["B and A both change 1 key (food/zeb.cfg [Shop] cost): only B's values are used"]
    );
    assert!(!report.findings[0].is_error());
    // A list is one value: the third mod's differs from both.
    let got = lines(&run(&game, &mods, "+A|+B|+C"));
    assert!(got[0].starts_with("A, B and C all change 1 key"), "{got:?}");
}

#[test]
fn patches_that_change_nothing_or_break_a_file_are_found() {
    let (game, mods) = (game(), TempDir::new("mc-patch-idle"));
    good(&game, "", "zeb", 5000);
    for name in ["food/none.cfg", "food/zeb/spr"] {
        mods.write(&format!("A/{name}.patch"), b"[a]\nb=1\n");
    }
    mods.write("A/food/old.cfg.patch", b"no header\n");
    mods.write("A/food_zeb.cfg.patch", b"");
    // The picture that the patch names is not there, and the game's own was.
    mods.write("B/food/zeb.cfg.patch", b"[Animations]\nidle = gone\n");
    let got = lines(&run(&game, &mods, ""));
    let starts = [
        "A: 1 file cannot be read (food_zeb.cfg.patch): ",
        "A: 1 patch file without effect (food/none.cfg.patch): the file to change is not in ",
        "A: 1 patch file without effect (food/old.cfg.patch): it holds no [section]",
        "A: 1 patch file without effect (food/zeb/spr.patch): this kind of file cannot be patched",
        "B: food/zeb.cfg: 1 picture missing or unusable, first food/zeb/gone/gone.ani",
    ];
    assert_eq!(got.len(), starts.len(), "{got:#?}");
    for (line, start) in got.iter().zip(starts) {
        assert!(line.starts_with(start), "{line}");
    }
    // The file may come from another mod.
    mods.write("C/food/none.cfg", b"[a]\nb=2\n");
    let got = lines(&run(&game, &mods, ""));
    assert!(!got.iter().any(|l| l.contains("food/none.cfg")), "{got:?}");
}

/// An ordinary archive of `files`.
fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, content) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn an_archive_written_in_streaming_mode_is_said_once_for_its_mod_and_is_no_error() {
    let (game, mods) = (game(), TempDir::new("mc-streaming"));
    let definition = definition(5000, "");
    let files = [
        ("food_zeb.cfg", "[food]\nzeb = food/zeb.cfg\n"),
        ("food/zeb.cfg", definition.as_str()),
        (
            "food/zeb/idle/idle.ani",
            "[animation]\ndir0=food\ndir1=zeb\nanimation=spr\n",
        ),
        ("food/zeb/spr", "sprite"),
    ];
    let said = "written in streaming mode: the 2001 game cannot read it, this game can";
    // An archive, and a folder with two archives: one line each. Nothing else is wrong.
    mods.write("Zebras.zip", &streaming_zip(&files));
    mods.write("Folder/a.zip", &streaming_zip(&files[..1]));
    mods.write("Folder/b.ztd", &streaming_zip(&files[1..]));
    mods.write("Plain.zip", &zip_of(&files));
    let report = run(&game, &mods, "-Plain.zip");
    let got = lines(&report);
    assert_eq!(
        got,
        [format!("Folder: {said}"), format!("Zebras: {said}")],
        "{got:?}"
    );
    assert!(report.findings.iter().all(|f| !f.is_error()));
    // The same files in an ordinary archive say nothing.
    assert!(lines(&run(&game, &mods, "-Zebras.zip|-Folder")).is_empty());
}
