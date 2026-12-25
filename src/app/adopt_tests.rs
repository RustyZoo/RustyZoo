//! Adopting animals through the log, on a made-up map with one pen.

use super::*;
use crate::camera::zoom_view;
use crate::config::Config;
use crate::entity::{Catalogue, EntityType};
use crate::fixtures::Install;
use crate::money::ANIMAL_PURCHASE;
use crate::render::order::project;
use crate::render::tests::{cache_install, flat_map, frame_file, tile_with};
use crate::ui::draw::Strings as UiStrings;
use crate::ui::layout::Tree;
use crate::vfs::Vfs;
use crate::zoo::{Common, Fence};

const SIZE: (u32, u32) = (128, 96);

struct Texts;

impl UiStrings for Texts {
    fn string(&self, id: i32) -> String {
        format!("text{id}")
    }

    fn text_entry(&self, _: &[u8]) -> Vec<u8> {
        vec![]
    }
}

fn animal(subtype: &str, cost: u32) -> EntityType {
    let ini = format!(
        "[Global]\nDefaultSubtype=m\n[m/Characteristics/Integers]\ncPurchaseCost={cost}\n[Sounds]\nplacesound=zplace\nplacesound=1500\n"
    );
    EntityType {
        class: "animals",
        type_name: b"zebra".to_vec(),
        subtype: subtype.into(),
        file: None,
        config: Some(std::sync::Arc::new(Config::parse(ini.as_bytes()).unwrap())),
        name_id: 5004,
        footprint: [1, 1, 1],
        height: 0,
    }
}

/// A map of 40 by 40 tiles with a pen of one tile at (20, 20).
fn map() -> Zoo {
    let mut zoo = tile_with(&[]);
    (zoo.width, zoo.height, zoo.tiles) = (40, 40, flat_map(40, 40));
    for (n, (x, y)) in [(32, 0), (63, 32), (32, 63), (0, 32)]
        .into_iter()
        .enumerate()
    {
        zoo.entities.push(Entity {
            class: "fences".into(),
            type_name: "iron".into(),
            subtype: "f".into(),
            body_size: None,
            common: Some(Common {
                x: 20 * 64 + x,
                y: 20 * 64 + y,
                z: 0,
                rotation: 2 * n as u32,
                id: n as u32 + 1,
                name: String::new(),
                colors: Vec::new(),
                fence: Some(Fence {
                    strength: 300,
                    life: 10,
                    timers: [0; 2],
                    portal: false,
                    open: false,
                }),
                ..Default::default()
            }),
        });
    }
    zoo.id_counter = 100;
    let (px, py) = project(0, 1280, 1280, 0);
    zoo.view.scroll = (px - SIZE.0 as i32 / 2, py - SIZE.1 as i32 / 2);
    zoo
}

/// The window point of the world point (`wx`, `wy`).
pub(super) fn point(camera: &Camera, wx: i32, wy: i32) -> Command {
    let (px, py) = zoom_view(camera.zoom, project(camera.rotation, wx, wy, 0));
    let (x, y) = (
        px - i64::from(camera.scroll.0),
        py - i64::from(camera.scroll.1),
    );
    Command::Mouse(Mouse::Move(x as i32, y as i32))
}

/// Runs `test` on a game with the pen map, the fences, a zebra (2) and a zookeeper (3) in the
/// catalogue, 2000 in cash, and the clock stopped.
pub(super) fn with_app(name: &str, test: impl FnOnce(&mut App)) {
    with_staff(name, &["m", "f"], test);
}

