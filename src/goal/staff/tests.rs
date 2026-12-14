//! A keeper's round on two pens: the choice, the food, the heal, the dung and the way in.

use super::*;
use crate::animal::Animal;
use crate::behaviour::{Call, Data, Heard, Number, Row, Timing, parse_call};
use crate::entity::Catalogue;
use crate::fixtures::unit_ty;
use crate::money::Money;
use crate::sim::Sim;
use crate::unit::testing::{centre, entity, rates, world_with};
use crate::world::World;
use crate::zoo::{Clocks, Entity, HabitatInfo};
use std::collections::HashMap;

const KEEPER: u32 = 1;
const ZEBRA_A: u32 = 10;
const ZEBRA_B: u32 = 11;
/// The pens: corners (left, top, right, bottom) and the column of the gate on the south side.
const PEN_A: (i32, i32, i32, i32, i32) = (3, 2, 7, 5, 5);
const PEN_B: (i32, i32, i32, i32, i32) = (12, 2, 16, 5, 14);

fn fences(e: &mut Vec<Entity>, (x0, y0, x1, y1, gate): (i32, i32, i32, i32, i32)) {
    for (x, y) in (x0..=x1).flat_map(|x| (y0..=y1).map(move |y| (x, y))) {
        for (d, outside) in [(0, y == y0), (2, x == x1), (4, y == y1), (6, x == x0)] {
            if outside {
                let mut piece =
                    entity("fences", "exhibit", 100 + e.len() as u32, centre((x, y)), d);
                if (x, y, d) == (gate, y1, 4) {
                    piece.subtype = "g".into();
                }
                e.push(piece);
            }
        }
    }
}

fn animal(id: u32, tile: (i32, i32)) -> Entity {
    let mut zebra = entity("animals", "zebra", id, centre(tile), 0);
    zebra.subtype = "f".into();
    zebra
}

/// A 22 by 12 map: the pens of `pens`, a zebra in each and the zookeeper on the grounds at (1, 9).
fn zoo(pens: &[(i32, i32, i32, i32, i32)], extra: &[Entity]) -> World {
    world_with((22, 12), |z| {
        for (n, &pen) in pens.iter().enumerate() {
            fences(&mut z.entities, pen);
            z.entities.push(animal(ZEBRA_A + n as u32, (pen.0, pen.1)));
            z.habitat_tiles.push((pen.0, pen.1));
            z.habitat_gates.push(((pen.4, pen.3), 4));
            z.habitat_info.push(HabitatInfo {
                name: format!("Pen {n}"),
                stats: [0; 9],
                created: 0,
                viewing: 0,
                serviced: 0,
            });
        }
        z.entities.extend(extra.iter().cloned());
        let mut keeper = entity("keeper", "keeper", KEEPER, centre((1, 9)), 2);
        keeper.subtype = "m".into();
        z.entities.push(keeper);
    })
}

/// The zebras stand still and neither age, eat, dung nor fall ill by themselves: called after the
/// first step, which creates their state.
fn calm(w: &mut World) {
    for id in [ZEBRA_A, ZEBRA_B] {
        if let Some(u) = w.units.get_mut(id) {
            u.goal.record.task = 134;
            u.part = crate::unit::Part::Animal(Animal {
                counters: [1000; 16],
                crowd_direction: -1,
                life: 5000,
                health: 500,
                ..Animal::default()
            });
        }
    }
}

fn zebra(w: &mut World, id: u32) -> &mut Animal {
    match w.units.get_mut(id).map(|u| &mut u.part) {
        Some(crate::unit::Part::Animal(a)) => a,
        _ => panic!("no zebra {id}"),
    }
}

fn catalogue() -> Catalogue {
    let mut cat = Catalogue::default();
    let keeper = "cFoodPerTile=1000\ncSicklyAnimalPct=15\ncDirt=6062\ncDirt=6093";
    for t in [
        unit_ty("keeper", "keeper", "m", 9500, keeper),
        unit_ty(
            "animals",
            "zebra",
            "f",
            1,
            "cNeededFood=100\ncPurchaseCost=1000\n[f/tricks]\ntrick=a\n",
        ),
        unit_ty(
            "food",
            "food",
            "herbchow",
            6060,
            "cPurchaseCost=50\ncMaxFoodUnits=1000\ncFood=1",
        ),
        unit_ty("objects", "other", "poo", 6062, "cStink=1"),
        unit_ty(
            "building",
            "compost",
            "",
            8026,
            "cCommerce=1\n[Characteristics/Floats]\ncDefaultCost=50\n[Satisfies]\ncompost",
        ),
    ] {
        cat.push(t);
    }
    cat
}

/// The sets of the keeper: the walk ends on arrival, the others last a few frames.
struct Sets(HashMap<String, Vec<Call>>);

fn sets() -> Sets {
    let call = |c: &str| vec![parse_call(c.as_bytes()).unwrap().0];
    let walk = ("bWalk", call("fWalk(0,0)"));
    let play =
        ["bFeedHerb", "bHeal", "bClean", "bSick", "bDoneSick"].map(|n| (n, call("fPlay(a)")));
    Sets(HashMap::from_iter(
        std::iter::once(walk)
            .chain(play)
            .map(|(n, c)| (n.into(), c)),
    ))
}

