//! The status values and the checks on synthetic values, and four animals in two exhibits.

use std::sync::Arc;

use super::*;
use crate::render::order::Kind;
use crate::sim::Sim;
use crate::timing::file_time;
use crate::world::{Shape, TankKind};
use crate::zoo::{Clocks, Common, Escape, Tile, UnitBlock, Zoo};

mod bored;
mod boxed;
pub(crate) mod breed;
mod escape;
mod fence;
mod life;
mod rampage;
mod stale;
mod tank;

fn keys() -> Keys {
    Keys::read(&|_, fallback| fallback, &Class::default())
}

/// An animal with every counter far from firing.
fn animal() -> Animal {
    Animal {
        counters: [1000; COUNTERS],
        crowd_direction: -1,
        life: 5000,
        ..Animal::default()
    }
}

/// The checks on a fresh generator: the messages posted.
fn run(a: &mut Animal, k: &Keys, class: &Class, env: &Env) -> Vec<i32> {
    super::run(a, k, class, env, &mut Rng::default()).messages
}

/// Runs the checks with one counter at 0 so that it fires.
fn fires(a: &mut Animal, counter: usize, k: &Keys, env: &Env) -> Vec<i32> {
    a.counters[counter] = 0;
    run(a, k, &Class::default(), env)
}

/// Whether `rng` has drawn exactly `n` numbers since it was new.
fn drew(rng: &Rng, n: usize) -> bool {
    let mut check = Rng::default();
    (0..n).for_each(|_| _ = check.rand());
    *rng == check
}

fn in_exhibit() -> Env {
    let census = Census {
        species: 3,
        adults: 3,
        all_adults: 3,
        unhappy: 0,
    };
    Env {
        exhibit: true,
        size: 100,
        species: 3,
        rating: 70,
        census,
        ..Env::default()
    }
}

#[test]
fn creation_draws_one_number_per_counter_and_one_more_for_a_young_animal() {
    let (k, class) = (keys(), Class::default());
    for (subtype, draws) in [("f", 16), ("m", 16), ("p", 16), ("y", 17)] {
        let (mut rng, mut check) = (Rng::default(), Rng::default());
        let a = Animal::create(&k, &class, subtype, &mut rng);
        let drawn: Vec<u32> = (0..draws).map(|_| check.rand()).collect();
        assert_eq!(rng, check, "{subtype}");
        for (i, c) in a.counters.iter().enumerate() {
            assert_eq!(*c, drawn[draws - 16 + i] as i32 % class.periods[i]);
        }
        assert_eq!(
            a.female,
            subtype != "m" && (subtype != "y" || drawn[0] & 1 == 0)
        );
        assert_eq!((a.happiness, a.health, a.hunger), (60, 500, 0));
    }
    // A period of 0 starts at -1 and draws nothing.
    let mut class = Class::default();
    class.periods[HABITAT] = 0;
    let mut rng = Rng::default();
    assert_eq!(
        Animal::create(&k, &class, "f", &mut rng).counters[HABITAT],
        -1
    );
    let mut check = Rng::default();
    (0..15).for_each(|_| _ = check.rand());
    assert_eq!(rng, check);
}

#[test]
fn the_update_applies_each_pending_change_once_and_clamps_it() {
    let k = keys();
    let mut a = Animal {
        happiness: 90,
        happiness_change: 30,
        hunger: 5,
        hunger_change: -20,
        energy: 90,
        energy_change: 40,
        dung_change: 500,
        health: 100,
        health_change: -1000,
        ..animal()
    };
    a.update(&k);
    assert_eq!(
        (a.happiness, a.hunger, a.energy, a.dung, a.health),
        (100, 0, 100, 100, 0)
    );
    assert!(a.at_minimum_health && !a.very_unhappy);
    assert_eq!(
        a.happiness_change + a.hunger_change + a.energy_change + a.dung_change,
        0
    );
    a.happiness_change = -181;
    a.update(&k);
    assert!(a.very_unhappy, "-81 is below -80");
    a.happiness_change = i32::MIN;
    a.update(&k);
    assert_eq!(a.happiness, -100, "a huge change saturates");
    // An egg loses a hit point per tick and keeps the other pending changes.
    let mut egg = Animal {
        egg: true,
        health: 10,
        happiness_change: 7,
        ..animal()
    };
    egg.update(&k);
    assert_eq!((egg.health, egg.happiness, egg.happiness_change), (9, 0, 7));
    // A low limit above the high one wins.
    let mut a = animal();
    a.update(&Keys {
        min_dirty: 50,
        max_dirty: 20,
        ..keys()
    });
    assert_eq!(a.dung, 50);
}

#[test]
fn captivity_wears_down_every_period() {
    let mut a = animal();
    fires(&mut a, CAPTIVITY, &keys(), &in_exhibit());
    assert_eq!((a.happiness_change, a.counters[CAPTIVITY]), (-5, 4));
}

#[test]
fn the_habitat_check_follows_the_rating_in_three_steps() {
    let k = Keys {
        habitat_preference: 50,
        ..keys()
    };
    let check = |rating: i32, exhibit: bool| {
        let mut a = animal();
        let env = Env {
            rating,
            exhibit,
            grounds: !exhibit,
            ..in_exhibit()
        };
        let messages = fires(&mut a, HABITAT, &k, &env);
        (a.happiness_change, messages)
    };
    assert_eq!(check(50, true), (20, vec![]));
    assert_eq!(check(49, true), (-10, vec![]));
    assert_eq!(
        check(5, true),
        (-10, vec![]),
        "5 * 100 is not below 10 * 50"
    );
    assert_eq!(check(4, true), (-20, vec![DISLIKES_EXHIBIT]));
    assert_eq!(
        check(0, false),
        (-20, vec![]),
        "the grounds rate 0 and say nothing"
    );
    // What the species think of each other: a tenth, cut to -50 and 150 first.
    let mut a = animal();
    fires(
        &mut a,
        HABITAT,
        &k,
        &Env {
            other: -1000,
            ..in_exhibit()
        },
    );
    assert_eq!(
        (a.happiness_change, a.important >> INCOMPATIBLE & 1),
        (20 - 50, 1)
    );
}

#[test]
fn the_social_check_judges_the_number_the_room_and_the_guests() {
    let k = Keys {
        habitat_size: 100,
        number_min: 3,
        number_max: 2,
        ..keys()
    };
    let change = |env: &Env, pressure: [i32; 3]| {
        let mut a = Animal {
            pressure,
            ..animal()
        };
        fires(&mut a, SOCIAL, &k, env);
        (a.happiness_change, a.advice)
    };
    let bit = |b: u32| 1u64 << b;
    let few = Env {
        species: 2,
        ..in_exhibit()
    };
    assert_eq!(change(&few, [0; 3]), (-5, bit(FEW)));
    // Three adults in 100 tiles: one room of a hundred takes two. Three rooms take six.
    assert_eq!(change(&in_exhibit(), [0; 3]), (-5, bit(MANY)));
    let big = Env {
        size: 300,
        ..in_exhibit()
    };
    assert_eq!(change(&big, [0; 3]), (0, 0));
    // 100 tiles for 7 adults round to 14, below 30.
    let census = Census {
        all_adults: 7,
        adults: 1,
        ..in_exhibit().census
    };
    assert_eq!(
        change(
            &Env {
                census,
                ..in_exhibit()
            },
            [0; 3]
        ),
        (-10, bit(CRAMPED))
    );
    assert_eq!(change(&big, [41, 0, 0]), (-1, bit(CROWDED)));
    assert_eq!(change(&big, [40, 0, 0]), (0, 0));
    // The direction away from the guests; no direction keeps the old one.
    let mut a = Animal {
        pressure: [50, 3, -2],
        ..animal()
    };
    fires(&mut a, SOCIAL, &k, &big);
    assert_eq!(a.crowd_direction, 7);
    let mut a = Animal {
        pressure: [50, 0, 0],
        crowd_direction: 3,
        ..animal()
    };
    fires(&mut a, SOCIAL, &k, &big);
    assert_eq!(a.crowd_direction, 3);
    // The bits follow the animal at every tick, the change only when the counter fires.
    let mut a = animal();
    run(&mut a, &k, &Class::default(), &few);
    assert_eq!((a.happiness_change, a.advice), (0, bit(FEW)));
    run(&mut a, &k, &Class::default(), &big);
    assert_eq!(a.advice, 0);
    // A room size of 0 (which crashes the original) leaves room for any number, a negative one
    // makes one room of the exhibit, and a huge number of animals per room is never reached.
    for (size, max, bits) in [(0, 2, 0), (-5, 2, bit(MANY)), (100, i32::MAX, 0)] {
        let k = Keys {
            habitat_size: size,
            number_max: max,
            ..k.clone()
        };
        let mut a = animal();
        fires(&mut a, SOCIAL, &k, &in_exhibit());
        assert_eq!(a.advice, bits, "{size} {max}");
    }
    // An animal whose counter ends during a show never checks again (issue 317).
    let mut a = Animal {
        in_show: true,
        ..animal()
    };
    fires(&mut a, SOCIAL, &k, &few);
    a.in_show = false;
    (0..100).for_each(|_| _ = run(&mut a, &k, &Class::default(), &few));
    assert!(a.counters[SOCIAL] < 0 && a.happiness_change == 0);
}

#[test]
fn an_enhanced_social_counter_restarts_during_a_show() {
    let k = Keys {
        habitat_size: 100,
        number_min: 3,
        number_max: 2,
        ..keys()
    };
    let few = Env {
        species: 2,
        fixes: true,
        ..in_exhibit()
    };
    let mut a = Animal {
        in_show: true,
        ..animal()
    };
    fires(&mut a, SOCIAL, &k, &few);
    // Restarted, without the changes of the show.
    assert!(a.counters[SOCIAL] >= 0 && a.happiness_change == 0);
    a.in_show = false;
    (0..100).for_each(|_| _ = run(&mut a, &k, &Class::default(), &few));
    assert!(a.counters[SOCIAL] >= 0 && a.happiness_change < 0);
}

#[test]
fn the_too_many_limit_is_rounded_to_single_precision() {
    // Size 7, habitat size 3, maximum 27: the limit is 62.999996, not 63 (animals 5.1).
    let k = Keys {
        habitat_size: 3,
        number_min: 0,
        number_max: 27,
        ..keys()
    };
    for (adults, many) in [(63, true), (62, false)] {
        let env = Env {
            size: 7,
            census: Census {
                adults,
                ..in_exhibit().census
            },
            ..in_exhibit()
        };
        let mut a = animal();
        fires(&mut a, SOCIAL, &k, &env);
        assert_eq!(a.advice >> MANY & 1 == 1, many, "{adults} adults");
    }
}

#[test]
fn the_other_checks_change_the_happiness_and_raise_the_flags() {
    let (k, env, class) = (keys(), in_exhibit(), Class::default());
    // A keeper's visit and mourning count once per tick.
    let mut a = Animal {
        keeper_visited: true,
        mourning: true,
        ..animal()
    };
    run(&mut a, &k, &class, &env);
    assert_eq!(a.happiness_change, 100 - 21);
    run(&mut a, &k, &class, &env);
    assert_eq!(a.happiness_change, 79);
    // The message below -60.
    for (happiness, said) in [(-61, vec![NOT_HAPPY]), (-60, vec![])] {
        let mut a = Animal {
            happiness,
            ..animal()
        };
        assert_eq!(fires(&mut a, MESSAGE, &k, &env), said);
    }
}

#[test]
fn a_crated_animal_and_an_egg_run_no_check_and_the_grounds_ask_for_an_exhibit() {
    let k = Keys {
        number_min: 3,
        ..keys()
    };
    let few = Env {
        species: 1,
        ..in_exhibit()
    };
    let grounds = Env {
        grounds: true,
        ..Env::default()
    };
    let mut crated = Animal {
        crated: true,
        advice: 0xff,
        ..animal()
    };
    fires(&mut crated, SOCIAL, &k, &few);
    assert_eq!((crated.advice, crated.happiness_change), (1 << 62, 0));
    let mut egg = Animal {
        egg: true,
        advice: 0xff,
        ..animal()
    };
    fires(&mut egg, SOCIAL, &k, &few);
    assert_eq!(egg.advice, 0);
    fires(&mut egg, SOCIAL, &k, &grounds);
    assert_eq!(egg.advice, 1 << 62);
    let mut a = Animal {
        advice: 1,
        ..animal()
    };
    run(&mut a, &k, &Class::default(), &grounds);
    assert_eq!(a.advice, 1 << 62, "on the grounds every other line goes");
    run(&mut a, &k, &Class::default(), &few);
    assert_eq!(a.advice >> 62, 0);
}

fn config(text: &str) -> Config {
    Config::parse(text.as_bytes()).unwrap()
}

#[test]
fn the_keys_come_from_the_subtype_then_the_default_then_the_plain_section_and_the_class_file() {
    let file = config(
        "[Characteristics/Integers]\ncCaptivityCheck=20\ncDeathChange=-20;\ncEnergyCheck=zebra\n",
    );
    let int = |key: &str, fallback| {
        let value = file.section("Characteristics/Integers").unwrap().get(key);
        value.and_then(to_int).unwrap_or(fallback)
    };
    let class = Class::read(&int);
    assert_eq!(
        (
            class.periods[CAPTIVITY],
            class.death_change,
            class.periods[ENERGY]
        ),
        (20, -20, 0)
    );
    let ty = EntityType {
        class: "animals",
        type_name: b"zebra".to_vec(),
        subtype: b"f".to_vec(),
        file: None,
        config: Some(Arc::new(config(
            "[Global]\nDefaultSubtype=m\n[f/Characteristics/Integers]\ncCaptivity=9\n\
             [m/Characteristics/Integers]\ncCaptivity=1\ncCrowd=2\n\
             [Characteristics/Integers]\ncCrowd=3\ncMaxHits=120\n",
        ))),
        name_id: 0,
        footprint: [1, 1, 1],
        height: 0,
    };
    let k = Keys::of(&ty, &class);
    assert_eq!((k.captivity, k.crowd, k.max_hits), (9, 2, 120));
    assert_eq!((k.keeper_arrives, k.number_max), (100, 10));
    assert_eq!(Class::default().periods[WATER], 30);
}

#[test]
fn the_keys_of_a_type_are_read_once_and_follow_the_class_and_the_subtype() {
    let file = Arc::new(config(
        "[f/Characteristics/Integers]\ncCrowd=9\n[Characteristics/Integers]\ncCrowd=3\n",
    ));
    let ty = |subtype: &[u8]| EntityType {
        class: "animals",
        type_name: b"zebra".to_vec(),
        subtype: subtype.to_vec(),
        file: None,
        config: Some(file.clone()),
        name_id: 0,
        footprint: [1, 1, 1],
        height: 0,
    };
    let (f, m) = (ty(b"f"), ty(b"m"));
    let read = KeysRead::default();
    let class = Class::default();
    for _ in 0..2 {
        assert_eq!(read.of(&f, &class), Keys::of(&f, &class));
        assert_eq!(read.of(&m, &class).crowd, 3);
    }
    assert_eq!(read.of(&f, &class).crowd, 9);
    let types = |r: &KeysRead| r.0.borrow().1.values().map(|t| t.1.len()).sum::<usize>();
    assert_eq!(types(&read), 2, "one entry for each subtype");
    let other = Class {
        death_chance: 7,
        ..Class::default()
    };
    assert_eq!(read.of(&f, &other).death_chance, 7);
    assert_eq!(types(&read), 1, "a new class reads the keys again");
    let none = EntityType {
        config: None,
        ..ty(b"f")
    };
    assert_eq!(read.of(&none, &class), Keys::of(&none, &class));
}