/// [`with_app`] with the zookeeper of these subtypes only.
fn with_staff(name: &str, sexes: &[&str], test: impl FnOnce(&mut App)) {
    let install: Install = cache_install(name, frame_file());
    let vfs = Vfs::open(&install.0).unwrap();
    let mut catalogue = Catalogue::default();
    for sub in [b"f", b"g"] {
        let ini = "[HabitatFence]\ncHeight=1\n[Characteristics/Integers]\ncPurchaseCost=125\n";
        catalogue.push(EntityType {
            class: "fences",
            type_name: b"iron".to_vec(),
            subtype: sub.to_vec(),
            file: None,
            config: Some(std::sync::Arc::new(Config::parse(ini.as_bytes()).unwrap())),
            name_id: 0,
            footprint: [1, 1, 1],
            height: 0,
        });
    }
    catalogue.push(animal("m", 800));
    let ini = "[Global]\nDefaultSubtype=m\n[Member]\nstaff\n[m/Characteristics/Integers]\ncPurchaseCost=800\n";
    for &sub in sexes {
        catalogue.push(EntityType {
            class: "keeper",
            type_name: b"keeper".to_vec(),
            subtype: sub.into(),
            file: None,
            config: Some(std::sync::Arc::new(Config::parse(ini.as_bytes()).unwrap())),
            name_id: 5500,
            footprint: [1, 1, 1],
            height: 0,
        });
    }
    // The last type is a geyser of random use: 20 to 60 ticks between two plays.
    let ini = "[Characteristics/Integers]\ncPurchaseCost=100\ncRandomUse=1\ncMinUsePeriod=20\ncMaxUsePeriod=60\n";
    catalogue.push(EntityType {
        class: "building",
        type_name: b"geyser".to_vec(),
        subtype: Vec::new(),
        file: None,
        config: Some(std::sync::Arc::new(Config::parse(ini.as_bytes()).unwrap())),
        name_id: 0,
        footprint: [2, 2, 1],
        height: 0,
    });
    // 6 the young of a species that lays eggs, 7 and 8 its adults; 9 an adult of a species with
    // no young.
    let eggs = "[Global]\nDefaultSubtype=m\n[m/Characteristics/Integers]\ncPurchaseCost=500\ncLaysEggs=1\n";
    for (name, sub) in [
        ("trike", "y"),
        ("trike", "m"),
        ("trike", "f"),
        ("lone", "m"),
    ] {
        catalogue.push(EntityType {
            type_name: name.into(),
            subtype: sub.into(),
            config: Some(std::sync::Arc::new(Config::parse(eggs.as_bytes()).unwrap())),
            ..animal(sub, 500)
        });
    }
    // From 10, three species on the list of the Adopt panel; the other animals are on none.
    for (name, id) in [("okapi", 5005), ("lynx", 5006), ("ibex", 5007)] {
        let ini = "[Global]\nDefaultSubtype=m\n[Member]\nanimals\n[m/Characteristics/Integers]\ncPurchaseCost=100\n";
        catalogue.push(EntityType {
            type_name: name.into(),
            config: Some(std::sync::Arc::new(Config::parse(ini.as_bytes()).unwrap())),
            name_id: id,
            ..animal("m", 100)
        });
    }
    let mut app = App::new(
        MapRenderer::new(&vfs, &catalogue),
        map(),
        Settings::default(),
        Timers::new(66, 16, 200),
        SIZE,
    )
    .unwrap();
    let tree = "[LayoutInfo]\nid=1\nx=0\ny=0\ndx=whole\ndy=whole\n[a]\ntype=ZTMapView\nid=7000\ndx=whole\ndy=whole\n";
    let files = Install::new("app-adopt-ui", &[("ui/root.lyt", tree.as_bytes().to_vec())]);
    let mut tree = Tree::load(&Vfs::open(&files.0).unwrap(), "ui/root.lyt", 0);
    tree.resolve(SIZE.0 as i32, SIZE.1 as i32, |_| 12);
    app.set_interface(Interface::new(tree, Box::new(Texts)));
    app.set_money(Money {
        cash: 2000.0,
        ..Money::default()
    });
    app.set_seed(1);
    app.pass(0, &[]);
    test(&mut app);
}

/// Chooses the unit item `ty` as the panel does: it is the tool and its pending unit is made.
pub(super) fn hold(app: &mut App, ty: usize) {
    let game = app.game.as_mut().unwrap();
    game.build.hold(ty);
    game.build.chose(ty);
    app.make_pending();
}