impl Data for Sets {
    fn set(&self, _: &Entity, name: &str) -> Option<&[Call]> {
        self.0.get(name).map(Vec::as_slice)
    }
    fn ambient(&self, _: &Entity, _: usize) -> &[Row] {
        &[]
    }
    fn timing(&self, _: &Entity, name: &str) -> Option<Timing> {
        let count = match name {
            "a" => 4,
            "idle" | "walk" | "trot" | "run" => 1,
            _ => return None,
        };
        Some(Timing { count, delay: 100 })
    }
    fn number(&self, _: &Entity, number: &Number) -> i32 {
        rates(number)
    }
    fn sound(&self, _: &Entity, _: &str) -> Option<Heard> {
        None
    }
}

struct Game {
    w: World,
    sim: Sim,
    money: Money,
    cat: Catalogue,
    data: Sets,
    log: Vec<String>,
    said: Vec<(i32, Vec<String>)>,
}

impl Game {
    fn new(pens: &[(i32, i32, i32, i32, i32)]) -> Game {
        Game::with(pens, &[], b"")
    }

    /// The pens, more pieces on the map and the ini text the first step already runs on.
    fn with(pens: &[(i32, i32, i32, i32, i32)], extra: &[Entity], ini: &[u8]) -> Game {
        let mut sim = Sim::new(b"");
        sim.set_seed(1);
        sim.start_game(22 * 12, Clocks::default());
        let (mut w, cat, data) = (zoo(pens, extra), catalogue(), sets());
        if !ini.is_empty() {
            w.units.set_ini(ini);
        }
        let mut g = Game {
            w,
            sim,
            money: Money::default(),
            cat,
            data,
            log: Vec::new(),
            said: Vec::new(),
        };
        g.run(1);
        calm(&mut g.w);
        g
    }

    fn run(&mut self, steps: usize) {
        for _ in 0..steps {
            let (w, money) = (&mut self.w, &mut self.money);
            self.sim
                .step_game(&self.data, &self.cat, w, money, 67, |_, _, _| {});
            let units = w
                .units
                .take_lines()
                .into_iter()
                .map(|l| format!("unit {l}"));
            let staff = w
                .units
                .take_staff_lines()
                .into_iter()
                .map(|l| format!("staff {l}"));
            let animals = w
                .units
                .take_animal_lines()
                .into_iter()
                .map(|l| format!("animal {l}"));
            self.log.extend(units.chain(staff).chain(animals));
            self.said
                .extend(w.units.take_messages().into_iter().map(|(m, _, n)| (m, n)));
        }
    }

    /// The lines of the log that start with one of the words, in order.
    fn lines(&self, words: &[&str]) -> Vec<&str> {
        let wanted = |l: &&String| words.iter().any(|w| l.contains(w));
        self.log.iter().filter(wanted).map(String::as_str).collect()
    }

    fn exhibit(&self, tile: (i32, i32)) -> u32 {
        self.w
            .exhibits()
            .region(tile.1 as usize * 22 + tile.0 as usize)
            .unwrap()
    }

    fn put(&mut self, ty: &str, tile: (i32, i32), units: i32) -> bool {
        let (class, kind) = if ty == "poo" {
            ("objects", "other")
        } else {
            ("food", "food")
        };
        let found = self
            .cat
            .find(class, kind.as_bytes(), ty.as_bytes())
            .unwrap();
        dirt::put(&mut self.w, found, (class, kind, ty), tile, 0, units)
    }
}

#[test]
fn a_keeper_feeds_the_hungry_exhibit_pays_for_it_and_notes_the_service() {
    let mut g = Game::new(&[PEN_A]);
    zebra(&mut g.w, ZEBRA_A).hunger = 100;
    let pen = g.exhibit((4, 3));
    g.run(1500);
    let round = g.lines(&["staff go", "habitatduties", "staff job", "staff done"]);
    let kept: Vec<&str> = round.iter().map(|l| l.split_once(' ').unwrap().1).collect();
    assert_eq!(
        kept[..6],
        [
            format!("staff go 1 {pen}").as_str(),
            "unit goal 1 habitatduties 0 - -",
            "staff job 1 PutFood",
            "staff job 1 PuttingFood",
            "staff job 1 none",
            format!("staff done 1 {pen}").as_str(),
        ]
        .map(|l| l.split_once(' ').unwrap().1),
        "{round:?}"
    );
    // One pile of 1000 units in the pen, paid as animal food, the service noted.
    let piles = food::pieces(&g.w, &g.cat, &[pen], 0);
    assert_eq!(piles.iter().map(|p| p.left).collect::<Vec<_>>(), [1000]);
    assert_eq!(g.money.total[crate::money::ANIMAL_FOOD], 50.0);
    assert_eq!(g.money.cash, -50.0);
    let x = g.w.exhibits().get(pen).unwrap();
    assert_eq!((x.stats.upkeep[1], x.rating.coming), (50.0, 0));
    assert!(x.rating.serviced > 0);
    // The gate opened and closed round him (his walks after the duties draw since the
    // reachability test draws, habitat rating 5.8, and may pass it again).
    let gates = g.lines(&["unit gate 1"]);
    let gates: Vec<&str> = gates
        .iter()
        .filter_map(|l| l.split(' ').rev().nth(1))
        .collect();
    assert_eq!(gates[..4], ["open", "close", "open", "close"], "in and out");
}

