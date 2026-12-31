//! The patches of the mods: a file `<path>.patch` changes some keys of `<path>`.

use super::*;

const LION: &str = "animals/lion.ai";
const PATCH: &str = "animals/lion.ai.patch";
/// A list, a key without a value, a section in two parts, a comment, `Icon` and `icon`, and bytes
/// that are not UTF-8.
const BASE: &[u8] =
    b"; the lion\r\n[Price]\r\ncost = 1000\r\nid=1\r\nid=2\r\nid=3\r\n[Member]\r\nanimals\r\n\
    [Icon]\nIcon = a/\xe9t\xe9\nicon==x ; y\n[Price]\nid=4\nup=[5]\n";

/// A game with [`BASE`] in an archive, and a mods folder.
fn game(name: &str) -> (TempDir, TempDir) {
    let install = TempDir::new(name);
    install.ini("./dlupdate;.");
    install.write(LION, BASE);
    install.archive("base.ztd", &[("animals/zebra.ai", "[Price]\ncost=5\n")]);
    (install, TempDir::new(&format!("{name}-mods")))
}

/// The game with the mods as the setting `saved` lists them, patched as the Enhanced version does.
fn open(install: &TempDir, mods: &TempDir, saved: &str) -> Vfs {
    let mut vfs = original(install, mods, saved);
    assert_eq!(vfs.apply_patches(), Vec::<String>::new());
    vfs
}

fn original(install: &TempDir, mods: &TempDir, saved: &str) -> Vfs {
    let list = crate::mods::list(&mods.0, &crate::mods::parse(saved), &mut Vec::new());
    Vfs::open_with(&install.0, &crate::mods::enabled(&list)).unwrap()
}

fn config(vfs: &Vfs, name: &str) -> Config {
    Config::parse(&vfs.read(name).unwrap()).unwrap()
}

fn values(vfs: &Vfs, name: &str, section: &str, key: &str) -> Vec<String> {
    let config = config(vfs, name);
    let values = config.section(section).map_or(&[][..], |s| s.get_all(key));
    let values = values.iter();
    values
        .map(|v| String::from_utf8_lossy(v).into_owned())
        .collect()
}

#[test]
fn a_patch_changes_the_keys_it_names_and_nothing_else() {
    let (install, mods) = game("patch-keys");
    mods.write(
        &format!("Cheap/{PATCH}"),
        b"[Price]\ncost=-7\nid=9\nid=8\n[Icon]\nicon=z\n[New]\nkey=1\nbare\n",
    );
    let vfs = open(&install, &mods, "");
    // The new values, the whole list among them, a new section, and `Icon` is not `icon`.
    assert_eq!(values(&vfs, LION, "Price", "cost"), ["-7"]);
    assert_eq!(values(&vfs, LION, "Price", "id"), ["9", "8"]);
    assert_eq!(values(&vfs, LION, "Price", "up"), ["[5]"]);
    assert_eq!(values(&vfs, LION, "Icon", "icon"), ["z"]);
    assert_eq!(values(&vfs, LION, "New", "key"), ["1"]);
    let lion = config(&vfs, LION);
    let icon = lion.section("Icon").unwrap().get("Icon");
    assert_eq!(icon, Some(&b"a/\xe9t\xe9"[..]));
    assert!(lion.section("Member").unwrap().has("animals"));
    assert!(lion.section("New").unwrap().has("bare"));
    assert_eq!(lion.sections().count(), 4);
    // Another spelling of the name is the same file, and another file is as it was.
    assert_eq!(
        vfs.read("Animals\\LION.ai").unwrap(),
        vfs.read(LION).unwrap()
    );
    assert_eq!(text(&vfs, "animals/zebra.ai"), "[Price]\ncost=5\n");
    // The mod owns nothing, so no saved zoo needs it.
    assert_eq!(vfs.mod_owner(LION), None);
}

#[test]
fn a_file_written_out_again_keeps_its_meaning() {
    let (install, mods) = game("patch-same");
    mods.write(&format!("Same/{PATCH}"), b"[Price]\ncost=1000\n");
    let vfs = open(&install, &mods, "");
    assert_ne!(vfs.read(LION).unwrap(), BASE);
    let (was, is) = (Config::parse(BASE).unwrap(), config(&vfs, LION));
    assert!(is.sections().eq(was.sections()));
}

