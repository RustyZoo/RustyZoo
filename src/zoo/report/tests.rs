use super::*;
use crate::entity::Catalogue;
use crate::mcp::json::parse;
use crate::profile::Profile;
use crate::sim::drive::Run;
use crate::zoo::addition::Extra;
use crate::zoo::tests::{file, hostile, made, new_animal, scenery};
use crate::zoo::{AnimalRecord, MIN_VERSION, StaffRecord};

/// A made-up zoo of version 106 with `ents`, saved as the game saves it with two mods.
fn saved(ents: Vec<Entity>) -> Vec<u8> {
    let empty = file(
        106,
        4,
        3,
        &[(false, false), (true, false), (true, true)],
        &[],
    );
    let (mut zoo, mut money) = Zoo::parse_money(&empty).unwrap();
    money.set_cash(1234.9);
    zoo.clocks.status.rating = 62;
    for (n, stats) in [[12.9f32, 3.0, 100.0, 4.5, 5.0, 60.0], [0.0; 6], [0.0; 6]]
        .iter()
        .enumerate()
    {
        for (k, v) in stats.iter().enumerate() {
            zoo.habitat_info[n].stats[k] = v.to_bits();
        }
    }
    // Each exhibit has a first tile of its own; the second and the third are tanks.
    (zoo.habitat_tiles[0], zoo.habitat_tiles[2]) = ((0, 0), (1, 1));
    zoo.tanks[1].tile = (1, 1);
    zoo.entrance = (3, 2);
    zoo.entities = ents;
    let extra = Extra {
        mods: vec!["One".into(), "Two \"2\"".into()],
        ..Extra::default()
    };
    zoo.save(&money, Profile::Enhanced, &extra).unwrap()
}

/// The common part of a thing in the middle of a tile.
fn at_tile(x: i32, y: i32, name: &str) -> Common {
    Common {
        x: x * 64 + 32,
        y: y * 64 + 32,
        name: name.into(),
        ..Common::default()
    }
}

/// An animal in good health with no state.
fn calm() -> AnimalRecord {
    AnimalRecord {
        happiness: 42,
        hunger: 20,
        health: 250,
        energy: 40,
        ..AnimalRecord::default()
    }
}

fn animal_of(subtype: &str, id: u32, a: AnimalRecord) -> Entity {
    let common = Common {
        id,
        name: format!("Ani\n{id}"),
        animal: Some(Box::new(a)),
        ..Common::default()
    };
    Entity {
        type_name: "lion".into(),
        ..made("animals", subtype, common)
    }
}

fn staff_of(class: &str, type_name: &str, exhibits: usize) -> Entity {
    let common = Common {
        name: type_name.into(),
        staff: Some(Box::new(StaffRecord {
            tiles: vec![[1, 2]; exhibits],
            ..StaffRecord::default()
        })),
        ..Common::default()
    };
    Entity {
        type_name: type_name.into(),
        ..made(class, "f", common)
    }
}

/// The field at the `path` of keys and places.
fn at(json: &Json, path: &str) -> Json {
    path.split('.')
        .fold(json.clone(), |j, key| match (&j, key.parse::<usize>()) {
            (Json::Arr(items), Ok(n)) => items.get(n).cloned().unwrap_or(Json::Null),
            _ => j
                .get(key)
                .cloned()
                .unwrap_or_else(|| panic!("no {key} in {path}")),
        })
}

fn told(json: &Json, path: &str) -> String {
    at(json, path).to_string()
}