/// Runs the game with the first zebra on its way home: the return flag up at every step and no
/// task, so that no return completes and lowers it.
fn homeward(g: &mut Game) {
    for _ in 0..2500 {
        let u = g.w.units.get_mut(ZEBRA_A).unwrap();
        (u.back, u.goal.record.task) = (true, 0);
        g.run(1);
    }
}

#[test]
fn a_keeper_does_not_heal_a_sick_animal_that_is_in_a_show() {
    // Shows 32.3 point 6: a sickly performer on its way home is no candidate, though it is nearer.
    let sick = |g: &mut Game, id| zebra(&mut g.w, id).health = 100;
    let mut g = Game::with(&[PEN_A], &[animal(ZEBRA_B, (7, 2))], b"");
    calm(&mut g.w);
    assert!(g.put("herbchow", (6, 4), 1000));
    sick(&mut g, ZEBRA_A);
    sick(&mut g, ZEBRA_B);
    homeward(&mut g);
    assert_eq!(
        zebra(&mut g.w, ZEBRA_A).health,
        100,
        "the performer is left"
    );
    assert_eq!(
        zebra(&mut g.w, ZEBRA_B).health,
        500,
        "the farther one is healed"
    );
    // With no other candidate the job ends with no target.
    let mut g = Game::new(&[PEN_A]);
    assert!(g.put("herbchow", (6, 4), 1000));
    sick(&mut g, ZEBRA_A);
    homeward(&mut g);
    assert_eq!(zebra(&mut g.w, ZEBRA_A).health, 100);
    assert!(g.lines(&["animal heal"]).is_empty());
}

#[test]
fn a_keeper_heals_a_sick_animal_then_rakes_the_dung_and_pays_the_medicine() {
    let mut g = Game::new(&[PEN_A]);
    let pen = g.exhibit((4, 3));
    // Food is there already; the zebra is sick, and a pile of dung lies in the pen.
    assert!(g.put("herbchow", (6, 4), 1000));
    assert!(g.put("poo", (6, 3), 0));
    zebra(&mut g.w, ZEBRA_A).health = 100;
    g.run(2500);
    let jobs: Vec<&str> = g
        .lines(&["staff job"])
        .iter()
        .map(|l| l.rsplit(' ').next().unwrap())
        .collect();
    assert_eq!(
        jobs,
        [
            "HealAnimal",
            "HealingAnimal",
            "none",
            "CleanDirt",
            "CleaningDirt",
            "none"
        ],
        "food first, then the heal, then the dung"
    );
    assert_eq!(zebra(&mut g.w, ZEBRA_A).health, 500);
    assert_eq!(g.money.total[crate::money::ANIMAL_HEALTH], 200.0);
    assert!(g.lines(&["animal heal 10"]).len() == 1);
    // The pile is gone and nothing is held.
    let dung = service::dung(
        &g.w,
        &g.cat,
        pen,
        type_of(&g.cat, &g.w.zoo.entities[g.w.find(KEEPER).unwrap()]).unwrap(),
    );
    assert!(dung.is_empty());
    assert!(!g.w.units.get(ZEBRA_A).unwrap().held);
}

#[test]
fn the_compost_pays_for_the_dung_a_keeper_rakes() {
    let compost = entity("building", "compost", 99, centre((18, 9)), 4);
    let mut g = Game::with(&[PEN_A], &[compost], b"");
    assert!(g.put("herbchow", (6, 4), 1000));
    assert!(g.put("poo", (6, 3), 0));
    g.run(2500);
    assert_eq!(g.lines(&["staff job 1 CleaningDirt"]).len(), 1);
    // The pile is raked: the compost has the use and the cash the recycling amount, booked as a
    // construction refund.
    assert!(!g.w.zoo.entities.iter().any(|e| e.subtype == "poo"));
    assert_eq!(g.w.units.buildings[&99].income[2], 50.0);
    assert_eq!(g.money.cash, 50.0);
    assert_eq!(g.money.total[crate::money::CONSTRUCTION_REFUND], 50.0);
}

