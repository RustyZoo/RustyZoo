use super::*;
use crate::entity::Catalogue;
use crate::mcp::json::parse;
use crate::profile::Profile;
use crate::sim::drive::Run;
use crate::zoo::addition::Extra;
use crate::zoo::tests::{file, hostile, made, new_animal};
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
    zoo.entities = ents;
    let extra = Extra {
        mods: vec!["One".into(), "Two \"2\"".into()],
        ..Extra::default()
    };
    zoo.save(&money, Profile::Enhanced, &extra).unwrap()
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
        staff_of("maint", "maint", 0),
    ])))
    .unwrap();
    assert_eq!(told(&r, "format"), "1");
    assert_eq!(told(&r, "ok"), "true");
    assert_eq!(
        told(&r, "zoo"),
        "{\"date\":{\"year\":3,\"month\":3,\"day\":14},\"cash\":1234,\"rating\":62,\"width\":4,\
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
        "{\"version\":106,\"language\":1033,\"expansion\":2,\"rustyzoo\":\"enhanced\",\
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
        "{\"id\":7,\"name\":\"Ani\\n7\",\"type\":\"lion\",\"sex\":\"m\",\"happiness\":71,\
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
fn each_kind_of_staff_has_its_role() {
    let r = parse(&report(&saved(vec![
        staff_of("keeper", "keeper", 2),
        staff_of("keeper", "scient", 0),
        staff_of("keeper", "Trainer", 1),
        staff_of("maint", "maint", 0),
        staff_of("tour", "tour", 0),
        staff_of("helicopter", "helicopter", 0),
    ])))
    .unwrap();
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
    for key in ["language", "expansion", "rustyzoo"] {
        assert_eq!(at(&r, &format!("file.{key}")), Json::Null, "{key}");
    }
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
    hostile(&mut check);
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

/// Every map of the install says the same in its report as in the running game: the counts of the
/// zoo window, the date, cash and rating, the bars of each animal's panel, the exhibits' money.
#[test]
#[ignore = "needs the game: set ZT_DATA_DIR to the install folder"]
fn the_report_of_each_map_is_what_the_game_shows() {
    let dir = std::env::var_os("ZT_DATA_DIR").expect("ZT_DATA_DIR is not set");
    let vfs = crate::vfs::Vfs::open(std::path::Path::new(&dir)).unwrap();
    let economy = vfs.read("economy.cfg").unwrap_or_default();
    let mut seen = 0;
    for map in vfs.list(Some("maps/*.zoo")) {
        let bytes = vfs.read(&map).unwrap();
        let cat = Catalogue::load(&vfs).unwrap();
        let Ok(read) = Zoo::parse_money_in(&bytes, &cat) else {
            continue;
        };
        let run = Run::from_vfs(&vfs, &economy, cat, read, 1, None);
        seen += compare(&parse(&report(&bytes)).unwrap(), &run, &map);
    }
    assert!(seen > 100, "{seen} animals");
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
        ("zoo.rating", run.sim.status.rating.into()),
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
        let sex = if live.female { "f" } else { "m" };
        assert_eq!(at(a, "sex").as_str(), Some(sex), "{what}: {id}");
    }
    animals.len()
}
