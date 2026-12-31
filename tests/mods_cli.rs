//! `--mods`, `--no-mods` and the mods folder of the user, through the program itself, on an install
//! made of nothing but an ini file and an archive.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use zip::ZipWriter;
use zip::write::SimpleFileOptions;

const MEMBER: &str = "animals/test.ai";

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mods-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn archive(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut zip = ZipWriter::new(std::fs::File::create(path).unwrap());
    zip.start_file(MEMBER, SimpleFileOptions::default())
        .unwrap();
    zip.write_all(content.as_bytes()).unwrap();
    zip.finish().unwrap();
}

/// A game folder whose only file of interest holds `base` for [`MEMBER`], and a user folder with
/// a `Mods` folder of one mod that holds `own`.
struct Setup {
    root: PathBuf,
}

impl Setup {
    fn new(name: &str) -> Setup {
        let root = folder(name);
        std::fs::create_dir_all(root.join("game")).unwrap();
        std::fs::write(root.join("game/zoo.ini"), "[resource]\npath=.\n").unwrap();
        archive(&root.join("game/base.ztd"), "base");
        archive(&root.join("user/Mods/Own.ztd"), "own");
        Setup { root }
    }

    fn run(&self, words: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_rustyzoo"))
            .arg("--data")
            .arg(self.root.join("game"))
            .args(words)
            .env("RUSTYZOO_USER_DIR", self.root.join("user"))
            .env("SDL_VIDEO_DRIVER", "dummy")
            .env_remove("ZT_DATA_DIR")
            .output()
            .unwrap()
    }

