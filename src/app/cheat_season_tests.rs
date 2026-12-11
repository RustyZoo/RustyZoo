//! The date hooks' availability (cheats 6) on a game with the four seasonal items.

use super::developer_tests::with_world;
use super::*;
use crate::cheat::{Cheat, HOLIDAY_TREE, JACK_O_LANTERN, SNOWMAN, YELLOW_BRICK};
use crate::config::Config;
use crate::entity::{Catalogue, EntityType};
use crate::render::tests::{cache_install_with, frame_file, tile_with};
use crate::timing::Date;
use crate::zoo::Clocks;

const IDS: [i32; 4] = [HOLIDAY_TREE, JACK_O_LANTERN, SNOWMAN, YELLOW_BRICK];

/// The four items, all available at the start.
fn items() -> Catalogue {
    let mut cat = Catalogue::default();
    for id in IDS {
        cat.push(EntityType {
            class: "objects",
            type_name: format!("item{id}").into_bytes(),
            subtype: Vec::new(),
            file: None,
            config: Some(std::sync::Arc::new(
                Config::parse(b"[Global]\nAvailableAtStartup=1\n").unwrap(),
            )),
            name_id: id,
            footprint: [1, 1, 1],
            height: 0,
        });
    }
    // A recolourable building, for the Halloween colours.
    cat.push(EntityType {
        class: "building",
        type_name: b"tent".to_vec(),
        subtype: Vec::new(),
        file: None,
        config: Some(std::sync::Arc::new(
            Config::parse(b"[Characteristics/Integers]\ncIsColorReplaced=1\n").unwrap(),
        )),
        name_id: 1,
        footprint: [1, 1, 1],
        height: 0,
    });
    cat
}

fn on(app: &App, cat: &Catalogue) -> [bool; 4] {
    let build = &app.game.as_ref().unwrap().build;
    [0, 1, 2, 3].map(|i| build.is_available(cat, i))
}

fn today(app: &mut App, month: u32, day: u32) {
    let date = Date {
        year: 2002,
        month,
        day,
        weekday: 0,
        hour: 12,
        minute: 0,
        second: 0,
        millisecond: 0,
    };
    let clocks = Clocks {
        calendar: date.game_ms(),
        ..Clocks::default()
    };
    app.sim.start_game(0, clocks);
}

/// A scenario start of `s/a.scn`, which runs the start hook at the end of its set-up.
fn restart(app: &mut App) {
    app.open_game(tile_with(&[]), Money::default()).unwrap();
    app.begin(&Start {
        path: "scenario.zoo".into(),
        label: "scenario".into(),
        forget_last: true,
        freeform: false,
        cash: Default::default(),
        reset: false,
        reset_fences: false,
        scenario: Some("s/a.scn".into()),
    });
}

/// A game after a scenario start, which runs the start hook.
fn run(body: impl FnOnce(&mut App, &Catalogue)) {
    with_world(
        "cheat-season",
        (false, false),
        (items(), &[]),
        |app, cat| {
            restart(app);
            body(app, cat);
        },
    );
}

/// A map with the scenario block naming `scenario`, or an empty block.
fn zoo(scenario: Option<&str>) -> Zoo {
    Zoo::parse(&crate::zoo::tests::naming(
        crate::zoo::tests::file(106, 2, 2, &[], &[]),
        scenario,
    ))
    .unwrap()
}

/// The items made available again after a start.
fn all_on(app: &mut App) {
    app.make_available(&IDS.map(|id| (id, true)));
}

#[test]
fn a_scenario_or_freeform_start_makes_the_four_items_unavailable() {
    run(|app, cat| {
        assert_eq!(on(app, cat), [false; 4]);
        all_on(app);
        restart(app);
        assert_eq!(on(app, cat), [false; 4]);
    });
}