#[test]
fn the_last_animal_going_calls_the_workers_for_the_dung_and_the_food_left() {
    let mut g = Game::new(&[PEN_A]);
    let pen = g.exhibit((4, 3));
    assert!(g.put("herbchow", (6, 4), 1000));
    assert!(g.put("poo", (6, 3), 0));
    // The pen is rated with its animal; the next rating finds it empty.
    g.run(120);
    assert!(
        g.w.units.pool.tasks.is_empty(),
        "no call while an animal is there"
    );
    assert!(g.w.remove(ZEBRA_A));
    g.w.exhibits_mut().mark(pen);
    g.run(3);
    let tile = |p: (i32, i32)| p.1 as usize * 22 + p.0 as usize;
    let calls: Vec<_> = (g.w.units.pool.tasks.iter())
        .map(|t| (t.job, t.tile))
        .collect();
    assert_eq!(
        calls,
        [(11, tile((6, 3))), (11, tile((6, 4)))],
        "the order of the exhibit's tiles"
    );
    // The animal count stays at 0: another rating calls nobody again.
    g.w.exhibits_mut().mark(pen);
    g.run(3);
    assert_eq!(g.w.units.pool.tasks.len(), 2);
}

#[test]
fn the_exhibit_with_the_most_trouble_comes_first_and_one_keeper_goes_to_a_place() {
    let mut g = Game::new(&[PEN_A, PEN_B]);
    let (a, b) = (g.exhibit((4, 3)), g.exhibit((13, 3)));
    let cat = catalogue();
    let keeper = type_of(&cat, &g.w.zoo.entities[g.w.find(KEEPER).unwrap()]).unwrap();
    let choose = |g: &mut Game, here| service::choose(&mut g.w, &cat, keeper, &[], here, &[]);
    // The keeper that the first step sent to the first pen is not on his way here.
    g.w.exhibits_mut().get_mut(a).unwrap().rating.coming = 0;
    // Both are due (never serviced) and tie: the list order wins, the one he stands in does not.
    assert_eq!(
        (choose(&mut g, None), choose(&mut g, Some(a))),
        (Some(a), Some(b))
    );
    // A hungry zebra with no food puts its exhibit first.
    zebra(&mut g.w, ZEBRA_B).hunger = 100;
    assert_eq!(choose(&mut g, None), Some(b));
    // A keeper on his way keeps the first pass away; the second needs a long wait.
    g.w.exhibits_mut().get_mut(b).unwrap().rating.coming = 1;
    assert_eq!(choose(&mut g, None), Some(a));
    g.w.exhibits_mut().get_mut(a).unwrap().rating.coming = 1;
    assert_eq!(choose(&mut g, None), None);
    g.w.units.ai_ticks = 5000;
    assert_eq!(choose(&mut g, None), Some(b));
    // Serviced a moment ago, with nothing wrong: no exhibit needs him.
    zebra(&mut g.w, ZEBRA_B).hunger = 0;
    for x in [a, b] {
        let e = g.w.exhibits_mut().get_mut(x).unwrap();
        (e.rating.coming, e.rating.serviced) = (0, 4990);
    }
    assert_eq!(choose(&mut g, None), None);
    g.w.units.service_interval = 5;
    assert_eq!(choose(&mut g, None), Some(a), "10 ticks are more than 5");
    // Assigned exhibits only.
    assert_eq!(
        service::choose(&mut g.w, &cat, keeper, &[b], None, &[]),
        Some(b)
    );
}

#[test]
fn a_blocked_entrance_posts_its_message_and_the_keeper_wanders_on_without_a_hold_on_the_gate() {
    // A pen of two tiles whose both tiles are full of bushes.
    let mut g = Game::new(&[(5, 2, 5, 3, 5)]);
    let pen = g.exhibit((5, 2));
    for tile in [(5, 2), (5, 3)] {
        for (dx, dy) in [(16, 16), (48, 16), (16, 48), (48, 48)] {
            let mut bush = entity("bush", "", 0, (tile.0 * 64 + dx, tile.1 * 64 + dy), 0);
            bush.subtype = String::new();
            g.w.add(bush, Some(bush_shape()));
        }
    }
    g.run(1500);
    let name = g.w.exhibits().get(pen).unwrap().name.clone();
    assert!(g.said.contains(&(11001, vec![name])), "{:?}", g.said);
    let keeper = g.w.units.get(KEEPER).unwrap();
    assert!(!keeper.mover.relaxed && keeper.gate.is_none());
    assert_eq!(g.w.exhibits().get(pen).unwrap().rating.coming, 0);
    // He wanders and tries again; every failure posts again (staff 10).
    assert!(g.said.iter().filter(|m| m.0 == 11001).count() > 1);
}

fn bush_shape() -> crate::world::Shape {
    crate::world::Shape {
        kind: crate::render::order::Kind::Fixed,
        footprint: (1, 1),
        fence: false,
        wall: false,
        gate: false,
        gated: false,
        tank: crate::world::TankKind::NONE,
        walkable: (false, false),
        forms: None,
        rubbleable: false,
    }
}