#[test]
fn the_report_gives_the_zoo_its_exhibits_and_the_file() {
    let r = parse(&report(&saved(vec![
        animal_of("m", 7, calm()),
        made("guests", "man", Common::default()),
        made("building", "gate", at_tile(3, 2, "My zoo")),
        made("building", "shop", at_tile(2, 2, "A shop")),
        staff_of("maint", "maint", 0),
    ])))
    .unwrap();
    assert_eq!(told(&r, "format"), "1");
    assert_eq!(told(&r, "ok"), "true");
    assert_eq!(
        told(&r, "zoo"),
        "{\"name\":\"My zoo\",\"date\":{\"year\":3,\"month\":3,\"day\":14},\"cash\":1234,\"rating\":62,\"width\":4,\
         \"height\":3,\"animals\":1,\"guests\":1,\"staff\":1,\"exhibits\":2}"
    );
    assert_eq!(
        told(&r, "exhibits.0"),
        "{\"id\":1,\"name\":\"ex\",\"kind\":\"land\",\"month\":{\"donations\":12,\"upkeep\":4},\
         \"last\":{\"donations\":3,\"upkeep\":5},\"total\":{\"donations\":100,\"upkeep\":60}}"
    );
    assert_eq!(told(&r, "exhibits.1.kind"), "\"tank\"");
    assert_eq!(told(&r, "exhibits.2.kind"), "\"show\"");
    assert_eq!(
        told(&r, "file"),
        "{\"version\":106,\"language\":1033,\"expansion\":2,\"expansions\":[\"marine\"],\"rustyzoo\":\"enhanced\",\
         \"mods\":[\"One\",\"Two \\\"2\\\"\"],\"unread\":0}"
    );
}

#[test]
fn an_animal_shows_the_needs_of_its_panel_and_its_states() {
    let egg = AnimalRecord {
        egg: true,
        ..calm()
    };
    let out = AnimalRecord {
        happiness: -100,
        hunger: 100,
        health: 0,
        energy: 100,
        egg: false,
        ..new_animal()
    };
    let wild = AnimalRecord {
        happiness: i32::MIN,
        hunger: i32::MIN,
        health: i32::MIN,
        energy: i32::MAX,
        ..AnimalRecord::default()
    };
    let bytes = saved(vec![
        animal_of("m", 7, calm()),
        animal_of("y", 8, egg),
        animal_of("f", 9, out),
        animal_of("m", 10, wild),
    ]);
    let r = parse(&report(&bytes)).unwrap();
    assert_eq!(
        told(&r, "animals.0"),
        "{\"id\":7,\"name\":\"Ani\\n7\",\"type\":\"lion\",\"species\":null,\"exhibit\":null,\"sex\":\"m\",\"happiness\":71,\
         \"hunger\":80,\"health\":null,\"hits\":250,\"energy\":60,\"state\":[]}"
    );
    let needs = |n: usize| {
        ["happiness", "hunger", "health", "hits", "energy"]
            .map(|key| told(&r, &format!("animals.{n}.{key}")))
            .join(" ")
    };
    assert_eq!(needs(1), "100 100 null 250 60");
    assert_eq!(told(&r, "animals.1.state"), "[\"young\",\"egg\"]");
    assert_eq!(needs(2), "0 0 0 0 0");
    assert_eq!(told(&r, "animals.2.sex"), "\"f\"");
    assert_eq!(
        told(&r, "animals.2.state"),
        "[\"sick\",\"escaped\",\"crated\"]"
    );
    assert_eq!(needs(3), "0 100 0 0 0");
}

#[test]
fn the_species_is_the_name_most_animals_of_the_type_were_given() {
    let long = format!("{} 1", "x".repeat(MAX_SPECIES + 1));
    let named = |ty: &str, name: &str| Entity {
        type_name: ty.into(),
        common: Some(Common {
            name: name.into(),
            ..animal_of("m", 1, calm()).common.unwrap()
        }),
        ..animal_of("m", 1, calm())
    };
    let r = parse(&report(&saved(vec![
        named("a", "Red Fox 1"),
        named("a", "Zed 7"),
        named("a", "Red Fox 12"),
        named("a", "Rex"),
        named("b", "Rex"),
        named("b", " 3"),
        named("b", "Rex 1a"),
        named("b", "Rex "),
        named("b", ""),
        named("b", &long),
    ])))
    .unwrap();
    for n in 0..10 {
        let wanted = if n < 4 { "\"Red Fox\"" } else { "null" };
        assert_eq!(told(&r, &format!("animals.{n}.species")), wanted, "{n}");
    }
}