#[test]
fn a_bare_map_does_not_run_the_start_hook() {
    run(|app, cat| {
        all_on(app);
        app.open_game(tile_with(&[]), Money::default()).unwrap();
        assert_eq!(on(app, cat), [true; 4]);
    });
}

#[test]
fn a_saved_game_with_a_scenario_block_runs_the_start_hook() {
    run(|app, cat| {
        all_on(app);
        app.open_zoo(zoo(Some("s/a.scn")), Money::default(), true)
            .unwrap();
        assert_eq!(on(app, cat), [false; 4]);
    });
}

#[test]
fn a_saved_game_with_an_empty_scenario_block_does_not_run_the_start_hook() {
    run(|app, cat| {
        all_on(app);
        app.open_zoo(zoo(None), Money::default(), true).unwrap();
        assert_eq!(on(app, cat), [true; 4]);
    });
}

#[test]
fn a_saved_game_whose_scenario_block_fails_is_refused_and_runs_no_start_hook() {
    run(|app, cat| {
        all_on(app);
        let refused = app.open_zoo(zoo(Some("s/missing.scn")), Money::default(), true);
        assert!(refused.is_err());
        assert_eq!(on(app, cat), [true; 4]);
        // The same block opened straight (no refusal) still runs no hook.
        app.open_game_as(zoo(Some("s/missing.scn")), Money::default(), true)
            .unwrap();
        assert_eq!(on(app, cat), [true; 4]);
    });
}

#[test]
fn the_permanent_halloween_flag_keeps_the_jack_o_lantern_over_a_guest_hook() {
    run(|app, cat| {
        app.cheats.season.halloween = true;
        app.make_available(&[(JACK_O_LANTERN, true)]);
        today(app, 11, 1);
        guest_created(app);
        assert_eq!(on(app, cat), [false, true, false, false]);
        app.make_available(&[(JACK_O_LANTERN, false)]);
        today(app, 10, 31);
        guest_created(app);
        assert_eq!(on(app, cat), [false; 4]);
        // The flag down: the day flag was left alone, so the day makes it available.
        app.cheats.season.halloween = false;
        guest_created(app);
        assert_eq!(on(app, cat), [false, true, false, false]);
    });
}

#[test]
fn a_guest_created_on_christmas_makes_the_snowman_and_the_tree_available_until_another_day() {
    run(|app, cat| {
        today(app, 12, 25);
        guest_created(app);
        // Order of the ids: tree, jack-o'-lantern, snowman, path.
        assert_eq!(on(app, cat), [true, false, true, false]);
        today(app, 12, 26);
        guest_created(app);
        assert_eq!(on(app, cat), [false; 4]);
    });
}

#[test]
fn a_guest_created_on_the_last_day_of_october_makes_the_jack_o_lantern_available() {
    run(|app, cat| {
        today(app, 10, 31);
        guest_created(app);
        assert_eq!(on(app, cat), [false, true, false, false]);
        today(app, 11, 1);
        guest_created(app);
        assert_eq!(on(app, cat), [false; 4]);
    });
}

#[test]
fn the_yellow_brick_path_follows_the_trio_flag_once_and_a_start_does_not_bring_it_back() {
    run(|app, cat| {
        today(app, 3, 3);
        guest_created(app);
        assert_eq!(on(app, cat), [false; 4]);
        app.game
            .as_mut()
            .unwrap()
            .world
            .units
            .cheat
            .lions_tigers_bears = true;
        guest_created(app);
        assert_eq!(on(app, cat), [false, false, false, true]);
        // A new game takes it away; the hook has spent its one time.
        restart(app);
        assert_eq!(on(app, cat), [false; 4]);
        app.game
            .as_mut()
            .unwrap()
            .world
            .units
            .cheat
            .lions_tigers_bears = true;
        guest_created(app);
        assert_eq!(on(app, cat), [false; 4]);
    });
}

#[test]
fn the_hooks_do_nothing_without_a_game() {
    run(|app, _| {
        app.game = None;
        guest_created(app);
        app.game_started();
    });
}