// Four zebras in two pens of 3 by 3 tiles: the ground of the first is grass, which the species
// likes, the ground of the other is of terrain type 2.
const SIZE: i32 = 8;

fn entity(class: &str, subtype: &str, (tx, ty): (i32, i32), rotation: u32, id: u32) -> Entity {
    Entity {
        class: class.to_string(),
        type_name: if class == "animals" { "zebra" } else { "" }.to_string(),
        subtype: subtype.to_string(),
        body_size: None,
        common: Some(Common {
            x: tx * 64 + 32,
            y: ty * 64 + 32,
            z: 0,
            rotation,
            id,
            name: String::new(),
            colors: Vec::new(),
            fence: None,
            ..Default::default()
        }),
    }
}

fn shape(e: &Entity) -> Option<Shape> {
    let gate = e.class == "gate";
    let unit = e.class == "animals";
    (gate || unit || e.class == "fences").then_some(Shape {
        kind: match () {
            _ if unit => Kind::Unit,
            _ if gate => Kind::Fixed,
            _ => Kind::Edge,
        },
        footprint: if gate { (2, 2) } else { (1, 1) },
        fence: !gate && !unit,
        wall: false,
        gate,
        gated: !gate && !unit,
        walkable: (gate, gate),
        forms: None,
        rubbleable: false,
        tank: TankKind::NONE,
    })
}

fn pens() -> World {
    pens_with(|n, x0| {
        [0, 1]
            .into_iter()
            .map(|i| {
                let id = 500 + 10 * n as u32 + i;
                entity("animals", "f", (x0 + i as i32, 2), 0, id)
            })
            .collect()
    })
}

/// The two pens with the animals `animals` makes for the pen `n` whose left column is `x0`.
fn pens_with(animals: impl Fn(usize, i32) -> Vec<Entity>) -> World {
    let mut entities = vec![entity("gate", "", (SIZE - 1, SIZE - 1), 2, 1)];
    for (n, x0) in [1, 5].into_iter().enumerate() {
        for i in 0..3 {
            for (at, d) in [
                ((x0 + i, 1), 0),
                ((x0 + i, 3), 4),
                ((x0, 1 + i), 6),
                ((x0 + 2, 1 + i), 2),
            ] {
                entities.push(entity("fences", "f", at, d, 100 + entities.len() as u32));
            }
        }
        entities.extend(animals(n, x0));
    }
    let tile = |x: i32| Tile {
        elevation: 0,
        shape: 0,
        terrain: if x >= 5 { 2 } else { 0 },
        edges: 0,
    };
    let zoo = Zoo {
        width: SIZE as u32,
        height: SIZE as u32,
        entrance: (SIZE as u32 - 1, SIZE as u32 - 1),
        id_counter: 10_000,
        tiles: (0..SIZE * SIZE).map(|t| tile(t % SIZE)).collect(),
        entities,
        ..Default::default()
    };
    World::new(zoo, shape)
}

fn zebras() -> Catalogue {
    // Neither starving nor falling ill: the pens are about the happiness.
    zebras_with("cHungryHealthChange=0\ncSickRandomChance=0", "")
}

/// The zebras with more keys (a key written twice keeps its first value) and more sections.
fn zebras_with(keys: &str, sections: &str) -> Catalogue {
    let mut cat = Catalogue::default();
    cat.push(EntityType {
        class: "animals",
        type_name: b"zebra".to_vec(),
        subtype: b"f".to_vec(),
        file: None,
        config: Some(Arc::new(config(&format!(
            "[f/Characteristics/Integers]\n{keys}\ncInitialHappiness=0\ncHabitatPreference=60\n\
                 cNumberAnimalsMin=2\ncHabitatSize=100\ncAnimalDensity=1\ncCaptivity=1\n\
                 [cCompatibleTerrain]\nv=0\nv=100\n{sections}"
        )))),
        name_id: 1,
        footprint: [1, 1, 1],
        height: 0,
    });
    cat
}

/// Ten minutes of 67 ms steps: the animals' log lines and the world's units.
fn ten_minutes() -> (Vec<String>, World) {
    let (mut world, cat) = (pens(), zebras());
    let mut sim = Sim::new(b"");
    sim.set_seed(1);
    sim.start_game(64, Clocks::default());
    let mut log = Vec::new();
    for _ in 0..600_000 / 67 {
        sim.step_in(&mut world, &cat, 67, |_, _, _| {});
        log.extend(world.units.take_animal_lines());
    }
    (log, world)
}

#[test]
fn animals_in_a_good_and_a_bad_exhibit_go_up_and_down_and_two_runs_agree() {
    let (log, world) = ten_minutes();
    // The grass pen rates 80 against a preference of 60, the other 50: +20 every third tick
    // and -10; both pay the captivity of 1 every fifth tick.
    let series = |id: u32| -> Vec<i32> {
        let from = format!("status {id} ");
        (log.iter())
            .filter_map(|l| l.strip_prefix(&from)?.split(' ').next()?.parse().ok())
            .collect()
    };
    let (good, bad) = (series(500), series(510));
    assert_eq!(good.len(), 600, "one line per second");
    assert_eq!(good[..8], [0, -1, 19, 19, 19, 39, 38, 38]);
    assert_eq!(bad[..8], [0, -1, -11, -11, -11, -21, -22, -22]);
    assert_eq!((good[17], bad[29]), (100, -100));
    assert_eq!(
        (good[599], series(501)[599], series(511)[599]),
        (100, 99, -100)
    );
    let (again, other) = ten_minutes();
    assert!(log == again && world.units.hash() == other.units.hash());
}

/// The record of a loaded animal: the values of the example, a few counters, the rest not stored.
fn record() -> AnimalRecord {
    let mut counters = [None; COUNTERS];
    counters[CAPTIVITY] = Some(6);
    counters[HABITAT] = Some(15);
    AnimalRecord {
        happiness: 38,
        hunger: 7,
        health: 250,
        energy: 15,
        dung: 3,
        female: true,
        counters,
        ..AnimalRecord::default()
    }
}

#[test]
fn a_loaded_animal_keeps_its_record_and_draws_nothing_at_its_turn() {
    let cat = zebras();
    let start = |loaded: bool| {
        let mut world = pens();
        if loaded {
            for e in &mut world.zoo.entities {
                if e.class == "animals" {
                    e.common.as_mut().unwrap().animal = Some(Box::new(record()));
                }
            }
        }
        let mut sim = Sim::new(b"");
        sim.set_seed(1);
        sim.start_game(64, Clocks::default());
        (sim, world)
    };
    let (mut sim, mut world) = start(true);
    let mut check = sim.rng.clone();
    sim.load(&mut world, &cat);
    // Four animals of a known sex: sixteen draws each, at the load, and they are started.
    (0..64).for_each(|_| _ = check.rand());
    assert_eq!(sim.rng, check);
    let Part::Animal(a) = &world.units.get(510).unwrap().part else {
        panic!("not an animal");
    };
    assert!(world.units.get(510).unwrap().started);
    let drawn = a.counters[SOCIAL];
    assert!((0..world.units.class.periods[SOCIAL]).contains(&drawn));
    assert_eq!(
        (a.happiness, a.hunger, a.energy, a.health, a.dung),
        (38, 7, 15, 250, 3)
    );
    assert_eq!((a.counters[CAPTIVITY], a.counters[HABITAT]), (6, 15));
    // The first step draws what it would draw without the animals' creation.
    sim.step_in(&mut world, &cat, 67, |_, _, _| {});
    let (mut other, mut fresh) = start(false);
    other.step_in(&mut fresh, &cat, 67, |_, _, _| {});
    assert_eq!(sim.rng, other.rng, "no draw at the first turn");
}

#[test]
fn an_animal_marked_boxed_is_crated_at_its_first_turn_and_the_others_are_not() {
    let cat = zebras();
    let mut world = pens();
    let mut sim = Sim::new(b"");
    sim.set_seed(1);
    sim.start_game(64, Clocks::default());
    world.units.get_mut(510).unwrap().boxed = true;
    sim.step_in(&mut world, &cat, 67, |_, _, _| {});
    let crated = |world: &World, id| match &world.units.get(id).unwrap().part {
        Part::Animal(a) => a.crated,
        _ => panic!("not an animal"),
    };
    assert!(world.units.get(510).unwrap().started);
    assert!(crated(&world, 510));
    assert!(!crated(&world, 511));
    assert!(!world.units.get(510).unwrap().boxed, "the mark is used up");
}

/// One run of the checks of an animal on a fresh generator, with the generator it leaves.
fn once(a: &mut Animal, k: &Keys, class: &Class, env: &Env) -> (Out, Rng) {
    let mut rng = Rng::default();
    (super::run(a, k, class, env, &mut rng), rng)
}

#[test]
fn a_negative_period_draws_a_remainder_and_never_fires() {
    let mut class = Class::default();
    class.periods[HABITAT] = -3;
    class.periods[BORED] = i32::MIN;
    let mut rng = Rng::default();
    let a = Animal::create(&keys(), &class, "f", &mut rng);
    assert!(drew(&rng, 16));
    assert!((0..3).contains(&a.counters[HABITAT]) && a.counters[BORED] >= 0);
    // A new animal serves no need (shows 32.1 point 1).
    assert_eq!(a.need, crate::guest::NO_NEED);
    let mut c = 0;
    assert!(fire(&mut c, -3) && c == -4);
    assert!(!(0..9).any(|_| fire(&mut c, -3)));
}

#[test]
fn captivity_draws_twice_below_the_threshold_and_tramples_only_bare_grass() {
    let k = Keys {
        dirt_chance: 100,
        ..keys()
    };
    let class = Class {
        ui_threshold: 75,
        dirt_chance_chance: 100,
        ..Class::default()
    };
    let grass = Env {
        grass: true,
        ..in_exhibit()
    };
    let go = |happiness, k: &Keys, class: &Class, env: &Env| {
        let mut a = Animal {
            happiness,
            ..animal()
        };
        a.counters[CAPTIVITY] = 0;
        let (out, rng) = once(&mut a, k, class, env);
        (out.trample, rng)
    };
    // The threshold is 2 * 75 - 201 = -51.
    let (trample, rng) = go(-51, &k, &class, &grass);
    assert!(trample && drew(&rng, 2));
    let (trample, rng) = go(-50, &k, &class, &grass);
    assert!(!trample && drew(&rng, 0));
    // Not bare grass: the draws are made all the same.
    let (trample, rng) = go(-100, &k, &class, &in_exhibit());
    assert!(!trample && drew(&rng, 2));
    // No dirt chance in the species: no draw. A first draw that fails: one draw.
    let none = Keys {
        dirt_chance: 0,
        ..k.clone()
    };
    assert!(drew(&go(-100, &none, &class, &grass).1, 0));
    let shy = Class {
        dirt_chance_chance: 0,
        ..class.clone()
    };
    let (trample, rng) = go(-100, &k, &shy, &grass);
    assert!(!trample && drew(&rng, 1));
    // The first draw is compared with the class chance, the second with the species'.
    for seed in 0..40 {
        let (mut rng, mut check) = (Rng::default(), Rng::default());
        rng.seed(seed);
        check.seed(seed);
        let (d1, d2) = (check.rand() % 100, check.rand() % 100);
        let class = Class {
            dirt_chance_chance: 40,
            ..class.clone()
        };
        let k = Keys {
            dirt_chance: 30,
            ..k.clone()
        };
        let mut a = Animal {
            happiness: -100,
            ..animal()
        };
        a.counters[CAPTIVITY] = 0;
        let out = super::run(&mut a, &k, &class, &grass, &mut rng);
        assert_eq!(out.trample, d1 < 40 && d2 < 30, "seed {seed}");
        assert!(drew_since(&rng, seed, if d1 < 40 { 2 } else { 1 }));
    }
}

/// Whether `rng` has drawn exactly `n` numbers since it was seeded with `seed`.
fn drew_since(rng: &Rng, seed: u32, n: usize) -> bool {
    let mut check = Rng::default();
    check.seed(seed);
    (0..n).for_each(|_| _ = check.rand());
    *rng == check
}

#[test]
fn the_rampage_draws_are_made_at_or_below_the_threshold_and_not_in_a_show() {
    let k = Keys {
        rampage_threshold: -10,
        rampage_chance: 100,
        rampage_min: 2,
        rampage_max: 5,
        ..keys()
    };
    let class = Class::default();
    let go = |happiness, k: &Keys, show: bool| {
        let mut a = Animal {
            happiness,
            in_show: show,
            ..animal()
        };
        a.counters[ESCAPE] = 0;
        let (_, rng) = once(&mut a, k, &class, &in_exhibit());
        (a, rng)
    };
    let (a, rng) = go(-10, &k, false);
    assert!(drew(&rng, 2) && a.counters[ESCAPE] == class.periods[ESCAPE] - 1);
    assert!(a.rampaging && (0..=3).contains(&a.rampage));
    assert!(drew(&go(-9, &k, false).1, 0));
    // A missing chance or minimum time, or a minimum below 1, draws nothing at any happiness.
    for k in [
        Keys {
            rampage_chance: 0,
            ..k.clone()
        },
        Keys {
            rampage_chance: -4,
            ..k.clone()
        },
        Keys {
            rampage_min: 0,
            ..k.clone()
        },
        Keys {
            rampage_min: -3,
            ..k.clone()
        },
    ] {
        let (a, rng) = go(-100, &k, false);
        assert!(drew(&rng, 0) && !a.rampaging);
    }
    // The defaults draw nothing; so does a maximum below the minimum after the first draw.
    assert!(drew(&go(-100, &keys(), false).1, 0));
    let short = Keys {
        rampage_max: 1,
        ..k.clone()
    };
    let (a, rng) = go(-100, &short, false);
    assert!(drew(&rng, 1) && !a.rampaging && a.rampage == 0);
    let (a, rng) = go(-100, &k, true);
    assert!(
        drew(&rng, 0) && a.counters[ESCAPE] == 0,
        "nothing runs in a show"
    );
    // One draw against the percent, a second only on success.
    for seed in 0..40 {
        let k = Keys {
            rampage_chance: 50,
            ..k.clone()
        };
        let mut rng = Rng::default();
        rng.seed(seed);
        let mut a = Animal {
            happiness: -100,
            ..animal()
        };
        super::run(&mut a, &k, &class, &in_exhibit(), &mut rng);
        let started = first(seed) % 100 < 50;
        assert_eq!(a.rampaging, started);
        assert!(drew_since(&rng, seed, if started { 2 } else { 1 }));
    }
}

