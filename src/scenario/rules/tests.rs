use super::*;
use crate::config::Config;
use crate::entity::EntityType;
use crate::research::{Branch, Category, Program};
use crate::unit::Part;
use crate::unit::testing::{amphibious_world, centre, entity, world_with};
use std::sync::Arc;

fn kind(class: &'static str, name: &str, sub: &str, name_id: i32, text: &str) -> EntityType {
    EntityType {
        class,
        type_name: name.into(),
        subtype: sub.into(),
        file: None,
        config: Some(Arc::new(Config::parse(text.as_bytes()).unwrap())),
        name_id,
        footprint: [1, 1, 1],
        height: 0,
    }
}

/// Polar bears (name id 5001, family 1, genus 10, location 3, habitat 7, era 2, Digs, attractive
/// 5), sharks (5002, family 2), goats (5003, family 1).
fn zoo_types() -> Catalogue {
    let mut cat = Catalogue::default();
    let ints = |f: i32, g: i32, l: i32, h: i32, extra: &str| {
        format!(
            "[Characteristics/Integers]\ncFamily={f}\ncGenus={g}\ncLocation={l}\ncHabitat={h}\n\
             cEra=2\n{extra}[cCompatibleTerrain]\nv=0\nv=100\n"
        )
    };
    let polar = ints(
        1,
        10,
        3,
        7,
        "cUnderwater=1\ncAttractiveness=5\ncExpansionID=1\n",
    );
    cat.push(kind("animals", "polar", "", 5001, &polar));
    let shark = ints(2, 20, 4, 8, "cUnderwater=1\ncOnlyUnderwater=1\n");
    cat.push(kind("animals", "shark", "", 5002, &shark));
    cat.push(kind(
        "animals",
        "goat",
        "",
        5003,
        &ints(1, 30, 3, 7, "cTreePref=2\ncRockPref=2\n"),
    ));
    for t in ["fences", "tankwall"] {
        cat.push(kind(t, "iron", "", 0, ""));
    }
    cat
}

/// Bears 1 in the tank and 3 on the land, shark 2 in the tank, goat 4 on the land.
fn world() -> World {
    let animals = [
        (1, "polar", (3, 3)),
        (2, "shark", (4, 3)),
        (3, "polar", (7, 3)),
        (4, "goat", (8, 3)),
    ];
    crate::unit::testing::gated(amphibious_world(2, &animals))
}

struct Parts {
    world: World,
    cat: Catalogue,
    money: Money,
    status: Status,
    research: Option<Tree>,
}

impl Parts {
    fn new(mut world: World, cat: Catalogue) -> Parts {
        let (money, status) = (Money::default(), Status::default());
        // The step recomputes the dirty exhibits before the pass (habitat rating 5.1).
        let ids: Vec<u32> = world.exhibits().list().iter().map(|x| x.id).collect();
        for id in ids {
            crate::exhibit::rating::refresh(&mut world, &cat, id, &mut || 0);
        }
        Parts {
            world,
            cat,
            money,
            status,
            research: None,
        }
    }

    /// The value of a rule with the goal's `value` 0, in January of the first year.
    fn read(&self, rule: [i32; 4]) -> i32 {
        self.value(rule, 0)
    }

    fn value(&self, rule: [i32; 4], value: i32) -> i32 {
        let game = Game {
            world: &self.world,
            cat: &self.cat,
            money: &self.money,
            status: &self.status,
            research: self.research.as_ref(),
        };
        eval(
            &rule,
            value,
            &Env::new(1, 0, Some(game)),
            &[],
            &Gui::default(),
        )
    }

    fn animal(&mut self, id: u32) -> &mut crate::animal::Animal {
        match &mut self.world.units.get_mut(id).unwrap().part {
            Part::Animal(a) => a,
            _ => panic!("not an animal"),
        }
    }
}

#[test]
fn rule_0_reads_the_accounts_truncated_and_an_unknown_category_or_table_reads_0() {
    let mut p = Parts::new(world(), zoo_types());
    p.money.month = 3;
    p.money.year = 1;
    p.money.monthly[3][2] = -1.7;
    p.money.yearly[3][1] = 250.9;
    p.money.total[3] = 9e12;
    p.money.monthly[14][2] = f32::NAN;
    assert_eq!([0, 1, 2].map(|t| p.read([0, 3, t, 0])), [-1, 250, i32::MAX]);
    assert_eq!(p.read([0, 14, 0, 0]), 0, "no number reads 0");
    for (b, t) in [
        (-1, 0),
        (31, 0),
        (i32::MAX, 0),
        (3, 3),
        (3, -1),
        (3, i32::MIN),
    ] {
        assert_eq!(p.read([0, b, t, 0]), 0, "category {b} table {t}");
    }
    // A game that ran for years: the month and year columns are cut to the tables.
    p.money.month = 99;
    p.money.year = 99;
    p.money.monthly[3][11] = 5.0;
    p.money.yearly[3][19] = 6.0;
    assert_eq!([0, 1].map(|t| p.read([0, 3, t, 0])), [5, 6]);
}