#[test]
fn a_keeper_leaving_lowers_the_count_of_the_exhibit_he_was_going_to() {
    let mut g = Game::new(&[PEN_A]);
    let pen = g.exhibit((4, 3));
    g.run(60);
    assert_eq!(
        g.w.exhibits().get(pen).unwrap().rating.coming,
        1,
        "on his way"
    );
    assert!(own(&g).is_some());
    // He remembers a gate he opened; giving up closes it.
    g.w.units.get_mut(KEEPER).unwrap().gate = Some(109);
    crate::staff::leaves(&mut g.w, KEEPER);
    assert_eq!(g.w.exhibits().get(pen).unwrap().rating.coming, 0);
    assert!(g.w.units.get(KEEPER).unwrap().gate.is_none());
    assert!(g.w.units.gate_frames().any(|(id, _)| id == 109));
    crate::staff::leaves(&mut g.w, KEEPER);
    assert_eq!(
        g.w.exhibits().get(pen).unwrap().rating.coming,
        0,
        "not below 0"
    );
}

#[test]
fn an_assigned_keeper_strolls_to_the_outside_of_the_gate_of_his_exhibit() {
    let mut g = Game::new(&[PEN_A, PEN_B]);
    let b = g.exhibit((13, 3));
    if let Some(Part::Staff(s)) = g.w.units.get_mut(KEEPER).map(|u| &mut u.part) {
        s.assigned = vec![b];
    }
    let at = g.w.find(KEEPER).unwrap();
    let mut unit = g.w.units.get(KEEPER).unwrap().clone();
    unit.path.clear();
    let mut rng = crate::sim::Rng::default();
    assert!(crate::unit::walk::random_walk(
        &mut unit, &mut g.w, &g.cat, &mut rng, at
    ));
    let outside = 6 * 22 + 14;
    assert_eq!(unit.path.last(), Some(&outside));
}

#[test]
fn a_search_that_fails_is_asked_again_relaxed_and_a_partial_path_brings_him_nearer_each_time() {
    // Far from the gate for a search that gives up after a few nodes.
    let mut g = Game::with(&[PEN_B], &[], b"[AI]\nNodeMax=15\n");
    let pen = g.exhibit((13, 3));
    g.run(3);
    let keeper = g.w.units.get(KEEPER).unwrap();
    assert!(!keeper.mover.relaxed, "the flag is cleared after the retry");
    assert!(
        keeper.walking || !keeper.path.is_empty(),
        "a partial path was taken"
    );
    assert_eq!(g.lines(&["staff go 1"]), [format!("staff go 1 {pen}")]);
    g.run(3000);
    assert!(
        !g.lines(&["unit enter 1"]).is_empty(),
        "he gets in by short stretches"
    );
    assert!(!g.w.units.get(KEEPER).unwrap().mover.relaxed);
}

#[test]
fn the_sickly_percentage_is_cut_to_0_and_100_and_a_food_need_of_0_sends_no_food() {
    let mut g = Game::new(&[PEN_A]);
    let pen = g.exhibit((4, 3));
    // Health 450 of 500 is 90 percent: sick while the percentage is at most 10 (the default).
    zebra(&mut g.w, ZEBRA_A).health = 450;
    let sick = |g: &mut Game, keys: &str| {
        let mut cat = Catalogue::default();
        cat.push(unit_ty("keeper", "keeper", "m", 9500, keys));
        let who = cat.find("keeper", b"keeper", b"m").unwrap();
        let mine = service::animals(&g.w, &g.cat, pen, who);
        mine.iter().map(|a| a.sick).collect::<Vec<_>>()
    };
    assert_eq!(sick(&mut g, ""), [true], "10 percent");
    assert_eq!(sick(&mut g, "cSicklyAnimalPct=9"), [true]);
    assert_eq!(sick(&mut g, "cSicklyAnimalPct=11"), [false]);
    assert_eq!(
        sick(&mut g, "cSicklyAnimalPct=100"),
        [false],
        "only health 0"
    );
    assert_eq!(sick(&mut g, "cSicklyAnimalPct=0"), [true]);
    assert_eq!(sick(&mut g, "cSicklyAnimalPct=-40"), [true], "cut to 0");
    assert_eq!(
        sick(&mut g, "cSicklyAnimalPct=99999999999"),
        [false],
        "cut to 100"
    );
    // The animals of a species that needs no food get none.
    let mut cat = Catalogue::default();
    for t in [
        unit_ty("keeper", "keeper", "m", 9500, ""),
        unit_ty("animals", "zebra", "f", 1, "cNeededFood=0"),
    ] {
        cat.push(t);
    }
    let who = cat.find("keeper", b"keeper", b"m").unwrap();
    assert_eq!(service::food_needed(&g.w, &cat, pen, who, 0), 0);
}

/// A plain fence piece across the gate of `PEN_A`: on the north side of the outside gate tile.
fn across() -> Entity {
    entity("fences", "exhibit", 900, centre((5, 6)), 0)
}

fn own(g: &Game) -> Option<usize> {
    g.w.units.get(KEEPER).unwrap().own_tile
}

