//! The mistakes of the maker of a mod (`modcheck/hints.rs`) and the notes of macOS.

use super::*;

/// The game with a list of scenery, buildings and animals, without which no user file is read.
fn shop() -> TempDir {
    let game = game();
    game.write("scenery.cfg", b"[objects]\nother\n");
    game.write("bldg.cfg", b"[building]\n");
    game.write("animal.cfg", b"[animals]\n");
    game
}

/// The user file `<mod>/scenery/<name>.ucs` with its picture and an icon, `text` put in place of
/// what the good file says.
fn tub(mods: &TempDir, at: &str, change: &[(&str, &[u8])]) {
    let good = "[Characteristics/Integers]\ncNameID = 19000\n[Member]\nscenery\n[Animations]\n\
                idle = food/p/idle/idle.ani\n[Icon]\nIcon = food/p/idle/idle\n[1033]\n\
                cName = Tub\ncTheString = the tub\n[1036]\ncName = Bac\n";
    let mut text = good.as_bytes().to_vec();
    for (old, new) in change {
        let old = old.as_bytes();
        let i = (text.windows(old.len()).position(|w| w == old)).expect("in the good file");
        text.splice(i..i + old.len(), new.iter().copied());
    }
    mods.write(at, &text);
    picture(mods, &format!("{}/", at.split('/').next().unwrap()), "p");
}

/// What the check says of a mod `M` with the one user file that [`tub`] makes, and its errors.
fn said(change: &[(&str, &[u8])]) -> Vec<String> {
    let (game, mods) = (shop(), TempDir::new("mc-hint"));
    tub(&mods, "M/scenery/tub.ucs", change);
    let report = run(&game, &mods, "");
    assert!(!report.findings.iter().any(Finding::is_error));
    lines(&report)
}

#[test]
fn a_good_user_file_is_no_finding() {
    assert_eq!(said(&[]), [""; 0]);
    // A word of the panels among others, and the hidden panel of the developers.
    assert_eq!(said(&[("scenery", b"zoo\nrocks")]), [""; 0]);
    assert_eq!(said(&[("scenery", b"developer")]), [""; 0]);
    // Any number of the user range will do.
    assert_eq!(said(&[("19000", b"21999")]), [""; 0]);
    assert_eq!(said(&[("19000", b"49000")]), [""; 0]);
}

#[test]
fn an_icon_that_is_not_there_is_found_for_what_a_panel_sells() {
    let icons = b"Icon = food/p/idle/idle\nIcon = food/p/no/no\nIcon = no.tga";
    assert_eq!(
        said(&[("Icon = food/p/idle/idle", icons)]),
        [
            "M: scenery/tub.ucs: 2 icons missing or unusable, first food/p/no/no.ani: \
          the button in the panel is empty"
        ]
    );
    // Nobody sees the icon of the developers' objects.
    let hidden = said(&[
        ("Icon = food/p/idle/idle", icons),
        ("scenery", b"developer"),
    ]);
    assert_eq!(hidden, [""; 0]);
    // A fence is shown with its first icon, and its gate with none.
    let (game, mods) = (shop(), TempDir::new("mc-hint-fence"));
    for (name, first) in [("a", "food/p/idle/idle"), ("b", "no")] {
        mods.write(
            &format!("M/fences_{name}.cfg"),
            format!("[fences]\n{name} = fences/{name}.ai\n[subtypes]\nf\ng\n").as_bytes(),
        );
        let text = format!(
            "[Characteristics/Integers]\ncNameID = 5000\n[Member]\nfence\n[Animations]\n\
             idle = food/p/idle/idle.ani\n[Icon]\nIcon = {first}\nIcon = no\n[g/Icon]\nIcon = no\n"
        );
        mods.write(&format!("M/fences/{name}.ai"), text.as_bytes());
    }
    picture(&mods, "M/", "p");
    let got = lines(&run(&game, &mods, ""));
    let icons: Vec<_> = got.iter().filter(|l| l.contains("icon")).collect();
    assert_eq!(icons.len(), 1, "{got:?}");
    assert!(
        icons[0].starts_with("M: fences/b.ai: 1 icon missing"),
        "{got:?}"
    );
}

#[test]
fn a_user_file_that_no_panel_lists_is_found_and_a_listed_type_is_not() {
    for member in ["", "scenry", "Scenery"] {
        assert_eq!(
            said(&[("scenery", member.as_bytes())]),
            ["M: scenery/tub.ucs: no tab under [Member], such as scenery: no panel sells it"],
            "{member}"
        );
    }
    let (game, mods) = (shop(), TempDir::new("mc-hint-tab"));
    tub(&mods, "M/a/hut.ucb", &[("[Member]\nscenery\n", b"")]);
    tub(
        &mods,
        "M/a/cat.uca",
        &[("[Member]\nscenery\n", b"[AnimPath]\nm = x\n")],
    );
    // A type that a list names may be out of the panels on purpose.
    food(
        &mods,
        "M/",
        "prop",
        "[Characteristics/Integers]\ncNameID = 5000\n[Animations]\nidle = food/p/idle/idle.ani\n",
    );
    assert_eq!(
        lines(&run(&game, &mods, "")),
        [
            "M: a/cat.uca: no tab under [Member], such as animals: no panel sells it",
            "M: a/hut.ucb: no tab under [Member], such as structures: no panel sells it"
        ]
    );
}