#[test]
fn rule_1_reads_the_zoo_status_after_month_arga_and_cash_truncated() {
    let mut p = Parts::new(world(), zoo_types());
    p.status.rating = 61;
    p.status.sums.animals = 4;
    p.status.sums.animal_happiness = 200;
    p.status.sums.guests = 2;
    p.status.sums.guest_happiness = -200;
    (p.status.sums.sick, p.status.sums.species) = (1, 7);
    p.money.cash = 3.9;
    let read = |p: &Parts, arga| (0..=7).map(|b| p.read([1, b, arga, 0])).collect::<Vec<_>>();
    assert_eq!(read(&p, 0), [75, 0, 61, 2, 4, 1, 7, 3]);
    assert_eq!(read(&p, 1), [75, 0, 61, 2, 4, 1, 7, 3], "month 1 is now");
    assert_eq!(read(&p, 2), [0; 8], "month 2 is later");
    assert_eq!(read(&p, i32::MAX), [0; 8]);
    assert_eq!(read(&p, i32::MIN)[2], 61);
    for b in [8, 9, 10, 12, -1, i32::MAX] {
        assert_eq!(p.read([1, b, 0, 0]), 0, "ruleb {b} reads 0");
    }
    for (cash, want) in [
        (-2.5, -2),
        (9999.6, 9999),
        (0.99, 0),
        (-0.5, 0),
        (f32::NAN, 0),
        (3.0e9, -1_294_967_296),
        (-3.0e9, 1_294_967_296),
        (1e20, 0),
        (-1e20, 0),
    ] {
        p.money.cash = cash;
        assert_eq!(p.read([1, 7, 0, 0]), want, "cash {cash}");
    }
}

#[test]
fn rule_1_ruleb_11_counts_the_awards_held_with_or_without_a_definition() {
    let mut p = Parts::new(world(), zoo_types());
    assert_eq!(p.read([1, 11, 0, 0]), 0);
    for id in [i32::MAX, 0, -1, 7, 7] {
        crate::award::add(&mut p.world.zoo.awards, id);
    }
    assert_eq!(p.read([1, 11, 0, 0]), 4);
    assert_eq!(p.read([1, 11, 1, 0]), 4, "month 1 is now");
    assert_eq!(p.read([1, 11, 2, 0]), 0, "month 2 is later");
    assert_eq!(p.read([1, 11, i32::MAX, 0]), 0);
    assert_eq!(p.read([1, 11, i32::MIN, 0]), 4);
}

#[test]
fn rule_2_counts_every_entity_by_name_id_and_subtype() {
    let mut cat = Catalogue::default();
    for (name, sub, id) in [
        ("polar", "m", 5001),
        ("polar", "f", 5001),
        ("zebra", "y", 5002),
    ] {
        cat.push(kind("animals", name, sub, id, ""));
    }
    cat.push(kind("bush", "tree", "", 7, ""));
    let world = world_with((4, 4), |z| {
        for (i, (class, name, sub)) in [
            ("animals", "polar", "m"),
            ("animals", "polar", "m"),
            ("animals", "polar", "f"),
            ("animals", "zebra", "y"),
            ("bush", "tree", ""),
            ("bush", "unknown", ""),
        ]
        .into_iter()
        .enumerate()
        {
            let mut e = entity(class, name, i as u32 + 1, centre((i as i32 % 4, 1)), 0);
            e.subtype = sub.into();
            z.entities.push(e);
        }
    });
    let p = Parts::new(world, cat);
    // ruleb 0 the name id, 1 the subtype (m f p y = 0 to 3), 2 both, 3 either.
    let counts = |b, id, sub| p.read([2, b, id, sub]);
    assert_eq!(counts(0, 5001, 9), 3);
    assert_eq!(counts(0, 7, 0), 1, "every class counts");
    assert_eq!(counts(1, 0, 0), 2);
    assert_eq!(counts(1, 0, 3), 1);
    assert_eq!(counts(2, 5001, 0), 2);
    assert_eq!(counts(2, 5001, 3), 0);
    assert_eq!(counts(3, 5001, 3), 4);
    for (b, id, sub) in [
        (4, 5001, 0),
        (-1, 5001, 0),
        (1, 0, 4),
        (1, 0, -1),
        (0, i32::MAX, 0),
    ] {
        assert_eq!(counts(b, id, sub), 0, "{b} {id} {sub}");
    }
    assert_eq!(
        Parts::new(world_with((2, 2), |_| {}), Catalogue::default()).read([2, 0, 0, 0]),
        0
    );
}