/// The map of 4 x 3 tiles: the exhibit 1 is the tiles (0, 0) and (0, 1), fenced on its side to the
/// east and to the south; the rest is open, with the entrance.
#[test]
fn an_animal_is_in_the_exhibit_its_fences_close() {
    let stands = |x: i32, y: i32| {
        let e = animal_of("m", 1, calm());
        let common = e.common.clone().map(|c| Common {
            x: x * 64 + 5,
            y: y * 64 + 60,
            ..c
        });
        Entity { common, ..e }
    };
    let fence = |x: i32, y: i32, rotation: u32| {
        let common = Common {
            rotation,
            fence: Some(crate::zoo::Fence::default()),
            ..at_tile(x, y, "")
        };
        made("fences", "f", common)
    };
    let tiles = [
        (0, 0),
        (0, 1),
        (0, 2),
        (1, 0),
        (3, 2),
        (-1, 0),
        (0, 3),
        (4, 0),
    ];
    let homes = |fences: Vec<Entity>| {
        let animals = tiles.iter().map(|&(x, y)| stands(x, y));
        let r = parse(&report(&saved(animals.chain(fences).collect()))).unwrap();
        (0..tiles.len())
            .map(|n| told(&r, &format!("animals.{n}.exhibit")))
            .collect::<Vec<_>>()
            .join(" ")
    };
    // A piece names its side from the tile it stands on, on either side of the line.
    let closed = vec![fence(0, 0, 2), fence(1, 1, 6), fence(0, 1, 4)];
    assert_eq!(homes(closed.clone()), "1 1 null null null null null null");
    // An open exhibit is a part of the grounds.
    assert_eq!(homes(closed[..2].to_vec()), ["null"; 8].join(" "));
}

#[test]
fn each_kind_of_staff_has_its_role_and_shows_its_expansion() {
    let r = parse(&report(&saved(vec![
        staff_of("keeper", "keeper", 2),
        staff_of("keeper", "scient", 0),
        staff_of("keeper", "Trainer", 1),
        staff_of("maint", "maint", 0),
        staff_of("tour", "tour", 0),
        staff_of("helicopter", "helicopter", 0),
    ])))
    .unwrap();
    assert_eq!(told(&r, "file.expansions"), "[\"dino\",\"marine\"]");
    let roles = (0..6).map(|n| {
        let role = at(&r, &format!("staff.{n}.role"));
        format!(
            "{} {}",
            role.as_str().unwrap(),
            told(&r, &format!("staff.{n}.assigned"))
        )
    });
    let wanted = "keeper 2, scientist 0, trainer 1, maintenance 0, guide 0, helicopter 0";
    assert_eq!(roles.collect::<Vec<_>>().join(", "), wanted);
}

#[test]
fn a_file_without_a_field_says_null() {
    let r = parse(&report(&file(60, 1, 1, &[], &[]))).unwrap();
    for key in ["language", "expansion", "expansions", "rustyzoo"] {
        assert_eq!(at(&r, &format!("file.{key}")), Json::Null, "{key}");
    }
    assert_eq!(at(&r, "zoo.name"), Json::Null);
    assert_eq!(told(&r, "file.mods"), "[]");
    // A record of a class that is not known is counted, one of size 0 holds nothing.
    let ents = [
        ("mystery", "x", "y", vec![7; 9]),
        ("objects", "x", "y", vec![]),
    ];
    let r = parse(&report(&file(70, 1, 1, &[], &ents))).unwrap();
    assert_eq!(told(&r, "file.unread"), "1");
}