/// An app with the four items and the scenario `s/a.scn` of this text.
fn with_scenario(name: &str, text: &str, ini: &str, body: impl FnOnce(&mut App, &Catalogue)) {
    let files = [("s/a.scn", text.as_bytes().to_vec())];
    let install = cache_install_with(name, frame_file(), &files);
    let mut vfs = crate::vfs::Vfs::open(&install.0).unwrap();
    vfs.overlay_ini(&Config::parse(ini.as_bytes()).unwrap())
        .unwrap();
    let cat = items();
    let mut app = App::empty(
        MapRenderer::new(&vfs, &cat),
        Timers::new(66, 16, 200),
        (64, 48),
        Settings::default(),
    )
    .unwrap();
    body(&mut app, &cat);
}

/// A trigger that makes the jack-o'-lantern's id available.
const MAKE: &str = "trulea=4\ntruleb=0\ntarga=7078\n";

#[test]
fn a_start_trigger_that_makes_an_item_available_is_undone_by_the_start_hook() {
    let text = format!("[start]\ntriggers=t\n[t]\n{MAKE}");
    with_scenario("cheat-season-start", &text, "", |app, cat| {
        restart(app);
        assert_eq!(on(app, cat), [false; 4]);
    });
}

#[test]
fn a_resume_trigger_that_makes_an_item_available_is_undone_by_the_start_hook() {
    let text = format!("[resume]\ntriggers=t\n[t]\n{MAKE}");
    with_scenario("cheat-season-resume", &text, "", |app, cat| {
        app.open_zoo(zoo(Some("s/a.scn")), Money::default(), true)
            .unwrap();
        assert_eq!(on(app, cat), [false; 4]);
    });
}

#[test]
fn an_ini_reward_that_makes_an_item_available_is_kept_after_the_start_hook() {
    let ini = "[user]\nunlockCount=1\nunlockEntity0=7078\n";
    with_scenario(
        "cheat-season-reward",
        "[duration]\nnummonths=-1\n",
        ini,
        |app, cat| {
            restart(app);
            assert_eq!(on(app, cat), [false, true, false, false]);
        },
    );
}

fn real_halloween() -> (u32, u32) {
    (10, 31)
}

fn real_other_day() -> (u32, u32) {
    (10, 30)
}

fn real_31_december() -> (u32, u32) {
    (12, 31)
}

/// The colours of the entities of the open game, in list order.
fn colours(app: &App) -> Vec<Vec<u8>> {
    let zoo = &app.game.as_ref().unwrap().world.zoo;
    zoo.entities
        .iter()
        .map(|e| e.common.as_ref().unwrap().colors.clone())
        .collect()
}

/// The open game's world is a man, a woman, a tent and a keeper, colours all 1.
fn dress(app: &mut App) {
    use crate::unit::testing::{centre, entity, world_with};
    let mut world = world_with((10, 10), |zoo| {
        for (id, class, kind) in [
            (1, "guests", "man"),
            (2, "guests", "woman"),
            (3, "building", "tent"),
            (4, "keeper", "keeper"),
        ] {
            let mut e = entity(class, kind, id, centre((id as i32, 1)), 0);
            e.common.as_mut().unwrap().colors = vec![1; 4];
            zoo.entities.push(e);
        }
    });
    if let Some(crate::unit::Part::Guest(g)) = world.units.get_mut(2).map(|u| &mut u.part) {
        g.female = true;
    }
    app.game.as_mut().unwrap().world = world;
}

#[test]
fn a_start_on_the_real_31_october_raises_the_flag_and_launches_the_permanent_witch_once() {
    run(|app, _| {
        app.sim.real_day = real_halloween;
        assert!(!app.cheats.season.halloween);
        app.game_started();
        assert!(app.cheats.season.halloween);
        app.game_started();
        let log = app.sim.take_lines();
        let witches = log.iter().filter(|l| l.as_str() == "fly 5084 30").count();
        assert_eq!(witches, 1, "{log:?}");
        // Another real day does not lower the flag.
        app.sim.real_day = real_other_day;
        app.game_started();
        assert!(app.cheats.season.halloween);
    });
}