/// The log lines of the pass `pass` that are about the world, the tool or the money.
fn said(app: &App, pass: u64) -> Vec<String> {
    let lead = format!("pass {pass} t={pass} ");
    app.log_lines(pass, pass)
        .iter()
        .filter_map(|l| l.strip_prefix(&lead))
        .filter(|l| {
            ["world ", "tool message", "tool refused", "money book"]
                .iter()
                .any(|w| l.starts_with(w))
        })
        .map(String::from)
        .collect()
}

pub(super) fn click(app: &mut App, pass: u64, to: Command) -> Vec<String> {
    app.pass(pass, &[to]);
    app.pass(pass + 1, &[Command::Mouse(Mouse::Down)]);
    app.pass(pass + 2, &[Command::Mouse(Mouse::Up)]);
    said(app, pass + 2)
}

#[test]
fn an_animal_is_adopted_into_the_pen_named_booked_and_refused_on_the_grounds() {
    with_app("app-adopt", |app| {
        hold(app, 2);
        let camera = app.camera().unwrap().clone();
        let at = |lx: i32, ly: i32| point(&camera, 20 * 64 + lx, 20 * 64 + ly);
        // Two animals in the pen, one in the first quarter of the tile and one in the last.
        let first = click(app, 10, at(10, 10));
        assert_eq!(
            first,
            [
                "world add animals/zebra/m 20,20 id 101 name=text5004 1",
                "money book 2 800"
            ]
        );
        let second = click(app, 20, at(50, 50));
        assert_eq!(
            second,
            [
                "world add animals/zebra/m 20,20 id 102 name=text5004 2",
                "money book 2 800"
            ]
        );
        let game = app.game.as_ref().unwrap();
        assert_eq!(
            (
                game.money.cash,
                game.money.total[ANIMAL_PURCHASE],
                game.world.units.len()
            ),
            (400.0, 1600.0, 2)
        );
        // A third does not fit the cash (10002), and the grounds refuse it (10108).
        assert_eq!(click(app, 30, at(50, 10)), ["tool message 10002"]);
        let grounds = point(&camera, 19 * 64 + 32, 20 * 64 + 32);
        assert_eq!(click(app, 40, grounds), ["tool message 10108"]);
        assert_eq!(app.money().unwrap().cash, 400.0);
    });
}

#[test]
fn a_staff_member_is_hired_anywhere_booked_in_the_wages_and_the_next_sex_is_drawn() {
    with_app("app-hire", |app| {
        // The clock stands still, so the only draws are the hire's.
        app.game.as_mut().unwrap().paused = true;
        hold(app, 3);
        let camera = app.camera().unwrap().clone();
        let grounds = point(&camera, 19 * 64 + 32, 20 * 64 + 32);
        let mut generator = app.sim.rng.clone();
        let told = click(app, 10, grounds);
        assert_eq!(
            told,
            [
                "world add keeper/keeper/m 19,20 id 101 name=text5500 1",
                "money book 11 800"
            ]
        );
        let game = app.game.as_ref().unwrap();
        assert_eq!(
            (
                game.money.cash,
                game.money.monthly[11][0],
                game.world.can_undo()
            ),
            (1200.0, 800.0, false)
        );
        // The new pending staff member of the same item drew two colours and two counters, then
        // one draw gave the sex of the next hire.
        for _ in 0..5 {
            generator.rand();
        }
        assert_eq!(app.sim.rng, generator);
        assert_eq!(app.sim.hire_male, (generator.state() >> 16) & 1 == 1);
        // A second hire, then the cash is short: a refusal draws nothing.
        let elsewhere = point(&camera, 20 * 64 + 32, 20 * 64 + 32);
        assert_eq!(click(app, 20, elsewhere).len(), 2);
        let state = app.sim.rng.clone();
        assert_eq!(
            click(app, 30, point(&camera, 18 * 64 + 32, 20 * 64 + 32)),
            ["tool message 10002"]
        );
        assert_eq!(app.sim.rng, state);
        let names: Vec<_> = (app.game.as_ref().unwrap().world.zoo.entities.iter())
            .filter_map(|e| e.common.as_ref().map(|c| c.name.clone()))
            .collect();
        assert_eq!(&names[4..], ["text5500 1", "text5500 2"]);
    });
}