#[test]
fn a_rampage_draws_nothing_while_it_lasts() {
    let k = Keys {
        rampage_threshold: -10,
        rampage_chance: 100,
        rampage_min: 1,
        rampage_max: 3,
        ..keys()
    };
    let class = Class::default();
    let (env, mut rng) = (in_exhibit(), Rng::default());
    // A rampage of 0 to 2 more checks: the counter goes up by 1 at each check and the flag
    // drops (counter 0) when it is above the maximum of 3.
    let mut a = Animal {
        happiness: -50,
        rampaging: true,
        rampage: 1,
        ..animal()
    };
    let seen: Vec<(bool, i32)> = (0..4)
        .map(|_| {
            super::run(&mut a, &k, &class, &env, &mut rng);
            (a.rampaging, a.rampage)
        })
        .collect();
    assert_eq!(seen[..3], [(true, 2), (true, 3), (false, 0)]);
    assert!(
        drew(&rng, 2),
        "no draw until the flag dropped, then the two that start it again"
    );
    assert!(a.rampaging);
    // Happiness above the threshold ends it at the next check, still without a draw.
    let mut rng = Rng::default();
    let mut a = Animal {
        happiness: -9,
        rampaging: true,
        rampage: 1,
        ..animal()
    };
    super::run(&mut a, &k, &class, &env, &mut rng);
    assert!(drew(&rng, 0) && !a.rampaging && a.rampage == 0);
    // While it lasts the bored check returns before its draw.
    let k = Keys { drink: 10, ..k };
    let mut a = Animal {
        happiness: -50,
        rampaging: true,
        rampage: 0,
        ..animal()
    };
    a.counters[BORED] = 0;
    let mut rng = Rng::default();
    super::run(&mut a, &k, &class, &env, &mut rng);
    assert!(drew(&rng, 0) && !a.thirsty && a.counters[BORED] == class.periods[BORED] - 1);
}

#[test]
fn a_loaded_animal_keeps_the_breath_of_its_record() {
    let cat = zebras();
    let breath = |saved: Option<i32>| {
        let mut world = pens();
        for e in &mut world.zoo.entities {
            if e.class == "animals" {
                e.common.as_mut().unwrap().animal = Some(Box::new(AnimalRecord {
                    breath: saved,
                    ..record()
                }));
            }
        }
        let mut sim = Sim::new(b"");
        sim.set_seed(1);
        sim.start_game(64, Clocks::default());
        sim.load(&mut world, &cat);
        let Part::Animal(a) = &world.units.get(500).unwrap().part else {
            panic!("not an animal");
        };
        a.breath
    };
    // Saved as is (not cut to 0..100); a record without it (before version 87) keeps 0.
    assert_eq!(
        (breath(Some(20)), breath(Some(250)), breath(None)),
        (20, 250, 0)
    );
}

#[test]
fn a_loaded_animal_keeps_its_thirst_and_its_rampage() {
    let cat = zebras_with(
        "cRampageChance=100\ncRampageTimeMin=1\ncRampageTimeMax=20\ncRampageThreshold=50",
        "",
    );
    let mut world = pens();
    for e in &mut world.zoo.entities {
        if e.class == "animals" {
            e.common.as_mut().unwrap().animal = Some(Box::new(AnimalRecord {
                thirsty: true,
                rampaging: true,
                rampage: 12,
                happiness: 20,
                ..record()
            }));
        }
    }
    let mut sim = Sim::new(b"");
    sim.set_seed(1);
    sim.start_game(64, Clocks::default());
    sim.load(&mut world, &cat);
    let Part::Animal(a) = &world.units.get(500).unwrap().part else {
        panic!("not an animal");
    };
    assert_eq!((a.thirsty, a.rampaging, a.rampage), (true, true, 12));
    // Its first checks draw no rampage number: the generator ends where a pen of animals
    // that never rampage leaves it.
    let after = |cat: &Catalogue, saved: bool| {
        let mut world = pens();
        for e in &mut world.zoo.entities {
            if e.class == "animals" {
                e.common.as_mut().unwrap().animal = Some(Box::new(AnimalRecord {
                    thirsty: saved,
                    rampaging: saved,
                    rampage: 12,
                    happiness: 20,
                    ..record()
                }));
            }
        }
        let mut sim = Sim::new(b"");
        sim.set_seed(1);
        sim.start_game(64, Clocks::default());
        sim.load(&mut world, cat);
        for _ in 0..40 {
            sim.step_in(&mut world, cat, 67, |_, _, _| {});
        }
        sim.rng.clone()
    };
    assert_eq!(after(&cat, true), after(&zebras(), true));
}

#[test]
fn a_reset_keeps_the_zap_counter() {
    let (k, env) = (keys(), in_exhibit());
    let class = Class {
        reset_interval: 1,
        ..Class::default()
    };
    let mut rng = Rng::default();
    let mut a = Animal::create(&k, &class, "f", &mut rng);
    a.zap = 3;
    a.rampaging = true;
    a.rampage = 4;
    super::run(&mut a, &k, &class, &env, &mut rng);
    assert_eq!(a.zap, 2, "the counter ran down across the reset");
    assert!(!a.rampaging && a.rampage == 0 && a.reset == 1);
}

/// The first number a generator seeded with `seed` gives.
fn first(seed: u32) -> u32 {
    let mut rng = Rng::default();
    rng.seed(seed);
    rng.rand()
}

#[test]
fn the_bored_check_draws_once_and_a_drink_raises_the_thirst_flag() {
    let k = Keys {
        drink: 10,
        chase: 10,
        ..keys()
    };
    let class = Class::default();
    let go = |a: &mut Animal, k: &Keys, env: &Env, seed| {
        a.counters[BORED] = 0;
        a.advice = 1 << STIMULATION;
        let mut rng = Rng::default();
        rng.seed(seed);
        super::run(a, k, &class, env, &mut rng);
        rng
    };
    for seed in 0..40 {
        let mut a = animal();
        let rng = go(&mut a, &k, &in_exhibit(), seed);
        let r = first(seed) as i32 % 20 + 1;
        assert!(
            drew_since(&rng, seed, 1) && a.thirsty == (r <= 10),
            "seed {seed}"
        );
        assert_eq!(a.advice, 0, "bit 6 is cleared when the counter fires");
        assert_eq!(a.counters[BORED], class.periods[BORED] - 1);
    }
    // Alone, the play chance is 0: the drink is the only choice, and nothing is drawn with none.
    let alone = Env {
        census: Census {
            species: 1,
            ..in_exhibit().census
        },
        ..in_exhibit()
    };
    let only_drink = Keys {
        drink: 5,
        ..k.clone()
    };
    let mut a = animal();
    assert!(drew_since(&go(&mut a, &only_drink, &alone, 7), 7, 1) && a.thirsty);
    let mut a = animal();
    assert!(drew_since(&go(&mut a, &k, &alone, 7), 7, 1) || !a.thirsty);
    let only_play = Keys {
        drink: 0,
        ..k.clone()
    };
    let mut a = animal();
    assert!(drew_since(&go(&mut a, &only_play, &alone, 7), 7, 0) && !a.thirsty);
    // Water, a full stomach, a tired, sick or busy animal: no draw, or no thirst.
    let wet = Env {
        wet: true,
        ..in_exhibit()
    };
    let mut a = animal();
    assert!(drew_since(&go(&mut a, &k, &wet, 3), 3, 1) && !a.thirsty);
    for tired in [
        Animal {
            energy: 70,
            ..animal()
        },
        Animal {
            hunger: 100,
            ..animal()
        },
        Animal {
            at_minimum_health: true,
            ..animal()
        },
        Animal {
            thirsty: true,
            ..animal()
        },
    ] {
        let mut a = tired;
        let rng = go(&mut a, &k, &in_exhibit(), 3);
        assert!(drew_since(&rng, 3, 0), "{a:?}");
        assert_eq!(a.advice, 0);
    }
    let mut a = Animal {
        energy: 69,
        hunger: 99,
        ..animal()
    };
    assert!(drew_since(&go(&mut a, &k, &in_exhibit(), 3), 3, 1));
    // An egg or an animal in a show: the counter waits.
    let mut a = Animal {
        in_show: true,
        ..animal()
    };
    go(&mut a, &k, &in_exhibit(), 3);
    assert_eq!(a.counters[BORED], 0);
}

#[test]
fn another_animal_that_is_very_unhappy_angers_the_animal_at_the_other_check() {
    let (k, class) = (keys(), Class::default());
    let upset = Env {
        census: Census {
            unhappy: 1,
            ..in_exhibit().census
        },
        ..in_exhibit()
    };
    let go = |k: &Keys, env: &Env| {
        let mut a = Animal {
            advice: 1 << ANGRY,
            ..animal()
        };
        run(&mut a, k, &class, env);
        a.counters[OTHER] = 0;
        run(&mut a, k, &class, env);
        (a.happiness_change, a.advice, a.important)
    };
    assert_eq!(go(&k, &upset), (-30, 1 << ANGRY, 1 << ANGRY));
    let mild = Keys {
        other_angry: -9,
        ..k.clone()
    };
    assert_eq!(go(&mild, &upset), (-9, 1 << ANGRY, 0));
    let calm = Keys {
        other_angry: 0,
        ..k.clone()
    };
    assert_eq!(go(&calm, &upset), (0, 0, 0));
    assert_eq!(go(&k, &in_exhibit()), (0, 0, 0));
    assert_eq!(
        go(
            &k,
            &Env {
                exhibit: false,
                ..upset
            }
        ),
        (0, 0, 0)
    );
}

#[test]
fn the_zap_counter_fires_below_1_and_draws_only_for_an_animal_with_a_chance_and_free() {
    let class = Class::default();
    let k = Keys {
        test_fence: 50,
        ..keys()
    };
    let (mut a, env) = (animal(), in_exhibit());
    let (_, rng) = once(&mut a, &k, &class, &env);
    assert!(
        drew(&rng, 1) && a.zap == class.zap - 1,
        "it acts at the first tick"
    );
    let mut rng = Rng::default();
    for _ in 0..class.zap {
        super::run(&mut a, &k, &class, &env, &mut rng);
    }
    assert!(drew(&rng, 1), "then every {} ticks", class.zap);
    // A negative counter fires every tick; a chance of 0 or a thirsty animal draws nothing.
    for (k, a) in [
        (keys(), animal()),
        (
            k.clone(),
            Animal {
                thirsty: true,
                ..animal()
            },
        ),
        (
            k.clone(),
            Animal {
                in_show: true,
                ..animal()
            },
        ),
    ] {
        let mut a = a;
        assert!(drew(&once(&mut a, &k, &class, &env).1, 0));
    }
    let mut a = Animal {
        zap: -7,
        ..animal()
    };
    assert!(drew(&once(&mut a, &k, &class, &env).1, 1));
    let off = Class { zap: 0, ..class };
    let mut a = animal();
    let mut rng = Rng::default();
    (0..3).for_each(|_| _ = super::run(&mut a, &k, &off, &env, &mut rng));
    assert!(drew(&rng, 3), "a period of 0 fires at every tick");
}

#[test]
fn the_checks_draw_in_the_original_order() {
    // Rampage (1 draw: the times are the wrong way round), captivity (2), bored (1), zap (1,
    // unless the bored check made it busy).
    let k = Keys {
        rampage_threshold: 0,
        rampage_chance: 100,
        rampage_min: 2,
        rampage_max: 1,
        dirt_chance: 100,
        drink: 10,
        chase: 10,
        test_fence: 100,
        ..keys()
    };
    let class = Class {
        ui_threshold: 75,
        dirt_chance_chance: 100,
        ..Class::default()
    };
    let env = Env {
        grass: true,
        ..in_exhibit()
    };
    for seed in 0..30 {
        let mut a = Animal {
            happiness: -60,
            ..animal()
        };
        a.counters[CAPTIVITY] = 0;
        a.counters[BORED] = 0;
        let mut rng = Rng::default();
        rng.seed(seed);
        let out = super::run(&mut a, &k, &class, &env, &mut rng);
        assert!(out.trample);
        // The bored check read the fourth number; a thirsty animal is busy and does not zap.
        let mut check = Rng::default();
        check.seed(seed);
        let fourth = (0..4).map(|_| check.rand()).last().unwrap() as i32;
        assert_eq!(a.thirsty, fourth % 20 < 10, "seed {seed}");
        assert!(
            drew_since(&rng, seed, if a.thirsty { 4 } else { 5 }),
            "seed {seed}"
        );
    }
}

#[test]
fn the_reset_interval_runs_the_creation_again_when_it_ends() {
    let (k, env) = (keys(), in_exhibit());
    let class = Class {
        reset_interval: 3,
        ..Class::default()
    };
    let mut rng = Rng::default();
    let mut a = Animal::create(&k, &class, "f", &mut rng);
    assert_eq!(a.reset, 3);
    let before = rng.clone();
    a.happiness = 10;
    a.thirsty = true;
    for left in [2, 1] {
        super::run(&mut a, &k, &class, &env, &mut rng);
        assert_eq!(
            (a.reset, a.happiness, rng.clone()),
            (left, 10, before.clone())
        );
    }
    super::run(&mut a, &k, &class, &env, &mut rng);
    assert_eq!((a.reset, a.happiness, a.thirsty), (3, 60, false));
    let mut check = before;
    (0..16).for_each(|_| _ = check.rand());
    assert_eq!(rng, check, "sixteen draws, none else");
    // A young animal draws its sex again.
    let young = Env {
        young: true,
        ..env.clone()
    };
    let mut a = Animal {
        reset: 1,
        ..animal()
    };
    let mut rng = Rng::default();
    super::run(&mut a, &k, &class, &young, &mut rng);
    // The new counters may fire at once and draw for their checks.
    assert!((17..20).any(|n| drew(&rng, n)));
    // 0 never resets, and a huge interval does not either; 1 resets at every tick.
    for (interval, resets) in [(0, 0), (i32::MAX, 0), (1, 5)] {
        // Checks that fire draw too: their periods are long.
        let class = Class {
            reset_interval: interval,
            periods: [30_000; COUNTERS],
            ..Class::default()
        };
        let mut rng = Rng::default();
        let mut a = Animal::create(&k, &class, "f", &mut rng);
        let start = rng.clone();
        (0..5).for_each(|_| _ = super::run(&mut a, &k, &class, &env, &mut rng));
        let mut check = start;
        (0..16 * resets).for_each(|_| _ = check.rand());
        assert_eq!(rng, check, "interval {interval}");
    }
}

#[test]
fn the_end_of_the_checks_asks_for_the_ambient_choice_unless_none_ran() {
    let (k, class, env) = (keys(), Class::default(), in_exhibit());
    let mut a = animal();
    run(&mut a, &k, &class, &env);
    assert!(a.ambient);
    for stopped in [
        Animal {
            crated: true,
            ..animal()
        },
        Animal {
            egg: true,
            ..animal()
        },
        Animal {
            dying: true,
            ..animal()
        },
    ] {
        let mut a = stopped;
        run(&mut a, &k, &class, &env);
        assert!(!a.ambient);
    }
}