#[test]
fn rule_2_counts_a_colony_of_any_sex_age_and_state_by_the_species_name_id() {
    let mut cat = Catalogue::default();
    for sub in ["m", "f", "y"] {
        cat.push(kind("animals", "pen", sub, 5039, ""));
    }
    cat.push(kind("animals", "owl", "m", 5040, ""));
    let (w, h) = (8, 4);
    let world = world_with((w, h), |z| {
        for i in 0..18u32 {
            let (name, sub) = match i {
                16 | 17 => ("owl", "m"),
                _ => ("pen", ["m", "f", "y"][i as usize % 3]),
            };
            let at = centre((i as i32 % w, i as i32 / w));
            let mut e = entity("animals", name, i + 1, at, 0);
            e.subtype = sub.into();
            z.entities.push(e);
        }
    });
    let mut p = Parts::new(world, cat);
    // Sixteen of the species, whatever the sex; another species does not count.
    assert_eq!(p.read([2, 0, 5039, 0]), 16);
    assert_eq!(p.read([2, 0, 5040, 0]), 2);
    // A crated one and an egg are in the list and count.
    p.animal(1).crated = true;
    p.animal(2).egg = true;
    assert_eq!(p.read([2, 0, 5039, 0]), 16);
    assert_eq!(p.read([2, 0, 5039, 3]), 16);
    assert_eq!(p.read([2, 0, 0, 0]), 0, "no name id 0");
    assert_eq!(p.read([2, 0, -5039, 0]), 0);
}

#[test]
fn rule_3_counts_the_exhibits_without_the_grounds() {
    let p = Parts::new(world(), zoo_types());
    // The tank and the land exhibit; the zoo grounds are not in the list.
    assert_eq!(p.read([3, 0, 0, 0]), 2);
    assert_eq!(p.read([3, 1, 0, 0]), 2);
    // Species: bear, shark, goat; families 1 and 2. Attractiveness: 5 + 1 and 5 + 1 over two.
    assert_eq!([2, 3, 4].map(|b| p.read([3, b, 0, 0])), [3, 2, 6]);
    for b in [5, -1, i32::MAX] {
        assert_eq!(p.read([3, b, 0, 0]), 0);
    }
    let empty = Parts::new(world_with((4, 4), |_| {}), zoo_types());
    assert_eq!(
        [0, 1, 2, 3, 4].map(|b| empty.read([3, b, 0, 0])),
        [0, 0, 0, 0, 0]
    );
}

#[test]
fn rule_4_counts_animals_by_type_state_and_expansion() {
    let mut p = Parts::new(world(), zoo_types());
    let n = |p: &Parts, b, x, y| p.read([4, b, x, y]);
    // By family, genus, species, location and habitat type.
    let single = [(0, 1), (0, 2), (1, 10), (2, 5001), (3, 3), (4, 7), (4, 9)];
    assert_eq!(single.map(|(b, x)| n(&p, b, x, 0)), [3, 1, 2, 2, 3, 3, 0]);
    // The pairs: family and location, genus and location, family and habitat, genus and habitat,
    // habitat and location.
    let pairs = [
        (5, 1, 3),
        (5, 1, 4),
        (6, 10, 3),
        (7, 1, 7),
        (8, 30, 7),
        (9, 7, 3),
        (9, 8, 4),
    ];
    assert_eq!(pairs.map(|(b, x, y)| n(&p, b, x, y)), [3, 0, 2, 3, 1, 3, 1]);
    // Crated and eggs, from the units; escapes are not modelled.
    p.animal(3).crated = true;
    p.animal(4).egg = true;
    let state = [
        (10, 0),
        (11, 1),
        (11, 2),
        (12, 10),
        (13, 0),
        (14, 1),
        (15, 30),
        (15, 10),
    ];
    assert_eq!(state.map(|(b, x)| n(&p, b, x, 0)), [1, 1, 0, 1, 1, 1, 1, 0]);
    assert_eq!([16, 17, 18].map(|b| n(&p, b, 1, 0)), [0; 3]);
    // Escaped: only the flag is read, so an escaped egg counts too (6.3).
    p.animal(1).escaped = true;
    p.animal(2).escaped = true;
    p.animal(4).escaped = true;
    assert_eq!(n(&p, 16, 0, 0), 3);
    assert_eq!(
        [(17, 1), (17, 2), (18, 10), (18, 30), (18, 20)].map(|(b, x)| n(&p, b, x, 0)),
        [2, 1, 1, 1, 1]
    );
    assert_eq!(n(&p, 16, -1, 7), 3, "arga and argb are not read by 16");
    for id in [1, 2, 4] {
        p.animal(id).escaped = false;
    }
    // The expansion of the type: bears 1, the rest 0.
    assert_eq!(
        [n(&p, 19, 1, 0), n(&p, 19, 0, 0), n(&p, 19, 2, 0)],
        [2, 2, 0]
    );
    for b in [20, -1, i32::MAX, i32::MIN] {
        assert_eq!(n(&p, b, 1, 0), 0, "ruleb {b}");
    }
}