#[test]
fn a_hire_draws_a_pending_staff_member_before_the_sex_and_another_after_it() {
    with_app("app-hire-draws", |app| {
        app.game.as_mut().unwrap().paused = true;
        // Two colours, then the keys are missing: the work counter of 5 and the chase counter of 2.
        let creation = |g: &mut crate::sim::Rng| {
            g.rand();
            g.rand();
            (g.pick(5) as i32, g.pick(2) as i32)
        };
        let made = |app: &App| {
            let made = app.game.as_ref().unwrap().placing.made.clone();
            made.and_then(|m| match m.part {
                crate::unit::Part::Staff(s) => Some((m.ty, s.work, s.chase)),
                _ => None,
            })
        };
        // The Hire panel opens on the sex drawn: its first item, the zookeeper (3 or 4), is chosen
        // and makes the pending staff member.
        let first = if app.sim.hire_male { 3 } else { 4 };
        let (mut ui, _vfs, _install) = crate::build::tests::interface("app-hire-draws-ui");
        ui.tree.resolve(SIZE.0 as i32, SIZE.1 as i32, |_| 12);
        assert!(ui.show(10));
        app.set_interface(ui);
        let mut generator = app.sim.rng.clone();
        app.pass(1, &[]);
        let drawn = creation(&mut generator);
        assert_eq!(app.sim.rng, generator);
        assert_eq!(made(app), Some((first, drawn.0, drawn.1)));
        // The release hires that very staff member: it keeps the draws and starts no state at its
        // first turn. Then the new pending staff member of the same item draws, then the sex, then
        // the rebuilt list's choice makes another one.
        let camera = app.camera().unwrap().clone();
        click(app, 10, point(&camera, 19 * 64 + 32, 20 * 64 + 32));
        creation(&mut generator);
        let male = (generator.rand() & 1) == 1;
        let next = creation(&mut generator);
        assert_eq!(app.sim.rng, generator);
        let game = app.game.as_ref().unwrap();
        let unit = game.world.units.get(101).unwrap();
        let crate::unit::Part::Staff(s) = &unit.part else {
            panic!("not staff");
        };
        assert_eq!((s.work, s.chase, unit.started), (drawn.0, drawn.1, true));
        // Its two colour draws are the colour list of the entity.
        let at = game.world.find(101).unwrap();
        let colors = &game.world.zoo.entities[at].common.as_ref().unwrap().colors;
        assert_eq!((colors, colors.len()), (&s.colours, 2));
        let ty = if male { 3 } else { 4 };
        assert_eq!(made(app), Some((ty, next.0, next.1)));
    });
}

#[test]
fn an_empty_hire_list_keeps_the_pending_staff_member_and_the_next_hire_draws_again() {
    // The data has women only: when a man is drawn the list is empty, and the pending woman is
    // hired by the next placement (unit placing 4.3).
    with_staff("app-hire-empty", &["f"], |app| {
        app.game.as_mut().unwrap().paused = true;
        app.set_money(Money {
            cash: 1e6,
            ..Money::default()
        });
        let (mut ui, _vfs, _install) = crate::build::tests::interface("app-hire-empty-ui");
        ui.tree.resolve(SIZE.0 as i32, SIZE.1 as i32, |_| 12);
        assert!(ui.show(10));
        app.set_interface(ui);
        let camera = app.camera().unwrap().clone();
        let at = |n: i32| point(&camera, (19 - n % 6) * 64 + 32, (20 - n / 6) * 64 + 32);
        let mut n = 0;
        // A seed makes the draws the same on every run.
        app.sim.set_seed(3);
        // The panel opens on a woman and draws no sex.
        app.sim.hire_male = false;
        app.pass(1, &[]);
        assert!(app.game.as_ref().unwrap().placing.made.is_some());
        assert!(!app.sim.hire_male);
        while !app.sim.hire_male {
            assert!(n < 40, "no man drawn");
            click(app, 10 + 10 * n as u64, at(n));
            n += 1;
        }
        let game = app.game.as_ref().unwrap();
        let units = game.world.units.len();
        let ui = app.ui.as_ref().unwrap();
        let empty = ui.tree.elements[ui.tree.find(3609).unwrap()].state;
        assert_eq!(
            empty & crate::ui::layout::HIDDEN,
            0,
            "the empty label shows"
        );
        let pending = game.placing.made.as_ref().map(|m| m.ty);
        assert!(pending.is_some(), "pending kept");
        assert!(game.build.tool().is_some(), "tool kept");
        // The next placement hires the pending woman and draws the sex again.
        let state = app.sim.rng.clone();
        click(app, 10 + 10 * n as u64, at(n));
        let game = app.game.as_ref().unwrap();
        assert_eq!(game.world.units.len(), units + 1);
        assert_ne!(app.sim.rng, state, "the hire drew the next sex");
        assert!(
            game.placing.made.is_some(),
            "the hire made the next pending staff member"
        );
    });
}