#[test]
fn every_start_on_the_real_31_october_gives_the_jack_o_lantern_back_and_recolours() {
    run(|app, cat| {
        app.sim.real_day = real_halloween;
        for _ in 0..2 {
            dress(app);
            app.game_started();
            assert_eq!(on(app, cat), [false, true, false, false]);
            let want = [vec![10, 2, 1, 1], vec![10, 11, 1, 1], vec![7, 5, 1, 1]];
            // The keeper (staff) keeps its colours.
            let want = [want.to_vec(), vec![vec![1; 4]]].concat();
            assert_eq!(
                colours(app)[..],
                want,
                "guests (10, 2 or 11), buildings (7, 5)"
            );
        }
    });
}

#[test]
fn a_start_on_another_real_day_recolours_nothing_and_leaves_the_four_items_unavailable() {
    run(|app, cat| {
        app.sim.real_day = real_other_day;
        dress(app);
        app.game_started();
        assert_eq!(on(app, cat), [false; 4]);
        assert!(colours(app).iter().all(|c| c[..] == [1; 4]));
        assert!(!app.cheats.season.halloween);
        assert!(!app.sim.take_lines().iter().any(|l| l.starts_with("fly")));
    });
}

#[test]
fn after_a_real_halloween_start_the_game_date_no_longer_offers_the_jack_o_lantern() {
    run(|app, cat| {
        app.sim.real_day = real_halloween;
        app.game_started();
        // A later start on another real day takes 7078 away and nothing gives it back (6.5.4).
        app.sim.real_day = real_other_day;
        app.game_started();
        today(app, 10, 31);
        guest_created(app);
        assert_eq!(on(app, cat), [false; 4]);
    });
}

#[test]
fn a_guest_created_on_the_game_date_launches_the_flying_objects() {
    run(|app, _| {
        let log = |app: &mut App, month, day| {
            today(app, month, day);
            created(app);
            app.sim
                .take_lines()
                .into_iter()
                .filter(|l| l.starts_with("fly"))
                .collect::<Vec<_>>()
        };
        app.sim.take_lines();
        assert_eq!(log(app, 12, 25), ["fly 5083"]);
        assert_eq!(
            log(app, 12, 25),
            Vec::<String>::new(),
            "the sleigh once while its flag is up"
        );
        assert_eq!(log(app, 12, 26), Vec::<String>::new());
        assert_eq!(
            log(app, 12, 25),
            ["fly 5083"],
            "another day lowered the flag"
        );
        assert_eq!(log(app, 9, 15), ["fly 5082"]);
        assert_eq!(log(app, 9, 15), Vec::<String>::new());
        // The witch comes at every creation, with or without the permanent flag.
        assert_eq!(log(app, 10, 31), ["fly 5084"]);
        app.cheats.season.halloween = true;
        assert_eq!(log(app, 10, 31), ["fly 5084"]);
    });
}

#[test]
fn a_start_and_a_file_load_stop_the_loops_so_the_sleigh_comes_again() {
    run(|app, _| {
        today(app, 12, 25);
        created(app);
        app.game_started();
        app.sim.take_lines();
        today(app, 12, 25);
        created(app);
        assert!(app.sim.take_lines().contains(&"fly 5083".to_string()));
        app.open_game(tile_with(&[]), Money::default()).unwrap();
        today(app, 12, 25);
        created(app);
        assert!(app.sim.take_lines().contains(&"fly 5083".to_string()));
    });
}