#[test]
fn rule_16_counts_the_tanks_by_wall_height() {
    let p = Parts::new(world(), zoo_types());
    // One tank, 2 steps high; the land exhibit is not a tank. `ruleb` 0 is at most, 1 at least,
    // 2 exactly.
    let n = |b, h| p.read([16, b, h, 0]);
    assert_eq!([n(0, 2), n(1, 2), n(2, 2)], [1, 1, 1]);
    assert_eq!([n(0, 1), n(1, 1), n(2, 1)], [0, 1, 0]);
    assert_eq!([n(0, 3), n(1, 3), n(2, 3)], [1, 0, 0]);
    assert_eq!(
        [n(0, -5), n(1, -5), n(0, i32::MAX), n(1, i32::MIN)],
        [0, 1, 1, 1]
    );
    assert_eq!(n(9, 2), 0, "another ruleb compares for equality");
}

#[test]
fn rules_5_and_6_average_the_suitability_of_the_animals_of_each_exhibit() {
    let p = Parts::new(world(), zoo_types());
    let shown = |p: &Parts, id| {
        let at = p.world.find(id).unwrap();
        i64::from(crate::exhibit::members::suitability(&p.world, &p.cat, at))
    };
    let (bear_tank, shark, bear_land, goat) =
        (shown(&p, 1), shown(&p, 2), shown(&p, 3), shown(&p, 4));
    let (tank, land) = ((bear_tank + shark) / 2, (bear_land + goat) / 2);
    assert!(
        bear_tank != shark && bear_land != goat,
        "{bear_tank} {shark} {bear_land} {goat}"
    );
    let value = |p: &Parts, rule, v| p.value(rule, i32::try_from(v).unwrap());
    // Rule 5: `value` while every exhibit with a matching animal averages it or more.
    let low = tank.min(land);
    assert_eq!(value(&p, [5, 0, 0, 0], low), low as i32);
    assert_eq!(value(&p, [5, 0, 0, 0], low + 1), 0);
    // By family: the bears only (family 1) and the goat; by species name id.
    let polar = bear_tank.min(bear_land);
    assert_eq!(value(&p, [5, 3, 5001, 0], polar), polar as i32);
    assert_eq!(value(&p, [5, 3, 5001, 0], polar + 1), 0);
    assert_eq!(
        value(&p, [5, 1, 1, 0], 0),
        0,
        "a value of 0 reads 0 as the rule does"
    );
    // No exhibit with a matching animal, an unknown filter: 0.
    assert_eq!(value(&p, [5, 3, 9999, 0], -1000), 0);
    // A kind outside 1 to 6 filters nothing, as 0 does.
    for b in [7, -1, i32::MAX, i32::MIN] {
        assert_eq!(value(&p, [5, b, 1, 0], low), low as i32, "ruleb {b}");
        assert_eq!(value(&p, [5, b, 1, 0], low + 1), 0, "ruleb {b}");
    }
    // Rule 6: `arga` exhibits average `value` or more, the filter value is `argb`. The tank
    // keeps its shark only; the land keeps the bears (the tank's too) and the goat, all rated
    // against it.
    let (t, l) = exhibit_ids(&p);
    let rated = |id: u32, key: &str| {
        i64::from(crate::exhibit::members::suitability_in(
            &p.world, &p.cat, id, key,
        ))
    };
    let tank = rated(t, "shark");
    let land = (2 * rated(l, "polar") + rated(l, "goat")) / 3;
    let (best, worst) = (tank.max(land), tank.min(land));
    assert_eq!(value(&p, [6, 0, 1, 0], best), best as i32);
    assert_eq!(value(&p, [6, 0, 1, 0], best + 1), 0);
    assert_eq!(value(&p, [6, 0, 2, 0], worst), worst as i32);
    assert_eq!(value(&p, [6, 0, 2, 0], worst + 1), 0);
    assert_eq!(value(&p, [6, 0, 3, 0], -1000), 0, "only two exhibits");
    let bears = rated(l, "polar");
    assert_eq!(value(&p, [6, 3, 1, 5001], bears), bears as i32);
    assert_eq!(value(&p, [6, 3, 1, 5001], bears + 1), 0);
    assert_eq!(value(&p, [6, 3, 1, 9999], -1000), 0);
}

#[test]
fn rules_5_and_6_average_eggs_and_crated_animals() {
    let mut p = Parts::new(world(), zoo_types());
    let shown = |p: &Parts, id| {
        let at = p.world.find(id).unwrap();
        i64::from(crate::exhibit::members::suitability(&p.world, &p.cat, at))
    };
    let (tank, land) = (
        (shown(&p, 1) + shown(&p, 2)) / 2,
        (shown(&p, 3) + shown(&p, 4)) / 2,
    );
    let low = tank.min(land) as i32;
    // The bears are crated and the goat is an egg: no state is tested, all of them stay.
    for id in [1, 3] {
        p.animal(id).crated = true;
    }
    p.animal(4).egg = true;
    assert_eq!(p.value([5, 0, 0, 0], low), low);
    assert_eq!(p.value([5, 0, 0, 0], low + 1), 0);
    assert_eq!(
        p.value([5, 3, 5003, 0], low.min(shown(&p, 4) as i32)),
        shown(&p, 4).min(low as i64) as i32
    );
    assert_eq!(p.value([6, 0, 2, 0], low), low);
    assert_eq!(p.value([6, 0, 2, 0], low + 1), 0);
    // Only crated bears and an egg stand there: a filter on them still finds the exhibits.
    assert_eq!(p.value([5, 3, 5001, 0], -1000), -1000);
    assert_eq!(p.value([6, 3, 1, 5003], -1000), -1000);
}