#[test]
fn the_new_keys_read_their_defaults_and_the_dirt_chance_falls_back_to_the_class() {
    let class = Class::default();
    assert_eq!(
        (
            class.zap,
            class.ui_threshold,
            class.dirt_chance_chance,
            class.dirt_chance
        ),
        (5, 50, 50, 10)
    );
    let k = keys();
    assert_eq!(
        (
            k.energy_threshold,
            k.hunger_threshold,
            k.drink,
            k.chase,
            k.other_angry,
            k.dirt_chance
        ),
        (70, 100, 0, 0, -30, 10)
    );
    let file = config("[Characteristics/Integers]\ncUIThreshold=75\ncDirtChance=5\ncZapCheck=0\n");
    let int = |key: &str, fallback| {
        let value = file.section("Characteristics/Integers").unwrap().get(key);
        value.and_then(to_int).unwrap_or(fallback)
    };
    let class = Class::read(&int);
    assert_eq!(
        (class.ui_threshold, class.dirt_chance, class.zap),
        (75, 5, 0)
    );
    assert_eq!(Keys::read(&|_, f| f, &class).dirt_chance, 5);
    assert_eq!(
        Keys::read(&|k, f| if k == "cDirtChance" { 0 } else { f }, &class).dirt_chance,
        0
    );
}

/// Runs `world` for `ms` milliseconds of 67 ms steps from seed 1 (the class keys of its units
/// are used as they are); the log lines of the animals and the simulation.
fn steps(world: &mut World, cat: &Catalogue, ms: u32) -> (Vec<String>, Sim) {
    let mut sim = Sim::new(b"");
    sim.set_seed(1);
    sim.start_game(64, Clocks::default());
    sim.load(world, cat);
    let mut log = Vec::new();
    for _ in 0..ms / 67 {
        sim.step_in(world, cat, 67, |_, _, _| {});
        log.extend(world.units.take_animal_lines());
    }
    (log, sim)
}

fn advice(world: &World, id: u32) -> u64 {
    let Part::Animal(a) = &world.units.get(id).unwrap().part else {
        panic!("not an animal");
    };
    a.advice
}

#[test]
fn a_herd_below_the_threshold_tramples_the_grass_it_stands_on() {
    // The grass pen rates 80 against a preference of 100: the zebras lose 10 every third tick
    // and reach -51 within a minute; each captivity tick then tramples the tile under a zebra.
    let cat = zebras_with("cHabitatPreference=100\ncDirtChance=100", "");
    let run = || {
        let mut world = pens();
        world.units.class = Class {
            ui_threshold: 75,
            dirt_chance_chance: 100,
            ..Class::default()
        };
        let (log, sim) = steps(&mut world, &cat, 300_000);
        (log, world, sim)
    };
    let (log, world, sim) = run();
    let trampled: Vec<usize> = (0..world.zoo.tiles.len())
        .filter(|&t| world.zoo.tiles[t].terrain == 16)
        .collect();
    // The zebras 500 and 501 stand on tiles (1, 2) and (2, 2) of the grass pen.
    assert_eq!(trampled, [2 * 8 + 1, 2 * 8 + 2]);
    let lines: Vec<&String> = log.iter().filter(|l| l.starts_with("trample ")).collect();
    assert!(lines.iter().any(|l| l.starts_with("trample 500 1,2")) && lines.len() >= 2);
    assert!(
        lines.iter().all(|l| !l.starts_with("trample 51")),
        "the bare pen is not grass"
    );
    // Once the exhibit is rated again, the ground it has left is worth less.
    let pen = world.exhibits().region(2 * 8 + 1).unwrap();
    assert!(
        world
            .exhibits()
            .get(pen)
            .unwrap()
            .rating
            .records
            .iter()
            .all(|r| r.terrain < 100.0)
    );
    // A second run agrees, and so does the state hash.
    let (again, other, sim2) = run();
    let money = crate::money::Money::default();
    assert!(
        log == again
            && crate::sim::hash::state(&sim, &world, &money)
                == crate::sim::hash::state(&sim2, &other, &money)
    );
}

#[test]
fn a_dung_pile_put_down_by_an_animal_marks_no_exhibit_dirty() {
    let (mut world, mut cat) = (pens(), zebras());
    cat.push(EntityType {
        class: "objects",
        type_name: b"other".to_vec(),
        subtype: b"poo".to_vec(),
        file: None,
        config: None,
        name_id: 2,
        footprint: [1, 1, 1],
        height: 0,
    });
    let x = world.exhibits().list()[0].id;
    crate::exhibit::rating::refresh(&mut world, &cat, x, &mut || 0);
    assert!(!world.exhibits().get(x).unwrap().rating.dirty);
    let (at, mut rng) = (world.find(500).unwrap(), Rng::default());
    assert!(dirt::put_down(&mut world, &cat, &mut rng, 500, at, &keys()));
    assert!(world.zoo.entities.iter().any(|e| e.subtype == "poo"));
    assert!(!world.exhibits().get(x).unwrap().rating.dirty);
    // Any other placement on the tile still marks it.
    let poo = cat.find("objects", b"other", b"poo").unwrap();
    assert!(dirt::put(
        &mut world,
        poo,
        ("objects", "other", "poo"),
        (2, 2),
        0,
        0
    ));
    assert!(world.exhibits().get(x).unwrap().rating.dirty);
}

#[test]
fn trampled_ground_marks_no_exhibit_dirty() {
    let (mut world, cat) = (pens(), zebras());
    let x = world.exhibits().list()[0].id;
    crate::exhibit::rating::refresh(&mut world, &cat, x, &mut || 0);
    assert!(!world.exhibits().get(x).unwrap().rating.dirty);
    trample(&mut world, (1, 2), 16, 500);
    assert_eq!(world.zoo.tiles[2 * 8 + 1].terrain, 16);
    assert!(!world.exhibits().get(x).unwrap().rating.dirty);
    // A terrain change still marks it.
    world.set_tile(1, 2, 0, 0, 0);
    assert!(world.exhibits().get(x).unwrap().rating.dirty);
}

#[test]
fn a_species_that_does_not_trample_leaves_the_grass_alone() {
    let cat = zebras_with("cDirtChance=0\ncHabitatPreference=100", "");
    let mut world = pens();
    world.units.class.ui_threshold = 75;
    let (log, _) = steps(&mut world, &cat, 200_000);
    assert!(log.iter().all(|l| !l.starts_with("trample ")));
    assert!(world.zoo.tiles.iter().all(|t| t.terrain != 16));
}

#[test]
fn the_social_counts_take_in_the_amphibious_neighbours() {
    // Each pen holds two adult zebras; with a limit of 3 per room of 100 tiles a pen alone is
    // not too full, but linked to the other it counts four adults.
    let cat = zebras_with("cNumberAnimalsMax=3", "");
    let advice_of = |linked: bool| {
        let mut world = pens();
        let ids: Vec<u32> = world.exhibits().list().iter().map(|e| e.id).collect();
        assert_eq!(ids.len(), 2);
        if linked {
            world.exhibits_mut().list_mut()[0].amphibious = vec![ids[1]];
        }
        steps(&mut world, &cat, 5_000);
        advice(&world, 500) >> MANY & 1
    };
    assert_eq!((advice_of(false), advice_of(true)), (0, 1));
}

#[test]
fn the_census_counts_species_in_the_exhibit_and_adults_around_it() {
    let mut world = pens();
    let ids: Vec<u32> = world.exhibits().list().iter().map(|e| e.id).collect();
    // The census reads the stored lists, which a recomputation fills.
    let cat = zebras();
    assert_eq!(census(&world, ids[0], &ids, "zebra").all_adults, 0);
    ids.iter()
        .for_each(|&n| rating::refresh(&mut world, &cat, n, &mut || 0));
    let alone = census(&world, ids[0], &ids[..1], "zebra");
    // The subtype `f` is an adult.
    assert_eq!(
        alone,
        Census {
            species: 2,
            adults: 2,
            all_adults: 2,
            unhappy: 0,
        }
    );
    let both = census(&world, ids[0], &ids, "zebra");
    assert_eq!((both.species, both.adults, both.all_adults), (2, 4, 4));
    assert_eq!(census(&world, ids[0], &ids, "lion").adults, 0);
}

#[test]
fn the_exhibit_mourns_from_its_stored_list_recomputed_first() {
    let mut world = pens();
    let cat = zebras();
    let ids: Vec<u32> = world.exhibits().list().iter().map(|e| e.id).collect();
    let mourning = |world: &World, id| match &world.units.get(id).unwrap().part {
        Part::Animal(a) => a.mourning,
        _ => false,
    };
    let (events, mut removals, mut rng) =
        (crate::sim::Events::default(), Vec::new(), Rng::default());
    let mut ctx = Ctx {
        rng: &mut rng,
        events: &events,
        removals: &mut removals,
        step: 67,
        cat: &cat,
    };
    // A dirty exhibit is recomputed first: all its animals mourn, the other pen's do not.
    assert!(world.exhibits().get(ids[0]).unwrap().rating.dirty);
    dirt::mourn(&mut world, &mut ctx, ids[0]);
    assert!(!world.exhibits().get(ids[0]).unwrap().rating.dirty);
    assert_eq!(
        [500, 501, 510, 511].map(|id| mourning(&world, id)),
        [true, true, false, false]
    );
    // Only the animals of the stored list mourn.
    let e = world.exhibits_mut().get_mut(ids[1]).unwrap();
    e.rating.dirty = false;
    e.rating.animals = vec![511];
    dirt::mourn(&mut world, &mut ctx, ids[1]);
    assert_eq!([510, 511].map(|id| mourning(&world, id)), [false, true]);
}

/// The exhibit reads of a tick of checks, with the bites the meal held at each.
fn reads(a: &mut Animal, k: &Keys, env: &Env) -> Vec<(Read, i32)> {
    let mut seen = Vec::new();
    let mut read =
        |r: Read, _: &Animal, m: &Meal, _: &mut Env, _: &mut Rng| seen.push((r, m.bites));
    let mut env = env.clone();
    let (class, mut rng) = (Class::default(), Rng::default());
    run_read(
        a,
        k,
        &class,
        &mut env,
        &mut rng,
        &mut |_, _| false,
        &mut read,
    );
    seen
}

#[test]
fn the_exhibit_is_read_at_the_social_check_after_the_bite_and_not_for_an_egg_a_crate_or_a_dying_animal()
 {
    let k = Keys { bite: 5, ..keys() };
    let env = Env {
        meal: Meal {
            left: 20,
            in_set: true,
            has_set: true,
            ..Meal::default()
        },
        ..in_exhibit()
    };
    // The social check reads at every tick, with the bite of the tick made.
    let mut eating = Animal {
        eating: true,
        hunger: 50,
        ..animal()
    };
    assert_eq!(reads(&mut eating, &k, &env), [(Read::Exhibit, 5)]);
    // The health check reads after the bite, the reproduction check before it.
    let mut due = Animal {
        eating: true,
        hunger: 50,
        ..animal()
    };
    (due.counters[HEALTH], due.counters[REPRODUCTION]) = (0, 0);
    let adult = Env {
        adult: true,
        ..env.clone()
    };
    let seen = reads(&mut due, &k, &adult);
    assert_eq!(
        seen,
        [(Read::Mates, 0), (Read::Sick, 5), (Read::Exhibit, 5)]
    );
    for (name, a) in [
        (
            "egg",
            Animal {
                egg: true,
                ..animal()
            },
        ),
        (
            "crate",
            Animal {
                crated: true,
                ..animal()
            },
        ),
        (
            "dying",
            Animal {
                dying: true,
                ..animal()
            },
        ),
    ] {
        let mut a = a;
        a.counters = [0; COUNTERS];
        assert!(reads(&mut a, &k, &adult).is_empty(), "{name}");
    }
}

#[test]
fn a_bite_that_empties_the_pile_recomputes_the_exhibit_inside_the_bite() {
    let k = Keys { bite: 5, ..keys() };
    let env = |left| Env {
        meal: Meal {
            left,
            in_set: true,
            has_set: true,
            ..Meal::default()
        },
        ..in_exhibit()
    };
    let eater = || {
        let mut a = Animal {
            eating: true,
            hunger: 50,
            ..animal()
        };
        a.counters[HEALTH] = 0;
        a
    };
    // At the eat step, before the health check and the rest of the tick.
    let seen = reads(&mut eater(), &k, &env(5));
    assert_eq!(
        seen,
        [(Read::Emptied, 5), (Read::Sick, 5), (Read::Exhibit, 5)]
    );
    // At the hunger check's second bite.
    let mut a = eater();
    a.counters[HUNGER] = 0;
    let seen = reads(&mut a, &k, &env(10));
    assert_eq!(
        seen,
        [(Read::Emptied, 10), (Read::Sick, 10), (Read::Exhibit, 10)]
    );
    // A bite that leaves food reads nothing more.
    assert_eq!(reads(&mut eater(), &k, &env(20))[0], (Read::Sick, 5));
    // The read recomputes the dirty exhibit under the eater.
    let (mut world, cat) = (pens(), zebras());
    let x = world.exhibits().list()[0].id;
    let at = world.find(500).unwrap();
    let mut rng = Rng::default();
    let (a, meal) = (animal(), Meal::default());
    let mut env = in_exhibit();
    read_exhibit(
        &mut world,
        &cat,
        (Read::Emptied, x, at),
        (&a, &meal, "zebra"),
        &mut env,
        &mut rng,
    );
    assert!(!world.exhibits().get(x).unwrap().rating.dirty);
    assert!(
        world
            .exhibits()
            .get(x)
            .unwrap()
            .rating
            .animals
            .contains(&500)
    );
}

#[test]
fn the_links_and_the_other_animals_sum_are_part_of_the_state_hash() {
    let hash = |world: &World| {
        let mut sim = Sim::new(b"");
        sim.set_seed(1);
        crate::sim::hash::state(&sim, world, &crate::money::Money::default())
    };
    let mut world = pens();
    let base = hash(&world);
    world.exhibits_mut().list_mut()[0].amphibious.push(2);
    let linked = hash(&world);
    assert_ne!(linked, base);
    world.exhibits_mut().list_mut()[0].rating.records = vec![Record::default()];
    let rated = hash(&world);
    world.exhibits_mut().list_mut()[0].rating.records[0].other = 1.0;
    assert_ne!(hash(&world), rated);
}

#[test]
fn an_incompatible_species_in_the_exhibit_sets_bit_10_and_lowers_the_happiness() {
    // The zebras dislike the type with name id 2 by 300: a tenth of it, -30, at each habitat tick.
    let mut cat = zebras_with("", "[cCompatibleAnimals]\nv=2\nv=-300\n");
    cat.push(EntityType {
        class: "animals",
        type_name: b"lion".to_vec(),
        subtype: b"f".to_vec(),
        file: None,
        config: Some(Arc::new(config(
            "[f/Characteristics/Integers]\ncCaptivity=1\n",
        ))),
        name_id: 2,
        footprint: [1, 1, 1],
        height: 0,
    });
    let mut world = pens();
    world
        .zoo
        .entities
        .iter_mut()
        .find(|e| e.common.as_ref().is_some_and(|c| c.id == 501))
        .unwrap()
        .type_name = "lion".into();
    steps(&mut world, &cat, 20_000);
    assert_eq!(advice(&world, 500) >> INCOMPATIBLE & 1, 1);
    let Part::Animal(a) = &world.units.get(500).unwrap().part else {
        panic!("not an animal");
    };
    assert_eq!(a.important >> INCOMPATIBLE & 1, 1);
    // The lion takes the habitat change of a species that likes no other: no bit.
    assert_eq!(advice(&world, 501) >> INCOMPATIBLE & 1, 0);
}

