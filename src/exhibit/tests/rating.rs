//! The rating on synthetic exhibits: the worked examples of habitat rating 16 (a flat grass
//! exhibit with two zebras, then one feature at a time), and the timers.

use crate::exhibit::rating::{Input, Item, Likes, Record, Site, State, Water, bit, disliked, rate};

fn zebra() -> Likes {
    let mut terrain = [0; 18];
    for (k, w) in [(1, 95), (9, 5), (8, -50), (10, -20), (16, -5)] {
        terrain[k] = w;
    }
    Likes {
        key: "zebra".into(),
        subtype: "m".into(),
        terrain,
        objects: vec![
            (9400, 3),
            (9410, -15),
            (7058, 3),
            (8104, 20),
            (9205, 2),
            (9414, -100),
        ],
        trees: 2,
        rocks: 2,
        shelter: true,
        attractiveness: 5,
        ..Likes::default()
    }
}

/// An item of a kind: `f` foliage, `r` rock, `s` shelter for two, `t` toy for two.
fn item(habitat: i32, name: i32, slots: i32, kind: char) -> Item {
    Item {
        habitat,
        name,
        slots,
        foliage: kind == 'f',
        rock: kind == 'r',
        rooms: match kind {
            's' => Some((2, 0)),
            't' => Some((0, 2)),
            _ => None,
        },
        ..Item::default()
    }
}

/// 25 tiles of grass, two zebras.
fn flat() -> Input {
    let mut site = Site {
        tiles: 25,
        ..Site::default()
    };
    site.terrain[0] = 25;
    site.slots = vec![Vec::new(); 25];
    Input {
        site,
        species: vec![zebra()],
        animals: vec![0, 0],
        ..Input::default()
    }
}

fn only(input: &Input) -> Record {
    let mut records = rate(input);
    assert_eq!(records.len(), 1);
    records.remove(0)
}

/// A neighbour tank of `tiles` tiles with no scenery.
fn pool(tiles: usize, water: Water) -> Site {
    Site {
        tiles,
        water: Some(water),
        ..Site::default()
    }
}

fn put(input: &mut Input, it: Item, tiles: &[usize]) {
    input.site.items.push(it);
    let at = input.site.items.len() - 1;
    for &t in tiles {
        input.site.slots[t].push(at);
    }
}