#[test]
fn a_real_31_of_another_month_is_no_halloween_at_the_start_and_at_the_arrival() {
    run(|app, cat| {
        app.sim.real_day = real_31_december;
        dress(app);
        app.game_started();
        assert_eq!(on(app, cat), [false; 4]);
        assert!(colours(app).iter().all(|c| c[..] == [1; 4]));
        assert!(!app.cheats.season.halloween);
        assert!(!app.sim.take_lines().iter().any(|l| l.starts_with("fly")));
    });
    assert_ne!(
        crate::guest::tests::arrival_shirt(real_31_december),
        10,
        "an uncoloured guest at the arrival"
    );
}

#[test]
fn a_start_on_the_real_31_october_leaves_the_staff_colours() {
    run(|app, _| {
        app.sim.real_day = real_halloween;
        dress(app);
        app.game_started();
        let staff = &app.game.as_ref().unwrap().world.zoo.entities;
        let keeper = staff.iter().find(|e| e.class == "keeper").unwrap();
        assert_eq!(keeper.common.as_ref().unwrap().colors, [1; 4]);
        assert_eq!(colours(app)[0][0], 10, "the guests were recoloured");
    });
}

/// The ambient types of the hooks and of the birds cheat, with the integers `ini` for each.
fn flights(ini: &str) -> Catalogue {
    let mut cat = items();
    for (id, name) in [
        (5082, "biplane"),
        (5083, "sleigh"),
        (5084, "witch"),
        (5052, "crow"),
        (5053, "seagull"),
    ] {
        cat.push(EntityType {
            class: "ambient",
            type_name: name.into(),
            subtype: Vec::new(),
            file: None,
            config: Some(std::sync::Arc::new(
                Config::parse(format!("[Characteristics/Integers]\n{ini}").as_bytes()).unwrap(),
            )),
            name_id: id,
            footprint: [1, 1, 1],
            height: 0,
        });
    }
    cat
}

/// A game after a scenario start, whose types include the three ambient ones.
fn fly(ini: &str, body: impl FnOnce(&mut App)) {
    let cat = (flights(ini), &[][..]);
    with_world("cheat-flights", (false, false), cat, |app, _| {
        restart(app);
        body(app);
    });
}

/// A guest created: the flights its creation makes, then the rest of the hook.
fn created(app: &mut App) {
    let (cat, vfs) = (app.renderer.catalogue(), app.renderer.vfs());
    let data = crate::behaviour::Library {
        catalogue: cat,
        vfs,
        timings: &app.timings,
    };
    let game = app.game.as_mut().unwrap();
    let season = &mut app.cheats.season;
    let mut loops = Vec::new();
    crate::cheat::guest_flights(
        season,
        &data,
        cat,
        &mut app.sim,
        &mut game.world,
        &mut loops,
    );
    game.vehicles.extend(loops);
    guest_created(app);
}

/// The rest of the hook of a guest created, the trio flag being as it is now.
fn guest_created(app: &mut App) {
    let trio = (app.game.as_ref()).is_some_and(|g| g.world.units.cheat.lions_tigers_bears);
    app.guest_created(trio);
}

/// The ambient creatures of the game: type name, speed.
fn creatures(app: &App) -> Vec<(String, u32)> {
    let zoo = &app.game.as_ref().unwrap().world.zoo;
    let speed = |e: &crate::zoo::Entity| e.common.as_ref().and_then(|c| c.flight).map(|f| f.speed);
    zoo.entities
        .iter()
        .filter(|e| e.class == "ambient")
        .map(|e| (e.type_name.clone(), speed(e).unwrap()))
        .collect()
}

#[test]
fn the_date_hooks_make_a_flight_of_the_type_of_the_day() {
    fly("cSpeed=100\n", |app| {
        for (month, day, name) in [(12, 25, "sleigh"), (9, 15, "biplane"), (10, 31, "witch")] {
            today(app, month, day);
            created(app);
            assert_eq!(creatures(app).pop(), Some((name.to_string(), 100)));
        }
        assert_eq!(creatures(app).len(), 3);
        // The same day again launches nothing more for the vehicles.
        today(app, 10, 31);
        created(app);
        today(app, 9, 15);
        created(app);
        today(app, 9, 15);
        created(app);
        assert_eq!(creatures(app).len(), 5, "a second witch, no second biplane");
    });
}

