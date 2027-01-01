//! Which types the mods bring, on small mods that the tests write themselves.

use crate::entity::{Catalogue, EntityType};
use crate::fixtures::TempDir;
use crate::vfs::Vfs;

/// The types the mods `on` of `folder` bring to the game `install`, as "class/type/subtype".
fn brought(install: &TempDir, folder: &TempDir, on: &[&str]) -> Vec<String> {
    let mods: Vec<_> = on.iter().map(|m| folder.0.join(m)).collect();
    let vfs = Vfs::open_with(&install.0, &mods).unwrap();
    let cat = Catalogue::load(&vfs).unwrap();
    let name = |ty: &EntityType| super::who(ty.class, &ty.type_name, &ty.subtype);
    let of = cat.brought_by_mods(&vfs);
    let mut names: Vec<String> = of.iter().map(|&i| name(&cat.types[i])).collect();
    names.sort();
    names
}

#[test]
fn a_mod_brings_the_types_the_game_alone_does_not_have() {
    let install = TempDir::new("brought-game");
    let folder = TempDir::new("brought-mods");
    let ini = b"[Characteristics/Integers]\ncNameID = 5000\n";
    install.write("zoo.ini", b"[resource]\npath=.\n");
    install.write(
        "animal.cfg",
        b"[animals]\nlion=animals/lion.ai\n[lion/subtypes]\nm\nf\n",
    );
    install.write(
        "paths.cfg",
        b"[paths]\ndirt=paths/dirt.ai\nsand=paths/sand.ai\n",
    );
    for file in [
        "animals/lion.ai",
        "paths/dirt.ai",
        "paths/sand.ai",
        "paths/spare.ai",
    ] {
        install.write(file, ini);
    }
    install.write("own.uca", ini);
    // New: an animal of its own and a user file. Look: another file and another lion.
    folder.write(
        "New/animalz.cfg",
        b"[animals]\nzebu=animals/zebu.ai\n[zebu/subtypes]\nm\n",
    );
    folder.write("New/animals/zebu.ai", ini);
    folder.write("New/mine.ucb", ini);
    folder.write("New/bldg.cfg", b"[building]\n");
    folder.write("Look/animals/lion.ai", ini);
    folder.write(
        "Look/animal0.cfg",
        b"[animals]\nlion=animals/big.ai\n[lion/subtypes]\nm\n",
    );
    folder.write("Look/animals/big.ai", ini);
    // Registry: the game's registry again, with one more type from a file of the game.
    folder.write(
        "Registry/paths.cfg",
        b"[paths]\ndirt=paths/new.ai\nsand=paths/sand.ai\nspare=paths/spare.ai\n",
    );
    folder.write("Registry/paths/new.ai", ini);

    assert!(brought(&install, &folder, &[]).is_empty());
    assert!(brought(&install, &folder, &["Look"]).is_empty());
    assert_eq!(
        brought(&install, &folder, &["Registry"]),
        ["paths/paths/spare"]
    );
    assert_eq!(
        brought(&install, &folder, &["Look", "New", "Registry"]),
        [
            "animals/zebu/m",
            "building/building/mine",
            "paths/paths/spare"
        ]
    );
}