#[test]
fn flat_grass_with_two_zebras() {
    let r = only(&flat());
    assert_eq!((r.animals, r.terrain, r.objects), (2, 0.0, 0.0));
    assert_eq!(
        (r.foliage, r.rocks, r.elevation, r.shelters, r.toys),
        (84.0, 88.0, 100.0, 100.0, 100.0)
    );
    assert!((r.rating() - 47.2).abs() < 1e-4);
    assert_eq!(r.shown(), 48);
    for b in [bit::FEW_TREES, bit::FEW_ROCKS, bit::NEEDS_SHELTER] {
        assert!(r.has(b), "bit {b}");
    }
    for b in [bit::FEW_TREES, bit::FEW_ROCKS, bit::NEEDS_SHELTER] {
        assert_eq!(r.important >> b & 1, 0, "bit {b} is not important");
    }
    // The savannah grass painted on all 25 tiles adds 0.3 x 95.
    let mut grass = flat();
    grass.site.terrain = [0, 25, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    assert_eq!(only(&grass).shown(), 76);
}

#[test]
fn a_disliked_terrain_is_too_much_but_never_important() {
    // Terrain 8 is valued below 0: present on 20 of 25 tiles, it shows "too much" only.
    let mut input = flat();
    input.site.terrain = [5, 0, 0, 0, 0, 0, 0, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let r = only(&input);
    let b = bit::terrain(8) + 1;
    assert!(r.has(b));
    assert_eq!(r.important >> b & 1, 0);
    // The liked savannah grass missing from the same exhibit is important.
    let b = bit::terrain(1);
    assert!(r.has(b));
    assert_eq!(r.important >> b & 1, 1);
}

#[test]
fn one_feature_at_a_time() {
    let mut input = flat();
    let shown = |input: &Input| {
        let r = only(input);
        (r.rating(), r.shown())
    };
    // The acacia (habitat 9400 + name 7058: value 6), a small rock (value 2).
    put(&mut input, item(9400, 7058, 1, 'f'), &[3]);
    let (rating, s) = shown(&input);
    assert!((rating - 48.4).abs() < 1e-4 && s == 49);
    assert!(
        !only(&input).has(bit::FEW_TREES),
        "4 percent of foliage is close enough"
    );
    put(&mut input, item(9411, 9205, 1, 'r'), &[4]);
    let (rating, s) = shown(&input);
    assert!((rating - 49.4).abs() < 1e-4 && s == 50);
    // One corner point raised: four tiles slope by one step.
    input.site.hills = 4;
    let (rating, s) = shown(&input);
    assert!((rating - 48.6).abs() < 1e-4 && s == 49);
    // A lean-to of 8 slots, value 5: 496 in the tile pass, 4 x 62 in the claims (original bug).
    put(
        &mut input,
        item(9410, 8104, 8, 's'),
        &[10, 10, 10, 10, 11, 11, 11, 11],
    );
    input.site.listed = vec![2];
    let r = only(&input);
    assert!((r.objects - 15.44).abs() < 1e-4);
    assert!((r.rating() - 50.088).abs() < 1e-3 && r.shown() == 51);
    assert!(!r.has(bit::NEEDS_SHELTER));
    // A swinging log (value -15, 4 slots): the sum turns negative and is multiplied by 50.
    put(&mut input, item(9410, 6100, 4, 't'), &[12, 12, 12, 12]);
    input.site.listed = vec![2, 3];
    let r = only(&input);
    assert!(r.objects < -100.0 && r.rating() < 0.0);
    assert_eq!(r.shown(), 0);
}

#[test]
fn a_path_tile_costs_ten_points() {
    let mut input = flat();
    input.site.paths = vec![(9414, 0)];
    let r = only(&input);
    assert_eq!(r.objects, -50.0);
    assert!((r.rating() - 37.2).abs() < 1e-4);
}

#[test]
fn shelters_toys_and_stink_follow_the_counts() {
    // Four zebras and no shelter: 15 points each beyond three.
    let mut input = flat();
    input.animals = vec![0; 4];
    let r = only(&input);
    assert_eq!(r.shelters, 40.0);
    // Three unused lean-tos are worth 250 points.
    let mut input = flat();
    input.animals = Vec::new();
    for k in 0..3 {
        put(&mut input, item(9410, 8104, 1, 's'), &[k]);
    }
    input.site.listed = vec![0, 1, 2];
    let r = only(&input);
    assert_eq!(r.animals, 0);
    assert!(r.has(bit::UNUSED_SHELTER) && r.shelters == -150.0);
    assert_eq!(
        r.important & 1 << bit::UNUSED_SHELTER,
        0,
        "three are not far off"
    );
    // Over 5 percent of the tiles is some stink, over 10 percent much.
    for (tiles, shown, much) in [(1, false, false), (2, true, false), (3, true, true)] {
        let mut input = flat();
        input.site.stinky = tiles;
        let r = only(&input);
        assert_eq!(
            (r.has(bit::STINK), r.important >> bit::STINK & 1 == 1),
            (shown, much)
        );
    }
}

#[test]
fn a_lean_to_adds_its_value_again_for_every_zebra_in_the_faithful_build_and_once_with_the_fixes() {
    // A lean-to for two, worth 3 on one slot: 300 in the tile pass over 100 for 25 tiles.
    for (zebras, fixes, objects) in [
        (0, false, 3.0),
        (1, false, 9.0),
        (2, false, 15.0),
        (2, true, 3.0),
        (1, true, 3.0),
        (1000, true, 3.0),
        (1000, false, 100.0),
    ] {
        let mut input = flat();
        input.animals = vec![0; zebras];
        input.fixes = fixes;
        put(&mut input, item(9400, 0, 1, 's'), &[0]);
        input.site.listed = vec![0];
        assert_eq!(only(&input).objects, objects, "{zebras} {fixes}");
    }
    // A building the species dislikes: the penalty (times 50) does not grow with the fixes.
    for (fixes, objects) in [(false, -25000.0), (true, -5000.0)] {
        let mut input = flat();
        input.fixes = fixes;
        put(&mut input, item(9414, 0, 1, 't'), &[0]);
        input.site.listed = vec![0];
        assert_eq!(only(&input).objects, objects, "{fixes}");
    }
}

#[test]
fn a_tank_is_rated_by_its_depth_and_water() {
    let mut input = flat();
    let mut likes = zebra();
    likes.depth = (3, 5);
    input.species = vec![likes];
    input.site.water = Some(Water {
        level: 1,
        purity: 40,
        ..Water::default()
    });
    let r = only(&input);
    assert_eq!((r.terrain, r.depth, r.water), (100.0, 60.0, 40.0));
    assert!(r.has(bit::TOO_SHALLOW) && r.has(bit::DIRTY_WATER));
    assert_eq!(
        r.important >> bit::TOO_SHALLOW & 1,
        0,
        "40 points are not far off"
    );
    input.site.water = Some(Water {
        level: 9,
        purity: 100,
        ..Water::default()
    });
    let r = only(&input);
    assert!(r.has(bit::TOO_DEEP) && r.depth == 20.0);
    assert_eq!(r.important >> bit::TOO_DEEP & 1, 1);
}

/// A generator that hands out the given draws and fails on one more.
fn draws(list: &'static [u32]) -> impl FnMut() -> u32 {
    let mut list = list.iter().copied();
    move || list.next().expect("more draws than the rules make")
}

fn ambient_zebras() -> Input {
    Input {
        species: vec![Likes {
            ambient: true,
            ..zebra()
        }],
        ..flat()
    }
}

#[test]
fn a_new_exhibit_is_rated_at_the_first_update_and_the_timer_restarts_at_random() {
    let mut state = State::new();
    state.update(67, &mut draws(&[4321]), flat);
    assert!(!state.dirty && state.records.len() == 1);
    assert_eq!((state.rating_ms, state.species_ms), (4321 % 200, 67));
    assert_eq!(state.attractiveness, 10);
    // Nothing is due until the timer passes 6999: no draw, and the description is not built.
    state.update(6878, &mut draws(&[]), || unreachable!());
    assert_eq!(state.rating_ms, 6999);
    state.update(1, &mut draws(&[399]), flat);
    assert_eq!(state.rating_ms, 399 % 200);
}

#[test]
fn the_species_list_is_revised_after_eight_seconds_and_draws_a_tile_for_a_sound() {
    let mut state = State {
        species_ms: 7990,
        ..State::default()
    };
    state.update(10, &mut draws(&[1234, 77]), ambient_zebras);
    assert_eq!(state.species_ms, 1234 % 200);
    assert_eq!(
        (state.types.clone(), state.sounds.clone()),
        (
            vec!["zebra/m".to_string()],
            vec![("zebra/m".to_string(), 77 % 25)]
        )
    );
    assert!(
        state.records.is_empty(),
        "the records wait for their own timer"
    );
    // The type is known now: no second sound. Both are due: the list first, the records last.
    let mut state = State {
        species_ms: 7990,
        rating_ms: 6995,
        ..state
    };
    state.update(10, &mut draws(&[9, 8]), ambient_zebras);
    assert_eq!((state.species_ms, state.rating_ms), (9, 8));
    assert_eq!(state.sounds.len(), 1);
    // The type left: its sound goes.
    state.species_ms = 8000;
    state.update(0, &mut draws(&[0]), Input::default);
    assert!(state.types.is_empty() && state.sounds.is_empty());
}

#[test]
fn extreme_values_neither_panic_nor_draw() {
    let mut input = flat();
    input.species[0].objects = vec![(9400, i32::MAX), (9410, i32::MIN)];
    input.species[0].depth = (i32::MIN, i32::MAX - 1);
    input.species[0].trees = i32::MAX;
    put(&mut input, item(9400, 9410, i32::MAX, 'f'), &[0, 0]);
    put(&mut input, item(9410, 0, 0, 's'), &[1]);
    input.site.listed = vec![1];
    input.site.water = Some(Water {
        level: i32::MAX,
        purity: -5,
        show: true,
        ..Water::default()
    });
    input.animals.push(7); // a type that is not in the list
    assert_eq!(only(&input).animals, 2);
    // Neighbour tanks of no size, of a huge one, of any purity; wanted water at its limits.
    let tank = |purity, filled, salt| Water {
        purity,
        filled,
        salt,
        ..Water::default()
    };
    let mut land = Input {
        species: vec![otter()],
        animals: vec![0],
        neighbours: vec![
            pool(0, tank(i32::MIN, true, false)),
            pool(usize::MAX, tank(i32::MIN, true, true)),
            pool(usize::MAX, tank(i32::MAX, true, false)),
        ],
        near: vec![otter()],
        ..flat()
    };
    for (fresh, salt) in [(1, 99), (99, 1), (100, 100), (0, -1), (i32::MAX, i32::MIN)] {
        (land.species[0].terrain[9], land.species[0].terrain[10]) = (fresh, salt);
        let r = only(&land);
        assert!(
            r.terrain.is_finite() && r.water.is_finite(),
            "{fresh} {salt}"
        );
    }
    land.site.tiles = usize::MAX;
    assert!(only(&land).terrain.is_finite());
    // No tiles, no animals, no species; the clock at its limit.
    assert!(rate(&Input::default()).is_empty());
    let mut state = State::new();
    state.update(u32::MAX, &mut draws(&[1, 2, 3]), ambient_zebras);
    state.update(u32::MAX, &mut draws(&[4, 5]), Input::default);
    assert_eq!(state.rating_ms, 5);
}

#[test]
#[ignore = "needs the game: set ZT_DATA_DIR to the install folder"]
fn the_likes_of_the_plains_zebra_in_the_full_game() {
    use crate::entity::Catalogue;
    let dir = std::env::var_os("ZT_DATA_DIR").expect("ZT_DATA_DIR is not set");
    let vfs = crate::vfs::Vfs::open(std::path::Path::new(&dir)).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let likes = |sub: &[u8]| Likes::of(catalogue.find("animals", b"zebra", sub).unwrap());
    let (adult, young) = (likes(b"m"), likes(b"y"));
    assert_eq!(
        (adult.terrain[1], adult.terrain[9], adult.terrain[8]),
        (95, 5, -50)
    );
    assert_eq!((adult.trees, adult.rocks, adult.elevation), (2, 2, 0));
    assert!(adult.shelter && !adult.toys);
    assert_eq!(
        adult.objects.iter().find(|p| p.0 == 9410),
        Some(&(9410, -15))
    );
    assert_eq!((adult.attractiveness, young.attractiveness), (5, 15));
}

#[test]
fn the_other_animals_sum_adds_name_genus_and_family_of_each_type_of_another_name() {
    let me = Likes {
        ids: [5004, 5104, 5204],
        compatible: vec![(1, -100), (2, -10), (3, 5), (9, 7), (2, -20)],
        ..zebra()
    };
    let lion = |subtype: &str| Likes {
        key: "lion".into(),
        subtype: subtype.into(),
        ids: [1, 2, 3],
        ..Likes::default()
    };
    // The other subtype of the zebra is skipped; the lion's two subtypes count twice, and the
    // last pair for an id wins.
    let kin = Likes {
        subtype: "f".into(),
        ..me.clone()
    };
    let input = Input {
        species: vec![me, kin, lion("m"), lion("f")],
        animals: vec![0, 2],
        ..flat()
    };
    let records = rate(&input);
    assert_eq!(
        (records[0].key.as_str(), records[0].other),
        ("zebra", -230.0)
    );
    assert_eq!((records[1].key.as_str(), records[1].other), ("lion", 0.0));
}

#[test]
fn the_scenery_a_species_dislikes_is_listed_once_per_type_and_by_how_much() {
    let kind = |class: &str, name: &str, habitat: i32, id: i32| Item {
        habitat,
        name: id,
        kind: format!("{class}/{name}"),
        slots: 1,
        ..Item::default()
    };
    let likes = Likes {
        // Values: -15 for the habitat 9410, -5, -6, -5 and -1 for names 1 to 4.
        objects: vec![(9400, 3), (9410, -15), (1, -5), (2, -6), (3, -5), (4, -1)],
        ..Likes::default()
    };
    let mut site = Site {
        tiles: 2,
        paths: vec![(9414, 77), (9414, 78)],
        ..Site::default()
    };
    site.items = vec![
        kind("objects", "a/x", 9410, 5),
        kind("objects", "b/x", 9999, 1),
        kind("objects", "c/x", 9999, 2),
        kind("building", "d/x", 9999, 3),
        kind("objects", "other/poo", 9410, 6),
        kind("objects", "other/dinopoo", 9410, 7),
        kind("animals", "e/x", 9410, 8),
        kind("objects", "f/x", 9999, 4),
        kind("objects", "a/x", 9410, 5),
    ];
    // The first tile holds the first object twice (two slots); the others one each.
    site.slots = vec![vec![0, 0, 1, 2, 3], vec![4, 5, 6, 7, 8]];
    // Important: the first path, then objects worth less than -5 (-15 and -6); the dung and the
    // animal are never listed. Others: -5 and -1, a second path adds nothing.
    assert_eq!(disliked(&site, &likes, true), [77, 5, 2]);
    assert_eq!(disliked(&site, &likes, false), [1, 3, 4]);
    assert!(disliked(&Site::default(), &likes, true).is_empty());
}

#[test]
fn a_tank_of_the_other_water_costs_400_points_and_says_so() {
    // The zebra wants fresh water (5) more than salt water (-20).
    let mut input = flat();
    let tank = |salt| Water {
        salt,
        ..Water::default()
    };
    input.site.water = Some(tank(true));
    let r = only(&input);
    assert_eq!(r.salinity, -400.0);
    assert!(r.has(bit::SALINITY) && r.important >> bit::SALINITY & 1 == 1);
    input.site.water = Some(tank(false));
    let r = only(&input);
    assert!(r.salinity == 100.0 && !r.has(bit::SALINITY));
    // A tie wants salt water; a land exhibit refuses no water.
    input.species[0].terrain[9] = -20;
    assert_eq!(only(&input).salinity, -400.0);
    input.site.water = None;
    assert_eq!(only(&input).salinity, 100.0);
}

/// An amphibious species that wants trees, rocks and hills, and a fresh water share of 30.
fn otter() -> Likes {
    let mut terrain = [0; 18];
    (terrain[0], terrain[9]) = (70, 30);
    Likes {
        key: "otter".into(),
        amphibious: true,
        terrain,
        trees: 30,
        rocks: 10,
        elevation: 40,
        ids: [7001, 7101, 7201],
        ..zebra()
    }
}

#[test]
fn an_amphibious_species_in_a_tank_with_no_land_beside_it_is_told_so() {
    let mut input = Input {
        species: vec![otter(), zebra()],
        animals: vec![0, 1],
        ..flat()
    };
    input.site.water = Some(Water::default());
    let records = rate(&input);
    let (otter, zebra) = (&records[0], &records[1]);
    // The trees, rocks and hills say nothing and the elevation is full; the trees still count.
    assert_eq!((otter.elevation, otter.foliage), (100.0, -140.0));
    let flags = [bit::FEW_TREES, bit::FEW_ROCKS, bit::TOO_FLAT];
    assert!(flags.iter().all(|&b| !otter.has(b)));
    assert!(otter.has(bit::NO_LAND) && otter.important >> bit::NO_LAND & 1 == 1);
    // A species that is not amphibious keeps them all.
    assert!(!zebra.has(bit::NO_LAND) && zebra.has(bit::FEW_TREES));
    // With land beside the tank, the otter is rated as the zebra is.
    input.linked = true;
    let otter = rate(&input).remove(0);
    assert_eq!(otter.elevation, 60.0);
    assert!(flags.iter().all(|&b| otter.has(b)) && !otter.has(bit::NO_LAND));
}

#[test]
fn a_land_exhibit_counts_the_water_of_its_neighbour_tank_for_an_amphibious_species() {
    let shark = Likes {
        key: "shark".into(),
        ids: [7002, 7102, 7202],
        ..Likes::default()
    };
    let mut zebra = zebra();
    zebra.ids = [5004, 5104, 5204];
    zebra.compatible = vec![(7001, -10), (7002, -50)];
    let tank = Water {
        filled: true,
        purity: 60,
        ..Water::default()
    };
    let mut input = Input {
        species: vec![zebra],
        animals: vec![0, 0],
        linked: true,
        near: vec![otter(), shark],
        neighbours: vec![pool(20, tank)],
        ..flat()
    };
    let records = rate(&input);
    let keys: Vec<&str> = records.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(keys, ["zebra", "otter", "shark"]);
    // Of the tank's 20 fresh tiles the otter counts the 10 that bring its share near 30: 25 of
    // 35 tiles of grass (70 at most) and 10 of water (28.57).
    let otter = &records[1];
    assert!((otter.terrain - 98.571).abs() < 0.01, "{}", otter.terrain);
    assert!(!otter.has(bit::terrain(9)));
    // The murk of the tank: 40 points of its 20 tiles, 8 tiles in all, of 20.
    assert_eq!((otter.animals, otter.water), (0, 60.0));
    // The zebra counts no water and meets the amphibious otter, not the shark.
    assert_eq!((records[0].water, records[0].other), (100.0, -10.0));
    // A salt tank or one not filled gives the otter no fresh water; murk is still counted.
    input.neighbours[0].water.as_mut().unwrap().salt = true;
    let otter = rate(&input).remove(1);
    assert_eq!(otter.terrain, 70.0);
    assert!(otter.has(bit::terrain(9)) && otter.important >> bit::terrain(9) & 1 == 1);
    input.neighbours[0].water.as_mut().unwrap().purity = 10;
    let otter = rate(&input).remove(1);
    assert_eq!(otter.water, 10.0);
    assert!(otter.has(bit::DIRTY_WATER) && otter.important >> bit::DIRTY_WATER & 1 == 1);
}

#[test]
fn gunnite_in_a_land_exhibit_sets_the_crowding_line() {
    let mut input = flat();
    (input.site.terrain[0], input.site.terrain[17]) = (24, 1);
    // 4 percent of gunnite is too much (bit 56), not important.
    let r = only(&input);
    assert!(r.has(56) && r.important >> 56 & 1 == 0 && !r.has(55));
    // 8 percent is important; bit 55 is the water quality's again.
    (input.site.terrain[0], input.site.terrain[17]) = (23, 2);
    let r = only(&input);
    assert!(r.has(56) && r.important >> 56 & 1 == 1 && !r.has(55));
    input.site.water = Some(Water::default());
    assert!(!only(&input).has(56), "a tank has no terrain bits");
}

#[test]
fn an_amphibious_animal_in_a_tank_takes_the_best_rating_of_the_land_beside_it() {
    use crate::exhibit::rating::rating;
    let full = Record {
        key: "otter".into(),
        depth: 100.0,
        water: 100.0,
        salinity: 100.0,
        objects: 100.0,
        foliage: 100.0,
        rocks: 100.0,
        elevation: 100.0,
        shelters: 100.0,
        toys: 100.0,
        tank: true,
        amphibious: true,
        ..Record::default()
    };
    // A tank that is not a show tank: an amphibious species loses 50 (6).
    assert_eq!(full.rating(), 50.0);
    // A show tank loses it only without a show neighbour.
    let show = Record {
        show: true,
        ..full.clone()
    };
    assert_eq!(show.rating(), 50.0);
    assert_eq!(
        Record {
            show_linked: true,
            ..show
        }
        .rating(),
        100.0
    );
    // A species that is not amphibious, and a land exhibit, lose nothing.
    assert_eq!(
        Record {
            amphibious: false,
            ..full.clone()
        }
        .rating(),
        100.0
    );
    assert_eq!(
        Record {
            tank: false,
            terrain: 100.0,
            ..full.clone()
        }
        .rating(),
        100.0
    );
    // The land exhibits 2 and 3 rate it 70 and 87.
    let land = |terrain| Record {
        tank: false,
        terrain,
        ..full.clone()
    };
    let mut records = |x: u32| match x {
        1 => vec![full.clone()],
        2 => vec![land(0.0)],
        3 => vec![land(56.67)],
        _ => Vec::new(),
    };
    let best = rating(1, &[2, 3], "otter", &mut records).unwrap();
    assert!((best - 87.0).abs() < 0.01, "{best}");
    assert_eq!(rating(1, &[], "otter", &mut records), Some(50.0));
    // A neighbour without the species counts nothing; none at all leaves -1000.
    assert_eq!(rating(1, &[4], "otter", &mut records), Some(-1000.0));
    assert_eq!(rating(1, &[2], "zebra", &mut records), None);
}

#[test]
fn the_sum_of_a_species_leaves_the_elevation_out_in_a_tank() {
    let r = Record {
        terrain: 1.0,
        objects: 2.0,
        foliage: 4.0,
        rocks: 8.0,
        elevation: 16.0,
        shelters: 32.0,
        toys: 64.0,
        depth: 128.0,
        water: 256.0,
        salinity: 512.0,
        ..Record::default()
    };
    assert_eq!(r.sum(), 127.0);
    let tank = Record { tank: true, ..r };
    assert_eq!(tank.sum(), 1006.0);
}

#[test]
fn the_update_tells_whether_it_rated() {
    let mut state = State::new();
    assert!(state.update(67, &mut draws(&[1]), flat));
    assert!(!state.update(67, &mut draws(&[]), || unreachable!()));
    // The species list alone is no rating.
    state.species_ms = 8000;
    assert!(!state.update(0, &mut draws(&[2]), flat));
}

#[test]
fn the_scenery_of_a_neighbour_tank_counts_for_an_amphibious_species() {
    // A rock the otter dislikes (-4, two slots) on two tiles of the tank, a bush it likes (6) on
    // the second: each slot adds its share of the value, and the rock counts whatever its value.
    let mut otter = otter();
    otter.objects = vec![(9400, -4), (1, 6)];
    let water = Water {
        filled: true,
        purity: 100,
        ..Water::default()
    };
    let mut tank = pool(20, water);
    tank.items = vec![item(9400, 0, 2, 'r'), item(9999, 1, 1, 'f')];
    tank.slots = vec![vec![0], vec![0, 1]];
    let mut input = Input {
        species: vec![otter, zebra()],
        animals: vec![0, 1],
        linked: true,
        neighbours: vec![tank.clone()],
        ..flat()
    };
    let records = rate(&input);
    let (otter, zebra) = (&records[0], &records[1]);
    // -200 - 200 + 600 over max(1, 0.025 x 25) hundreds; the share of the 45 tiles of 5.5.3: one
    // tile of foliage, two rock slots.
    assert_eq!(otter.objects, 2.0);
    let (tree, rock) = (100.0f32 / 45.0, 2.0f32 * 100.0 / (4.0 * 45.0));
    assert_eq!(otter.foliage, 100.0 - 8.0 * (tree - 30.0f32).abs());
    assert_eq!(otter.rocks, 100.0 - 6.0 * (rock - 10.0f32).abs());
    // The zebra is not amphibious: no scenery of the tank, and no water in its counts.
    assert_eq!((zebra.objects, zebra.rocks), (0.0, 88.0));
    // A tank does not count the scenery of the land beside it.
    tank.water = None;
    input.neighbours = vec![tank];
    input.site.water = Some(water);
    assert_eq!(rate(&input)[0].objects, 0.0);
}

#[test]
fn the_shelters_and_toys_of_a_neighbour_join_the_list() {
    // Two zebras need shelter and the exhibit has none.
    let mut input = flat();
    assert!(only(&input).has(bit::NEEDS_SHELTER));
    // The tank beside it has a shelter for two: they claim it, and every walk adds its value
    // (3 for the habitat 9400): the shelter walk once per zebra, the toy walk too.
    let mut tank = pool(20, Water::default());
    tank.items = vec![item(9400, 0, 1, 's')];
    (tank.slots, tank.listed) = (vec![vec![0]], vec![0]);
    (input.neighbours, input.linked) = (vec![tank.clone()], true);
    let r = only(&input);
    assert!(!r.has(bit::NEEDS_SHELTER) && !r.has(bit::UNUSED_SHELTER));
    assert_eq!((r.shelters, r.objects), (100.0, 12.0));
    // A tank's zebras claim the shelter of the land beside it the same way.
    tank.water = None;
    input.neighbours = vec![tank];
    input.site.water = Some(Water::default());
    assert!(!only(&input).has(bit::NEEDS_SHELTER));
}

#[test]
fn the_species_of_the_neighbours_join_a_tank_but_not_its_surrounding_list() {
    // A tank with a shark; the land beside it holds an otter the shark hates.
    let shark = Likes {
        key: "shark".into(),
        compatible: vec![(7001, -10)],
        ..Likes::default()
    };
    let mut input = Input {
        species: vec![shark],
        animals: vec![0],
        linked: true,
        near: vec![otter()],
        ..flat()
    };
    input.site.water = Some(Water::default());
    let records = rate(&input);
    let keys: Vec<&str> = records.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(keys, ["shark", "otter"]);
    assert_eq!((records[0].other, records[1].animals), (0.0, 0));
    // In a land exhibit the amphibious otter is in the surrounding list.
    input.site.water = None;
    assert_eq!(rate(&input)[0].other, -10.0);
}

#[test]
fn a_lion_a_tiger_and_a_grizzly_bear_in_one_exhibit_raise_the_trio_flag() {
    let species = |ids: &[i32]| Input {
        species: ids
            .iter()
            .map(|&id| Likes {
                key: id.to_string(),
                ids: [id, 0, 0],
                ..Likes::default()
            })
            .collect(),
        ..flat()
    };
    let revised = |ids: &[i32]| {
        let mut state = State {
            revise: true,
            ..State::default()
        };
        state.revise_list(&species(ids), &mut draws(&[]));
        state.trio
    };
    assert!(revised(&[5016, 5006, 5007]));
    assert!(revised(&[1, 5007, 2, 5016, 5006]));
    // Two of the three, or the same animal twice, do not.
    assert!(!revised(&[5006, 5007]));
    assert!(!revised(&[5006, 5016, 5016]));
    assert!(!revised(&[]));
    assert!(!revised(&[i32::MAX, -5006, 0]));
    // A later revision without one lowers the exhibit's own flag.
    let mut state = State {
        revise: true,
        ..State::default()
    };
    state.revise_list(&species(&[5006, 5007, 5016]), &mut draws(&[]));
    state.revise_list(&species(&[5006, 5007]), &mut draws(&[]));
    assert!(!state.trio);
}
