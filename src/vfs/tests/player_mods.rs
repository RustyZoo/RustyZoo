//! The mods of a player: archives and folders put before the search path.

use super::*;

const TEST_AI: &str = "animals/test.ai";

/// An install with `./dlupdate;.` and a base archive that holds `C` for `animals/test.ai`, and a
/// mods folder of its own.
pub(super) fn game(name: &str) -> (TempDir, TempDir) {
    let install = TempDir::new(name);
    install.ini("./dlupdate;.");
    install.archive("base.ztd", &[(TEST_AI, "C")]);
    install.archive("dlupdate/zzz.ztd", &[(TEST_AI, "D")]);
    (install, TempDir::new(&format!("{name}-mods")))
}

pub(super) fn open(install: &TempDir, mods: &TempDir, saved: &str) -> Vfs {
    let mut warnings = Vec::new();
    let list = crate::mods::list(&mods.0, &crate::mods::parse(saved), &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    Vfs::open_with(&install.0, &crate::mods::enabled(&list)).unwrap()
}

#[test]
fn enabled_mods_come_before_every_folder_of_the_path_in_the_order_of_the_list() {
    let (install, mods) = game("pm-order");
    mods.archive("a.ztd", &[(TEST_AI, "A")]);
    mods.archive("b.zip", &[(TEST_AI, "B")]);
    // Unlisted: name order, so a.ztd wins, and it beats dlupdate and the base game.
    assert_eq!(text(&open(&install, &mods, ""), TEST_AI), "A");
    assert_eq!(text(&open(&install, &mods, "+b.zip|+a.ztd"), TEST_AI), "B");
    // Off: the mod is not used. Both off: the game as it was.
    assert_eq!(text(&open(&install, &mods, "-a.ztd"), TEST_AI), "B");
    let vfs = open(&install, &mods, "-a.ztd|-b.zip");
    assert_eq!(text(&vfs, TEST_AI), "D");
    assert!(vfs.mods().is_empty());
    // A listed mod that is gone changes nothing; one not listed is on, after the listed ones.
    assert_eq!(
        text(&open(&install, &mods, "+gone.ztd|+b.zip"), TEST_AI),
        "B"
    );
    assert_eq!(text(&open(&install, &mods, "+b.zip|-a.ztd"), TEST_AI), "B");
    let vfs = open(&install, &mods, "+b.zip");
    assert_eq!(vfs.mods(), ["b.zip", "a.ztd"]);
    assert_eq!(vfs.which(TEST_AI).unwrap().len(), 4);
}

#[test]
fn a_mod_folder_is_one_element_with_loose_files_before_its_archives() {
    let (install, mods) = game("pm-folder");
    mods.write("Old Lions/animals/test.ai", b"L");
    mods.archive(
        "Old Lions/inner.ztd",
        &[(TEST_AI, "I"), ("animals/other.ai", "O")],
    );
    mods.archive("Old Lions/zinner.ztd", &[("animals/other.ai", "Z")]);
    mods.archive("z.ztd", &[(TEST_AI, "A")]);
    // The folder is listed first: loose file, then its archives, the last name first.
    let vfs = open(&install, &mods, "+Old Lions|+z.ztd");
    assert_eq!(text(&vfs, TEST_AI), "L");
    assert_eq!(text(&vfs, "animals/other.ai"), "Z");
    assert_eq!(vfs.mods(), ["Old Lions", "z.ztd"]);
    assert_eq!(vfs.library_dirs(), [mods.0.join("Old Lions")]);
    std::fs::remove_file(mods.0.join("Old Lions/animals/test.ai")).unwrap();
    assert_eq!(
        text(&open(&install, &mods, "+Old Lions|+z.ztd"), TEST_AI),
        "I"
    );
    assert_eq!(
        text(&open(&install, &mods, "+z.ztd|+Old Lions"), TEST_AI),
        "A"
    );
}

#[test]
fn a_broken_mod_is_left_out_with_one_warning_that_names_it() {
    let (install, mods) = game("pm-broken");
    mods.write("junk.ztd", &[0u8; 4096]);
    mods.write("short.zip", b"PK");
    mods.archive("good.ztd", &[(TEST_AI, "G")]);
    mods.write("part/readme.txt", b"not an archive");
    mods.write("part/bad.ztd", b"not a zip file at all, only text");
    mods.archive("part/ok.ztd", &[("animals/part.ai", "P")]);
    let vfs = open(&install, &mods, "+junk.ztd|+short.zip|+good.ztd|+part");
    assert_eq!(text(&vfs, TEST_AI), "G");
    assert_eq!(vfs.mods(), ["good.ztd", "part"]);
    let left_out = |name: &str| {
        let found: Vec<_> = vfs.warnings().iter().filter(|w| w.contains(name)).collect();
        assert_eq!(found.len(), 1, "{name}: {:?}", vfs.warnings());
        assert!(found[0].contains("left out"), "{found:?}");
    };
    left_out("junk.ztd");
    left_out("short.zip");
    left_out("bad.ztd");
    assert_eq!(vfs.warnings().len(), 3, "{:?}", vfs.warnings());
    // What is good in a mod folder still serves.
    assert_eq!(text(&vfs, "animals/part.ai"), "P");
    // The game's own archives keep their rule: a broken one is ignored, as before.
    install.write("bad.ztd", b"not a zip file at all, only text");
    let vfs = Vfs::open_with(&install.0, &[]).unwrap();
    assert!(
        vfs.warnings()[0].contains("is ignored"),
        "{:?}",
        vfs.warnings()
    );
}

#[cfg(unix)]
#[test]
fn a_mod_the_system_will_not_open_is_left_out_and_the_game_starts() {
    use std::os::unix::fs::PermissionsExt;
    let (install, mods) = game("pm-denied");
    mods.archive("secret.ztd", &[(TEST_AI, "S")]);
    let path = mods.0.join("secret.ztd");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    let denied = File::open(&path).is_err();
    let vfs = Vfs::open_with(&install.0, &[path]).unwrap();
    if denied {
        assert!(vfs.mods().is_empty());
        assert_eq!(vfs.warnings().len(), 1);
        assert!(vfs.warnings()[0].contains("mod secret.ztd is left out"));
    }
    assert_eq!(text(&vfs, TEST_AI), if denied { "D" } else { "S" });
}

#[test]
fn without_mods_the_files_the_warnings_and_the_names_are_the_same() {
    let (install, _) = game("pm-none");
    install.write("loose.txt", b"x");
    let (plain, with) = (
        Vfs::open(&install.0).unwrap(),
        Vfs::open_with(&install.0, &[]).unwrap(),
    );
    assert_eq!(plain.list(None), with.list(None));
    assert_eq!(plain.warnings(), with.warnings());
    assert_eq!(plain.directory_count(), with.directory_count());
    assert!(with.mods().is_empty() && with.library_dirs().is_empty());
}

#[test]
fn a_mod_owns_the_files_it_serves_that_no_folder_of_the_game_has() {
    let (install, mods) = game("pm-owner");
    mods.archive("a.ztd", &[(TEST_AI, "A"), ("animals/only_a.ai", "1")]);
    mods.archive(
        "b.zip",
        &[("animals/only_b.ai", "2"), ("animals/only_a.ai", "3")],
    );
    mods.write("Folder/animals/f.ai", b"F");
    install.archive("dlupdate/zzy.ztd", &[("animals/patched.ai", "P")]);
    mods.archive("c.ztd", &[("animals/patched.ai", "C")]);
    let vfs = open(&install, &mods, "+a.ztd|+b.zip|+Folder|+c.ztd");
    // The Mods page shows an archive without its ending.
    assert_eq!(
        vfs.mod_names().collect::<Vec<_>>(),
        ["a", "b", "Folder", "c"]
    );
    let owner = |name: &str| vfs.mod_owner(name);
    assert_eq!(owner("animals/only_a.ai"), Some(0));
    assert_eq!(owner("ANIMALS\\Only_B.ai"), Some(1));
    assert_eq!(owner("animals/f.ai"), Some(2));
    // A mod that replaces a file of the game, or of its update folder, owns nothing.
    assert_eq!(owner(TEST_AI), None);
    assert_eq!(owner("animals/patched.ai"), None);
    assert_eq!(owner("animals/nobody.ai"), None);
    assert_eq!(owner(""), None);
    // No mod: nobody owns anything.
    let vfs = open(&install, &mods, "-a.ztd|-b.zip|-Folder|-c.ztd");
    assert_eq!(vfs.mod_names().count(), 0);
    assert_eq!(vfs.mod_owner(TEST_AI), None);
    assert_eq!(vfs.mod_owner("animals/f.ai"), None);
}

#[test]
fn the_notes_of_macos_are_left_out_of_mods_and_not_of_the_game() {
    let (install, mods) = game("pm-macos");
    let notes = ["__MACOSX/animals/_a.uca", "animals/._a.uca", "._b.ai"];
    let members = notes.map(|name| (name, "note"));
    mods.archive("a.zip", &members);
    mods.archive("Folder/in.ztd", &members);
    mods.archive("Folder/._in.ztd", &[("hidden.ai", "H")]);
    for name in notes {
        mods.write(&format!("Folder/{name}"), b"note");
        // The folders of the game hold what they hold.
        install.write(&format!("dlupdate/{name}x"), b"game");
    }
    install.archive("dlupdate/zzz.ztd", &[("__MACOSX/c.ai", "C")]);
    let vfs = open(&install, &mods, "");
    for name in notes.iter().chain(&["hidden.ai"]) {
        assert!(!vfs.contains(name), "{name}");
        assert_eq!(vfs.mod_owner(name), None);
    }
    for name in notes {
        assert_eq!(text(&vfs, &format!("{name}x")), "game");
    }
    assert_eq!(text(&vfs, "__macosx/c.ai"), "C");
}
