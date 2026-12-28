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
            b"not even a zip".to_vec()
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
            ("lang0.dll", b"two"),
        ],
        &[("sub/", b""), ("sub/a.ztd", b"one"), ("lang0.dll", b"two")],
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
        assert_eq!(got, ["a.ztd", "lang0.dll"], "{i}");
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
        add(&s.mods, &s.from.0.join("Lions"), false).map(|a| a.name).as_deref(),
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
    s.add("Z.ztd", b"old").unwrap();
    assert_eq!(s.add("Z.ztd", b"new"), Err(AddError::Taken("Z.ztd".into())));
    assert_eq!(read(&s.mods.join("Z.ztd")), b"old");
    assert_eq!(
        add(&s.mods, &s.from.0.join("Z.ztd"), true).map(|a| a.name).as_deref(),
        Ok("Z.ztd")
    );
    assert_eq!(read(&s.mods.join("Z.ztd")), b"new");
    assert_eq!(s.names(), ["Z.ztd"]);
    // A folder made from a ZIP file is replaced whole: nothing of the old one stays.
    let wrapped = zip_of(&[("a.ztd", b"1")]);
    s.add("W.zip", &wrapped).unwrap();
    fs::write(s.mods.join("W").join("extra.txt"), b"x").unwrap();
    assert_eq!(s.add("W.zip", &wrapped), Err(AddError::Taken("W".into())));
    assert_eq!(
        add(&s.mods, &s.from.0.join("W.zip"), true).map(|a| a.name).as_deref(),
        Ok("W")
    );
    assert_eq!(s.files_in("W"), ["a.ztd"]);
    assert_eq!(s.names(), ["W", "Z.ztd"]);
}

#[test]
fn what_is_no_mod_or_has_a_bad_name_is_refused_and_a_bad_zip_is_added_as_it_is() {
    let s = Setup::new("refused");
    assert_eq!(s.add("notes.txt", b"x"), Err(AddError::NotAMod));
    assert_eq!(s.add("rar.rar", b"x"), Err(AddError::NotAMod));
    assert_eq!(s.add(".hidden.ztd", b"x"), Err(AddError::BadName));
    assert_eq!(
        s.add(".zip", &zip_of(&[("a.ztd", b"1")])),
        Err(AddError::BadName)
    );
    let missing = add(&s.mods, &s.from.0.join("missing.ztd"), false);
    assert!(matches!(missing, Err(AddError::Io(_))), "{missing:?}");
    assert!(s.names().is_empty());
    // A file that is no ZIP file is a mod that cannot be used: the page says it on its line.
    assert_eq!(
        s.add("broken.zip", b"PK nothing").as_deref(),
        Ok("broken.zip")
    );
    let mut cut = zip_of(&[("a.ztd", b"123456")]);
    cut.truncate(cut.len() - 10);
    assert_eq!(s.add("cut.zip", &cut).as_deref(), Ok("cut.zip"));
    assert_eq!(s.names(), ["broken.zip", "cut.zip"]);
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
    let twice = s.add("Twice.zip", &zip_of(&[("a.ztd", b"1"), ("x/A.ztd", b"2")]));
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
    s.add("Z.ztd", b"mine").unwrap();
    // Replacing a mod by itself must not delete it.
    assert_eq!(
        add(&s.mods, &s.mods.join("Z.ztd"), true).map(|a| a.name).as_deref(),
        Ok("Z.ztd")
    );
    assert_eq!(read(&s.mods.join("Z.ztd")), b"mine");
    // A folder that holds the mods folder would be copied into itself.
    let held = s.mods.parent().unwrap();
    let inside = add(&s.mods, held, false);
    assert!(matches!(inside, Err(AddError::Io(_))), "{inside:?}");
    assert_eq!(s.names(), ["Z.ztd"]);
    // The leftover of a run that was stopped does not matter.
    fs::write(s.mods.join(".Y.ztd.adding"), b"old").unwrap();
    assert_eq!(s.add("Y.ztd", b"y").as_deref(), Ok("Y.ztd"));
    assert_eq!(s.names(), ["Y.ztd", "Z.ztd"]);
}

#[test]
fn remove_deletes_the_mod_and_never_leaves_the_folder() {
    let s = Setup::new("remove");
    s.add("A.ztd", b"a").unwrap();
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