#[test]
fn zero_negative_and_huge_values_of_the_new_keys_never_panic() {
    let sets = crate::animal::life::Sets {
        has_sleep: true,
        has_sick: true,
        has_die: true,
        ..crate::animal::life::Sets::default()
    };
    let env = Env {
        grass: true,
        sick_near: 3,
        sets,
        ..in_exhibit()
    };
    for v in [0, -1, i32::MIN, i32::MAX] {
        let k = Keys {
            energy_threshold: v,
            hunger_threshold: v,
            drink: v,
            chase: v,
            other_angry: v,
            rampage_threshold: v,
            rampage_chance: v,
            test_fence: v,
            dirt_chance: v,
            energy_increment: v,
            dirty_increment: v,
            dirty_threshold: v,
            pct_hits: v,
            sick_change: v,
            other_sick_change: v,
            sick_chance: v,
            sick_random: v,
            sick_time: v,
            time_death: v,
            death_chance: v,
            building_use: v,
            ..keys()
        };
        let class = Class {
            death_chance: v,
            zap: v,
            ui_threshold: v,
            dirt_chance_chance: v,
            reset_interval: v,
            ..Class::default()
        };
        let mut rng = Rng::default();
        let mut a = Animal::create(&k, &class, "f", &mut rng);
        a.happiness = -100;
        for _ in 0..100 {
            a.counters = [0; COUNTERS];
            super::run(&mut a, &k, &class, &env, &mut rng);
            a.update(&k);
        }
    }
    // A sum of two chances that wraps is negative: no draw. A negative drink chance draws.
    let go = |drink, chase| {
        let k = Keys {
            drink,
            chase,
            ..keys()
        };
        let mut a = animal();
        a.counters[BORED] = 0;
        let mut rng = Rng::default();
        super::run(&mut a, &k, &Class::default(), &in_exhibit(), &mut rng);
        (a.thirsty, drew(&rng, 1))
    };
    assert_eq!(go(i32::MAX, i32::MAX), (false, false));
    assert_eq!(go(i32::MAX, 0), (true, true));
    assert_eq!(go(-5, 10), (false, true));
}

// Hunger and eating (animals-needs 4, 5).

/// The zebra of animals-needs 16.1.
fn hungry_zebra() -> Keys {
    let int = |key: &str, fallback: i32| match key {
        "cHungerIncrement" => 3,
        "cHungerThreshold" => 50,
        "cNoFoodChange" => -50,
        "cHungryHealthChange" => 10,
        "cKeeperFoodUnitsEaten" => 5,
        "cMaxHits" => 120,
        _ => fallback,
    };
    Keys::read(&int, &Class::default())
}

/// One status tick of a hunger check: the pending changes first, then the checks.
fn hunger_check(a: &mut Animal, k: &Keys, env: &Env) -> Out {
    a.update(k);
    a.counters[HUNGER] = 0;
    super::run(a, k, &Class::default(), env, &mut Rng::default())
}

#[test]
fn a_zebra_without_food_notes_it_once_then_complains_and_pays_at_the_maximum() {
    let (k, env) = (hungry_zebra(), Env::default());
    let mut a = Animal {
        health: 120,
        ..animal()
    };
    let mut messages = Vec::new();
    for n in 1..=36 {
        let out = hunger_check(&mut a, &k, &env);
        messages.push(out.messages.contains(&NO_FOOD));
        // Hunger 3 (n - 1) is tested before the check's own rise.
        assert_eq!(a.hunger, (3 * (n - 1)).min(100), "check {n}");
        let paid = (a.happiness_change, a.health_change);
        // From the second check the "hungry" bit is shown and important.
        assert_eq!(
            (a.advice & 1, a.important & 1),
            (u64::from(n > 18), u64::from(n > 18))
        );
        match n {
            18 => assert!(
                a.no_food && !messages[17],
                "the first hungry check only notes it"
            ),
            19..=34 => assert_eq!(paid, (0, 0), "check {n}: no penalty before 100"),
            35 | 36 => assert_eq!(paid, (-50, -10), "check {n}"),
            _ => assert!(!a.no_food && messages[n as usize - 1..].iter().all(|m| !m)),
        }
    }
    assert_eq!(
        messages.iter().filter(|&&m| m).count(),
        18,
        "checks 19 to 36"
    );
}

#[test]
fn a_zebra_in_a_show_without_food_is_not_told_but_pays_and_shows_the_bit() {
    let (k, env) = (hungry_zebra(), Env::default());
    let mut a = Animal {
        health: 120,
        hunger: 100,
        in_show: true,
        no_food: true,
        ..animal()
    };
    let out = hunger_check(&mut a, &k, &env);
    assert!(out.messages.is_empty());
    assert_eq!((a.happiness_change, a.health_change), (-50, -10));
    assert_eq!((a.advice & 1, a.important & 1), (1, 1));
}

#[test]
fn a_hungry_animal_that_finds_food_wants_it_and_forgets_its_thirst_and_its_drink() {
    let k = hungry_zebra();
    let env = Env {
        food_total: 1,
        ..Env::default()
    };
    let mut a = Animal {
        hunger: 50,
        thirsty: true,
        drinking: true,
        ..animal()
    };
    let out = hunger_check(&mut a, &k, &env);
    assert!(a.wants_food && !a.thirsty && !a.drinking && !a.no_food && out.messages.is_empty());
    // In a show it wants nothing and keeps drinking; with no food the flag stays too.
    for (in_show, total) in [(true, 1), (false, 0)] {
        let mut a = Animal {
            hunger: 50,
            drinking: true,
            in_show,
            ..animal()
        };
        let env = Env {
            food_total: total,
            ..Env::default()
        };
        hunger_check(&mut a, &k, &env);
        assert!(a.drinking && !a.wants_food);
    }
    // Not hungry enough, already on its way, or on the keeper food task: nothing.
    for (hunger, wants, task) in [(49, false, false), (50, true, false), (50, false, true)] {
        let mut a = Animal {
            hunger,
            wants_food: wants,
            ..animal()
        };
        let env = Env {
            food_total: 1,
            food_task: task,
            ..Env::default()
        };
        hunger_check(&mut a, &k, &env);
        assert_eq!((a.wants_food, a.no_food), (wants, false));
    }
    // Food with nothing left in total is no food.
    let mut a = Animal {
        hunger: 60,
        ..animal()
    };
    hunger_check(&mut a, &k, &Env::default());
    assert!(!a.wants_food && a.no_food);
}

#[test]
fn eating_takes_a_bite_per_tick_and_two_on_a_hunger_check_tick() {
    let k = hungry_zebra();
    let meal = Meal {
        left: 60,
        in_set: true,
        has_set: true,
        ..Meal::default()
    };
    let env = Env {
        meal,
        ..Env::default()
    };
    // The tick's bite: the pending hunger is the bite's worth.
    let mut a = Animal {
        hunger: 60,
        eating: true,
        ..animal()
    };
    let out = super::run(&mut a, &k, &Class::default(), &env, &mut Rng::default());
    assert_eq!((out.meal.left, a.hunger_change), (55, -5));
    // On a hunger check tick the food loses two bites, and the hunger change is set once: the
    // increment is gone (original bug, issue 316).
    let mut a = Animal {
        hunger: 60,
        eating: true,
        ..animal()
    };
    let out = hunger_check(&mut a, &k, &env);
    assert_eq!(
        (out.meal.left, out.meal.bites, a.hunger_change),
        (50, 10, -5)
    );
    assert!(out.meal.queue && !out.meal.start && !out.meal.stop);
    // At hunger 0 the animal stops, and the date is kept.
    let mut a = Animal {
        eating: true,
        wants_food: true,
        ..animal()
    };
    let at = Env {
        now: 777,
        ..env.clone()
    };
    let out = super::run(&mut a, &k, &Class::default(), &at, &mut Rng::default());
    assert!(!a.eating && out.meal.stop && a.fed == 777 && out.meal.bites == 0);
}

#[test]
fn an_enhanced_eater_takes_one_bite_on_a_hunger_check_tick_and_keeps_the_increment() {
    let k = hungry_zebra();
    let fixed = Env {
        fixes: true,
        meal: Meal {
            left: 60,
            in_set: true,
            has_set: true,
            ..Meal::default()
        },
        ..Env::default()
    };
    let mut a = Animal {
        hunger: 60,
        eating: true,
        ..animal()
    };
    let out = hunger_check(&mut a, &k, &fixed);
    assert_eq!(
        (out.meal.left, out.meal.bites, a.hunger_change),
        (55, 5, k.hunger_increment - 5)
    );
}

/// Animals needs 5.3 point 7: a bite that leaves food queues another `bEat`, except for a species
/// that keeps moving.
#[test]
fn a_keep_moving_animal_queues_no_second_eat() {
    let meal = Meal {
        left: 50,
        has_set: true,
        in_set: true,
        ..Meal::default()
    };
    for (keep, queued) in [
        (1, false),
        (0, true),
        (-1, true),
        (2, true),
        (i32::MAX, true),
    ] {
        let k = Keys {
            keep_moving: keep,
            ..hungry_zebra()
        };
        let (mut a, mut m) = (animal(), meal.clone());
        food::eat(&mut a, &k, &mut m);
        assert_eq!(
            (m.queue, m.random, a.eating),
            (queued, !queued, queued),
            "{keep}"
        );
    }
}

#[test]
fn eating_starts_the_eat_set_and_stops_on_no_food_water_or_a_bite_of_zero() {
    let k = hungry_zebra();
    let case = |m: Meal| {
        let (mut a, mut m) = (animal(), m);
        food::eat(&mut a, &k, &mut m);
        (a, m)
    };
    let meal = Meal {
        left: 3,
        has_set: true,
        ..Meal::default()
    };
    // The first bite starts the set; the bite is what is left.
    let (a, m) = case(meal.clone());
    assert!(!a.eating && m.start && m.stop && !m.queue && (m.left, m.bites) == (0, 3));
    assert_eq!(a.hunger_change, -3);
    // A bite that leaves some keeps the eater eating, and clears the hungry bit.
    let (mut a, mut m) = (
        animal(),
        Meal {
            left: 8,
            ..meal.clone()
        },
    );
    a.mark(0, true);
    food::eat(&mut a, &k, &mut m);
    assert!(a.eating && m.queue && !m.stop && (m.left, a.advice & 1) == (3, 0));
    // Where it cannot act (animals-needs 2) the next `bEat` is not queued.
    let (a, m) = case(Meal {
        left: 8,
        cannot_act: true,
        ..meal.clone()
    });
    assert!(a.eating && !m.queue && m.left == 3);
    // A type without the set eats nothing and does not stop.
    let (a, m) = case(Meal {
        has_set: false,
        ..meal.clone()
    });
    assert!(!a.eating && !m.stop && m.bites == 0);
    // No food, a negative count, or water: stop.
    for bad in [(0, false), (-9, false), (3, true)] {
        let (a, m) = case(Meal {
            left: bad.0,
            wet: bad.1,
            ..meal.clone()
        });
        assert!(!a.eating && m.stop && m.bites == 0 && !a.no_food);
    }
    // A bite of 0 or below eats nothing; the worth of a huge food is capped.
    let with = |key: &'static str, v: i32| {
        Keys::read(&|k, f| if k == key { v } else { f }, &Class::default())
    };
    for bite in [0, -5] {
        let (mut a, mut m) = (animal(), meal.clone());
        food::eat(&mut a, &with("cKeeperFoodUnitsEaten", bite), &mut m);
        assert!(m.stop && m.bites == 0);
    }
    let (mut a, mut m) = (
        animal(),
        Meal {
            left: i32::MAX,
            ..meal
        },
    );
    food::eat(&mut a, &with("cFoodUnitValue", i32::MAX), &mut m);
    assert_eq!((m.bites, a.hunger_change), (20, -i32::MAX));
}

#[test]
fn a_pile_shows_empty_half_or_full_by_thirds_of_its_full_amount() {
    use food::fullness;
    // 16.2: 39 of 60 is half, below 20 is empty; a full amount of 0 counts as 1.
    let at = |left| fullness(left, 60);
    assert_eq!([at(61), at(41), at(40), at(39), at(21)], [2, 2, 1, 1, 1]);
    assert_eq!([at(20), at(19), at(0), at(-5)], [1, 0, 0, 0]);
    assert_eq!([fullness(0, 0), fullness(1, 0), fullness(1, -4)], [0, 2, 2]);
    assert_eq!(fullness(i32::MAX, 1), 2);
}

#[test]
fn the_facing_towards_food_is_the_nearest_of_the_eight_directions() {
    // The original's arc tangent with its shortened constants.
    #[allow(clippy::approx_constant)] // the program's own, shorter constant
    let formula = |dx: i32, dy: i32| {
        let a = f64::from(dy).atan2(f64::from(dx));
        let i = ((a + 3.1415926535) * 0.15915494309644432 * 8.0 + 0.5) as u32;
        (i + 6) % 8
    };
    assert_eq!(food::nearest_direction(0, 0), None);
    for dx in -9..=9 {
        for dy in -9..=9 {
            if (dx, dy) != (0, 0) {
                assert_eq!(
                    food::nearest_direction(dx, dy),
                    Some(formula(dx, dy)),
                    "{dx} {dy}"
                );
            }
        }
    }
    assert_eq!(food::nearest_direction(i32::MIN, i32::MAX), Some(5));
}