#[test]
fn the_permanent_witch_makes_no_flight() {
    fly("cSpeed=100\n", |app| {
        app.sim.real_day = real_halloween;
        app.game_started();
        assert!(creatures(app).is_empty());
    });
}

/// The types the spawn list makes a creature of at world second `clock`.
fn spawned(app: &mut App, clock: u32) -> Vec<i32> {
    let due = app.sim.spawns.due(app.renderer.catalogue(), clock);
    due.iter().map(|t| t.name_id).collect()
}

#[test]
fn the_permanent_witch_adds_the_witch_to_the_spawn_list_with_a_period_of_30_seconds() {
    fly("cFrequency=0\n", |app| {
        app.sim.real_day = real_halloween;
        app.game_started();
        assert!(spawned(app, 29).is_empty());
        assert_eq!(spawned(app, 30), [5084]);
        assert!(spawned(app, 59).is_empty());
        assert_eq!(spawned(app, 60), [5084]);
        // Only the first start of the run adds it.
        app.game_started();
        assert!(spawned(app, 90).len() <= 1);
    });
}

#[test]
fn a_launch_adds_its_type_to_the_spawn_list_each_time_but_a_missing_type_none() {
    fly("cFrequency=20\n", |app| {
        today(app, 10, 31);
        created(app);
        created(app);
        assert_eq!(spawned(app, 20), [5084, 5084]);
        // A new game (`today` starts one) empties the list.
        today(app, 12, 25);
        created(app);
        assert_eq!(spawned(app, 40), [5083]);
    });
    run(|app, _| {
        today(app, 12, 25);
        created(app);
        assert!(spawned(app, 1000).is_empty());
    });
}

#[test]
fn the_enhanced_witch_comes_once_per_game_31_october() {
    let mut s = crate::cheat::Season::default();
    let count = |s: &mut crate::cheat::Season, fixes| {
        (0..20)
            .map(|_| s.flights(10, 31, fixes).len())
            .sum::<usize>()
    };
    assert_eq!(count(&mut s, false), 20);
    let mut s = crate::cheat::Season::default();
    assert_eq!(count(&mut s, true), 1);
    // Another day, or a start, lowers the flag.
    s.flights(10, 30, true);
    assert_eq!(s.flights(10, 31, true), [crate::cheat::Fly::Witch]);
    s.game_started(false);
    assert_eq!(s.flights(10, 31, true), [crate::cheat::Fly::Witch]);
}

#[test]
fn the_enhanced_build_keeps_one_witch_entry_in_the_spawn_list_on_31_october() {
    for (fixes, with_permanent, witches, entries) in [
        (false, false, 20, 20),
        (true, false, 1, 1),
        (false, true, 20, 21),
        (true, true, 1, 1),
    ] {
        fly("cFrequency=20\n", |app| {
            app.fix_original_bugs(fixes);
            today(app, 10, 31);
            if with_permanent {
                app.sim.real_day = real_halloween;
                app.game_started();
            }
            let before = creatures(app).len();
            (0..20).for_each(|_| created(app));
            assert_eq!(
                creatures(app).len() - before,
                witches,
                "{fixes} {with_permanent}"
            );
            assert_eq!(spawned(app, 30).len(), entries, "{fixes} {with_permanent}");
        });
    }
}

