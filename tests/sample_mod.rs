//! The sample mod of `docs/modding.md`, made with the commands of the guide.
use std::path::{Path, PathBuf};
use std::process::Command;

use rustyzoo::anim::{AnimSet, Animation};
use rustyzoo::entity::Catalogue;
use rustyzoo::usertext;
use rustyzoo::vfs::Vfs;

/// An install with an empty list of scenery (the user files are read only when there is one), and
/// a folder of mods that holds the sample.
struct Setup {
    root: PathBuf,
}

impl Setup {
    fn new(name: &str) -> Setup {
        let root = std::env::temp_dir().join(format!("sample-mod-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (game, mod_dir) = (root.join("game"), root.join("mods/flower-tub"));
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("zoo.ini"), "[resource]\npath=.\n").unwrap();
        std::fs::write(game.join("scenery.cfg"), "[objects]\nother\n").unwrap();
        let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/mods/flower-tub");
        copy(&sample, &mod_dir);
        let commands: Vec<&str> = include_str!("../docs/modding.md")
            .lines()
            .filter_map(|l| l.strip_prefix("rustyzoo make-ani "))
            .collect();
        assert_eq!(commands.len(), 2, "one for the map and one for the icon");
        for command in commands {
            let made = Command::new(env!("CARGO_BIN_EXE_rustyzoo"))
                .arg("make-ani")
                .args(command.split(' ').map(|word| word.trim_matches('"')))
                .current_dir(&mod_dir)
                .output()
                .unwrap();
            let why = String::from_utf8_lossy(&made.stderr);
            assert!(made.status.success(), "{command}: {why}");
        }
        Setup { root }
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn check_mods_finds_nothing_wrong_in_the_sample() {
    let s = Setup::new("check");
    let got = Command::new(env!("CARGO_BIN_EXE_rustyzoo"))
        .arg("--data")
        .arg(s.root.join("game"))
        .arg("--mods")
        .arg(s.root.join("mods"))
        .arg("check-mods")
        .env("RUSTYZOO_USER_DIR", s.root.join("user"))
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&got.stdout);
    assert!(got.status.success(), "{out}");
    assert!(out.contains("1 mod checked: 0 errors, 0 warnings"), "{out}");
}

#[test]
fn the_flower_tub_is_for_sale_with_its_names_and_pictures() {
    let s = Setup::new("catalogue");
    let vfs = Vfs::open_with(&s.root.join("game"), &[s.root.join("mods/flower-tub")]).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let tub = catalogue
        .find("objects", b"other", b"rzflowertub")
        .expect("in the catalogue");
    let file = vfs.read("scenery/rzflowertub.ucs").unwrap();
    let file = String::from_utf8(file).unwrap();
    let mut lines = file.lines();
    assert!(
        lines.clone().any(|l| l == "scenery"),
        "the tab that sells it"
    );
    for (language, name) in [("1033", "Flower tub"), ("1036", "Bac fleuri")] {
        let texts = usertext::names(&catalogue, language, None);
        assert_eq!(
            texts.len(),
            3,
            "the name, the help and the name in a sentence"
        );
        assert_eq!(texts[0], (tub.name_id, name.to_string()));
        assert!(texts.iter().all(|(_, text)| !text.is_empty()));
    }
    let icon = lines.find_map(|l| l.strip_prefix("Icon = ")).unwrap();
    let icon = format!("{icon}.ani");
    let idle = tub.base_animation().and_then(|a| a.member).unwrap();
    for member in [icon, idle] {
        let set = AnimSet::load(&vfs, &member).unwrap_or_else(|e| panic!("{member}: {e}"));
        assert!(Animation::open(&vfs, set).is_ok(), "{member}");
    }
}