    fn mods(&self, name: &str, content: &str) -> String {
        let dir = self.root.join(name);
        archive(&dir.join("Extra.ztd"), content);
        dir.display().to_string()
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn a_command_ignores_the_mods_folder_unless_it_is_given_mods() {
    let s = Setup::new("cat");
    // The user's own Mods folder (`Own.ztd`) is not read by a command.
    let plain = s.run(&["cat", MEMBER]);
    assert!(plain.status.success(), "{}", err(&plain));
    assert_eq!(out(&plain), "base");
    let served = |words: &[&str]| s.run(words);
    // `--mods` takes the folder given, wherever it stands on the line.
    let dir = s.mods("other", "extra");
    for words in [
        ["--mods", &dir, "cat", MEMBER],
        ["cat", MEMBER, "--mods", &dir],
    ] {
        let got = served(&words);
        assert!(got.status.success(), "{}", err(&got));
        assert_eq!(out(&got), "extra", "{words:?}");
    }
    // `--no-mods` alone changes nothing for a command; with `--mods` it is refused.
    assert_eq!(out(&s.run(&["--no-mods", "cat", MEMBER])), out(&plain));
    let both = s.run(&["--mods", &dir, "--no-mods", "cat", MEMBER]);
    assert!(
        !both.status.success() && err(&both).contains("--no-mods"),
        "{}",
        err(&both)
    );
    // `--mods` needs a folder.
    assert_eq!(s.run(&["cat", MEMBER, "--mods"]).status.code(), Some(2));
}

#[test]
fn a_headless_run_names_its_mods_and_without_mods_the_output_is_the_same() {
    let s = Setup::new("log");
    let run = ["run", "--headless", "--passes", "1", "--clock", "20"];
    let plain = out(&s.run(&run));
    assert!(
        plain.starts_with("size ") && plain.contains("startup files "),
        "{plain}"
    );
    // The user's Mods folder is not read by a headless run, and an empty folder gives no line.
    assert!(!plain.contains("startup mods"));
    let empty = folder("log-empty");
    let none = s.run(&[&run[..], &["--mods", empty.to_str().unwrap()]].concat());
    assert_eq!(out(&none), plain);
    assert_eq!(err(&none), err(&s.run(&run)));
    // One mod: one more line, after the game files, that gives the number and the names.
    let dir = s.mods("log-mods", "extra");
    let with = out(&s.run(&[&run[..], &["--mods", &dir]].concat()));
    let lines: Vec<&str> = with.lines().collect();
    assert_eq!(lines[3], "startup mods 1 Extra.ztd", "{with}");
    assert_ne!(lines[2], plain.lines().nth(2).unwrap(), "the files changed");
    assert_eq!(lines.len(), plain.lines().count() + 1);
    let _ = std::fs::remove_dir_all(empty);
}

#[test]
fn a_broken_mod_is_one_warning_and_the_run_goes_on() {
    let s = Setup::new("broken");
    let dir = s.mods("broken-mods", "extra");
    std::fs::write(
        Path::new(&dir).join("junk.ztd"),
        b"not a zip file at all, only text",
    )
    .unwrap();
    let got = s.run(&["--mods", &dir, "cat", MEMBER]);
    assert!(got.status.success(), "{}", err(&got));
    assert!(out(&got).contains("extra"));
    let warnings: Vec<_> = err(&got)
        .lines()
        .filter(|l| l.contains("junk.ztd"))
        .map(String::from)
        .collect();
    assert_eq!(warnings.len(), 1, "{}", err(&got));
    assert!(warnings[0].contains("left out"));
}

/// A small program image with a string table, as `lang0.dll` is: zero bytes with these pieces at
/// these places.
fn library() -> Vec<u8> {
    const PIECES: [(usize, &str); 14] = [
        (0, "4d5a"),
        (60, "4000000050450000000001"),
        (84, "e00000000b01"),
        (180, "10"),
        (201, "100000f2"),
        (320, "f200000000100000f20000000002"),
        (524, "01000100a0000080200000800600000038000080"),
        (556, "01000000aa00008050000080"),
        (582, "01000100000068000080"),
        (606, "01000904000080"),
        (630, "01000904000090000000b810000005"),
        (656, "c010000032"),
        (746, "030045006e0064"),
        (
            672,
            "0400540045005800540004004c0049004f004e000000000068656c6c6f000000020048006900000003005a006f006f00010000d8",
        ),
    ];
    let mut bytes = vec![0; 754];
    for (at, hex) in PIECES {
        for (i, pair) in hex.as_bytes().chunks(2).enumerate() {
            let pair = std::str::from_utf8(pair).unwrap();
            bytes[at + i] = u8::from_str_radix(pair, 16).unwrap();
        }
    }
    bytes
}

#[test]
fn strings_reads_the_language_libraries_of_the_mods_it_is_given() {
    let s = Setup::new("strings");
    std::fs::write(s.root.join("game/lang0.dll"), library()).unwrap();
    let libraries = |words: &[&str]| -> Vec<String> {
        let got = s.run(words);
        assert!(got.status.success(), "{}", err(&got));
        let text = out(&got);
        text.lines()
            .filter_map(|l| l.strip_prefix("LIB\t").map(String::from))
            .collect()
    };
    assert_eq!(libraries(&["strings"]), ["lang0.dll"]);
    // The library of a mod folder joins the install's, and the user's own folder is not read.
    let dir = s.root.join("fan");
    std::fs::create_dir_all(dir.join("Fan Mod")).unwrap();
    std::fs::write(dir.join("Fan Mod/lang1.dll"), library()).unwrap();
    let dir = dir.display().to_string();
    let wanted = ["Fan Mod/lang1.dll", "lang0.dll"];
    assert_eq!(libraries(&["--mods", &dir, "strings"]), wanted);
    assert_eq!(libraries(&["strings", "--mods", &dir]), wanted);
    assert_eq!(libraries(&["--no-mods", "strings"]), ["lang0.dll"]);
}

#[test]
fn a_patch_is_read_in_the_enhanced_version_only() {
    let s = Setup::new("patch");
    std::fs::write(s.root.join("game/dial.cfg"), "[a]\nx=1\ny=2\n").unwrap();
    let dir = s.root.join("patches");
    std::fs::create_dir_all(dir.join("Dial")).unwrap();
    std::fs::write(dir.join("Dial/dial.cfg.patch"), "[a]\nx=5\n").unwrap();
    let dir = dir.to_str().unwrap();
    // The commands that show a file show what a patch does to it, and where it comes from.
    assert_eq!(
        out(&s.run(&["--mods", dir, "cat", "dial.cfg"])),
        "[a]\nx=5\ny=2\n"
    );
    let which = out(&s.run(&["--mods", dir, "which", "dial.cfg"]));
    let lines: Vec<&str> = which.lines().collect();
    assert_eq!(lines.len(), 2, "{which}");
    assert!(lines[0].starts_with("supplied by loose file ") && lines[0].contains("(12 bytes)"));
    assert!(lines[1].starts_with("patched by  loose file ") && lines[1].contains("dial.cfg.patch"));
    // A run says which game files it reads: the Original version reads them without the patch.
    let run = |profile: &str, mods: &[&str]| {
        let words = ["run", "--headless", "--passes", "1", "--clock", "20"];
        let got = out(&s.run(&[&words[..], &["--profile", profile], mods].concat()));
        let files = got.lines().find(|l| l.starts_with("startup files "));
        (files.expect("the line of the files").to_string(), got)
    };
    let with = ["--mods", dir];
    assert_eq!(run("faithful", &with).0, run("faithful", &[]).0);
    let (files, log) = run("enhanced", &with);
    assert_ne!(files, run("enhanced", &[]).0);
    // A replay has the profile of its log, so the same files.
    let file = s.root.join("log");
    std::fs::write(&file, log).unwrap();
    let words = ["run", "--headless", "--replay", file.to_str().unwrap()];
    let again = s.run(&[&words[..], &with].concat());
    assert!(out(&again).contains(&files), "{}", err(&again));
    assert!(!err(&again).contains("other game files"), "{}", err(&again));
    let without = s.run(&words);
    assert!(
        err(&without).contains("other game files"),
        "{}",
        err(&without)
    );
}