/// Sets for the walk to the food and the meal.
struct Eats(std::collections::HashMap<&'static str, Vec<crate::behaviour::Call>>);

impl Eats {
    fn new() -> Eats {
        let call = |c: &str| crate::behaviour::parse_call(c.as_bytes()).unwrap().0;
        let sets = [
            ("bFindKeeperFood", vec!["fWalk(0,0)", "fPlaySet(bEat)"]),
            ("bEat", vec!["fFaceTowardFood()", "fPlay(stand)"]),
        ];
        let sets = sets.map(|(name, calls)| (name, calls.into_iter().map(call).collect()));
        Eats(sets.into_iter().collect())
    }
}

impl crate::behaviour::Data for Eats {
    fn set(&self, _: &Entity, name: &str) -> Option<&[crate::behaviour::Call]> {
        self.0.get(name).map(Vec::as_slice)
    }
    fn ambient(&self, _: &Entity, _: usize) -> &[crate::behaviour::Row] {
        &[]
    }
    fn timing(&self, _: &Entity, name: &str) -> Option<crate::behaviour::Timing> {
        ["idle", "walk", "stand"]
            .contains(&name)
            .then_some(crate::behaviour::Timing {
                count: 1,
                delay: 100,
            })
    }
    fn number(&self, _: &Entity, number: &crate::behaviour::Number) -> i32 {
        crate::unit::testing::rates(number)
    }
    fn sound(&self, _: &Entity, _: &str) -> Option<crate::behaviour::Heard> {
        None
    }
}

/// The zebras that hunger slowly, and a food type of 100 units.
fn feeding() -> Catalogue {
    feeding_of("")
}

/// [`feeding`] with the zebra keys `keys` added.
fn feeding_of(keys: &str) -> Catalogue {
    let mut cat = zebras_with(
        &format!("cHungerIncrement=1\ncHungerThreshold=50\n{keys}"),
        "",
    );
    cat.push(EntityType {
        class: "food",
        type_name: b"food".to_vec(),
        subtype: b"herbchow".to_vec(),
        file: None,
        config: Some(Arc::new(config(
            "[Characteristics/Integers]\ncMaxFoodUnits=100\n",
        ))),
        name_id: 2,
        footprint: [1, 1, 1],
        height: 0,
    });
    cat
}

/// One step of 67 ms with the sets of `data`: the `unit` and `animal` log lines.
fn step_log(run: &mut crate::sim::drive::Run, data: &dyn crate::behaviour::Data) -> Vec<String> {
    run.sim.step_game(
        data,
        &run.cat,
        &mut run.world,
        &mut run.money,
        67,
        |_, _, _| {},
    );
    let units = run
        .world
        .units
        .take_lines()
        .into_iter()
        .map(|l| format!("unit {l}"));
    let animals = run
        .world
        .units
        .take_animal_lines()
        .into_iter()
        .map(|l| format!("animal {l}"));
    units.chain(animals).collect()
}

#[test]
fn a_hungry_zebra_walks_to_the_food_a_script_puts_down_eats_it_and_the_pile_goes() {
    use crate::sim::drive::{Command, Run};
    let mut run = Run::new(
        (b"", b""),
        (feeding(), Class::default()),
        pens(),
        Default::default(),
        1,
    );
    let data = Eats::new();
    let mut log = step_log(&mut run, &data);
    // The zebra 500 is hungry; the pile of 45 units lies on the other side of its pen.
    let Part::Animal(a) = &mut run.world.units.get_mut(500).unwrap().part else {
        panic!("not an animal");
    };
    (a.hunger, a.counters[HUNGER]) = (60, 0);
    assert!(run.apply(&Command::Food(3, 2, "herbchow".into(), Some(45))));
    assert!(
        !run.apply(&Command::Food(3, 2, "nothing".into(), None)),
        "no such type"
    );
    assert!(
        !run.apply(&Command::Food(-1, 2, "herbchow".into(), None)),
        "off the map"
    );
    let pile = run
        .world
        .zoo
        .entities
        .last()
        .unwrap()
        .common
        .as_ref()
        .unwrap()
        .id;
    for _ in 0..40 * 15 {
        log.extend(step_log(&mut run, &data));
    }
    let lines = |what: &str| -> Vec<&str> {
        (log.iter().map(String::as_str))
            .filter(|l| l.contains(what))
            .collect()
    };
    let walk = lines("unit goal 500 keeperfood");
    assert_eq!(walk.len(), 1, "{walk:?}");
    assert_eq!(lines("unit set 500 bFindKeeperFood").len(), 1);
    // A short set is queued again after each bite until the food is gone.
    assert!(!lines("unit set 500 bEat").is_empty());
    let eats: Vec<_> = lines("animal eat 500")
        .into_iter()
        .map(|l| l.rsplitn(3, ' ').collect::<Vec<_>>())
        .collect();
    let left: Vec<_> = eats.iter().map(|e| e[1]).collect();
    let state: Vec<_> = eats.iter().map(|e| e[0]).collect();
    assert_eq!(left, ["25", "5", "0"], "bites of 20, 20 and what is left");
    assert_eq!(state, ["empty"; 3]);
    // The pile goes at the next removal pass, and the zebra stops: its goal is reset.
    assert!(run.world.find(pile).is_none());
    assert_eq!(lines("unit goal 500 none").len(), 1);
    let Part::Animal(a) = &run.world.units.get(500).unwrap().part else {
        panic!("not an animal");
    };
    assert!(!a.eating && !a.wants_food && a.hunger < 60);
    // The other zebra was never hungry.
    assert!(lines("animal eat 501").is_empty());
}

#[test]
fn the_walk_to_keeper_food_ends_on_the_pile_or_on_a_neighbour_where_the_animal_eats() {
    use crate::sim::drive::{Command, Run};
    let width = usize::try_from(SIZE).unwrap();
    let pile = 2 * width + 3;
    let (mut onto, mut beside) = (0, 0);
    for seed in 1..40 {
        let mut run = Run::new(
            (b"", b""),
            (feeding(), Class::default()),
            pens(),
            Default::default(),
            seed,
        );
        let data = Eats::new();
        step_log(&mut run, &data);
        let Part::Animal(a) = &mut run.world.units.get_mut(500).unwrap().part else {
            panic!("not an animal");
        };
        (a.hunger, a.counters[HUNGER]) = (60, 0);
        assert!(run.apply(&Command::Food(3, 2, "herbchow".into(), Some(45))));
        let (mut target, mut eaten_on) = (None, None);
        for _ in 0..40 * 15 {
            let log = step_log(&mut run, &data);
            let unit = run.world.units.get(500).unwrap();
            if target.is_none() && log.iter().any(|l| l == "unit set 500 bFindKeeperFood") {
                target = unit.goal.record.target.tile;
            }
            if log.iter().any(|l| l.starts_with("animal eat 500")) {
                eaten_on = run
                    .world
                    .find(500)
                    .and_then(|at| crate::guest::view::tile_of(&run.world, at));
                break;
            }
        }
        let target = target.expect("the walk started");
        let (x, y) = (target % width, target / width);
        let (px, py) = (pile % width, pile / width);
        let step = x.abs_diff(px) + y.abs_diff(py);
        assert!(
            step <= 1,
            "seed {seed}: target {target} is not the pile or beside it"
        );
        // The animal eats on its target tile, the pile or the neighbour.
        assert_eq!(eaten_on, Some(target), "seed {seed}");
        if step == 0 {
            onto += 1;
        } else {
            beside += 1;
        }
    }
    assert!(
        onto > 0 && beside > 0,
        "{onto} onto the pile, {beside} beside it"
    );
}

/// The path of zebra 500 and the target of its walk to the pile at tile (3, 2) when the walk
/// starts, with the extra zebra keys `keys`, for each seed from 1 to 39.
fn walks_to_the_pile(keys: &str) -> Vec<(Vec<usize>, usize)> {
    walks_of(keys, (500, (3, 2)))
}

/// [`walks_to_the_pile`] for zebra `id` and the pile at the tile `pile`.
fn walks_of(keys: &str, (id, pile): (u32, (i32, i32))) -> Vec<(Vec<usize>, usize)> {
    use crate::sim::drive::{Command, Run};
    let mut found = vec![];
    for seed in 1..40 {
        let mut run = Run::new(
            (b"", b""),
            (feeding_of(keys), Class::default()),
            pens(),
            Default::default(),
            seed,
        );
        let data = Eats::new();
        step_log(&mut run, &data);
        let Part::Animal(a) = &mut run.world.units.get_mut(id).unwrap().part else {
            panic!("not an animal");
        };
        (a.hunger, a.counters[HUNGER]) = (60, 0);
        assert!(run.apply(&Command::Food(pile.0, pile.1, "herbchow".into(), Some(45))));
        for _ in 0..40 * 15 {
            let log = step_log(&mut run, &data);
            if log
                .iter()
                .any(|l| l == &format!("unit set {id} bFindKeeperFood"))
            {
                let unit = run.world.units.get(id).unwrap();
                let target = unit.goal.record.target.tile.unwrap();
                found.push((unit.path.clone(), target));
                break;
            }
        }
    }
    found
}

#[test]
fn a_keep_moving_animal_goes_on_over_the_pile_and_one_step_past_it() {
    let width = usize::try_from(SIZE).unwrap();
    let pile = 2 * width + 3;
    let mut beside = 0;
    for (path, target) in walks_to_the_pile("cKeepMoving=1\n") {
        if target == pile {
            assert_eq!(path.last(), Some(&pile), "straight onto the pile");
            continue;
        }
        beside += 1;
        // The goal's target stays the neighbour; the path goes over the pile to the tile past it.
        let past = 2 * pile - target;
        let n = path.len();
        assert_eq!(path[n - 3..], [target, pile, past], "{path:?}");
    }
    assert!(beside > 0);
}

/// A pile in the corner of its pen: the step past it is fenced off or off the map, so the path
/// of a keep-moving animal gets the pile appended and nothing after it.
#[test]
fn a_keep_moving_animal_gets_no_point_past_a_pile_whose_far_side_is_blocked() {
    let width = usize::try_from(SIZE).unwrap();
    // (3, 1) in the first pen has the north and east fences behind it; (7, 1) in the second pen
    // is in the corner on the east edge of the map.
    for (animal, pile) in [(500, (3, 1)), (510, (7, 1))] {
        let tile = usize::try_from(pile.1).unwrap() * width + usize::try_from(pile.0).unwrap();
        let walks = walks_of("cKeepMoving=1\n", (animal, pile));
        assert!(walks.iter().any(|(_, target)| *target != tile), "{pile:?}");
        for (path, target) in walks {
            let n = path.len();
            assert_eq!(path.last(), Some(&tile), "{pile:?}: {path:?}");
            if target != tile {
                assert_eq!(path[n - 2], target, "{pile:?}: {path:?}");
            }
        }
    }
}

#[test]
fn an_animal_that_does_not_keep_moving_ends_its_path_on_the_neighbour() {
    let width = usize::try_from(SIZE).unwrap();
    let pile = 2 * width + 3;
    for keys in ["", "cKeepMoving=0\n", "cKeepMoving=-1\n", "cKeepMoving=2\n"] {
        let walks = walks_to_the_pile(keys);
        assert!(walks.iter().any(|&(_, target)| target != pile), "{keys}");
        for (path, target) in walks {
            assert_eq!(path.last(), Some(&target), "{keys}: {path:?}");
        }
    }
    let huge = format!("cKeepMoving={}\n", i32::MAX);
    assert!(
        walks_to_the_pile(&huge)
            .iter()
            .all(|(p, t)| p.last() == Some(t))
    );
}

/// The eating flag and the task of zebra 500 in the step of its first bite, with the extra zebra
/// keys `keys`, for each seed from 1 to 9.
fn first_bites(keys: &str) -> Vec<(bool, u8, u8)> {
    use crate::sim::drive::{Command, Run};
    let mut found = vec![];
    for seed in 1..10 {
        let mut run = Run::new(
            (b"", b""),
            (feeding_of(keys), Class::default()),
            pens(),
            Default::default(),
            seed,
        );
        let data = Eats::new();
        step_log(&mut run, &data);
        let Part::Animal(a) = &mut run.world.units.get_mut(500).unwrap().part else {
            panic!("not an animal");
        };
        (a.hunger, a.counters[HUNGER]) = (60, 0);
        assert!(run.apply(&Command::Food(3, 2, "herbchow".into(), Some(45))));
        for _ in 0..40 * 15 {
            if step_log(&mut run, &data)
                .iter()
                .any(|l| l.starts_with("animal eat 500"))
            {
                let unit = run.world.units.get(500).unwrap();
                let Part::Animal(a) = &unit.part else {
                    panic!("not an animal");
                };
                found.push((a.eating, unit.goal.record.task, unit.goal.record.mode));
                break;
            }
        }
    }
    found
}

#[test]
fn a_keep_moving_animal_takes_the_random_walk_when_it_eats_and_sets_no_eating_flag() {
    let keep = first_bites("cKeepMoving=1\n");
    assert_eq!(keep.len(), 9);
    assert!(
        keep.iter().all(|&b| b == (false, crate::goal::RANDOM, 0)),
        "{keep:?}"
    );
    // Any other value eats the usual way: the flag is up and the food task goes on.
    let huge = format!("cKeepMoving={}\n", i32::MAX);
    for keys in [
        "",
        "cKeepMoving=0\n",
        "cKeepMoving=-1\n",
        "cKeepMoving=2\n",
        &huge,
    ] {
        let usual = first_bites(keys);
        assert_eq!(usual.len(), 9, "{keys}");
        let food = crate::goal::KEEPER_FOOD;
        assert!(
            usual.iter().all(|&b| (b.0, b.1) == (true, food)),
            "{keys}: {usual:?}"
        );
    }
}

#[test]
fn the_bite_that_empties_a_pile_stops_every_animal_that_aims_at_it_at_once() {
    use crate::sim::drive::{Command, Run};
    let mut run = Run::new(
        (b"", b""),
        (feeding(), Class::default()),
        pens(),
        Default::default(),
        1,
    );
    let data = Eats::new();
    step_log(&mut run, &data);
    for id in [500, 501] {
        let Part::Animal(a) = &mut run.world.units.get_mut(id).unwrap().part else {
            panic!("not an animal");
        };
        (a.hunger, a.counters[HUNGER]) = (60, 0);
    }
    assert!(run.apply(&Command::Food(3, 2, "herbchow".into(), Some(45))));
    let mut last = Vec::new();
    for _ in 0..40 * 15 {
        let step = step_log(&mut run, &data);
        if step.iter().any(|l| l.ends_with(" 0 empty")) {
            last = step;
            break;
        }
    }
    // In the step of the bite, both animals reset their goal and are no longer eating.
    for id in [500, 501] {
        assert!(
            (last.iter()).any(|l| l.starts_with(&format!("unit goal {id} none "))),
            "{id}: {last:?}"
        );
        let Part::Animal(a) = &run.world.units.get(id).unwrap().part else {
            panic!("not an animal");
        };
        assert!(!a.eating);
    }
}

#[test]
fn the_goal_s_bite_that_empties_the_pile_recomputes_the_exhibit_inside_the_bite() {
    use crate::sim::drive::{Command, Run};
    let mut run = Run::new(
        (b"", b""),
        (feeding(), Class::default()),
        pens(),
        Default::default(),
        1,
    );
    assert!(run.apply(&Command::Food(3, 2, "herbchow".into(), Some(1))));
    let food = (run.world.zoo.entities.iter())
        .find(|e| e.class == "food")
        .and_then(|e| e.common.as_ref())
        .unwrap()
        .id;
    let x = run.world.exhibits().list()[0].id;
    crate::exhibit::rating::refresh(&mut run.world, &run.cat, x, &mut || 0);
    let at = run.world.find(500).unwrap();
    let slot = run.world.units.get_mut(500).unwrap();
    let mut unit = std::mem::replace(slot, Unit::new(500, slot.kind));
    if let Part::Animal(a) = &mut unit.part {
        a.food = food;
    }
    let (events, mut removals, mut rng) =
        (crate::sim::Events::default(), Vec::new(), Rng::default());
    let mut ctx = Ctx {
        rng: &mut rng,
        events: &events,
        removals: &mut removals,
        step: 67,
        cat: &run.cat,
    };
    food::feed(&mut crate::goal::Cx {
        unit: &mut unit,
        world: &mut run.world,
        ctx: &mut ctx,
        at,
        data: &Eats::new(),
    });
    let e = run.world.exhibits().get(x).unwrap();
    assert!(!e.rating.dirty);
    assert!(e.rating.animals.contains(&500));
}

#[test]
fn an_emptied_pile_stops_the_eaters_of_the_stored_list() {
    let mut world = pens();
    let cat = zebras();
    let ids: Vec<u32> = world.exhibits().list().iter().map(|e| e.id).collect();
    let (events, mut removals, mut rng) =
        (crate::sim::Events::default(), Vec::new(), Rng::default());
    let mut ctx = Ctx {
        rng: &mut rng,
        events: &events,
        removals: &mut removals,
        step: 67,
        cat: &cat,
    };
    let eating = |world: &mut World| {
        for id in [501, 510] {
            let Part::Animal(a) = &mut world.units.get_mut(id).unwrap().part else {
                panic!("not an animal");
            };
            (a.food, a.eating) = (77, true);
        }
    };
    let eats = |world: &World, id| match &world.units.get(id).unwrap().part {
        Part::Animal(a) => a.eating,
        _ => false,
    };
    let at = world.find(500).unwrap();
    // Only its own animals stop, not the other pen's.
    crate::exhibit::rating::refresh(&mut world, &cat, ids[0], &mut || 0);
    eating(&mut world);
    food::stop_others(&mut world, &mut ctx, &Eats::new(), 77, (500, at));
    assert_eq!([501, 510].map(|id| eats(&world, id)), [false, true]);
    // Only the animals of the stored list stop, even when the exhibit is dirty.
    eating(&mut world);
    let e = world.exhibits_mut().get_mut(ids[0]).unwrap();
    (e.rating.animals, e.rating.dirty) = (vec![500], true);
    food::stop_others(&mut world, &mut ctx, &Eats::new(), 77, (500, at));
    assert_eq!([501, 510].map(|id| eats(&world, id)), [true, true]);
}

#[test]
fn the_bite_that_empties_a_pile_leaves_an_amphibious_animal_of_the_neighbour_exhibit_its_goal() {
    use crate::sim::drive::{Command, Run};
    // The zebras swim: the pen on the water is the neighbour of the land pen that holds the pile.
    let mut run = Run::new(
        (b"", b""),
        (feeding_of("cUnderwater=1"), Class::default()),
        pens(),
        Default::default(),
        1,
    );
    let ids: Vec<u32> = run.world.exhibits().list().iter().map(|e| e.id).collect();
    run.world.exhibits_mut().list_mut()[0].amphibious = vec![ids[1]];
    let data = Eats::new();
    step_log(&mut run, &data);
    assert!(run.apply(&Command::Food(3, 2, "herbchow".into(), Some(45))));
    let pile = (run.world.zoo.entities.iter())
        .find(|e| e.class == "food")
        .and_then(|e| e.common.as_ref())
        .map(|c| c.id)
        .unwrap();
    // 510 lies on the water of the neighbour pen and aims at the pile on the land.
    for id in [500, 501] {
        let Part::Animal(a) = &mut run.world.units.get_mut(id).unwrap().part else {
            panic!("not an animal");
        };
        (a.hunger, a.counters[HUNGER]) = (60, 0);
    }
    let Part::Animal(a) = &mut run.world.units.get_mut(510).unwrap().part else {
        panic!("not an animal");
    };
    a.food = pile;
    let mut last = Vec::new();
    for _ in 0..40 * 15 {
        let step = step_log(&mut run, &data);
        if step.iter().any(|l| l.ends_with(" 0 empty")) {
            last = step;
            break;
        }
    }
    assert!(!last.is_empty(), "the pile was not emptied");
    assert!(
        !last.iter().any(|l| l.starts_with("unit goal 510 none ")),
        "{last:?}"
    );
}

#[test]
fn the_keeper_food_goal_draws_before_looking_and_picks_by_them() {
    use food::{Piece, choose};
    let piece = |id, left, tile| Piece {
        id,
        at: id as usize,
        tile,
        left,
    };
    // Distances 9, 25 and 1; units left 50, 10 and 30. A neighbour holds piece 3.
    let home = vec![piece(0, 50, 3), piece(1, 10, 5), piece(2, 30, 1)];
    let groups = [home.clone(), vec![piece(3, 1, 0)]];
    let distance = |tile: usize| (tile * tile) as i64;
    let mut seen = [false; 3];
    for seed in 0..120 {
        let (mut rng, mut check) = (Rng::default(), Rng::default());
        rng.seed(seed);
        check.seed(seed);
        // A first draw not 0: the nearest, one draw. A first 0 and a second not 0: the least left.
        // Two 0s: a random one by a third draw.
        let (kind, expected, draws) = match check.rand() & 3 {
            0 if check.rand() & 3 != 0 => (1, 1, 2),
            0 => (2, home[check.rand() as usize % 3].id, 3),
            _ => (0, 2, 1),
        };
        assert_eq!(
            choose(&groups, distance, &mut rng).map(|p| p.id),
            Some(expected)
        );
        let mut reference = Rng::default();
        reference.seed(seed);
        (0..draws).for_each(|_| _ = reference.rand());
        assert_eq!(rng, reference, "seed {seed}");
        seen[kind] = true;
        // With no piece the first two draws are made, and a third only with a piece to pick.
        let mut empty = Rng::default();
        empty.seed(seed);
        assert_eq!(choose(&[vec![]], distance, &mut empty), None);
        let mut reference = Rng::default();
        reference.seed(seed);
        (0..draws.min(2)).for_each(|_| _ = reference.rand());
        assert_eq!(empty, reference, "empty, seed {seed}");
        // The neighbour is searched when the home exhibit has none.
        let mut near = Rng::default();
        near.seed(seed);
        let only = [vec![], vec![piece(3, 1, 0)]];
        assert_eq!(choose(&only, distance, &mut near).map(|p| p.id), Some(3));
    }
    assert_eq!(seen, [true; 3], "every way of choosing came up");
    assert_eq!(choose(&[], distance, &mut Rng::default()), None);
}

#[test]
fn the_crate_period_is_the_class_key_or_two() {
    let boxed = |v: Option<i32>| {
        let int = |key: &str, fallback| match (key, v) {
            ("cBoxedCheck", Some(v)) => v,
            _ => fallback,
        };
        Class::read(&int).boxed
    };
    assert_eq!(
        [
            boxed(None),
            boxed(Some(0)),
            boxed(Some(-5)),
            boxed(Some(i32::MAX))
        ],
        [2, 0, -5, i32::MAX]
    );
}

#[test]
fn a_new_animal_takes_the_creation_values_of_the_counters_it_does_not_draw() {
    let cat = zebras_with(
        "cTimeDeath=4320\ncBabyToAdult=1000\ncReproductionInterval=1601\ncMatePickDelay=4",
        "",
    );
    let mut world = pens();
    world.units.class.boxed = 3;
    let mut zoo = world.saved(|_| true);
    world.finish_save(&mut zoo, &cat);
    let a = zoo
        .entities
        .iter()
        .find(|e| e.common.as_ref().is_some_and(|c| c.id == 500))
        .and_then(|e| e.common.as_ref()?.animal.clone())
        .unwrap();
    assert_eq!(
        (a.life, a.baby, a.interval, a.mate_delay, a.boxed),
        (Some(4319), 999, 1601, Some(2), 2)
    );
    assert_eq!(a.second, "\n");
}

#[test]
fn an_animal_slot_is_loaded_and_saved_as_the_unit_byte_and_a_reset_keeps_it() {
    use crate::guest::NO_SLOT;
    let cat = zebras();
    let slot_of = |world: &World| {
        let mut zoo = world.saved(|_| true);
        world.finish_save(&mut zoo, &cat);
        let c = zoo.entities.iter().filter_map(|e| e.common.as_ref());
        c.filter(|c| c.id == 500)
            .find_map(|c| c.unit.as_ref().map(|u| u.slot))
    };
    let live = |world: &mut World| match &mut world.units.get_mut(500).unwrap().part {
        crate::unit::Part::Animal(a) => a.slot,
        _ => panic!("an animal"),
    };
    // A made animal holds none; the loaded byte is kept, whatever it is.
    for byte in [0, 3, 255] {
        let mut world = pens();
        let at = world.find(500).unwrap();
        let mut block = crate::zoo::fresh::unit_new(None);
        block.slot = byte;
        world.zoo.entities[at].common.as_mut().unwrap().unit = Some(Box::new(block));
        let mut sim = Sim::new(b"");
        sim.set_seed(1);
        sim.start_game(64, Clocks::default());
        sim.load(&mut world, &cat);
        assert_eq!(live(&mut world), usize::from(byte));
        // Started, the animal writes its live slot; a reset leaves it.
        world.units.get_mut(500).unwrap().started = true;
        assert_eq!(slot_of(&world), Some(byte));
        if let crate::unit::Part::Animal(a) = &mut world.units.get_mut(500).unwrap().part {
            a.slot = 2;
        }
        assert_eq!(slot_of(&world), Some(2));
        let u = world.units.get_mut(500).unwrap();
        crate::goal::stop_use(u);
        assert_eq!(slot_of(&world), Some(2));
    }
    assert_eq!(
        Animal::create(&keys(), &Class::default(), "m", &mut Rng::default()).slot,
        NO_SLOT
    );
}

#[test]
fn a_saved_unit_holds_its_live_goal_and_job() {
    let cat = zebras();
    let mut world = pens();
    let mut sim = Sim::new(b"");
    sim.set_seed(1);
    sim.start_game(64, Clocks::default());
    sim.load(&mut world, &cat);
    let active = |world: &World| {
        let mut zoo = world.saved(|_| true);
        world.finish_save(&mut zoo, &cat);
        let at = zoo
            .entities
            .iter()
            .position(|e| e.common.as_ref().is_some_and(|c| c.id == 500));
        let block = zoo.entities[at.unwrap()]
            .common
            .as_ref()
            .unwrap()
            .unit
            .clone()
            .unwrap();
        (block.target.active, block.target.active_sub)
    };
    // The unit has had its first turn.
    world.units.get_mut(500).unwrap().typed = true;
    world.units.get_mut(500).unwrap().goal.record.task = crate::goal::DRINK;
    world.units.get_mut(500).unwrap().goal.record.job = 3;
    let built = |world: &mut World| {
        let u = world.units.get_mut(500).unwrap();
        u.goal.built(u.kind, i32::from(u.goal.record.task), 3);
    };
    built(&mut world);
    assert_eq!(active(&world), (i32::from(crate::goal::DRINK), 3));
    // A task with no goal object for an animal is none; until the object is replaced the old one
    // is held.
    world.units.get_mut(500).unwrap().goal.record.task = crate::goal::MAINT;
    assert_eq!(active(&world), (i32::from(crate::goal::DRINK), 3));
    built(&mut world);
    assert_eq!(active(&world), (-1, 3));
}

#[test]
fn a_saved_animal_holds_its_live_state_and_keeps_the_rest_of_its_record() {
    let cat = zebras();
    let escape = Escape {
        a: [1, 2],
        b: [3, 4],
        kind: 2,
        reached: 1,
        across: 0,
        broken: 1,
    };
    let mut world = pens();
    for e in &mut world.zoo.entities {
        if e.class == "animals" {
            e.common.as_mut().unwrap().animal = Some(Box::new(AnimalRecord {
                sleeping: true,
                eating: true,
                drinking: true,
                escape: Some(escape),
                home: [3, 4],
                dates: [5, 6],
                second: "x".into(),
                spare: (1..=94).collect(),
                ..record()
            }));
        }
    }
    let mut sim = Sim::new(b"");
    sim.set_seed(1);
    sim.start_game(64, Clocks::default());
    sim.load(&mut world, &cat);
    let saved = |world: &World| {
        let mut zoo = world.saved(|_| true);
        world.finish_save(&mut zoo, &cat);
        let at = zoo
            .entities
            .iter()
            .position(|e| e.common.as_ref().is_some_and(|c| c.id == 500));
        *zoo.entities[at.unwrap()]
            .common
            .as_ref()
            .unwrap()
            .animal
            .clone()
            .unwrap()
    };
    // Loaded, then saved at once: the same record, with the counters creation drew.
    let a = saved(&world);
    // The flag comes back as saved, whatever the saved goal (animals-needs 6.1).
    assert_eq!((a.sleeping, a.eating, a.drinking), (true, true, true));
    assert_eq!(
        (a.happiness, a.hunger, a.health, a.energy),
        (38, 7, 250, 15)
    );
    assert_eq!(
        (a.counters[CAPTIVITY], a.counters[HABITAT]),
        (Some(6), Some(15))
    );
    assert!(a.counters[HUNGER].is_some() && a.breath == Some(0));
    // What the engine does not model is kept as read.
    assert_eq!(a.escape, Some(escape));
    assert_eq!((a.home, a.dates, a.second.as_str()), ([3, 4], [5, 6], "x"));
    assert_eq!(a.spare, (1..=94).collect::<Vec<u8>>());
    // What it models is the live state.
    let Part::Animal(live) = &mut world.units.get_mut(500).unwrap().part else {
        panic!("not an animal");
    };
    live.hunger = 33;
    live.counters[HABITAT] = 7;
    live.counters[WATER] = 9;
    live.breath = 12;
    live.rampage = 4;
    live.female = false;
    (live.sleeping, live.eating, live.drinking) = (false, false, true);
    let a = saved(&world);
    assert_eq!(
        (a.hunger, a.counters[HABITAT], a.counters[WATER]),
        (33, Some(7), Some(9))
    );
    assert_eq!(
        (a.breath, a.drinking, a.rampage, a.female),
        (Some(12), true, 4, false)
    );
    // The flags are the live ones.
    assert_eq!((a.sleeping, a.eating), (false, false));
    assert_eq!(a.escape, Some(escape));
}

#[test]
fn an_animals_hunt_state_is_loaded_and_saved() {
    let cat = zebras();
    let mut world = pens();
    for e in &mut world.zoo.entities {
        let Some(c) = e.common.as_mut().filter(|c| c.id == 500) else {
            continue;
        };
        c.stamp = Some(123);
        c.unit = Some(Box::new(crate::zoo::UnitBlock {
            b2: 1,
            ..Default::default()
        }));
        c.animal = Some(Box::new(AnimalRecord {
            playing: true,
            caught_prey: true,
            prey: 501,
            ..record()
        }));
    }
    let mut sim = Sim::new(b"");
    sim.set_seed(1);
    sim.start_game(64, Clocks::default());
    sim.load(&mut world, &cat);
    // Loaded (animals 20.8 point 2).
    let u = world.units.get(500).unwrap();
    let Part::Animal(a) = &u.part else {
        panic!("not an animal");
    };
    assert_eq!(
        (a.playing, a.caught_prey, a.prey, a.stamp),
        (true, true, 501, 123)
    );
    assert!(u.caught);
    // And saved: the live values, not the file's bytes.
    let save = |world: &World| {
        let mut zoo = world.saved(|_| true);
        world.finish_save(&mut zoo, &cat);
        let c = (zoo.entities.iter())
            .find_map(|e| e.common.as_ref().filter(|c| c.id == 500))
            .unwrap();
        (
            *c.animal.clone().unwrap(),
            c.unit.clone().unwrap().b2,
            c.stamp,
        )
    };
    let (r, caught, stamp) = save(&world);
    assert_eq!((r.playing, r.caught_prey, r.prey), (true, true, 501));
    assert_eq!((caught, stamp), (1, Some(123)));
    let u = world.units.get_mut(500).unwrap();
    u.caught = false;
    let Part::Animal(a) = &mut u.part else {
        panic!("not an animal");
    };
    (a.playing, a.caught_prey, a.prey, a.stamp) = (false, false, 0, 9);
    let (r, caught, stamp) = save(&world);
    assert_eq!((r.playing, r.caught_prey, r.prey), (false, false, 0));
    assert_eq!((caught, stamp), (0, Some(9)));
}

/// The record of the animal `id` of `zoo`, after a save.
fn saved_record(zoo: &Zoo, id: u32) -> AnimalRecord {
    let c = zoo
        .entities
        .iter()
        .find_map(|e| e.common.as_ref().filter(|c| c.id == id));
    *c.and_then(|c| c.animal.clone()).unwrap()
}

#[test]
fn a_loaded_animal_keeps_its_life_grow_up_interval_and_mate_delay_clamped_to_the_limits() {
    let cat = zebras_with("cTimeDeath=4320", "");
    let mut world = pens();
    // The limits: life 4319 (the key), mate delay 2 (the class default 3, less one).
    for e in &mut world.zoo.entities {
        let Some(c) = e.common.as_mut().filter(|_| e.class == "animals") else {
            continue;
        };
        let (life, delay) = match c.id {
            500 => (i32::MAX, i32::MAX),
            501 => (0, 0),
            510 => (-7, -2),
            _ => (4000, 1),
        };
        c.animal = Some(Box::new(AnimalRecord {
            life: Some(life),
            mate_delay: Some(delay),
            baby: 77,
            interval: 5,
            ..record()
        }));
    }
    let mut sim = Sim::new(b"");
    sim.set_seed(1);
    sim.start_game(64, Clocks::default());
    sim.load(&mut world, &cat);
    let mut zoo = world.saved(|_| true);
    world.finish_save(&mut zoo, &cat);
    let want = [
        (500, (4319, 2)),
        (501, (0, 0)),
        (510, (-7, -2)),
        (511, (4000, 1)),
    ];
    for (id, (life, delay)) in want {
        let a = saved_record(&zoo, id);
        assert_eq!(
            (a.life, a.mate_delay, a.baby, a.interval),
            (Some(life), Some(delay), 77, 5),
            "{id}"
        );
    }
}

#[test]
fn a_record_below_version_43_leaves_the_creation_life_and_mate_delay() {
    let cat = zebras_with("cTimeDeath=4320", "");
    let mut world = pens();
    // A version below 43 has no life or mate delay: the record holds none (`None`).
    for e in &mut world.zoo.entities {
        let Some(c) = e.common.as_mut().filter(|_| e.class == "animals") else {
            continue;
        };
        c.animal = Some(Box::new(AnimalRecord {
            baby: 77,
            interval: 5,
            ..record()
        }));
    }
    let mut sim = Sim::new(b"");
    sim.set_seed(1);
    sim.start_game(64, Clocks::default());
    sim.load(&mut world, &cat);
    let mut zoo = world.saved(|_| true);
    world.finish_save(&mut zoo, &cat);
    // The creation values: life 4319 (cTimeDeath - 1), mate delay 2 (the class default 3, less one).
    let a = saved_record(&zoo, 500);
    assert_eq!((a.life, a.mate_delay, a.baby), (Some(4319), Some(2), 77));
}

#[test]
fn a_loaded_animal_writes_its_last_fed_and_slept_dates_as_play_sets_them() {
    let cat = zebras();
    // The first date has 300 ns more than a millisecond: an unchanged date keeps its file time.
    let base = [file_time(1000) + 3, file_time(2000)];
    let mut world = pens_with(|_, x0| vec![entity("animals", "f", (x0, 2), 0, 500)]);
    world
        .zoo
        .entities
        .iter_mut()
        .filter_map(|e| e.common.as_mut())
        .for_each(|c| {
            c.animal = Some(Box::new(AnimalRecord {
                dates: base,
                ..record()
            }));
        });
    let mut sim = Sim::new(b"");
    sim.set_seed(1);
    sim.start_game(64, Clocks::default());
    sim.load(&mut world, &cat);
    let mut zoo = world.saved(|_| true);
    world.finish_save(&mut zoo, &cat);
    assert_eq!(saved_record(&zoo, 500).dates, base);
    // Play sets the last fed date (5000 game ms) and leaves the last slept date.
    let Part::Animal(live) = &mut world.units.get_mut(500).unwrap().part else {
        panic!("not an animal");
    };
    live.fed = 5000;
    let mut zoo = world.saved(|_| true);
    world.finish_save(&mut zoo, &cat);
    assert_eq!(saved_record(&zoo, 500).dates, [file_time(5000), base[1]]);
}

#[test]
fn a_reset_animal_starts_its_dates_at_the_game_date() {
    let class = Class {
        reset_interval: 1,
        ..Class::default()
    };
    let mut a = Animal {
        reset: 1,
        fed: 5,
        slept: 5,
        ..animal()
    };
    let env = Env {
        now: 99,
        ..Env::default()
    };
    super::run(&mut a, &keys(), &class, &env, &mut Rng::default());
    assert_eq!((a.fed, a.slept), (99, 99));
}

#[test]
fn research_changes_the_keys_of_the_type_and_the_life_of_the_live_animals() {
    let (mut world, cat) = (pens(), zebras());
    let mut sim = Sim::new(b"");
    sim.set_seed(1);
    sim.start_game(64, Clocks::default());
    sim.load(&mut world, &cat);
    let at = world.find(500).unwrap();
    let before = super::keys(&world, &cat, at);
    let life = |w: &World| match &w.units.get(500).unwrap().part {
        Part::Animal(a) => a.life,
        _ => unreachable!(),
    };
    for id in [500, 501] {
        if let Part::Animal(a) = &mut world.units.get_mut(id).unwrap().part {
            a.life = 5000;
        }
    }
    assert_eq!((before.time_death, life(&world)), (5001, 5000));
    // Longevity +25 %, sick chance set to 3, keeper arrives +5.
    let mut changes = world.research.apply(&cat, 4, 0, [4, 25, 2]);
    changes.extend(world.research.apply(&cat, 4, 0, [3, 3, 1]));
    world.research.apply(&cat, 4, 0, [0, 5, 0]);
    lengthen(&mut world, &changes);
    let after = super::keys(&world, &cat, at);
    assert_eq!((after.time_death, life(&world)), (6251, 6250));
    assert_eq!(
        (after.sick_chance, after.keeper_arrives),
        (3, before.keeper_arrives + 5)
    );
    assert_eq!(after.number_max, before.number_max, "the other keys stay");
}

#[test]
fn a_free_life_program_changes_the_animals_the_map_placed() {
    use crate::research::{Branch, Category, Program, Tree};
    let (mut world, cat) = (pens(), zebras());
    let mut sim = Sim::new(b"");
    sim.set_seed(1);
    sim.start_game(64, Clocks::default());
    sim.load(&mut world, &cat);
    let life = |w: &World| match &w.units.get(500).unwrap().part {
        Part::Animal(a) => a.life,
        _ => unreachable!(),
    };
    if let Part::Animal(a) = &mut world.units.get_mut(500).unwrap().part {
        a.life = 5000;
    }
    // The tree of a new game is built after the map: longevity +25 %, cost 0.
    let program = |cost| Program {
        name: 1,
        cost,
        progress: 0.0,
        target: 0,
        effect: 4,
        vals: [4, 25, 2],
        order: 1,
        icon: String::new(),
        ..Program::default()
    };
    let mut tree = Tree {
        branches: vec![Branch {
            name: 1,
            funding: Vec::new(),
            level: 0,
            categories: vec![Category {
                name: 1,
                expansion: 0,
                tick: true,
                programs: vec![program(0.0), program(10.0)],
                ..Default::default()
            }],
            current: None,
            ..Default::default()
        }],
        ..Tree::default()
    };
    let (_, changes) = tree.apply(&cat, &mut world.research);
    assert_eq!(changes.len(), 1, "only the free program is complete");
    lengthen(&mut world, &changes);
    assert_eq!(life(&world), 6250);
}

#[test]
fn a_load_does_not_lengthen_the_life_of_researched_animals_again_when_fixed() {
    use crate::research::{Branch, Category, Program, Tree};
    // Longevity +25 % complete in the file; the animal of the file holds 4000, or 6000.
    for (fixes, stored, want) in [
        (false, 4000, 5000),
        (false, 6000, 6250),
        (true, 4000, 4000),
        (true, 6000, 6000),
        (true, 9000, 6250),
    ] {
        let (mut world, cat) = (pens(), zebras());
        world.fixes = fixes;
        let program = Program {
            name: 1,
            effect: 4,
            vals: [4, 25, 2],
            order: 1,
            ..Program::default()
        };
        let mut tree = Tree {
            branches: vec![Branch {
                name: 1,
                categories: vec![Category {
                    name: 1,
                    tick: true,
                    programs: vec![program],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Tree::default()
        };
        let (_, section) = tree.apply(&cat, &mut world.research);
        for e in &mut world.zoo.entities {
            if e.class == "animals" {
                e.common.as_mut().unwrap().animal = Some(Box::new(AnimalRecord {
                    life: Some(stored),
                    ..record()
                }));
            }
        }
        let mut sim = Sim::new(b"");
        sim.set_seed(1);
        sim.start_game(64, Clocks::default());
        sim.load(&mut world, &cat);
        let life = tree.loaded_life(&cat, false, section);
        lengthen_loaded(&mut world, &life);
        let Part::Animal(a) = &world.units.get(500).unwrap().part else {
            panic!("not an animal");
        };
        assert_eq!(a.life, want, "{fixes} {stored}");
    }
}

#[test]
fn a_held_animal_is_saved_and_loaded_held() {
    let cat = zebras();
    let mut world = pens();
    // The hold is the first byte of the unit block (staff 7.7): any non-zero byte holds.
    for (id, held) in [(500, 1), (501, 0), (510, 255)] {
        let c = (world.zoo.entities.iter_mut())
            .filter_map(|e| e.common.as_mut())
            .find(|c| c.id == id)
            .unwrap();
        c.unit = Some(Box::new(UnitBlock {
            b7: held,
            ..Default::default()
        }));
    }
    let mut sim = Sim::new(b"");
    sim.set_seed(1);
    sim.start_game(64, Clocks::default());
    sim.load(&mut world, &cat);
    let held = |w: &World, id| w.units.get(id).unwrap().held;
    assert!(held(&world, 500) && !held(&world, 501) && held(&world, 510) && !held(&world, 511));
    let byte = |zoo: &Zoo, id| {
        let c = (zoo.entities.iter())
            .filter_map(|e| e.common.as_ref())
            .find(|c| c.id == id);
        c.and_then(|c| c.unit.as_ref()).map(|b| b.b7)
    };
    let mut zoo = world.saved(|_| true);
    world.finish_save(&mut zoo, &cat);
    assert_eq!(byte(&zoo, 500), Some(1));
    assert_eq!(byte(&zoo, 501), Some(0));
    // A started unit writes its live flag: a held one 1, a lowered one 0.
    for id in [500, 510, 511] {
        world.units.get_mut(id).unwrap().started = true;
    }
    world.units.get_mut(511).unwrap().held = true;
    world.units.get_mut(500).unwrap().held = false;
    let mut zoo = world.saved(|_| true);
    world.finish_save(&mut zoo, &cat);
    assert_eq!(byte(&zoo, 511), Some(1));
    assert_eq!((byte(&zoo, 500), byte(&zoo, 510)), (Some(0), Some(1)));
}

/// A rated pen under the zebra 500, then `edit` the animals' state without marking anything dirty.
fn rated(edit: impl FnOnce(&mut Animal)) -> (World, Catalogue, u32, usize) {
    let (mut world, cat) = (pens(), feeding());
    let x = world.exhibits().list()[0].id;
    crate::exhibit::rating::refresh(&mut world, &cat, x, &mut || 0);
    let Part::Animal(a) = &mut world.units.get_mut(501).unwrap().part else {
        panic!("not an animal");
    };
    edit(a);
    let at = world.find(500).unwrap();
    (world, cat, x, at)
}

/// What the check `read` of the animal 500 reads of exhibit `x` after the edit.
fn read_of(world: &mut World, cat: &Catalogue, (read, x, at): (Read, u32, usize)) -> Env {
    let (a, meal, mut env) = (animal(), Meal::default(), in_exhibit());
    let mut rng = Rng::default();
    read_exhibit(
        world,
        cat,
        (read, x, at),
        (&a, &meal, "zebra"),
        &mut env,
        &mut rng,
    );
    env
}

#[test]
fn the_health_check_counts_the_sick_animals_of_the_last_rating_pass() {
    let (mut world, cat, x, at) = rated(|a| a.at_minimum_health = true);
    let read = (Read::Sick, x, at);
    // Falling ill marks nothing dirty: the pass has not seen it yet (animals needs 9 point 5).
    assert_eq!(read_of(&mut world, &cat, read).sick_near, 0);
    world.exhibits_mut().get_mut(x).unwrap().rating.dirty = true;
    assert_eq!(read_of(&mut world, &cat, read).sick_near, 1);
}

#[test]
fn the_other_check_counts_the_very_unhappy_animals_of_the_last_rating_pass() {
    let (mut world, cat, x, at) = rated(|a| a.very_unhappy = true);
    let read = (Read::Exhibit, x, at);
    assert_eq!(read_of(&mut world, &cat, read).census.unhappy, 0);
    world.exhibits_mut().get_mut(x).unwrap().rating.dirty = true;
    assert_eq!(read_of(&mut world, &cat, read).census.unhappy, 1);
}

#[test]
fn the_other_check_counts_the_amphibious_neighbours() {
    let (mut world, cat, x, at) = rated(|_| ());
    let next = world.exhibits().list()[1].id;
    crate::exhibit::rating::refresh(&mut world, &cat, next, &mut || 0);
    world.exhibits_mut().get_mut(x).unwrap().amphibious = vec![next];
    let Part::Animal(a) = &mut world.units.get_mut(511).unwrap().part else {
        panic!("not an animal");
    };
    a.very_unhappy = true;
    let read = (Read::Exhibit, x, at);
    assert_eq!(read_of(&mut world, &cat, read).census.unhappy, 0);
    world.exhibits_mut().get_mut(next).unwrap().rating.dirty = true;
    assert_eq!(read_of(&mut world, &cat, read).census.unhappy, 1);
}

#[test]
fn the_hunger_check_counts_the_food_of_the_last_rating_pass() {
    use crate::sim::drive::{Command, Run};
    let mut run = Run::new(
        (b"", b""),
        (feeding(), Class::default()),
        pens(),
        Default::default(),
        1,
    );
    assert!(run.apply(&Command::Food(3, 2, "herbchow".into(), Some(45))));
    let (x, at) = (
        run.world.exhibits().list()[0].id,
        run.world.find(500).unwrap(),
    );
    let read = (Read::Food, x, at);
    assert_eq!(read_of(&mut run.world, &run.cat, read).food_total, 45);
    // A pile that shrinks without marking the exhibit is still counted whole.
    let pile = (run.world.zoo.entities.iter_mut())
        .find(|e| e.class == "food")
        .and_then(|e| e.common.as_mut())
        .unwrap();
    pile.food = 5;
    assert_eq!(read_of(&mut run.world, &run.cat, read).food_total, 45);
    run.world.exhibits_mut().get_mut(x).unwrap().rating.dirty = true;
    assert_eq!(read_of(&mut run.world, &run.cat, read).food_total, 5);
}