#[test]
fn a_fenced_off_gate_posts_11001_and_a_short_path_raises_no_count() {
    let mut g = Game::with(&[PEN_A], &[across()], b"");
    let pen = g.exhibit((4, 3));
    g.run(1500);
    let name = g.w.exhibits().get(pen).unwrap().name.clone();
    assert!(g.said.contains(&(11001, vec![name])), "{:?}", g.said);
    assert!(g.said.iter().all(|m| m.0 != 11004), "{:?}", g.said);
    assert_eq!(g.w.exhibits().get(pen).unwrap().rating.coming, 0);
    assert!(g.lines(&["unit enter 1"]).is_empty());
    // A walk that stops short of an open entrance raises no count and says nothing.
    let mut g = Game::with(&[PEN_B], &[], b"[AI]\nNodeMax=15\n");
    let pen = g.exhibit((13, 3));
    g.run(3);
    let keeper = g.w.units.get(KEEPER).unwrap();
    assert!(keeper.walking || !keeper.path.is_empty());
    assert_eq!(g.w.exhibits().get(pen).unwrap().rating.coming, 0);
    assert!(g.said.is_empty(), "{:?}", g.said);
}

#[test]
fn the_entrance_is_blocked_by_a_fence_across_the_gate_or_an_object_in_a_gate_tile() {
    let blocked = |g: &Game| {
        let pen = g.exhibit((4, 3));
        let gate = service::gate_tiles(&g.w, pen).unwrap();
        let at = g.w.find(KEEPER).unwrap();
        let mover = movement::mover(g.w.units.get(KEEPER).unwrap(), &g.w, at, 9 * 22 + 1);
        service::entrance_blocked(&g.w, &mover, gate, false)
    };
    assert!(!blocked(&Game::new(&[PEN_A])), "as built");
    assert!(
        blocked(&Game::with(&[PEN_A], &[across()], b"")),
        "a fence across the gate"
    );
    for tile in [(5, 6), (5, 5)] {
        let mut g = Game::new(&[PEN_A]);
        assert!(g.put("poo", tile, 0));
        assert!(blocked(&g), "an object in the gate tile {tile:?}");
    }
}

#[test]
fn the_keepers_own_target_tile_is_claimed_on_his_way_and_kept_into_his_duties() {
    let mut g = Game::new(&[PEN_A]);
    zebra(&mut g.w, ZEBRA_A).hunger = 100;
    let task = |g: &Game| g.w.units.get(KEEPER).unwrap().goal.record.task;
    let mut go = None;
    while task(&g) != HABITAT || own(&g).is_none() {
        g.run(1);
        assert!(g.log.len() < 100, "he sets out");
    }
    go = go.or(own(&g));
    assert!(service::claimed(&g.w).contains(&go.unwrap()), "on his way");
    while task(&g) != DUTIES {
        g.run(1);
        assert!(g.log.len() < 1000, "he arrives");
    }
    assert_eq!(own(&g), go, "kept into his duties");
    assert!(service::claimed(&g.w).contains(&go.unwrap()));
    while g.w.units.get(KEEPER).unwrap().goal.record.job == 0 {
        g.run(1);
        assert!(g.log.len() < 1000, "his first job");
    }
    assert_ne!(own(&g), go, "the first job sets another");
    assert!(own(&g).is_some());
}

#[test]
fn a_visit_with_nothing_to_do_ends_at_once_and_is_not_started_again_by_the_ladder() {
    // The pen was never serviced, so it wants a keeper, but it has food and nothing else to do.
    let mut g = Game::new(&[PEN_A]);
    assert!(g.put("herbchow", (5, 3), 1000));
    let pen = g.exhibit((4, 3));
    g.run(1500);
    let done = g.lines(&["staff done"]);
    assert_eq!(done.len(), 1, "{:?}", g.lines(&["staff", "habitatduties"]));
    assert!(done[0].ends_with(&format!(" 1 {pen}")), "{done:?}");
    assert_eq!(
        g.lines(&["habitatduties"]).len(),
        1,
        "the duties start once"
    );
    assert!(
        g.lines(&["staff job"]).is_empty(),
        "{:?}",
        g.lines(&["staff job"])
    );
    assert!(g.w.exhibits().get(pen).unwrap().rating.serviced > 0);
}

/// A game whose catalogue also has the egg layers emu (f, m) and kiwi (f), with names.
fn layers() -> Game {
    let mut g = Game::new(&[PEN_A]);
    for (name, sub, id) in [("emu", "f", 2), ("emu", "m", 3), ("kiwi", "f", 4)] {
        g.cat.push(unit_ty("animals", name, sub, id, "cLaysEggs=1"));
    }
    g.w.units.names.insert(2, "Emu".into());
    g.w.units.names.insert(4, "Kiwi".into());
    g
}

/// The first seed of the heal draws whose first `% 10` is zero (or not).
fn seed_where(zero: bool) -> u32 {
    (1..)
        .find(|&s| {
            let mut r = crate::sim::Rng::default();
            r.seed(s);
            (r.pick(10) == 0) == zero
        })
        .unwrap()
}

fn species_of(g: &Game) -> (String, String) {
    let e = &g.w.zoo.entities[g.w.find(ZEBRA_A).unwrap()];
    (e.type_name.clone(), e.subtype.clone())
}