#[test]
fn the_game_block_is_null_without_game_files_and_tells_what_the_files_lack() {
    let bytes = saved(vec![animal_of("m", 7, calm())]);
    let plain = report(&bytes);
    assert_eq!(told(&parse(&plain).unwrap(), "game"), "null");
    // A folder with no game in it: the report keeps every field; the lion is not in its types,
    // and the mods the save notes are not on. The save says it was made with the Enhanced rules.
    let dir = crate::fixtures::TempDir::new("report-no-game");
    dir.write("zoo.ini", b"[resource]\npath=.\n");
    let vfs = crate::vfs::Vfs::open(&dir.0).unwrap();
    let with = report_with_game(&bytes, &vfs);
    let r = parse(&with).unwrap();
    assert_eq!(with.replace(&told(&r, "game"), "null"), plain);
    assert_eq!(told(&r, "game.rules"), "\"enhanced\"");
    assert_eq!(told(&r, "game.missing.animals"), "1");
    assert_eq!(told(&r, "game.mods_missing"), "[\"One\",\"Two \\\"2\\\"\"]");
    assert_eq!(told(&r, "game.animals"), "[]");
    // A save of the original game is scored with the original rules.
    let original = report_with_game(&file(106, 2, 2, &[], &[]), &vfs);
    assert_eq!(
        told(&parse(&original).unwrap(), "game.rules"),
        "\"original\""
    );
    // An unreadable save has no block, with game files or without.
    assert_eq!(report_with_game(b"no", &vfs), report(b"no"));
}

#[test]
fn a_save_that_the_game_files_cannot_load_keeps_its_report_with_an_error_code() {
    // Below version 70 a record with no type fails the load.
    let ents = [("objects", "zqgone", "bin", scenery(69, 1, "Gone"))];
    let bytes = file(69, 2, 2, &[], &ents);
    let dir = crate::fixtures::TempDir::new("report-no-types");
    dir.write("zoo.ini", b"[resource]\npath=.\n");
    let vfs = crate::vfs::Vfs::open(&dir.0).unwrap();
    let plain = report(&bytes);
    assert!(plain.contains("\"ok\":true"), "{plain}");
    let with = report_with_game(&bytes, &vfs);
    assert_eq!(
        with,
        plain.replace("\"game\":null", "\"game\":{\"error\":\"types\"}")
    );
}

#[test]
fn the_errors_are_told_apart() {
    let versioned = |v: u32| [&b"TZFB"[..], &v.to_le_bytes()].concat();
    let good = file(106, 2, 2, &[], &[]);
    let huge = [&good[..], &vec![0; MAX_SIZE]].concat();
    for (bytes, error, place) in [
        (vec![], "not-a-save", "null"),
        (b"PK\x03\x04 a zip".to_vec(), "not-a-save", "null"),
        (vec![0; MAX_SIZE + 1], "not-a-save", "null"),
        (versioned(MIN_VERSION - 1), "too-old", "null"),
        (versioned(107), "too-new", "null"),
        (huge, "too-big", "null"),
        (versioned(106), "damaged", "\"header\""),
        (good[..20].to_vec(), "damaged", "\"habitats\""),
        (
            good[..good.len() - 1].to_vec(),
            "damaged",
            "\"later sections\"",
        ),
    ] {
        assert_eq!(
            report(&bytes),
            format!("{{\"format\":1,\"ok\":false,\"error\":\"{error}\",\"where\":{place}}}")
        );
    }
}

#[test]
fn a_hostile_file_gives_a_report_in_proportion_to_its_size() {
    let mut check = |bytes: &[u8]| {
        let text = report(bytes);
        let r = parse(&text).expect("the report is JSON");
        let ok = matches!(at(&r, "ok"), Json::Bool(_));
        assert!(ok && text.len() < 1024 + 8 * bytes.len());
    };
    hostile(&[106], &mut check);
    let good = saved(vec![
        animal_of("m", 7, new_animal()),
        staff_of("keeper", "keeper", 2),
    ]);
    for n in 0..good.len() {
        check(&good[..n]);
        for value in [0x00, 0x01, 0x7f, 0x80, 0xff] {
            let mut bad = good.clone();
            bad[n] = value;
            check(&bad);
        }
    }
}

