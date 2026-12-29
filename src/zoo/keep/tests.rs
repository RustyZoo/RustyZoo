//! What missing mods leave in a zoo, on small mods that the tests write themselves.

use super::*;
use crate::fixtures::TempDir;
use crate::mods;
use crate::money::Money;
use crate::profile::Profile;
use crate::vfs::Vfs;

/// A definition file with a footprint of `fp` half tiles.
fn def(fp: i32) -> Vec<u8> {
    format!("[Characteristics/Integers]\ncNameID = 5000\ncFootprintX = {fp}\ncFootprintY = {fp}\n")
        .into_bytes()
}

/// A type `name` of the registry `prefix` and section `section` in the folder `at`.
fn kind(dir: &TempDir, at: &str, (prefix, section): (&str, &str), name: &str, fp: i32) {
    dir.write(
        &format!("{at}{prefix}_{name}.cfg"),
        format!("[{section}]\n{name} = {section}/{name}.cfg\n").as_bytes(),
    );
    dir.write(&format!("{at}{section}/{name}.cfg"), &def(fp));
}

const FOOD: (&str, &str) = ("food", "food");
const PATH: (&str, &str) = ("paths", "paths");
const BUILDING: (&str, &str) = ("bldg", "building");

/// The game has the food `old`, the path `walk` and the building `shed`; Zebras adds the food
/// `zeb` (2 by 2), the path `zpath` and the building `zshed`; Other adds the food `oth`.
struct Install {
    game: TempDir,
    folder: TempDir,
}

impl Install {
    fn new() -> Install {
        let game = TempDir::new("keep-game");
        game.write("zoo.ini", b"[resource]\npath=.\n");
        kind(&game, "", FOOD, "old", 1);
        kind(&game, "", PATH, "walk", 1);
        kind(&game, "", BUILDING, "shed", 2);
        let folder = TempDir::new("keep-mods");
        kind(&folder, "Zebras/", FOOD, "zeb", 2);
        kind(&folder, "Zebras/", PATH, "zpath", 1);
        kind(&folder, "Zebras/", BUILDING, "zshed", 2);
        kind(&folder, "Other/", FOOD, "oth", 1);
        Install { game, folder }
    }

    /// The types with the mods `on` (names separated by `|`).
    fn cat(&self, on: &str) -> Catalogue {
        let all = ["Zebras", "Other"];
        let mut saved: Vec<String> = on.split('|').filter(|m| !m.is_empty()).map(|m| format!("+{m}")).collect();
        saved.extend(all.iter().filter(|m| !on.split('|').any(|o| o == **m)).map(|m| format!("-{m}")));
        let list = mods::list(&self.folder.0, &mods::parse(&saved.join("|")), &mut Vec::new());
        let vfs = Vfs::open_with(&self.game.0, &mods::enabled(&list)).unwrap();
        Catalogue::load(&vfs).unwrap()
    }
}

/// The record of a thing of `class`, `name` and `subtype`, its id and the tile (column, row) whose
/// centre it stands on; a building has its figures after the entity base.
fn thing(class: &'static str, name: &'static str, id: u32, (tx, ty): (i32, i32)) -> (&'static str, &'static str, &'static str, Vec<u8>) {
    let mut body = crate::zoo::tests::scenery(106, id, "N");
    for (at, n) in [(4, 64 * tx + 32), (8, 64 * ty + 32), (12, 0)] {
        body[at..at + 4].copy_from_slice(&n.to_le_bytes());
    }
    if class == "building" {
        // Users now 1, guests since, income since, price, one user (unit 3, slot 0), fill,
        // income last and this month, guests last and this month, built (8 bytes), upkeep,
        // upgrade, members.
        let words = [1u32, 5, 6, 7, 1, 3, 0, 9, 10, 11, 12, 13, 14, 15, 16, 17, 0];
        words.iter().for_each(|w| body.extend(w.to_le_bytes()));
    }
    (class, class, name, body)
}