/// The ids of the tank and the land exhibit of [`world`].
fn exhibit_ids(p: &Parts) -> (u32, u32) {
    let list = p.world.exhibits().list();
    let tank = list.iter().find(|x| x.tank.is_some()).unwrap().id;
    (tank, list.iter().find(|x| x.tank.is_none()).unwrap().id)
}

#[test]
fn rule_6_keeps_the_animals_whose_home_is_the_exhibit() {
    let mut p = Parts::new(world(), zoo_types());
    // The bears are amphibious and the land beside their tank is their home; the shark and the
    // goat have their own. `arga` 2 asks for both exhibits, the value -1000 only counts them.
    let n = |p: &Parts, b, x, arga| p.value([6, b, arga, x], -1000);
    // The shark is kept by the tank only, the goat by the land only: one exhibit each.
    assert_eq!([n(&p, 3, 5002, 1), n(&p, 3, 5002, 2)], [-1000, 0]);
    assert_eq!([n(&p, 3, 5003, 1), n(&p, 3, 5003, 2)], [-1000, 0]);
    // The bears are the land's, even those that swim in the tank.
    assert_eq!([n(&p, 3, 5001, 1), n(&p, 3, 5001, 2)], [-1000, 0]);
    // With no gate on the land the bears have no home: the tank keeps its own.
    let (_, land) = exhibit_ids(&p);
    p.world.exhibits_mut().get_mut(land).unwrap().gate = None;
    assert_eq!(n(&p, 3, 5001, 2), -1000);
    // The land gathers the tank's animals too: the shark has its home in the tank, so the land
    // still ignores it.
    assert_eq!(n(&p, 3, 5002, 2), 0);
}

#[test]
fn rule_6_needs_one_counted_exhibit() {
    let p = Parts::new(world(), zoo_types());
    // No animal passes the filter: no exhibit has an average, whatever `arga`.
    for arga in [0, -1, i32::MIN, 1, i32::MAX] {
        assert_eq!(p.value([6, 3, arga, 9999], -1000), 0, "arga {arga}");
    }
    // One exhibit counted: `arga` of 0 or less asks for that one only.
    for arga in [0, -1, i32::MIN, 1] {
        assert_eq!(p.value([6, 3, arga, 5003], -1000), -1000, "arga {arga}");
    }
    assert_eq!(p.value([6, 3, i32::MAX, 5003], -1000), 0);
    // Counted, but below the value.
    assert_eq!(p.value([6, 3, 0, 5003], i32::MAX), 0);
}

#[test]
fn rule_10_answers_a_press_for_every_non_zero_ruleb() {
    let env = Env::new(1, 0, None);
    let gui = Gui::default();
    let ask = |b| eval(&[10, b, 5, 0], 7, &env, &[], &gui);
    assert_eq!(ask(2), 0, "the first question makes the entry, not a press");
    gui.pressed(5, None);
    assert_eq!(ask(2), 7, "ruleb 2 answers the press");
    assert_eq!(ask(2), 0, "the press is consumed");
    gui.pressed(5, None);
    assert_eq!(ask(-1), 7, "a negative ruleb is a press too");
    gui.pressed(5, None);
    assert_eq!(ask(0), 0, "ruleb 0 reads the shown state, not a press");
    gui.sync(&|id| id == 5, &|_| Vec::new());
    assert_eq!(ask(0), 7, "ruleb 0 reads shown");
    assert_eq!(ask(1), 7, "ruleb 0 did not consume the press");
}

#[test]
fn rules_that_read_the_game_read_0_without_one() {
    let env = Env::new(1, 0, None);
    for rule in [0, 1, 2, 3, 4, 5, 6, 16] {
        assert_eq!(
            eval(&[rule, 0, 0, 0], 0, &env, &[], &Gui::default()),
            0,
            "rule {rule}"
        );
    }
}

fn listed(p: &mut Parts, x: u32) -> &mut Vec<u32> {
    &mut p.world.exhibits_mut().get_mut(x).unwrap().rating.animals
}

#[test]
fn rules_5_and_6_read_the_stored_animal_lists_recomputed_first() {
    let mut p = Parts::new(world(), zoo_types());
    let (tank, _) = exhibit_ids(&p);
    let shark = p.world.find(2).unwrap();
    let shown = |p: &Parts| {
        i64::from(crate::exhibit::members::suitability(
            &p.world, &p.cat, shark,
        ))
    };
    let low = shown(&p);
    // The shark stands in the tank but is not in its stored list: rule 5 no longer sees it
    // and rule 6 gives the tank no animal, so only the land counts.
    listed(&mut p, tank).retain(|&id| id != 2);
    assert_eq!(
        p.value([6, 3, 1, 5002], -1000),
        0,
        "the list is the shark's"
    );
    assert_eq!(
        p.value([5, 3, 5002, 0], low as i32),
        0,
        "no exhibit counted"
    );
    // Back in the list, it counts.
    listed(&mut p, tank).push(2);
    assert_eq!(p.value([5, 3, 5002, 0], low as i32), low as i32);
}