#[test]
fn an_adoption_plays_the_place_sound_of_its_type_and_a_hire_place_wav() {
    with_app("app-adopt-sound", |app| {
        hold(app, 2);
        let camera = app.camera().unwrap().clone();
        let heard = |app: &App| {
            let sounds = app.unit_sounds().iter();
            let all = sounds.map(|u| (u.id, u.file.clone(), u.base));
            (all.collect::<Vec<_>>(), app.sounds().contains(&"place"))
        };
        click(app, 10, point(&camera, 20 * 64 + 10, 20 * 64 + 10));
        let want = (101, "animals/zebra/zplace.wav".to_string(), 1500);
        assert_eq!(heard(app), (vec![want], false));
        // The keeper has none: `place.wav` alone.
        hold(app, 3);
        click(app, 20, point(&camera, 19 * 64 + 32, 20 * 64 + 32));
        assert_eq!(heard(app), (vec![], true));
    });
}

/// The unit `id` of the world, as an animal.
fn animal_of(app: &App, id: u32) -> crate::animal::Animal {
    match app
        .game
        .as_ref()
        .unwrap()
        .world
        .units
        .get(id)
        .map(|u| &u.part)
    {
        Some(crate::unit::Part::Animal(a)) => a.clone(),
        _ => panic!("no animal {id}"),
    }
}

#[test]
fn a_pending_animal_takes_its_id_and_draws_when_it_is_made_and_the_placed_one_keeps_them() {
    with_app("app-adopt-made", |app| {
        let before = app.sim.rng.clone();
        hold(app, 2);
        assert_ne!(app.sim.rng, before, "the creation drew its counters");
        let first = app.game.as_ref().unwrap().placing.made.clone().unwrap();
        assert_eq!(first.id, 101);
        // Choosing again uses another id: the first one is lost with its pending unit.
        hold(app, 2);
        let made = app.game.as_ref().unwrap().placing.made.clone().unwrap();
        assert_eq!(made.id, 102);
        assert_eq!(app.game.as_ref().unwrap().world.zoo.id_counter, 102);
        // Its state is the unit's when it is placed, and the click draws nothing for it.
        let game = app.game.as_mut().unwrap();
        if let Some(crate::unit::Part::Animal(a)) = game.placing.made.as_mut().map(|m| &mut m.part)
        {
            a.happiness = -77;
        }
        let camera = app.camera().unwrap().clone();
        let said = click(app, 10, point(&camera, 20 * 64 + 10, 20 * 64 + 10));
        assert_eq!(
            said[0],
            "world add animals/zebra/m 20,20 id 102 name=text5004 1"
        );
        let a = animal_of(app, 102);
        assert_eq!(a.happiness, -77);
        let unit = app.game.as_ref().unwrap().world.units.get(102).unwrap();
        assert!(unit.started, "no creation at the first turn");
        // The next pending unit of the item took the next id.
        let next = app.game.as_ref().unwrap().placing.made.clone().unwrap();
        assert_eq!(next.id, 103);
        // The first turn draws no creation counters: the animal keeps what it was made with.
        app.pass(50, &[]);
        assert_eq!(animal_of(app, 102).counters, a.counters);
    });
}