type Things<'a> = &'a [(&'static str, &'static str, &'static str, Vec<u8>)];

fn file(things: Things) -> Vec<u8> {
    crate::zoo::tests::file(106, 8, 8, &[], things)
}

/// What a list holds of its entities that the load decides: the names, the id and the place.
fn list(zoo: &Zoo) -> Vec<(String, String, u32, i32, i32)> {
    let of = |e: &Entity| {
        let c = e.common.as_ref().unwrap();
        (e.class.clone(), e.subtype.clone(), c.id, c.x, c.y)
    };
    zoo.entities.iter().map(of).collect()
}

/// A file saved by the Enhanced version, with what its zoo keeps.
fn saved(zoo: &Zoo) -> Vec<u8> {
    let extra = crate::zoo::Extra {
        keep: zoo.carried.keep.clone(),
        ..Default::default()
    };
    zoo.save(&Money::default(), Profile::Enhanced, &extra).unwrap()
}

/// The zoo of `bytes` read with `cat`, with what missing mods left put back when `back`.
fn open(bytes: &[u8], cat: &Catalogue, back: bool) -> Zoo {
    let mut zoo = Zoo::parse_in(bytes, cat).unwrap();
    if back {
        zoo.bring_back(cat, true);
    }
    zoo
}

fn zeb_zoo() -> Vec<u8> {
    file(&[
        thing("food", "old", 10, (1, 1)),
        thing("food", "zeb", 11, (3, 3)),
        thing("paths", "zpath", 12, (5, 5)),
        thing("building", "zshed", 13, (6, 2)),
        thing("paths", "walk", 14, (1, 5)),
        thing("food", "zeb", 15, (3, 6)),
    ])
}

#[test]
fn what_a_missing_mod_left_comes_back_with_the_mod_as_if_it_had_never_gone() {
    let install = Install::new();
    let (with, without) = (install.cat("Zebras"), install.cat(""));
    let original = open(&zeb_zoo(), &with, true);
    assert_eq!(original.entities.len(), 6);
    // Without the mod: four records are gone from the list and kept for the save.
    let mut zoo = open(&zeb_zoo(), &without, true);
    assert_eq!(list(&zoo).iter().map(|e| e.2).collect::<Vec<_>>(), [10, 14]);
    assert_eq!((zoo.carried.keep.records.len(), zoo.missing.kept()), (4, 4));
    // Saved and read again without the mod: the same four are kept, and nothing is told twice.
    let mut bytes = saved(&zoo);
    let first = zoo.carried.keep.encode();
    for _ in 0..10 {
        zoo = open(&bytes, &without, true);
        assert_eq!(zoo.missing.kept(), 0);
        assert_eq!(zoo.carried.keep.records.len(), 4);
        // The id counter of the file grows with each load, as in the original; what is kept does not.
        let again = saved(&zoo);
        let (a, b) = (Zoo::addition(&again).unwrap(), Zoo::addition(&bytes).unwrap());
        assert_eq!(a.keep, b.keep, "ten saves without the mod keep the same bytes");
        assert_eq!(a.keep.unwrap().encode(), first);
        bytes = again;
    }
    // With the mod back, the list is the one the file had, ids and order included.
    let back = open(&bytes, &with, true);
    assert_eq!(list(&back), list(&original));
    assert_eq!(back.carried.back, Back { back: 4, no_room: 0 });
    assert!(back.carried.keep.is_empty());
    // And that saved again keeps nothing.
    assert!(Zoo::addition(&saved(&back)).unwrap().keep.is_none());
}

#[test]
fn a_zoo_with_no_mod_missing_is_written_as_it_was() {
    let install = Install::new();
    let with = install.cat("Zebras");
    let zoo = open(&zeb_zoo(), &with, true);
    let bytes = saved(&zoo);
    assert!(Zoo::addition(&bytes).unwrap().keep.is_none());
    let plain = zoo.save(&Money::default(), Profile::Enhanced, &Default::default()).unwrap();
    assert_eq!(bytes, plain);
}

#[test]
fn only_the_enhanced_version_writes_and_brings_back() {
    let install = Install::new();
    let (with, without) = (install.cat("Zebras"), install.cat(""));
    let zoo = open(&zeb_zoo(), &without, true);
    let extra = crate::zoo::Extra {
        keep: zoo.carried.keep.clone(),
        ..Default::default()
    };
    let original = zoo.save(&Money::default(), Profile::Faithful, &extra).unwrap();
    assert!(Zoo::addition(&original).unwrap().keep.is_none());
    // A file with kept records, read by the Original: nothing comes back, and the records count
    // as missing things, the mod being on or not.
    let kept = saved(&zoo);
    for cat in [&with, &without] {
        let mut zoo = Zoo::parse_in(&kept, cat).unwrap();
        zoo.bring_back(cat, false);
        assert_eq!(zoo.entities.len(), 2);
        assert!(zoo.carried.keep.is_empty());
        assert_eq!((zoo.missing.records(), zoo.missing.kept()), (4, 0));
    }
}

#[test]
fn guests_birds_and_rubble_are_not_kept_and_say_only_a_log() {
    let install = Install::new();
    let without = install.cat("");
    let zoo = open(
        &file(&[
            thing("guests", "gst", 20, (1, 1)),
            thing("ambient", "bird", 21, (2, 2)),
            thing("rubble", "rub", 22, (3, 3)),
            thing("animals", "zlion", 23, (4, 4)),
            ("food", "food", "zeb", vec![]),
        ]),
        &without,
        true,
    );
    // The animal's body is not one an animal has (a scenery body): nothing decodes.
    assert!(zoo.carried.keep.is_empty());
    assert_eq!((zoo.missing.records(), zoo.missing.lost()), (5, 2));
}