#[test]
fn the_rename_cheat_turns_a_healed_animal_into_an_egg_layer_of_its_subtype() {
    let mut g = layers();
    let at = g.w.find(ZEBRA_A).unwrap();
    g.w.zoo.entities[at].common.as_mut().unwrap().name = "Stripes".into();
    let mut rng = crate::sim::Rng::default();
    // The flag down: nothing is drawn, nothing changes.
    rng.seed(seed_where(true));
    let before = rng.clone();
    dirt::change_species(&mut g.w, &g.cat, &mut rng, &g.data, ZEBRA_A);
    assert_eq!((rng.clone(), species_of(&g).0), (before, "zebra".into()));
    // The flag up and the first draw not 0: one draw, no change.
    g.w.units.cheat.heal_changes_species = true;
    rng.seed(seed_where(false));
    let mut one = rng.clone();
    one.rand();
    dirt::change_species(&mut g.w, &g.cat, &mut rng, &g.data, ZEBRA_A);
    assert_eq!((rng, species_of(&g).0), (one, "zebra".into()));
    // The first draw 0: the second picks among emu f and kiwi f (not emu m, not the zebra).
    let mut rng = crate::sim::Rng::default();
    rng.seed(seed_where(true));
    let mut two = rng.clone();
    let pick = (two.rand(), two.pick(2)).1;
    dirt::change_species(&mut g.w, &g.cat, &mut rng, &g.data, ZEBRA_A);
    assert_eq!(rng, two, "two draws");
    let want = ["emu", "kiwi"][pick as usize];
    assert_eq!(species_of(&g), (want.into(), "f".into()));
    let name = &g.w.zoo.entities[at].common.as_ref().unwrap().name;
    assert_eq!(
        name,
        &format!("{} 1", want[..1].to_uppercase() + &want[1..])
    );
    assert!(g.w.units.get_mut(ZEBRA_A).is_some_and(|u| !u.typed));
}

#[test]
fn the_rename_cheat_with_no_candidate_draws_once_and_changes_nothing() {
    let mut g = Game::new(&[PEN_A]);
    g.w.units.cheat.heal_changes_species = true;
    let mut rng = crate::sim::Rng::default();
    rng.seed(seed_where(true));
    let mut one = rng.clone();
    one.rand();
    dirt::change_species(&mut g.w, &g.cat, &mut rng, &g.data, ZEBRA_A);
    assert_eq!((rng, species_of(&g).0), (one, "zebra".into()));
}

#[test]
fn a_keeper_heal_under_the_rename_cheat_sometimes_changes_the_species() {
    let changed = (1..80).find(|&seed| {
        let mut g = layers();
        g.sim.set_seed(seed);
        g.w.units.cheat.heal_changes_species = true;
        assert!(g.put("herbchow", (6, 4), 1000));
        zebra(&mut g.w, ZEBRA_A).health = 100;
        g.run(2500);
        assert_eq!(zebra(&mut g.w, ZEBRA_A).health, 500, "healed either way");
        species_of(&g).0 != "zebra"
    });
    assert!(changed.is_some());
}

#[test]
fn the_keeper_feeds_from_the_stored_list_recomputed_first() {
    // Two hungry zebras in one pen; the keeper's pick is the first hungry one of the exhibit's
    // stored animal list (habitat rating 5.1), recomputed first when dirty.
    let pick = |stored: Vec<u32>, dirty: bool| {
        let mut g = Game::with(&[PEN_A], &[animal(ZEBRA_B, (6, 4))], b"");
        let pen = g.exhibit((4, 3));
        for id in [ZEBRA_A, ZEBRA_B] {
            zebra(&mut g.w, id).hunger = 100;
        }
        // The stored state is set before every step, the world manager recomputes it after.
        for _ in 0..3000 {
            let rating = &mut g.w.exhibits_mut().get_mut(pen).unwrap().rating;
            (rating.animals, rating.dirty) = (stored.clone(), dirty);
            g.run(1);
            if g.w.units.get(KEEPER).unwrap().goal.record.job == 1 {
                break;
            }
        }
        g.w.units.get(KEEPER).unwrap().goal.record.job_target.id
    };
    assert_eq!(pick(vec![ZEBRA_B, ZEBRA_A], false), ZEBRA_B, "list order");
    assert_eq!(pick(vec![ZEBRA_A, ZEBRA_B], false), ZEBRA_A);
    // A dirty exhibit is recomputed first: an empty stale list is filled again.
    assert_eq!(pick(vec![], true), ZEBRA_A, "recomputed");
}

/// The zebra of the pen with `cStaySick` as the ini text says (`""` leaves it out), heals once.
fn stay_game(key: &str) -> Game {
    let mut g = layers();
    let keys = format!("cNeededFood=100\ncPurchaseCost=1000\n{key}");
    let at = g
        .cat
        .types
        .iter()
        .position(|t| t.type_name == b"zebra")
        .unwrap();
    g.cat.types[at] = unit_ty("animals", "zebra", "f", 1, &keys);
    assert!(g.put("herbchow", (6, 4), 1000));
    zebra(&mut g.w, ZEBRA_A).health = 100;
    g
}