/// A tree of one branch (name 10), one category (20) of programs 31 (cost 5, progress 5) and 32
/// (cost 5, progress 4), and an empty category (21).
fn tree() -> Tree {
    let program = |name, progress| Program {
        name,
        cost: 5.0,
        progress,
        ..Program::default()
    };
    let category = |name, programs| Category {
        name,
        programs,
        ..Category::default()
    };
    Tree {
        branches: vec![Branch {
            name: 10,
            categories: vec![
                category(20, vec![program(31, 5.0), program(32, 4.0)]),
                category(21, vec![]),
                // A second record with the name of the first program is never reached.
                category(22, vec![program(31, 0.0)]),
            ],
            ..Branch::default()
        }],
        ..Tree::default()
    }
}

fn research_of(p: &Parts, ids: &[i32]) -> i32 {
    let game = Game {
        world: &p.world,
        cat: &p.cat,
        money: &p.money,
        status: &p.status,
        research: p.research.as_ref(),
    };
    research(ids, &Env::new(1, 0, Some(game)))
}

#[test]
fn rule_13_counts_the_listed_ids_that_are_complete() {
    let mut p = Parts::new(world(), zoo_types());
    p.research = Some(tree());
    // A program complete at its cost, a program short of it, a category with a short program, an
    // empty category, a branch (never), an unknown id, an id listed twice counts twice.
    assert_eq!(research_of(&p, &[31]), 1);
    assert_eq!(research_of(&p, &[32]), 0);
    assert_eq!(research_of(&p, &[20]), 0);
    assert_eq!(research_of(&p, &[21]), 1);
    assert_eq!(research_of(&p, &[10]), 0);
    assert_eq!(research_of(&p, &[99, 0, -1, i32::MAX]), 0);
    assert_eq!(research_of(&p, &[31, 31, 21, 32, 10]), 3);
    assert_eq!(research_of(&p, &[]), 0);
    // The first record found decides: the second program 31 is not complete, the first is.
    assert_eq!(research_of(&p, &[22]), 0);
    // Progress moves the count.
    p.research.as_mut().unwrap().branches[0].categories[0].programs[1].progress = 5.0;
    assert_eq!(research_of(&p, &[20, 32]), 2);
    // No tree: nothing is complete.
    p.research = None;
    assert_eq!(research_of(&p, &[31, 21]), 0);
}

#[test]
fn rule_13_counts_a_branch_complete_when_all_its_categories_are_with_the_fixes() {
    let mut p = Parts::new(world(), zoo_types());
    p.research = Some(tree());
    let set = |p: &mut Parts, fixes: bool, progress: f32| {
        p.world.fixes = fixes;
        let t = p.research.as_mut().unwrap();
        for c in &mut t.branches[0].categories {
            for g in &mut c.programs {
                g.progress = progress;
            }
        }
    };
    // Every program complete: never counted in the faithful game, counted with the fixes.
    set(&mut p, false, 5.0);
    assert_eq!(research_of(&p, &[10]), 0);
    set(&mut p, true, 5.0);
    assert_eq!(research_of(&p, &[10, 10]), 2);
    // One program short.
    set(&mut p, true, 4.0);
    assert_eq!(research_of(&p, &[10]), 0);
    // A branch with no category is complete.
    p.research.as_mut().unwrap().branches[0].categories.clear();
    assert_eq!(research_of(&p, &[10]), 1);
    p.world.fixes = false;
    assert_eq!(research_of(&p, &[10]), 0);
}

#[test]
fn rule_13_reads_every_arga_of_the_goal_section_and_no_other_key() {
    use crate::scenario::Scenario;
    let text = "[goals]\ngoal=r\n[r]\nrulea=13\nruleb=5\narga=31\narga=32\narga=31\nargb=21\n\
        type=0\nvalue=2\n";
    let main = Config::parse(text.as_bytes()).unwrap();
    let mut p = Parts::new(world(), zoo_types());
    p.research = Some(tree());
    let mut s = Scenario::build("s.scn", &main, &[]);
    let pass = |s: &mut Scenario, p: &Parts| {
        let game = Game {
            world: &p.world,
            cat: &p.cat,
            money: &p.money,
            status: &p.status,
            research: p.research.as_ref(),
        };
        s.update(
            crate::scenario::PERIOD,
            &Env::new(1, 0, Some(game)),
            &mut Vec::new(),
        );
        s.states()[1]
    };
    // 31 twice is 2: the goal is met; the single value of an `arga` read as the first only would
    // count 1.
    assert_eq!(pass(&mut s, &p), 1);
    let mut s = Scenario::build("s.scn", &main, &[]);
    p.research.as_mut().unwrap().branches[0].categories[0].programs[0].progress = 0.0;
    assert_eq!(pass(&mut s, &p), 0);
}

