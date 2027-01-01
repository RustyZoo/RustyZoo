use std::io::Write;
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::*;
use crate::fixtures::TempDir;

/// A ZIP file of the entries `(name, content)`, the first half deflated and the rest stored.
fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(io::Cursor::new(Vec::new()));
    for (i, (name, content)) in entries.iter().enumerate() {
        let method = if i % 2 == 0 {
            CompressionMethod::Deflated
        } else {
            CompressionMethod::Stored
        };
        zip.start_file(
            *name,
            SimpleFileOptions::default().compression_method(method),
        )
        .unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// A `.ztd` file that opens: an archive with one file, whose content tells copies apart.
fn ztd(content: &[u8]) -> Vec<u8> {
    zip_of(&[("animals/a.ai", content)])
}

/// A folder for the sources and a path for the mods folder, which does not exist yet.
struct Setup {
    from: TempDir,
    mods: PathBuf,
    _mods: TempDir,
}

impl Setup {
    fn new(name: &str) -> Setup {
        let from = TempDir::new(&format!("modfiles-{name}-from"));
        let held = TempDir::absent(&format!("modfiles-{name}-mods"));
        Setup {
            from,
            mods: held.0.join("Mods"),
            _mods: held,
        }
    }

    fn source(&self, name: &str, bytes: &[u8]) -> PathBuf {
        self.from.write(name, bytes);
        self.from.0.join(name)
    }

    fn add(&self, name: &str, bytes: &[u8]) -> Result<String, AddError> {
        self.added(name, bytes).map(|a| a.name)
    }

    /// Adds the file and gives all that was made.
    fn added(&self, name: &str, bytes: &[u8]) -> Result<Added, AddError> {
        let source = self.source(name, bytes);
        add(&self.mods, &source, false)
    }

    /// The names in the mods folder, hidden ones included, in order.
    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.mods)
            .map(|dir| {
                dir.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    fn files_in(&self, folder: &str) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.mods.join(folder))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

fn read(path: &Path) -> Vec<u8> {
    fs::read(path).unwrap()
}

#[test]
fn an_archive_is_copied_as_it_is_and_the_original_stays() {
    let s = Setup::new("plain");
    for name in ["Zebras.ztd", "Plain.ZIP"] {
        let bytes = if name.ends_with("ZIP") {
            zip_of(&[("animals/zebra.ai", b"x")])
        } else {
            ztd(b"zebra")
        };
        assert_eq!(s.add(name, &bytes).as_deref(), Ok(name));
        assert_eq!(read(&s.mods.join(name)), bytes);
        assert_eq!(read(&s.from.0.join(name)), bytes);
    }
    // The folder is made by the first mod, and nothing else is in it.
    assert_eq!(s.names(), ["Plain.ZIP", "Zebras.ztd"]);
}

#[test]
fn a_zip_that_wraps_a_mod_is_unpacked_to_a_folder_with_its_files_directly_in_it() {
    let layouts: [&[(&str, &[u8])]; 6] = [
        &[
            ("a.ztd", b"one"),
            ("lang0.dll", b"two"),
            ("readme.txt", b"no"),
        ],
        &[("Wrapper/a.ztd", b"one"), ("Wrapper/lang0.dll", b"two")],
        &[("dlupdate/a.ztd", b"one"), ("dlupdate/lang0.dll", b"two")],
        &[
            ("Wrapper/Updates/a.ztd", b"one"),
            ("wrapper/updates/LANG0.DLL", b"two"),
        ],
        &[
            ("Wrapper\\DLUPDATE\\a.ztd", b"one"),
            ("Wrapper\\", b""),
            ("Wrapper/lang0.dll", b"two"),
        ],
        &[
            ("sub/", b""),
            ("sub/a.ztd", b"one"),
            ("sub/lang0.dll", b"two"),
        ],
    ];
    for (i, entries) in layouts.iter().enumerate() {
        let s = Setup::new(&format!("wrapped{i}"));
        assert_eq!(
            s.add("Big Mod.zip", &zip_of(entries)).as_deref(),
            Ok("Big Mod")
        );
        let mut got: Vec<String> = s
            .files_in("Big Mod")
            .iter()
            .map(|n| n.to_lowercase())
            .collect();
        got.sort();
        // The text file at the level of the mod comes along.
        let texts: &[&str] = if i == 0 { &["readme.txt"] } else { &[] };
        let want: Vec<&str> = ["a.ztd", "lang0.dll"]
            .iter()
            .chain(texts)
            .copied()
            .collect();
        assert_eq!(got, want, "{i}");
        assert_eq!(read(&s.mods.join("Big Mod").join("a.ztd")), b"one", "{i}");
        // No ZIP file in the folder, nothing hidden left behind.
        assert_eq!(s.names(), ["Big Mod"], "{i}");
    }
    // With no wrapped file, and no outer folder to take off: a mod as it is.
    for (i, entries) in [
        vec![("animals/zebra.ai", &b"x"[..])],
        vec![("Animals/zebra.ai", &b"x"[..]), ("ui/a.tga", &b"x"[..])],
        vec![("zebra.ai", &b"x"[..]), ("Outer/a.ai", &b"x"[..])],
    ]
    .iter()
    .enumerate()
    {
        let s = Setup::new(&format!("nowrap{i}"));
        let bytes = zip_of(entries);
        assert_eq!(s.add("M.zip", &bytes).as_deref(), Ok("M.zip"));
        assert_eq!(read(&s.mods.join("M.zip")), bytes);
    }
}

#[test]
fn a_zip_with_one_outer_folder_around_the_game_folders_is_unpacked_without_it() {
    let s = Setup::new("outer");
    let zip = zip_of(&[
        ("MyMod/", b""),
        ("MyMod/animals/zebra.ai", b"ai"),
        ("mymod/ui/a b.tga", b"tga"),
        ("MyMod/readme.txt", b"hi"),
        ("__MACOSX/MyMod/._readme.txt", b"junk"),
        ("MyMod/.DS_Store", b"junk"),
    ]);
    assert_eq!(s.add("My Mod.zip", &zip).as_deref(), Ok("My Mod"));
    assert_eq!(s.files_in("My Mod"), ["animals", "readme.txt", "ui"]);
    assert_eq!(
        read(&s.mods.join("My Mod").join("animals").join("zebra.ai")),
        b"ai"
    );
    assert_eq!(
        read(&s.mods.join("My Mod").join("ui").join("a b.tga")),
        b"tga"
    );
    assert_eq!(s.names(), ["My Mod"]);
    // The folder the game uses at its root is no outer folder: the ZIP file stays as it is.
    for only in ["animals", "UI", "Scenery"] {
        let s = Setup::new("outer-game");
        let bytes = zip_of(&[
            (&format!("{only}/x/y.ai"), b"1"),
            (&format!("{only}/z.ai"), b"2"),
        ]);
        assert_eq!(
            s.add("Plain.zip", &bytes).as_deref(),
            Ok("Plain.zip"),
            "{only}"
        );
        assert_eq!(read(&s.mods.join("Plain.zip")), bytes);
    }
    // The same checks and limits as for the other kind.
    let bad: [&[(&str, &[u8])]; 5] = [
        &[("Mod/animals/a.ai", b"1"), ("Mod/../../evil.ai", b"2")],
        &[("Mod/animals/a.ai", b"1"), ("Mod/animals/con.ai", b"2")],
        &[("Mod/animals/a.ai", b"1"), ("Mod/animals/b:c.ai", b"2")],
        &[("Mod/a.ai", b"1"), ("Mod/A.AI", b"2")],
        &[("Mod/a/b/c/d/e/f/g/h/i/j/k/l/m/n/o.ai", b"1")],
    ];
    for (i, entries) in bad.iter().enumerate() {
        let s = Setup::new(&format!("outer-bad{i}"));
        assert!(s.add("Bad.zip", &zip_of(entries)).is_err(), "{i}");
        assert!(s.names().is_empty(), "{i} {:?}", s.names());
    }
    let s = Setup::new("outer-many");
    let names: Vec<String> = (0..=MAX_FILES)
        .map(|i| format!("Mod/animals/f{i}.ai"))
        .collect();
    let entries: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
    assert_eq!(s.add("Many.zip", &zip_of(&entries)), Err(AddError::TooBig));
    assert!(s.names().is_empty());
    let s = Setup::new("outer-link");
    let mut zip = ZipWriter::new(io::Cursor::new(Vec::new()));
    zip.add_symlink(
        "Mod/animals/l.ai",
        "/etc/passwd",
        SimpleFileOptions::default(),
    )
    .unwrap();
    assert_eq!(
        s.add("L.zip", &zip.finish().unwrap().into_inner()),
        Err(AddError::Unsafe)
    );
    assert!(s.names().is_empty());
}

#[test]
fn a_folder_is_copied_with_what_is_in_it() {
    let s = Setup::new("folder");
    s.from.write("Lions/animals/lion.ai", b"ai");
    s.from.write("Lions/lang0.dll", b"dll");
    assert_eq!(
        add(&s.mods, &s.from.0.join("Lions"), false)
            .map(|a| a.name)
            .as_deref(),
        Ok("Lions")
    );
    assert_eq!(
        read(&s.mods.join("Lions").join("animals").join("lion.ai")),
        b"ai"
    );
    assert_eq!(s.names(), ["Lions"]);
    assert!(s.from.0.join("Lions").join("lang0.dll").exists());
}

#[test]
fn a_name_that_is_taken_asks_and_replaces_only_when_told() {
    let s = Setup::new("taken");
    let (old, new) = (ztd(b"old"), ztd(b"new"));
    s.add("Z.ztd", &old).unwrap();
    assert_eq!(s.add("Z.ztd", &new), Err(AddError::Taken("Z.ztd".into())));
    assert_eq!(read(&s.mods.join("Z.ztd")), old);
    assert_eq!(
        add(&s.mods, &s.from.0.join("Z.ztd"), true)
            .map(|a| a.name)
            .as_deref(),
        Ok("Z.ztd")
    );
    assert_eq!(read(&s.mods.join("Z.ztd")), new);
    assert_eq!(s.names(), ["Z.ztd"]);
    // A folder made from a ZIP file is replaced whole: nothing of the old one stays.
    let wrapped = zip_of(&[("a.ztd", b"1")]);
    s.add("W.zip", &wrapped).unwrap();
    fs::write(s.mods.join("W").join("extra.txt"), b"x").unwrap();
    assert_eq!(s.add("W.zip", &wrapped), Err(AddError::Taken("W".into())));
    assert_eq!(
        add(&s.mods, &s.from.0.join("W.zip"), true)
            .map(|a| a.name)
            .as_deref(),
        Ok("W")
    );
    assert_eq!(s.files_in("W"), ["a.ztd"]);
    assert_eq!(s.names(), ["W", "Z.ztd"]);
}

#[test]
fn what_is_no_mod_or_has_a_bad_name_or_is_a_bad_zip_is_refused() {
    let s = Setup::new("refused");
    assert_eq!(s.add("notes.txt", b"x"), Err(AddError::NotAMod));
    assert_eq!(s.add("rar.rar", b"x"), Err(AddError::NotAMod));
    assert_eq!(s.add(".hidden.ztd", &ztd(b"x")), Err(AddError::BadName));
    assert_eq!(
        s.add(".zip", &zip_of(&[("a.ztd", b"1")])),
        Err(AddError::BadName)
    );
    let missing = add(&s.mods, &s.from.0.join("missing.ztd"), false);
    assert!(matches!(missing, Err(AddError::Io(_))), "{missing:?}");
    assert!(s.names().is_empty());
    // A damaged ZIP file is refused, and nothing is left.
    assert_eq!(s.add("broken.zip", b"PK nothing"), Err(AddError::Damaged));
    let mut cut = zip_of(&[("a.ztd", b"123456")]);
    cut.truncate(cut.len() - 10);
    assert_eq!(s.add("cut.zip", &cut), Err(AddError::Damaged));
    assert_eq!(s.add("empty.zip", b""), Err(AddError::Damaged));
    assert!(s.names().is_empty(), "{:?}", s.names());
    // A `.ztd` that is no archive is refused as well, whatever it says it is, and nothing is
    // copied; a file the game opens is copied.
    for bytes in [&b"PK nothing"[..], b"just text", b""] {
        assert_eq!(s.add("broken.ztd", bytes), Err(AddError::Damaged));
    }
    assert!(s.names().is_empty(), "{:?}", s.names());
    assert!(!s.mods.join(".broken.ztd.adding").exists());
    assert_eq!(s.add("good.ztd", &ztd(b"1")).as_deref(), Ok("good.ztd"));
}

#[test]
fn a_zip_that_could_write_outside_its_folder_is_refused_and_leaves_nothing() {
    let good: (&str, &[u8]) = ("good.ztd", b"1");
    let bad: [&[(&str, &[u8])]; 7] = [
        &[good, ("../evil.ztd", b"2")],
        &[good, ("a/../../evil.ztd", b"2")],
        &[good, ("..\\evil.ztd", b"2")],
        &[good, ("/evil.ztd", b"2")],
        &[good, ("C:/evil.ztd", b"2")],
        &[good, ("evil.ztd:stream", b"2")],
        &[good, ("x/..", b"")],
    ];
    for (i, entries) in bad.iter().enumerate() {
        let s = Setup::new(&format!("evil{i}"));
        assert_eq!(
            s.add("Evil.zip", &zip_of(entries)),
            Err(AddError::Unsafe),
            "{i}"
        );
        assert!(s.names().is_empty(), "{i} {:?}", s.names());
        let outside = s.mods.parent().unwrap();
        assert!(!outside.join("evil.ztd").exists());
    }
    // A link in the ZIP file, a name Windows keeps for a device, two files of one name.
    let s = Setup::new("link");
    let mut zip = ZipWriter::new(io::Cursor::new(Vec::new()));
    zip.add_symlink("link.ztd", "/etc/passwd", SimpleFileOptions::default())
        .unwrap();
    let link = zip.finish().unwrap().into_inner();
    assert_eq!(s.add("Link.zip", &link), Err(AddError::Unsafe));
    assert_eq!(
        s.add("Dev.zip", &zip_of(&[("con.ztd", b"1")])),
        Err(AddError::Unsafe)
    );
    assert_eq!(
        s.add("Dev2.zip", &zip_of(&[("Lpt1.txt.ztd", b"1")])),
        Err(AddError::Unsafe)
    );
    let twice = s.add(
        "Twice.zip",
        &zip_of(&[("a.ztd", b"1"), ("dlupdate/A.ztd", b"2")]),
    );
    assert!(matches!(twice, Err(AddError::Io(_))), "{twice:?}");
    assert!(s.names().is_empty(), "{:?}", s.names());
}

#[test]
fn too_many_files_or_bytes_or_levels_are_refused() {
    let s = Setup::new("big");
    let names: Vec<String> = (0..=MAX_FILES).map(|i| format!("f{i}.ztd")).collect();
    let entries: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
    assert_eq!(s.add("Many.zip", &zip_of(&entries)), Err(AddError::TooBig));
    // A size the central directory declares, far more than the limit.
    let mut huge = zip_of(&[("a.ztd", b"1234")]);
    let at = huge.windows(4).rposition(|w| w == b"PK\x01\x02").unwrap();
    huge[at + 24..at + 28].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(s.add("Huge.zip", &huge), Err(AddError::TooBig));
    // A size larger than its data: damaged, and nothing left.
    let mut lies = zip_of(&[("a.ztd", b"1234")]);
    let at = lies.windows(4).rposition(|w| w == b"PK\x01\x02").unwrap();
    lies[at + 20..at + 24].copy_from_slice(&1_000_000u32.to_le_bytes());
    let damaged = s.add("Lies.zip", &lies);
    assert!(matches!(damaged, Err(AddError::Io(_))), "{damaged:?}");
    assert!(s.names().is_empty(), "{:?}", s.names());
    let mut deep = String::from("Deep");
    for _ in 0..=MAX_DEPTH {
        deep.push_str("/d");
    }
    s.from.write(&format!("{deep}/x.ai"), b"x");
    assert_eq!(
        add(&s.mods, &s.from.0.join("Deep"), false),
        Err(AddError::TooBig)
    );
    assert!(s.names().is_empty(), "{:?}", s.names());
}

#[cfg(unix)]
#[test]
fn a_folder_with_a_link_in_it_is_refused() {
    let s = Setup::new("links");
    s.from.write("Linked/a.ztd", b"1");
    std::os::unix::fs::symlink("/etc", s.from.0.join("Linked").join("etc")).unwrap();
    assert_eq!(
        add(&s.mods, &s.from.0.join("Linked"), false),
        Err(AddError::Unsafe)
    );
    assert!(s.names().is_empty(), "{:?}", s.names());
}

#[test]
fn a_mod_added_from_the_mods_folder_itself_changes_nothing() {
    let s = Setup::new("itself");
    let mine = ztd(b"mine");
    s.add("Z.ztd", &mine).unwrap();
    // Replacing a mod by itself must not delete it.
    assert_eq!(
        add(&s.mods, &s.mods.join("Z.ztd"), true)
            .map(|a| a.name)
            .as_deref(),
        Ok("Z.ztd")
    );
    assert_eq!(read(&s.mods.join("Z.ztd")), mine);
    // A folder that holds the mods folder would be copied into itself.
    let held = s.mods.parent().unwrap();
    let inside = add(&s.mods, held, false);
    assert!(matches!(inside, Err(AddError::Io(_))), "{inside:?}");
    assert_eq!(s.names(), ["Z.ztd"]);
    // The leftover of a run that was stopped does not matter.
    fs::write(s.mods.join(".Y.ztd.adding"), b"old").unwrap();
    assert_eq!(s.add("Y.ztd", &ztd(b"y")).as_deref(), Ok("Y.ztd"));
    assert_eq!(s.names(), ["Y.ztd", "Z.ztd"]);
}

#[test]
fn remove_deletes_the_mod_and_never_leaves_the_folder() {
    let s = Setup::new("remove");
    s.add("A.ztd", &ztd(b"a")).unwrap();
    s.add("B.zip", &zip_of(&[("a.ztd", b"1")])).unwrap();
    s.from.write("Folder/x.ai", b"x");
    add(&s.mods, &s.from.0.join("Folder"), false).unwrap();
    // Next to the mods folder, what must stay.
    let outside = s.mods.parent().unwrap().join("outside.txt");
    fs::write(&outside, b"keep").unwrap();
    for bad in [
        "",
        "..",
        ".",
        "../outside.txt",
        "Folder/x.ai",
        "Folder\\x.ai",
    ] {
        assert!(remove(&s.mods, bad).is_err(), "{bad:?}");
    }
    assert!(outside.exists() && s.mods.join("Folder").join("x.ai").exists());
    assert!(remove(&s.mods, "A.ztd").is_ok() && remove(&s.mods, "Folder").is_ok());
    assert_eq!(s.names(), ["B"]);
    // Gone already: nothing to do, and no mods folder at all is no failure either.
    assert!(remove(&s.mods, "A.ztd").is_ok());
    assert!(remove(&s.mods.join("none"), "A.ztd").is_ok());
    assert!(outside.exists());
}

#[cfg(unix)]
#[test]
fn removing_a_link_leaves_what_it_leads_to() {
    let s = Setup::new("remove-link");
    s.from.write("Real/x.ai", b"x");
    fs::create_dir_all(&s.mods).unwrap();
    std::os::unix::fs::symlink(s.from.0.join("Real"), s.mods.join("Real")).unwrap();
    assert!(remove(&s.mods, "Real").is_ok());
    assert!(!s.mods.join("Real").exists());
    assert_eq!(read(&s.from.0.join("Real").join("x.ai")), b"x");
}

/// What the mods folder holds, visible names only, in order.
fn listed(s: &Setup) -> Vec<String> {
    s.names()
        .into_iter()
        .filter(|n| !n.starts_with('.'))
        .collect()
}

#[test]
fn the_main_mod_is_the_shallowest_level_and_every_other_ztd_is_an_option() {
    // Files at the root, and `.ztd` files in a sub-folder: those are options.
    let s = Setup::new("options");
    let zip = zip_of(&[
        ("a.ztd", b"main"),
        ("lang0.dll", b"dll"),
        ("FRex/", b""),
        ("FRex/1.ztd", b"one"),
        ("FRex/2.ztd", b"two"),
        ("FRex/deeper/FRex 3.ztd", b"three"),
        ("FRex/notes.txt", b"not kept"),
    ]);
    let added = s.added("Volume III.zip", &zip).unwrap();
    assert_eq!(added.name, "Volume III");
    assert_eq!(
        added.options,
        [
            "Volume III, FRex 1.ztd",
            "Volume III, FRex 2.ztd",
            "Volume III, FRex deeper FRex 3.ztd"
        ]
    );
    assert_eq!(s.files_in("Volume III"), ["a.ztd", "lang0.dll"]);
    assert_eq!(read(&s.mods.join("Volume III, FRex 2.ztd")), b"two");
    assert_eq!(listed(&s).len(), 4);
    assert_eq!(s.names(), listed(&s), "nothing hidden is left behind");
    // The main mod may lie deep under outer folders and a `dlupdate` folder, whatever the depth.
    let s = Setup::new("deep");
    let zip = zip_of(&[
        ("Outer/Inner/dlupdate/a.ztd", b"main"),
        ("Outer/Inner/b.ztd", b"main too"),
        ("Outer/Inner/Readme.TXT", b"read"),
        ("Outer/Inner/More/c.ztd", b"option"),
        ("Outer/readme.txt", b"not at its level"),
    ]);
    let added = s.added("Deep.zip", &zip).unwrap();
    assert_eq!(added.options, ["Deep, More c.ztd"]);
    assert_eq!(s.files_in("Deep"), ["Readme.TXT", "a.ztd", "b.ztd"]);
}

#[test]
fn alternatives_only_make_the_first_in_name_order_the_main_mod() {
    let s = Setup::new("alternatives");
    let zip = zip_of(&[
        ("Pick/Zulu/z.ztd", b"3"),
        ("Pick/alpha/a.ztd", b"1"),
        ("Pick/alpha/lang1.dll", b"1"),
        ("Pick/Beta/b.ztd", b"2"),
        ("Pick/Beta/lang2.dll", b"ignored"),
    ]);
    let added = s.added("Pick One.zip", &zip).unwrap();
    assert_eq!(
        added.options,
        ["Pick One, Beta b.ztd", "Pick One, Zulu z.ztd"]
    );
    assert_eq!(s.files_in("Pick One"), ["a.ztd", "lang1.dll"]);
    assert_eq!(read(&s.mods.join("Pick One, Zulu z.ztd")), b"3");
}

#[test]
fn an_option_takes_a_free_safe_name() {
    let s = Setup::new("names");
    let zip = zip_of(&[("a.ztd", b"1"), ("v?1/x.ztd", b"2"), ("v_1/x.ztd", b"3")]);
    fs::create_dir_all(&s.mods).unwrap();
    fs::write(s.mods.join("M, v_1 x.ztd"), b"taken").unwrap();
    let added = s.added("M.zip", &zip).unwrap();
    // Sorted by folder: `v?1` and `v_1` both become `v_1 x`, and the name that was taken stays.
    assert_eq!(added.options, ["M, v_1 x 2.ztd", "M, v_1 x 3.ztd"]);
    assert_eq!(read(&s.mods.join("M, v_1 x.ztd")), b"taken");
    for name in &added.options {
        assert!(
            crate::mods::listable(name) && !name.contains(['?', '|']),
            "{name}"
        );
    }
}

#[test]
fn a_zip_in_a_zip_is_opened_one_level_deep_and_handled_by_the_same_rules() {
    let inner = zip_of(&[
        ("inner.ztd", b"in"),
        ("Opt/o.ztd", b"opt"),
        ("lang0.dll", b"d"),
    ]);
    let s = Setup::new("nested");
    let outer = zip_of(&[("Pack/Inside.zip", &inner), ("Pack/readme.txt", b"hi")]);
    let added = s.added("Nested.zip", &outer).unwrap();
    assert_eq!(added.options, ["Nested, Opt o.ztd"]);
    // The ZIP file in the ZIP file is a folder there: the main mod is its top level.
    assert_eq!(s.files_in("Nested"), ["inner.ztd", "lang0.dll"]);
    assert_eq!(read(&s.mods.join("Nested").join("inner.ztd")), b"in");
    assert_eq!(read(&s.mods.join("Nested, Opt o.ztd")), b"opt");
    // A ZIP file in a ZIP file in a ZIP file is not opened: there is no mod.
    let s = Setup::new("nested-twice");
    let twice = zip_of(&[("One.zip", &zip_of(&[("Two.zip", &inner)]))]);
    assert_eq!(s.add("Twice.zip", &twice), Err(AddError::NoMod));
    // A damaged inner file is only a file.
    let s = Setup::new("nested-bad");
    let bad = zip_of(&[("a.ztd", b"1"), ("Bad.zip", b"PK no")]);
    assert_eq!(s.add("Bad.zip", &bad).as_deref(), Ok("Bad"));
    assert_eq!(s.files_in("Bad"), ["a.ztd"]);
    // The same checks reach into it: a path that leaves, a name twice.
    let s = Setup::new("nested-evil");
    let evil = zip_of(&[("a.ztd", b"1"), ("In.zip", &zip_of(&[("../x.ztd", b"2")]))]);
    assert_eq!(s.add("Evil.zip", &evil), Err(AddError::Unsafe));
    assert!(s.names().is_empty(), "{:?}", s.names());
}

#[test]
fn the_limits_count_all_the_files_and_the_bytes_read_to_look_inside() {
    let names: Vec<String> = (0..MAX_FILES / 2 + 1)
        .map(|i| format!("f{i}.ztd"))
        .collect();
    let entries: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
    let half = zip_of(&entries);
    // Each half is within the limit, the two together are not.
    let s = Setup::new("limits");
    assert_eq!(s.add("Half.zip", &half).as_deref(), Ok("Half"));
    let more: Vec<(&str, &[u8])> = entries
        .iter()
        .cloned()
        .chain([("In.zip", &half[..])])
        .collect();
    assert_eq!(s.add("Both.zip", &zip_of(&more)), Err(AddError::TooBig));
    assert_eq!(listed(&s), ["Half"]);
    // An inner ZIP file that declares more bytes than the limit is not read.
    let mut huge = zip_of(&[("In.zip", &zip_of(&[("a.ztd", b"1")]))]);
    let at = huge.windows(4).rposition(|w| w == b"PK\x01\x02").unwrap();
    huge[at + 24..at + 28].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(s.add("Huge.zip", &huge), Err(AddError::TooBig));
    assert_eq!(listed(&s), ["Half"]);
}

#[test]
fn a_zip_that_fails_half_way_leaves_nothing_not_even_an_option() {
    let s = Setup::new("halfway");
    let mut zip = zip_of(&[("a.ztd", b"1234"), ("Opt/b.ztd", b"5678")]);
    // The second member claims more data than the file holds.
    let at = zip.windows(4).rposition(|w| w == b"PK\x01\x02").unwrap();
    zip[at + 20..at + 24].copy_from_slice(&1_000_000u32.to_le_bytes());
    let failed = s.add("Half.zip", &zip);
    assert!(matches!(failed, Err(AddError::Io(_))), "{failed:?}");
    assert!(s.names().is_empty(), "{:?}", s.names());
}

#[test]
fn a_zip_with_no_mod_in_it_is_refused() {
    let none: [&[(&str, &[u8])]; 6] = [
        &[("My Zoo.zoo", b"z")],
        &[("a.png", b"p"), ("b.JPG", b"p")],
        &[("notes.txt", b"t"), ("README", b"t"), ("Pics/a.gif", b"g")],
        &[("__MACOSX/a.ztd", b"junk"), (".DS_Store", b"x")],
        &[("Saved/My Zoo.zoo", b"z"), ("Saved/a.png", b"p")],
        &[],
    ];
    for (i, entries) in none.iter().enumerate() {
        let s = Setup::new(&format!("nomod{i}"));
        assert_eq!(
            s.add("Nothing.zip", &zip_of(entries)),
            Err(AddError::NoMod),
            "{i}"
        );
        assert!(s.names().is_empty(), "{i} {:?}", s.names());
    }
    // A scenario or a map in a folder of the game is part of a mod.
    let s = Setup::new("scenario");
    let zip = zip_of(&[("scenario/My Zoo.zoo", b"z"), ("readme.txt", b"t")]);
    assert_eq!(s.add("Scenario.zip", &zip).as_deref(), Ok("Scenario.zip"));
}

#[test]
fn the_text_files_of_the_main_level_are_kept_up_to_five_of_a_megabyte() {
    let s = Setup::new("texts");
    let big = vec![b'x'; (1 << 20) + 1];
    let just = vec![b'x'; 1 << 20];
    let mut entries: Vec<(String, &[u8])> = vec![
        ("a.ztd".into(), b"1"),
        ("big.txt".into(), &big),
        ("just.txt".into(), &just),
        ("q?.txt".into(), b"x"),
        ("sub/inner.txt".into(), b"x"),
        ("Readme.txt".into(), b"x"),
    ];
    entries.extend((1..=6).map(|i| (format!("t{i}.txt"), &b"x"[..])));
    let pairs: Vec<(&str, &[u8])> = entries.iter().map(|(n, b)| (n.as_str(), *b)).collect();
    assert_eq!(s.add("Texts.zip", &zip_of(&pairs)).as_deref(), Ok("Texts"));
    // The first five in name order that are small and safe, and the mod.
    assert_eq!(
        s.files_in("Texts"),
        [
            "Readme.txt",
            "a.ztd",
            "just.txt",
            "t1.txt",
            "t2.txt",
            "t3.txt"
        ]
    );
    // Only five are kept, however many there are.
    let names: Vec<String> = (0..MAX_FILES).map(|i| format!("t{i}.txt")).collect();
    let many: Vec<(&str, &[u8])> = std::iter::once(("a.ztd", &b"1"[..]))
        .chain(names.iter().map(|n| (n.as_str(), &b"x"[..])))
        .collect();
    let s = Setup::new("texts-many");
    assert_eq!(s.add("Many.zip", &zip_of(&many)).as_deref(), Ok("Many"));
    assert_eq!(s.files_in("Many").len(), 1 + 5);
}

#[test]
fn the_text_to_read_first_is_a_read_me_else_the_first_by_name() {
    let s = Setup::new("readme");
    assert_eq!(readme_of(&s.mods), None);
    s.from.write("Mod/a.ztd", b"1");
    assert_eq!(readme_of(&s.from.0.join("Mod")), None);
    s.from.write("Mod/b notes.txt", b"1");
    s.from.write("Mod/a.txt", b"1");
    let name =
        |p: Option<PathBuf>| p.and_then(|p| p.file_name().map(|n| n.to_string_lossy().into()));
    assert_eq!(
        name(readme_of(&s.from.0.join("Mod"))),
        Some("a.txt".to_string())
    );
    s.from.write("Mod/Read Me.TXT", b"1");
    assert_eq!(
        name(readme_of(&s.from.0.join("Mod"))),
        Some("Read Me.TXT".to_string())
    );
    s.from.write("Mod/lisez-moi.txt", b"1");
    assert_eq!(
        name(readme_of(&s.from.0.join("Mod"))),
        Some("lisez-moi.txt".to_string())
    );
    // A folder of that name is no text.
    s.from.write("Dir/readme.txt/x", b"1");
    assert_eq!(readme_of(&s.from.0.join("Dir")), None);
}

#[test]
fn names_are_composed_and_a_mod_on_disk_apart_is_the_one_found_and_replaced() {
    let s = Setup::new("nfc");
    fs::create_dir_all(&s.mods).unwrap();
    let (apart, together) = ("Tre\u{301}s.ztd", "Tr\u{e9}s.ztd");
    fs::write(s.mods.join(apart), ztd(b"old")).unwrap();
    let new = ztd(b"new");
    assert_eq!(s.add(together, &new), Err(AddError::Taken(together.into())));
    let source = s.from.0.join(together);
    let done = add(&s.mods, &source, true).unwrap();
    assert_eq!(done.name, together);
    // Replaced where it was, not added beside it.
    assert_eq!(fs::read(s.mods.join(apart)).unwrap(), new);
    assert_eq!(fs::read_dir(&s.mods).unwrap().count(), 1);
    // A source named apart gives the composed name, and so do its options.
    let pack = zip_of(&[("a.ztd", b"1"), ("x/b.ztd", b"2")]);
    let added = s.added("Ve\u{301}ge\u{301}.zip", &pack).unwrap();
    assert_eq!(added.name, "V\u{e9}g\u{e9}");
    assert_eq!(added.options, ["V\u{e9}g\u{e9}, x b.ztd"]);
    assert!(s.mods.join(&added.options[0]).is_file());
}

#[test]
fn a_finder_zip_of_a_folder_is_added_unpacked_without_its_folder_and_without_the_notes() {
    use crate::fixtures::streaming_zip;
    // The Finder: the folder at the top, its notes beside it, every size after the data.
    let finder = streaming_zip(&[
        ("flower-tub/", ""),
        ("flower-tub/objects/", ""),
        ("flower-tub/objects/flower-tub.ucs", "[Member]\nscenery\n"),
        ("flower-tub/scenery/pics/tub.ani", "animation"),
        ("flower-tub/.DS_Store", "junk"),
        ("__MACOSX/", ""),
        ("__MACOSX/flower-tub/", ""),
        ("__MACOSX/flower-tub/._objects", "junk"),
        ("__MACOSX/flower-tub/objects/._flower-tub.ucs", "junk"),
    ]);
    let s = Setup::new("finder");
    assert_eq!(
        s.add("flower-tub.zip", &finder).as_deref(),
        Ok("flower-tub")
    );
    assert_eq!(s.files_in("flower-tub"), ["objects", "scenery"]);
    let file = s.mods.join("flower-tub/objects/flower-tub.ucs");
    assert_eq!(read(&file), b"[Member]\nscenery\n");
    assert_eq!(s.names(), ["flower-tub"]);
    // The folders at the top, the same notes: the file is copied as it is and the game reads it.
    let flat = streaming_zip(&[
        ("objects/flower-tub.ucs", "[Member]\nscenery\n"),
        ("scenery/pics/tub.ani", "animation"),
        ("__MACOSX/objects/._flower-tub.ucs", "junk"),
    ]);
    let s = Setup::new("finder-flat");
    assert_eq!(
        s.add("flower-tub.zip", &flat).as_deref(),
        Ok("flower-tub.zip")
    );
    let vfs = crate::vfs::Vfs::of_mod(&s.mods.join("flower-tub.zip"));
    assert_eq!(
        vfs.list(None),
        ["objects/flower-tub.ucs", "scenery/pics/tub.ani"]
    );
    assert_eq!(vfs.read("scenery/pics/tub.ani").unwrap(), b"animation");
}