fn sets_of_zebra(g: &Game) -> Vec<&str> {
    let line = format!("unit set {ZEBRA_A} ");
    let sets = g.log.iter().filter_map(|l| l.strip_prefix(&line));
    sets.filter(|s| s.starts_with("bSick") || s.starts_with("bDoneSick"))
        .collect()
}

#[test]
fn a_species_with_stay_sick_starts_sick_at_the_decide_and_done_sick_after_the_heal() {
    let mut g = stay_game("cStaySick=1");
    while g.lines(&["HealAnimal"]).is_empty() {
        g.run(1);
        assert!(g.log.len() < 1000, "the decide");
    }
    assert!(!g.w.units.get(ZEBRA_A).unwrap().held, "not held");
    g.run(2500);
    assert_eq!(zebra(&mut g.w, ZEBRA_A).health, 500, "healed");
    assert_eq!(sets_of_zebra(&g), ["bSick", "bDoneSick"]);
}

#[test]
fn stay_sick_other_than_1_holds_the_animal_and_starts_no_set() {
    for key in ["cStaySick=0", "cStaySick=-1", "cStaySick=2147483647", ""] {
        let mut g = stay_game(key);
        while g.lines(&["HealAnimal"]).is_empty() {
            g.run(1);
            assert!(g.log.len() < 1000, "the decide");
        }
        assert!(g.w.units.get(ZEBRA_A).unwrap().held, "held {key}");
        g.run(2500);
        assert_eq!(zebra(&mut g.w, ZEBRA_A).health, 500, "healed {key}");
        assert!(
            sets_of_zebra(&g).is_empty(),
            "{key}: {:?}",
            sets_of_zebra(&g)
        );
    }
}

#[test]
fn the_stay_sick_after_a_species_change_is_the_new_types() {
    let changed = (1..80).find_map(|seed| {
        let mut g = stay_game("");
        for t in g.cat.types.iter_mut().filter(|t| t.name_id > 1) {
            t.config = unit_ty("animals", "", "f", 0, "cLaysEggs=1\ncStaySick=1").config;
        }
        g.sim.set_seed(seed);
        g.w.units.cheat.heal_changes_species = true;
        g.run(2500);
        (species_of(&g).0 != "zebra").then_some(g)
    });
    let g = changed.expect("a seed changes the species");
    assert_eq!(
        sets_of_zebra(&g),
        ["bDoneSick"],
        "new type: done sick, never sick"
    );
}

/// Runs the goal reset of the keeper, as a pick-up or a removal's reset would.
fn reset_keeper(g: &mut Game) {
    let mut u = g.w.units.get(KEEPER).unwrap().clone();
    let mut rng = crate::sim::Rng::default();
    let events = crate::sim::Events::default();
    let mut removals = Vec::new();
    let mut ctx = crate::unit::Ctx {
        rng: &mut rng,
        events: &events,
        removals: &mut removals,
        step: 67,
        cat: &g.cat,
    };
    let at = g.w.find(KEEPER).unwrap();
    let mut cx = Cx {
        unit: &mut u,
        world: &mut g.w,
        ctx: &mut ctx,
        at,
        data: &g.data,
    };
    cx.reset();
    *g.w.units.get_mut(KEEPER).unwrap() = u;
}

#[test]
fn a_goal_reset_in_the_heal_job_starts_no_done_sick() {
    let mut g = stay_game("cStaySick=1");
    while g.lines(&["HealAnimal"]).is_empty() {
        g.run(1);
        assert!(g.log.len() < 1000, "the decide");
    }
    reset_keeper(&mut g);
    g.run(3);
    assert_eq!(sets_of_zebra(&g), ["bSick"], "no bDoneSick without a heal");
}

#[test]
fn a_goal_reset_in_the_heal_job_leaves_the_animal_held() {
    let mut g = stay_game("");
    while g.lines(&["HealAnimal"]).is_empty() {
        g.run(1);
        assert!(g.log.len() < 1000, "the decide");
    }
    reset_keeper(&mut g);
    assert!(g.w.units.get(ZEBRA_A).unwrap().held);
}

#[test]
fn the_heal_decide_resets_the_goal_of_the_held_animal() {
    // Staff 7.7 job 3 decide: `stopEverything(1, 0, 1)` resets the goal, not only the walk.
    let mut g = stay_game("");
    let mut first = true;
    while g.lines(&["HealAnimal"]).is_empty() {
        if let Some(u) = g.w.units.get_mut(ZEBRA_A).filter(|_| first) {
            u.goal.record.task = crate::goal::KEEPER_FOOD;
            u.goal.record.mode = 1;
            first = false;
        }
        g.run(1);
        assert!(g.log.len() < 1000, "the decide");
    }
    let u = g.w.units.get(ZEBRA_A).unwrap();
    assert!(u.held);
    assert_eq!(u.goal.record.task, crate::goal::NONE, "goal reset");
}