/// The state of the first goal of a freeform award file `goals` (a goal named `animal_care`, a rule 1
/// goal that the file gives `extra` keys), in `month`, in the file `file`.
fn care_state(file: &str, extra: &str, month: i32, fixes: bool) -> u32 {
    use crate::scenario::Scenario;
    let main = Config::parse(b"[desc]\nname=1\n").unwrap();
    let text =
        format!("[goals]\ngoal=animal_care\n[animal_care]\nrulea=1\nruleb=5\narga=11\n{extra}");
    let cfg = Config::parse(text.as_bytes()).unwrap();
    let mut s = Scenario::build("s.scn", &main, &[(file.to_string(), cfg)]);
    let mut p = Parts::new(world(), zoo_types());
    p.world.fixes = fixes;
    let game = Game {
        world: &p.world,
        cat: &p.cat,
        money: &p.money,
        status: &p.status,
        research: None,
    };
    s.update(
        crate::scenario::PERIOD,
        &Env::new(month, 0, Some(game)),
        &mut Vec::new(),
    );
    s.states()[1]
}

#[test]
fn with_the_fixes_the_animal_care_award_goal_takes_three_sick_animals_and_waits_for_its_month() {
    let file = "freeform/awards.scn";
    // Faithful: no value reads 0, "below 0" never holds.
    assert_eq!(care_state(file, "type=4\n", 11, false), 0);
    assert_eq!(care_state(file, "type=4\n", 12, false), 0);
    // Enhanced: not before total month 11, then the no sick animal is below 3.
    assert_eq!(care_state(file, "type=4\n", 10, true), 0);
    assert_eq!(care_state(file, "type=4\n", 0, true), 0);
    assert_eq!(care_state(file, "type=4\n", 11, true), 2);
    assert_eq!(care_state(file, "type=4\n", 12, true), 2);
    // A value the file gives is kept, and another file's goal gets no default.
    assert_eq!(care_state(file, "type=4\nvalue=0\n", 11, true), 0);
    assert_eq!(care_state("freeform/other.scn", "type=4\n", 11, true), 0);
}

#[test]
fn with_the_fixes_a_below_goal_of_rule_1_waits_for_its_month_and_others_do_not() {
    // A given value of 3: faithful, the goal holds from the first pass; enhanced, from month 11.
    let file = "freeform/other.scn";
    assert_eq!(care_state(file, "type=4\nvalue=3\n", 10, false), 2);
    assert_eq!(care_state(file, "type=4\nvalue=3\n", 10, true), 0);
    assert_eq!(care_state(file, "type=4\nvalue=3\n", 11, true), 2);
    // Types 1 and 7 wait too; type 3 ("at least") is not a below goal and is read as before.
    assert_eq!(care_state(file, "value=3\ntype=1\n", 10, true), 0);
    assert_eq!(care_state(file, "value=3\ntype=7\n", 10, true), 0);
    assert_eq!(care_state(file, "value=0\ntype=3\n", 10, true), 2);
}

/// A show info 1000 with two typed records (keys 5400 scripted and 5402 not), 2000 with one.
fn shows(p: &mut Parts) {
    use crate::zoo::{ShowInfo, TypeRecord};
    let f = |v: f32| v.to_bits();
    let mut a = ShowInfo::new(1001, 0, 0);
    let mut b = ShowInfo::new(1000, 0, 0);
    a.receipts = [f(10.0), f(20.0), f(300.0)];
    a.upkeep = [f(1.0), f(6.0), f(50.0)];
    a.attendance = [1, 2, 7];
    let mut x = TypeRecord::new(5400, 2000, 0);
    x.receipts = [f(1.0), f(2.0), f(30.0)];
    x.attendance = [0, 1, 4];
    let y = TypeRecord::new(5402, u16::MAX, 0);
    let z = TypeRecord::new(5040, 2001, 0);
    a.records = vec![z, x, y];
    b.receipts = [f(0.0), f(1.5), f(100.7)];
    b.upkeep = [f(0.0), f(0.0), f(0.2)];
    b.attendance = [0, 0, 3];
    p.world.zoo.shows.infos = vec![Some(a), None, Some(b)];
}

