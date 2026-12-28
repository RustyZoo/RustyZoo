//! The language libraries of mods join those of the install.

use super::*;
use crate::fixtures::TempDir;
use crate::pe::tests::library;

/// An install with a base library and the one of an expansion.
fn install(name: &str) -> TempDir {
    let dir = TempDir::new(name);
    dir.write("zoo.ini", b"[resource]\npath=.\n");
    dir.write(
        "lang0.dll",
        &library(&[(100, "base"), (101, "base101")], &[("FOO", b"base foo")]),
    );
    dir.write("lang300.dll", &library(&[(100, "cc")], &[]));
    dir
}

fn tables(install: &TempDir, mods: &[&TempDir]) -> StringTables {
    let paths: Vec<PathBuf> = mods.iter().map(|m| m.0.clone()).collect();
    StringTables::open_with(&install.0, &paths).unwrap()
}

#[test]
fn a_library_of_a_mod_overrides_what_sorts_after_it_and_a_library_made_to_add_only_adds() {
    let game = install("sm-sort");
    let mod_folder = TempDir::new("sm-sort-mod");
    mod_folder.write(
        "langZA01.dll",
        &library(&[(100, "mod"), (102, "modnew")], &[]),
    );
    mod_folder.write(
        "lang--extra.dll",
        &library(&[(100, "tail"), (101, "tail"), (103, "tail103")], &[]),
    );
    let t = tables(&game, &[&mod_folder]);
    assert_eq!(
        t.libraries().collect::<Vec<_>>(),
        [
            "sm-sort-mod/langZA01.dll",
            "lang300.dll",
            "lang0.dll",
            "sm-sort-mod/lang--extra.dll"
        ]
        .map(|n| n.replace(
            "sm-sort-mod",
            mod_folder.0.file_name().unwrap().to_str().unwrap()
        ))
    );
    assert_eq!(t.string(100), "mod");
    // The extra library sorts after the base library, so it adds only what nobody has.
    assert_eq!(t.string(101), "base101");
    assert_eq!(t.string(102), "modnew");
    assert_eq!(t.string(103), "tail103");
    // Without the mod the game is as it was.
    assert_eq!(StringTables::open(&game.0).unwrap().string(100), "cc");
}

#[test]
fn of_two_libraries_with_the_same_name_the_earlier_mod_wins_then_the_install() {
    let game = install("sm-same");
    let (one, two) = (TempDir::new("sm-same-1"), TempDir::new("sm-same-2"));
    one.write(
        "lang0.dll",
        &library(&[(100, "one"), (104, "one104")], &[("FOO", b"one foo")]),
    );
    two.write(
        "lang0.dll",
        &library(&[(100, "two"), (104, "two104"), (105, "two105")], &[]),
    );
    let t = tables(&game, &[&one, &two]);
    // The three lang0.dll sort together and keep the order one, two, the install.
    assert_eq!(
        (t.string(101), t.string(104), t.string(105)),
        ("base101", "one104", "two105")
    );
    // lang300.dll of the install is greater than every lang0.dll.
    assert_eq!(t.string(100), "cc");
    assert_eq!(t.text("foo"), "one foo");
    let t = tables(&game, &[&two, &one]);
    assert_eq!((t.string(104), t.text("foo")), ("two104", "one foo"));
    let sources: Vec<_> = t.libraries().filter(|l| l.ends_with("lang0.dll")).collect();
    assert_eq!(sources.len(), 3);
    assert!(
        sources[0].contains("sm-same-2")
            && sources[1].contains("sm-same-1")
            && sources[2] == "lang0.dll"
    );
}

#[test]
fn a_broken_library_of_a_mod_is_skipped_with_one_warning_that_names_it() {
    let game = install("sm-broken");
    let folder = TempDir::new("sm-broken-mod");
    folder.write("lang900.dll", b"MZ");
    folder.write("lang901.dll", &library(&[(110, "fine")], &[]));
    let t = tables(&game, &[&folder]);
    assert_eq!(t.string(110), "fine");
    assert_eq!(t.warnings().len(), 1);
    assert!(t.warnings()[0].contains("lang900.dll") && t.warnings()[0].contains("sm-broken-mod"));
    // A mod folder that cannot be listed has no library; the install does not change.
    let gone = TempDir::absent("sm-broken-gone");
    assert_eq!(tables(&game, &[&gone]).string(100), "cc");
}

#[test]
fn the_libraries_of_the_mods_of_a_vfs_are_seen_through_it() {
    let game = install("sm-vfs");
    let mods = TempDir::new("sm-vfs-mods");
    mods.write(
        "Words/langZA01.dll",
        &library(&[(22015, "1036"), (6208, "Expo")], &[]),
    );
    mods.write(
        "Words/dlupdate/lang999.dll",
        &library(&[(100, "nope")], &[]),
    );
    mods.write("plain.ztd", b"not a zip file at all, only text");
    let paths = [mods.0.join("Words"), mods.0.join("plain.ztd")];
    let vfs = Vfs::open_with(&game.0, &paths).unwrap();
    let t = StringTables::of(&vfs).unwrap();
    assert_eq!(t.string(100), "cc");
    assert_eq!(t.install_language(), 1036);
    assert_eq!(Language::in_game(&vfs).number, 1036);
    assert_eq!(Language::in_game(&vfs).exhibit_words[0], "Expo");
    // Only the folder itself is searched, not what is below it, and the install alone is as before.
    assert!(t.libraries().all(|l| !l.contains("lang999")));
    assert_eq!(
        Language::in_game(&Vfs::open(&game.0).unwrap()).number,
        SHIPPED_LANGUAGE
    );
}