#[test]
fn a_user_file_without_its_number_or_its_name_is_found() {
    let none = ["M: scenery/tub.ucs: no cNameID: it has no name, write cNameID = 19000"];
    assert_eq!(said(&[("cNameID = 19000", b"")]), none);
    assert_eq!(said(&[("19000", b"0")]), none);
    for (id, name) in [("5000", 1), ("-5", 1), ("99999999", 2)] {
        let got = said(&[("19000", id.as_bytes())]);
        assert_eq!(got.len(), name, "{got:?}");
        let want = format!(
            "M: scenery/tub.ucs: cNameID is {id}, not 19000: the cName in the file is not used"
        );
        assert!(got.contains(&want), "{got:?}");
    }
    // The name is that of a library, as in many older mods.
    let library = said(&[
        ("19000", b"5000"),
        ("cName = Tub\n", b""),
        ("cName = Bac", b""),
    ]);
    assert_eq!(library, [""; 0]);
    let nameless = said(&[("cName = Tub", b"cName ="), ("cName = Bac", b"")]);
    assert_eq!(
        nameless,
        ["M: scenery/tub.ucs: no cName in a section such as [1033]: it has no name"]
    );
    assert_eq!(said(&[("cName = Bac", b"")]), [""; 0]);
}

#[test]
fn texts_in_utf8_are_found_and_windows_1252_is_not() {
    assert_eq!(said(&[("Bac", b"B\xe2c fleuri\xe9")]), [""; 0]);
    assert_eq!(
        said(&[
            ("the tub", "the t\u{fc}b".as_bytes()),
            ("Bac", "B\u{e2}c".as_bytes())
        ]),
        [
            "M: scenery/tub.ucs: 2 texts saved as UTF-8, first [1033] cTheString: letters with \
          accents show as two wrong ones, save the file as ANSI (Windows-1252)"
        ]
    );
}

#[test]
fn a_file_of_the_game_that_ends_in_txt_is_found_and_notes_are_not() {
    let (game, mods) = (shop(), TempDir::new("mc-hint-txt"));
    tub(&mods, "M/scenery/tub.ucs", &[]);
    for name in ["a/old.AI.txt", "a/x.cfg.patch.txt", "b.ucs.TXT"] {
        mods.write(&format!("M/{name}"), b"x");
    }
    // Notes, a copy beside its file, and a file that the game would not read either.
    for name in [
        "readme.txt",
        "v1.2.txt",
        "scenery/tub.ucs.txt",
        "zoo.ini.txt",
    ] {
        mods.write(&format!("M/{name}"), b"x");
    }
    let report = run(&game, &mods, "");
    assert_eq!(
        lines(&report),
        [
            "M: 3 files with .txt at the end of the name (a/old.ai.txt, a/x.cfg.patch.txt, \
          b.ucs.txt): the game does not read them, take the .txt off"
        ]
    );
    assert!(!report.findings[0].is_error());
}

#[test]
fn a_patch_that_adds_to_a_file_says_what() {
    let (game, mods) = (shop(), TempDir::new("mc-hint-new"));
    good(&game, "", "zeb", 5000);
    let patch = b"[Characteristics/Integers]\ncNameID = 5001\ncnameid = 1\n\
                  [characteristics/Integers]\na = 1\nb = 2\n[Member]\ntoys\n";
    mods.write("A/food/zeb.cfg.patch", patch);
    // The file of another mod counts, and what a second patch adds is still new.
    mods.write("B/food/own.cfg", b"[a]\nb = 2\n");
    mods.write("A/food/own.cfg.patch", b"[a]\nb = 1\n");
    mods.write("C/food/own.cfg.patch", b"[a]\nc = 1\n");
    mods.write("D/food/own.cfg.patch", b"[a]\nc = 1\n");
    let report = run(&game, &mods, "");
    let tail = "added, check the spelling if you meant to change a line";
    let own = "1 section or key that the patched file does not have (food/own.cfg [a] c)";
    assert_eq!(
        lines(&report),
        [
            format!(
                "A: 2 sections or keys that the patched file does not have (food/zeb.cfg \
                 [Characteristics/Integers] cnameid, food/zeb.cfg [characteristics/Integers]): {tail}"
            ),
            format!("C: {own}: {tail}"),
            format!("D: {own}: {tail}"),
        ]
    );
    assert!(!report.findings.iter().any(Finding::is_error));
}

#[test]
fn the_notes_of_macos_are_not_files_of_a_mod() {
    let (game, mods) = (shop(), TempDir::new("mc-macos"));
    let note = || "\0\u{5}note".to_string();
    archive(
        &mods,
        "Zip.zip",
        &[
            ("readme.ucs.cfg", "[a]\nb = 1\n".into()),
            ("__MACOSX/scenery/._tub.ucs", note()),
            ("__MACOSX/tub.ucs", note()),
            ("scenery/._tub.ucs", note()),
        ],
    );
    tub(&mods, "Folder/scenery/tub.ucs", &[]);
    for name in ["._more.ztd", "scenery/._tub.ucs", "__macosx/._a.uca"] {
        mods.write(&format!("Folder/{name}"), note().as_bytes());
    }
    archive(
        &mods,
        "Folder/in.ztd",
        &[("__MACOSX/._b.ucb", note()), ("x.cfg", note())],
    );
    let report = run(&game, &mods, "");
    assert_eq!(lines(&report), [""; 0]);
    let files: Vec<_> = (report.mods.iter())
        .map(|m| (m.name.as_str(), m.files))
        .collect();
    // The user file, the two files of its picture, the archive and the one file in it.
    assert_eq!(files, [("Folder", 5), ("Zip", 1)]);
}