#[test]
fn rule_15_sums_the_show_figures_in_single_precision_and_truncates() {
    let mut p = Parts::new(world(), zoo_types());
    assert_eq!(p.read([15, 3, 0, 0]), 0, "no show");
    shows(&mut p);
    let all = |p: &Parts, b| p.read([15, b, 0, 0]);
    // The shows' own figures (arga 0 or less): last month, cumulative, the same minus upkeep.
    assert_eq!([0, 1, 2, 3, 4].map(|b| all(&p, b)), [21, 400, 15, 350, 10]);
    assert_eq!(p.read([15, 3, -7, 0]), 350, "arga below 0 is the same");
    assert_eq!(p.read([15, 3, i32::MIN, 0]), 350);
    // A species: the show info 1001 holds three records, two with a script, so its upkeep is
    // shared by 2; the record 5402 has the script id 0xffff and is found but not counted in n.
    let one = |p: &Parts, b, t| p.read([15, b, t, 0]);
    assert_eq!([0, 1, 2, 3, 4].map(|b| one(&p, b, 5400)), [2, 30, -1, 5, 4]);
    assert_eq!(one(&p, 3, 5402), -25);
    // An unknown species adds nothing; a ruleb above 4 or negative reads 0.
    assert_eq!(one(&p, 3, 4999), 0);
    for b in [5, -1, i32::MAX, i32::MIN] {
        assert_eq!([b].map(|b| one(&p, b, 5400)), [0]);
        assert_eq!(p.read([15, b, 0, 0]), 0, "ruleb {b}");
    }
    // The sum is truncated toward 0: -3 + -0.5 gives -3, and 0.9 gives 0.
    p.world.zoo.shows.infos[0].as_mut().unwrap().upkeep[1] = 1.0f32.to_bits();
    assert_eq!(
        p.read([15, 2, 5040, 0]),
        0,
        "receipts 0 minus 1/2 gives -0.5, cut to 0"
    );
    // A show with no scripted record shares by 1.
    let mut c = crate::zoo::ShowInfo::new(1002, 0, 0);
    c.receipts[2] = 10.0f32.to_bits();
    c.upkeep[2] = 7.0f32.to_bits();
    c.records = vec![crate::zoo::TypeRecord::new(5402, u16::MAX, 0)];
    p.world.zoo.shows.infos.push(Some(c));
    assert_eq!(one(&p, 3, 5402), -32);
}

#[test]
fn rule_15_keeps_the_low_32_bits_of_the_chopped_64_bit_sum_and_gives_0_outside_the_range() {
    let mut p = Parts::new(world(), zoo_types());
    for (v, want) in [
        (3.0e9f32, -1_294_967_296),
        (-3.0e9, 1_294_967_296),
        (1e20, 0),
        (-1e20, 0),
        (f32::NAN, 0),
    ] {
        let mut i = crate::zoo::ShowInfo::new(1, 0, 0);
        i.receipts[2] = v.to_bits();
        p.world.zoo.shows.infos = vec![Some(i)];
        assert_eq!(p.read([15, 1, 0, 0]), want, "figure {v}");
    }
}

/// The goals of the shipped Marine Mania scenario 32 name programs of its research tree; each is
/// complete once its progress reaches its cost, and the goals of the shipped extra file read the
/// show figure 3 of the shows 5040, 5414, 5400 and 5402 (scenarios 6.1, 6.2).
#[test]
#[ignore = "needs the game: set ZT_DATA_DIR to the install folder"]
fn full_game_scn32_research_goals_and_unlock02_show_goals() {
    use crate::config::to_int;
    let dir = std::env::var_os("ZT_DATA_DIR").expect("ZT_DATA_DIR is not set");
    if !crate::fixtures::with_expansions("full_game_scn32", &dir) {
        return;
    }
    let vfs = crate::vfs::Vfs::open(std::path::Path::new(&dir)).unwrap();
    let file = "scenario/scn32/scn32.scn";
    let cfg = Config::parse(&vfs.read(file).unwrap()).unwrap();
    let mut tree = Tree::of_scenario(&vfs, file, &mut || 0).unwrap();
    let names = [
        "RESEARCH_MANATEE",
        "RESEARCH_BELUGA",
        "RESEARCH_MANTARAY",
        "RESEARCH_HUMPBACK",
    ];
    for name in names {
        let s = cfg.section(name).unwrap();
        let ids: Vec<i32> = (s.get_all("arga").iter())
            .filter_map(|v| to_int(v))
            .collect();
        assert_eq!(ids.len(), 1, "{name}");
        assert_eq!(s.get("rulea").and_then(to_int), Some(13), "{name}");
        assert!(!tree.id_complete(ids[0], false), "{name} starts incomplete");
        for p in tree.branches.iter_mut().flat_map(|b| &mut b.categories) {
            for p in p.programs.iter_mut().filter(|p| p.name == ids[0]) {
                p.progress = p.cost;
            }
        }
        assert!(
            tree.id_complete(ids[0], false),
            "{name} is complete at its cost"
        );
    }
    let cfg = Config::parse(&vfs.read("freeform/unlock02.scn").unwrap()).unwrap();
    let shows = [
        ("sea_lion_show_rule", 5040),
        ("sea_otter_show_rule", 5414),
        ("orca_show_rule", 5400),
        ("dolphin_show_rule", 5402),
    ];
    for (name, id) in shows {
        let s = cfg.section(name).unwrap();
        let int = |k: &str| s.get(k).and_then(to_int).unwrap_or(0);
        assert_eq!(
            (int("rulea"), int("ruleb"), int("arga")),
            (15, 3, id),
            "{name}"
        );
    }
}