#[test]
fn a_type_that_is_missing_makes_no_flight_and_no_loop_and_a_line_says_so() {
    run(|app, _| {
        app.sim.take_lines();
        today(app, 12, 25);
        created(app);
        let log = app.sim.take_lines();
        assert!(log.contains(&"fly 5083".to_string()), "{log:?}");
        assert!(log.contains(&"flight 5083 missing".to_string()), "{log:?}");
        assert!(creatures(app).is_empty());
        assert!(app.loop_sounds_placed().is_empty());
        // The permanent witch is no launch of a type, so it has nothing to miss.
        app.sim.real_day = real_halloween;
        app.game_started();
        assert!(!app.sim.take_lines().iter().any(|l| l.contains("missing")));
    });
}

#[test]
fn the_sleigh_and_the_biplane_hold_a_loop_each_and_the_witch_none() {
    fly("cSpeed=100\n", |app| {
        let loops = |app: &App| {
            let mut sounds: Vec<_> = (app.loop_sounds_placed().into_iter())
                .map(|s| (s.file, s.base))
                .collect();
            sounds.sort();
            sounds
        };
        assert!(loops(app).is_empty());
        today(app, 10, 31);
        created(app);
        assert!(loops(app).is_empty(), "the witch has no loop");
        today(app, 12, 25);
        created(app);
        assert_eq!(loops(app), [("sounds/sleigh.wav".to_string(), 0)]);
        today(app, 9, 15);
        created(app);
        assert_eq!(
            loops(app),
            [
                ("sounds/biplane.wav".to_string(), 1000),
                ("sounds/sleigh.wav".to_string(), 0)
            ]
        );
        // A new game drops the holds: the flights of the old one are gone with it.
        app.open_game(tile_with(&[]), Money::default()).unwrap();
        assert!(loops(app).is_empty());
    });
}

#[test]
fn a_flight_leaves_the_map_and_takes_its_loop_with_it() {
    // 1,000 units a second: the one-tile map is crossed in a few steps.
    fly("cSpeed=1000\n", |app| {
        today(app, 12, 25);
        created(app);
        let at = |app: &App| {
            let c = app.game.as_ref().unwrap().world.zoo.entities[0]
                .common
                .clone()
                .unwrap();
            (c.x, c.y)
        };
        let start = at(app);
        assert_eq!(app.loop_sounds_placed().len(), 1);
        app.pass(200, &[]);
        // The first move takes it off the map; it stays, with its loop, until the next removal pass.
        assert_ne!(at(app), start, "it flew");
        assert_eq!(creatures(app).len(), 1);
        for now in [400, 600] {
            app.pass(now, &[]);
        }
        assert!(creatures(app).is_empty(), "and left the map");
        assert!(app.loop_sounds_placed().is_empty());
    });
}

#[test]
fn the_birds_cheat_adds_15_crow_and_seagull_entries_each_with_a_creature_and_90_draws() {
    fly("cSpeed=50\ncFrequency=20\n", |app| {
        let mut expected = app.sim.rng.clone();
        (0..90).for_each(|_| _ = expected.rand());
        app.guest_cheat(Cheat::GuestsLeave);
        let names: Vec<_> = creatures(app).into_iter().map(|c| c.0).collect();
        let pairs = ["crow", "seagull"].repeat(15);
        assert_eq!(names, pairs, "a crow then a seagull, 15 times");
        assert_eq!(app.sim.rng, expected, "three draws for each of the 30");
        assert_eq!(spawned(app, 19), [] as [i32; 0]);
        assert_eq!(spawned(app, 20), [5052, 5053].repeat(15));
    });
}

#[test]
fn the_birds_cheat_without_the_types_adds_entries_but_draws_nothing_and_makes_no_bird() {
    run(|app, _| {
        let before = app.sim.rng.clone();
        app.guest_cheat(Cheat::GuestsLeave);
        assert_eq!(app.sim.rng, before);
        assert!(creatures(app).is_empty());
        assert!(spawned(app, 1000).is_empty());
    });
}

#[test]
fn an_ordinary_game_draws_nothing_for_the_birds() {
    fly("cSpeed=50\ncFrequency=20\n", |app| {
        today(app, 12, 25);
        created(app);
        assert_eq!(creatures(app).len(), 1, "the sleigh alone");
        assert_eq!(spawned(app, 20), [5083]);
    });
}