#[test]
fn an_egg_layer_is_adopted_as_an_egg_of_the_sex_of_the_button_and_the_next_is_the_same() {
    with_app("app-adopt-egg", |app| {
        let camera = app.camera().unwrap().clone();
        for (adult, female) in [(7, false), (8, true)] {
            hold(app, adult);
            let made = app.game.as_ref().unwrap().placing.made.clone().unwrap();
            assert_eq!(made.ty, 6, "the young of the species");
            let a = match &made.part {
                crate::unit::Part::Animal(a) => a.clone(),
                _ => panic!("not an animal"),
            };
            assert!(a.egg && a.female == female);
            // The pending egg is judged by the egg footprint and priced as the species.
            let said = click(
                app,
                10 * adult as u64,
                point(&camera, 20 * 64 + 32, 20 * 64 + 32),
            );
            let want = format!(
                "world add animals/trike/y 20,20 id {} name=text5004 {}",
                made.id,
                adult - 6
            );
            assert_eq!(said[0], want);
            let placed = animal_of(app, made.id);
            assert!(placed.egg && placed.female == female);
            // The successor is an egg of the same sex, with its own id.
            let next = app.game.as_ref().unwrap().placing.made.clone().unwrap();
            assert_eq!(next.ty, 6);
            assert!(
                matches!(&next.part, crate::unit::Part::Animal(a) if a.egg && a.female == female)
            );
            assert_eq!(next.id, made.id + 1);
            // An egg makes no sound of its type: `place.wav`.
            assert!(app.sounds().contains(&"place"));
            // The tile holds it: the second egg waits for the next test round.
            app.game.as_mut().unwrap().world.remove(made.id);
        }
    });
}

#[test]
fn a_species_with_no_young_type_makes_no_pending_unit_and_places_nothing() {
    with_app("app-adopt-no-young", |app| {
        hold(app, 9);
        assert!(app.game.as_ref().unwrap().placing.made.is_none());
        let camera = app.camera().unwrap().clone();
        let units = app.game.as_ref().unwrap().world.units.len();
        let said = click(app, 10, point(&camera, 20 * 64 + 32, 20 * 64 + 32));
        assert!(said.is_empty(), "{said:?}");
        assert_eq!(app.game.as_ref().unwrap().world.units.len(), units);
        assert!(app.game.as_ref().unwrap().placing.pending.is_none());
    });
}

#[test]
fn a_keeper_hired_in_an_exhibit_starts_his_duties_there_at_once_and_one_on_the_grounds_does_not() {
    with_app("app-hire-drop-rule", |app| {
        let camera = app.camera().unwrap().clone();
        let task = |app: &App, id: u32| {
            app.game
                .as_ref()
                .unwrap()
                .world
                .units
                .get(id)
                .unwrap()
                .goal
                .record
                .task
        };
        hold(app, 3);
        let id = app.game.as_ref().unwrap().placing.made.as_ref().unwrap().id;
        click(app, 10, point(&camera, 20 * 64 + 32, 20 * 64 + 32));
        assert_eq!(task(app, id), crate::goal::DUTIES);
        let id = app.game.as_ref().unwrap().placing.made.as_ref().unwrap().id;
        click(app, 20, point(&camera, 19 * 64 + 32, 20 * 64 + 32));
        assert_ne!(task(app, id), crate::goal::DUTIES);
    });
}

#[test]
fn the_ghost_of_a_pending_egg_is_drawn_as_an_egg_and_a_pending_zebra_as_itself() {
    with_app("app-adopt-ghost", |app| {
        let camera = app.camera().unwrap().clone();
        let ghost = |app: &mut App, pass: u64, ty: usize| {
            hold(app, ty);
            app.pass(pass, &[point(&camera, 20 * 64 + 32, 20 * 64 + 32)]);
            assert!(app.game.as_ref().unwrap().placing.pending.is_some());
            app.restage();
            let ghosts = &app.game.as_ref().unwrap().extra.ghosts;
            assert_eq!(ghosts.len(), 1);
            ghosts[0].anim
        };
        assert_eq!(ghost(app, 10, 7), Some("egg_idle"));
        assert_eq!(ghost(app, 20, 2), None);
    });
}