/// The report of a map says what the running game shows: the zoo's name, counts, date and cash,
/// the bars and the exhibit of each animal, the money of each exhibit.
#[test]
#[ignore = "needs the game: set ZT_DATA_DIR to the install folder"]
fn the_report_of_a_map_is_what_the_game_shows() {
    let dir = std::env::var_os("ZT_DATA_DIR").expect("ZT_DATA_DIR is not set");
    let vfs = crate::vfs::Vfs::open(std::path::Path::new(&dir)).unwrap();
    let economy = vfs.read("economy.cfg").unwrap_or_default();
    let mut seen = 0;
    for map in ["med_kids", "scn01a", "scn36"].map(|m| format!("maps/{m}.zoo")) {
        // An install without an expansion lacks its maps.
        let Ok(bytes) = vfs.read(&map) else {
            continue;
        };
        let cat = Catalogue::load(&vfs).unwrap();
        let Ok(read) = Zoo::parse_money_in(&bytes, &cat) else {
            continue;
        };
        let run = Run::from_vfs(&vfs, &economy, cat, read, 1, None);
        seen += compare(&parse(&report(&bytes)).unwrap(), &run, &map);
    }
    assert!(seen > 18, "{seen} animals");
}

/// Compares the report `r` with the game `run` just opened on the same file; the animals compared.
fn compare(r: &Json, run: &Run, what: &str) -> usize {
    use crate::panel::animal::bars;
    use crate::unit::Part;
    let world = &run.world;
    let counts = crate::status::info::Counts::of(world, &run.cat);
    let date = run.sim.calendar().date();
    for (path, value) in [
        ("zoo.animals", counts.animals as i64),
        ("zoo.guests", counts.guests as i64),
        ("zoo.staff", counts.staff as i64),
        ("zoo.exhibits", counts.exhibits as i64),
        ("zoo.cash", whole_units(run.money.cash.into())),
        ("zoo.date.year", i64::from(date.year) - 2000),
        ("zoo.date.month", date.month.into()),
        ("zoo.date.day", date.day.into()),
    ] {
        assert_eq!(told(r, path), value.to_string(), "{what}: {path}");
    }
    let list = |key: &str| match at(r, key) {
        Json::Arr(items) => items,
        _ => panic!("{key}"),
    };
    let entrance = crate::status::info::entrance(world);
    let named = entrance.and_then(|at| world.zoo.entities[at].common.as_ref());
    assert_eq!(
        at(r, "zoo.name"),
        named.map_or(Json::Null, |c| Json::text(&c.name)),
        "{what}"
    );
    let area = |(x, y): (i32, i32)| world.exhibits().region(world.tile_index(x, y)?);
    for (x, tile) in list("exhibits").iter().zip(&world.zoo.habitat_tiles) {
        let stats = &world.exhibits().get(area(*tile).unwrap()).unwrap().stats;
        for (k, key) in ["last", "month", "total"].iter().enumerate() {
            for (part, live) in [("donations", stats.donations), ("upkeep", stats.upkeep)] {
                let live = whole_units(live[k].into()).to_string();
                assert_eq!(told(x, &format!("{key}.{part}")), live, "{what}: {key}");
            }
        }
    }
    let animals = list("animals");
    for a in &animals {
        let id = at(a, "id").as_f64().unwrap() as u32;
        let unit = world.units.get(id).unwrap();
        let Part::Animal(live) = &unit.part else {
            panic!("{what}: {id}")
        };
        let place = world.find(id).unwrap();
        let keys = crate::animal::keys(world, &run.cat, place);
        let [happiness, hunger, health, _] = bars(live, &keys, 0, false).values;
        assert_eq!(told(a, "happiness"), happiness.to_string(), "{what}: {id}");
        assert_eq!(told(a, "hunger"), hunger.to_string(), "{what}: {id}");
        let hits = at(a, "hits").as_f64().unwrap() as i32;
        assert_eq!(percent(hits, 0, keys.max_hits), health, "{what}: {id}");
        let c = world.zoo.entities[place].common.as_ref().unwrap();
        let on = area((c.x.div_euclid(64), c.y.div_euclid(64)))
            .filter(|&x| world.exhibits().get(x).is_some());
        let got = at(a, "exhibit")
            .as_f64()
            .and_then(|n| area(world.zoo.habitat_tiles[n as usize - 1]));
        assert_eq!(got, on, "{what}: {id}");
        let sex = if live.female { "f" } else { "m" };
        assert_eq!(at(a, "sex").as_str(), Some(sex), "{what}: {id}");
    }
    animals.len()
}