/// A game on the date `month`/`day` whose zoo has a pen with a zebra and an entrance, where a
/// guest is created at every new-guest check: the types are the hooks' and the guests'.
fn crowded(month: u32, day: u32, body: impl FnOnce(&mut App, &Catalogue)) {
    use crate::unit::testing::{centre, entity, world_with};
    let mut cat = flights("cSpeed=100\n");
    for (name, class, id) in [("man", "guests", 9503), ("zebra", "animals", 5)] {
        cat.push(EntityType {
            class,
            type_name: name.into(),
            subtype: Vec::new(),
            file: None,
            config: Some(std::sync::Arc::new(
                Config::parse(b"[Global]\nDefaultSubtype=man\n").unwrap(),
            )),
            name_id: id,
            footprint: [1, 1, 1],
            height: 0,
        });
    }
    let world = world_with((8, 8), |zoo| {
        zoo.entrance = (7, 7);
        for i in 1..=3 {
            for (at, d) in [((i, 1), 0), ((i, 3), 4), ((1, i), 6), ((3, i), 2)] {
                let id = 100 + zoo.entities.len() as u32;
                zoo.entities.push(entity("fences", "", id, centre(at), d));
            }
        }
        zoo.entities
            .push(entity("animals", "zebra", 500, centre((2, 2)), 0));
    });
    with_world("cheat-crowd", (false, false), (cat, &[]), |app, cat| {
        restart(app);
        app.game.as_mut().unwrap().world = world;
        today(app, month, day);
        app.sim.status.settings.create_chance = [100; 5];
        body(app, cat);
    });
}

/// Passes of the app until a guest more is in the zoo, with the rating kept high and the
/// new-guest check due; the guests of the zoo.
fn until_a_guest(app: &mut App, now: &mut u64) -> usize {
    let guests = |app: &App| {
        let zoo = &app.game.as_ref().unwrap().world.zoo;
        zoo.entities.iter().filter(|e| e.class == "guests").count()
    };
    let before = guests(app);
    for _ in 0..50 {
        app.sim.status.rating = 85;
        app.sim.status.timers[2] = app.sim.status.settings.new_guest as u32;
        *now += 100;
        app.pass(*now, &[]);
        if guests(app) > before {
            break;
        }
    }
    guests(app)
}

#[test]
fn a_pass_of_the_app_on_25_december_makes_the_sleigh_with_the_first_guest() {
    crowded(12, 25, |app, _| {
        let mut now = 0;
        assert_eq!(until_a_guest(app, &mut now), 1);
        assert_eq!(creatures(app), [("sleigh".to_string(), 100)]);
        assert_eq!(until_a_guest(app, &mut now), 2);
        assert_eq!(creatures(app).len(), 1, "one sleigh a day");
    });
    crowded(12, 24, |app, _| {
        assert_eq!(until_a_guest(app, &mut 0), 1);
        assert!(creatures(app).is_empty());
    });
}

#[test]
fn the_brick_path_follows_the_trio_as_the_creation_saw_it() {
    crowded(3, 3, |app, cat| {
        let mut now = 0;
        // The trio is found by the rating of this very step, after the guest was created.
        let world = &mut app.game.as_mut().unwrap().world;
        let rating = &mut world.exhibits_mut().list_mut()[0].rating;
        (rating.trio, rating.revise, rating.species_ms) = (true, false, 0);
        assert_eq!(until_a_guest(app, &mut now), 1);
        assert!(
            app.game
                .as_ref()
                .unwrap()
                .world
                .units
                .cheat
                .lions_tigers_bears
        );
        assert!(!on(app, cat)[3], "not before the next guest");
        assert_eq!(until_a_guest(app, &mut now), 2);
        assert!(on(app, cat)[3]);
    });
}