#[test]
fn all_patches_of_a_file_apply_and_the_first_mod_wins_a_shared_key() {
    let (install, mods) = game("patch-order");
    mods.write(&format!("A/{PATCH}"), b"[Price]\ncost=1\na=1\n");
    mods.archive("B.ztd", &[(PATCH, "[Price]\ncost=2\nb=2\nid=2\n")]);
    mods.write(&format!("C/{PATCH}"), b"[Price]\ncost=3\nid=3\n");
    let all = |saved: &str| {
        let vfs = open(&install, &mods, saved);
        ["cost", "a", "b", "id"].map(|key| values(&vfs, LION, "Price", key).join(" "))
    };
    assert_eq!(all("+A|+B.ztd|+C"), ["1", "1", "2", "2"]);
    assert_eq!(all("+C|+B.ztd|+A"), ["3", "1", "2", "3"]);
    assert_eq!(all("+B.ztd|-A|+C"), ["2", "", "2", "2"]);
    assert_eq!(all("-B.ztd|-A|-C"), ["1000", "", "", "1 2 3 4"]);
    // `which` tells the copy that wins, and apart from it the patches in the order of use.
    let vfs = open(&install, &mods, "+B.ztd|+A|-C");
    assert_eq!(vfs.which(LION).unwrap().len(), 1);
    let from = |name: &str| -> Vec<(PathBuf, bool)> {
        let patches = vfs.patches_of(name).iter();
        patches.map(|p| (p.path.clone(), p.in_archive)).collect()
    };
    let loose = mods.0.join("A").join("animals").join("lion.ai.patch");
    assert_eq!(
        from("ANIMALS/lion.ai"),
        [(mods.0.join("B.ztd"), true), (loose, false)]
    );
    assert_eq!(from("animals/zebra.ai"), []);
}

#[test]
fn a_patch_applies_to_the_copy_that_wins_wherever_it_comes_from() {
    let (install, mods) = game("patch-mod");
    mods.write(&format!("Patch/{PATCH}"), b"[Price]\nup=6\n");
    mods.archive("Whole.ztd", &[(LION, "[Price]\ncost=77\n")]);
    // Above or below the mod that has the whole file.
    for saved in ["+Patch|+Whole.ztd", "+Whole.ztd|+Patch"] {
        let vfs = open(&install, &mods, saved);
        assert_eq!(text(&vfs, LION), "[Price]\ncost=77\nup=6\n", "{saved}");
        // Only the first copy is what the game reads.
        let copies = vfs.read_copies(LION).unwrap();
        assert_eq!(copies[0], vfs.read(LION).unwrap());
        assert_eq!(copies[1..], [BASE]);
    }
    // In one mod, the loose patch hides the one of its archives, as any file does.
    mods.archive("Patch/in.ztd", &[(PATCH, "[Price]\nup=7\nin=7\n")]);
    let vfs = open(&install, &mods, "");
    assert_eq!(text(&vfs, LION), "[Price]\ncost=77\nup=6\n");
    assert_eq!(vfs.patches_of(LION).len(), 1);
}

#[test]
fn without_patches_every_byte_is_the_same() {
    let (install, mods) = game("patch-none");
    // Not patches: in the game folder, of another kind of file, of a file that is not there, and
    // one without a section.
    install.write(PATCH, b"[Price]\ncost=0\n");
    install.write("notes.txt", b"[a]\n");
    mods.write("M/notes.txt.patch", b"[a]\nb=1\n");
    mods.write("M/animals/nobody.ai.patch", b"[a]\nb=1\n");
    mods.write("M/animals/zebra.ai.patch", b"cost=0\n");
    let vfs = open(&install, &mods, "");
    assert_eq!(vfs.read(LION).unwrap(), BASE);
    assert_eq!(text(&vfs, "animals/zebra.ai"), "[Price]\ncost=5\n");
    assert_eq!(text(&vfs, "notes.txt"), "[a]\n");
    assert!(vfs.patches_of("animals/zebra.ai").is_empty());
    // A patch makes no file.
    assert!(vfs.read("animals/nobody.ai").is_err() && !vfs.contains("animals/nobody.ai"));
    assert!(!vfs.list(None).contains(&"animals/nobody.ai".to_string()));
    // The Original version: nothing is patched until `apply_patches`.
    mods.write(&format!("M/{PATCH}"), b"[Price]\ncost=0\n");
    let mut vfs = original(&install, &mods, "");
    assert_eq!(vfs.read(LION).unwrap(), BASE);
    assert!(vfs.patches_of(LION).is_empty());
    vfs.apply_patches();
    assert_eq!(values(&vfs, LION, "Price", "cost"), ["0"]);
}

#[test]
fn a_patch_that_cannot_be_used_is_a_warning_and_the_file_is_read_as_it_was() {
    let (install, mods) = game("patch-bad");
    mods.write(&format!("Empty/{PATCH}"), b"");
    mods.write(&format!("Huge/{PATCH}"), &vec![b' '; MAX_INPUT_LEN + 1]);
    mods.write(&format!("Good/{PATCH}"), b"[Price]\ncost=4\n");
    let mut vfs = original(&install, &mods, "");
    let warnings = vfs.apply_patches();
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    for (warning, name) in warnings.iter().zip(["Empty", "Huge"]) {
        let start = format!("a patch of mod {name} is left out: ");
        assert!(warning.starts_with(&start), "{warning}");
        assert!(warning.contains(PATCH), "{warning}");
    }
    assert_eq!(values(&vfs, LION, "Price", "cost"), ["4"]);
    // A file that its patches would make too large to be read stays as it is.
    let full: String = (0..160_000).map(|n| format!("{n:05}\n")).collect();
    let full = format!("[a]\n{full}");
    assert!(full.len() < MAX_INPUT_LEN);
    install.write(LION, full.as_bytes());
    assert!(text(&vfs, LION) == full);
}
