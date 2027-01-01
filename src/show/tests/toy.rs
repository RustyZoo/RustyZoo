//! A toy trick from the holding tank to the toy and out of it again (shows 23.7), and the same way
//! into a shelter on the floor of a tank.

use super::cycle::{item, record};
use super::*;
use crate::behaviour::{Call, Data, Heard, Number, Row, Timing, parse_call};
use crate::fixtures::ty;
use crate::goal::{ENTER_BUILDING, ENTRANCE, EXIT_BUILDING, GO_BUILDING, USE};
use crate::sim::Sim;
use crate::unit::testing::{rates, shape, show_world};
use crate::zoo::{Clocks, Common, Item, Script, Zoo};

const DOLPHIN: u32 = 5402;
const HOOP: u32 = 6503;
const TOY: u32 = 700;
const CAVE: u32 = 701;
/// The surface of the tanks, 4 levels above their floor.
const TOP: i32 = 64;

/// The sets of the dolphins, which live in tanks: each walk is one move call, the trick goes in the
/// hoop, plays and comes out.
struct Sets(Vec<(&'static str, Vec<Call>)>);

impl Sets {
    fn new() -> Sets {
        let sets: [(_, &[&str]); 3] = [
            ("bWalk", &["fSwim(0,0)"]),
            ("bRun", &["fSwim(0,0)"]),
            (
                "bhoophoopjump0",
                &["fEnterBuilding()", "fPlay(a)", "fExitBuilding()"],
            ),
        ];
        let calls = |c: &[&str]| {
            (c.iter().map(|c| parse_call(c.as_bytes()).unwrap().0)).collect::<Vec<_>>()
        };
        Sets(sets.iter().map(|&(n, c)| (n, calls(c))).collect())
    }
}

impl Data for Sets {
    fn set(&self, _: &crate::zoo::Entity, name: &str) -> Option<&[Call]> {
        let found = self.0.iter().find(|s| s.0 == name);
        found.map(|s| s.1.as_slice())
    }
    fn ambient(&self, _: &crate::zoo::Entity, _: usize) -> &[Row] {
        &[]
    }
    fn timing(&self, _: &crate::zoo::Entity, _: &str) -> Option<Timing> {
        Some(Timing {
            count: 2,
            delay: 100,
        })
    }
    fn number(&self, e: &crate::zoo::Entity, number: &Number) -> i32 {
        match number {
            Number::Characteristic(k) if e.class == "animals" && k == "cUnderwater" => 1,
            _ => rates(number),
        }
    }
    fn sound(&self, _: &crate::zoo::Entity, _: &str) -> Option<Heard> {
        None
    }
}

fn catalogue() -> Catalogue {
    let hoop = "[Characteristics/Integers]\ncCapacity=1\ncUserStaysOutside=0\ncUserUsesExit=1\n\
        cDirectEntrance=1\n[Satisfies]\nbuilding\nshowtrick\n[slots]\nname=slot\n[slot]\n\
        slotpos=0\nslotpos=0\nentrpos=0\nentrpos=-64\nexitpos=0\nexitpos=64\ncapacity=1\n";
    let swims = "[Characteristics/Integers]\ncSwims=1\ncUnderwater=1\n[tricks]\ntrick=a\n";
    let cave = "[Characteristics/Integers]\ncCapacity=1\ncUserStaysOutside=0\ncHideUser=1\n\
        cTimeInside=3\n[Satisfies]\nbuilding\nanimalrest\n[slots]\nname=slot\n[slot]\n\
        slotpos=0\nslotpos=0\nentrpos=0\nentrpos=-64\ncapacity=1\n";
    let mut cat = Catalogue::default();
    for (id, t) in [
        (DOLPHIN, ty("animals", "dolphin", "m", swims)),
        (KEEPER, ty("keeper", "trainer", "", "")),
        (HOOP, ty("building", "hall", "hoop", hoop)),
        (8135, ty("building", "hall", "cave", cave)),
    ] {
        cat.push(EntityType {
            name_id: id as i32,
            ..t
        });
    }
    cat
}

fn hoopjump() -> Item {
    Item {
        names: ["hoopjump".into(), "".into(), "".into(), "".into()],
        building: HOOP,
        kind: DOLPHIN,
        ..item(1, 4, 4)
    }
}

/// The show tank with a hoop at the surface, and the dolphins (1, 2...) on the floor of the tank
/// beside it, called to a show of the one trick in two seconds.
fn stage(dolphins: &[(i32, i32)]) -> World {
    let mut animals: Vec<_> = (dolphins.iter().enumerate())
        .map(|(i, &at)| (1 + i as u32, "dolphin", at))
        .collect();
    animals.push((30, "trainer", (11, 7)));
    let mut zoo = show_world(&animals).zoo.clone();
    for e in &mut zoo.entities {
        match e.type_name.as_str() {
            "dolphin" => e.subtype = "m".into(),
            "trainer" => e.class = "keeper".into(),
            _ => {}
        }
    }
    let mut hoop = entity("building", "hall", TOY, centre((7, 3)), 0);
    hoop.subtype = "hoop".into();
    common(&mut hoop).z = TOP;
    zoo.entities.push(hoop);
    let mut info = info(1001);
    (info.schedule, info.next) = (vec![DOLPHIN], 2);
    let ids: Vec<u32> = (1..=dolphins.len() as u32).collect();
    info.records = vec![record(DOLPHIN, 2000, &ids), record(KEEPER, 0, &[30])];
    zoo.shows.infos = vec![Some(info)];
    zoo.shows.scripts = vec![Script {
        id: 2000,
        marker: 0,
        kind: DOLPHIN,
        items: vec![hoopjump()],
    }];
    (zoo.habitat_tiles, zoo.habitat_gates) = (vec![(6, 2)], vec![((6, 2), 0)]);
    zoo.habitat_info = vec![HabitatInfo {
        name: String::new(),
        stats: [0; 9],
        created: 0,
        viewing: 0,
        serviced: 0,
    }];
    opened(zoo)
}

fn common(e: &mut crate::zoo::Entity) -> &mut Common {
    e.common.as_mut().unwrap()
}

/// The zoo on the map: two full tanks, the show tank and the one beside it, linked.
fn opened(zoo: Zoo) -> World {
    let mut w = World::new(zoo, shape);
    for (tile, show) in [(2 * 12 + 2, false), (2 * 12 + 6, true)] {
        let id = w.tank_at(tile).unwrap();
        let k = w.exhibits_mut().get_mut(id).unwrap().tank.as_mut().unwrap();
        (k.show, k.filled, k.level) = (show, true, 4);
        w.set_height(id, 5);
        w.set_height(id, 4);
        // The gate of the show tank, in its south wall: a toy is looked for from the tile inside.
        if show {
            w.exhibits_mut().get_mut(id).unwrap().gate = Some(1844);
        }
    }
    w.take_moves();
    w
}

fn game() -> Sim {
    let mut s = Sim::new(b"");
    s.set_seed(1);
    s.start_game(0, Clocks::default());
    s
}

fn task(w: &World, id: u32) -> u8 {
    w.units.get(id).unwrap().goal.record.task
}

fn height(w: &World, id: u32) -> i32 {
    let at = w.find(id).unwrap();
    w.zoo.entities[at].common.as_ref().unwrap().z
}

/// What a dolphin did in the show.
#[derive(Default)]
struct Seen {
    tasks: Vec<u8>,
    /// Its height at the first step out of the hoop.
    left: Option<i32>,
}

/// Steps the game until the show is over; the sums (tricks done, satisfaction) as they last stood
/// and what each of the `n` dolphins did.
fn play(w: &mut World, n: u32, s: &mut Sim) -> ((u32, u32), Vec<Seen>) {
    let (cat, sets) = (catalogue(), Sets::new());
    let mut seen: Vec<Seen> = (0..n).map(|_| Seen::default()).collect();
    let (mut sums, mut ran) = ((0, 0), false);
    for _ in 0..3000 {
        s.step_with(&sets, &cat, w, 67, |_, _, _| {});
        for (i, d) in seen.iter_mut().enumerate() {
            let t = task(w, 1 + i as u32);
            if d.tasks.last() == Some(&USE) && t != USE {
                d.left = Some(height(w, 1 + i as u32));
            }
            if d.tasks.last() != Some(&t) {
                d.tasks.push(t);
            }
        }
        let show = &w.zoo.shows.infos.iter().flatten().next().unwrap().show;
        if ran && !show.running {
            return (sums, seen);
        }
        ran |= show.running;
        if show.running {
            sums = (show.done, show.achieved);
        }
    }
    panic!("the show does not end: {:?}", seen[0].tasks);
}

#[test]
fn a_dolphin_from_the_tank_beside_jumps_through_the_hoop_and_leaves_it_at_the_surface() {
    let mut w = stage(&[(3, 3)]);
    assert_eq!(height(&w, 1), 0);
    let (sums, seen) = play(&mut w, 1, &mut game());
    assert_eq!(sums, (1, 4), "one trick of satisfaction 4");
    let chain = [ENTRANCE, ENTER_BUILDING, USE];
    assert!(seen[0].tasks.windows(3).any(|t| t == chain));
    assert_eq!(seen[0].left, Some(TOP));
    assert_eq!(w.zoo.shows.scripts[0].items.len(), 1);
}

#[test]
fn two_dolphins_race_for_one_hoop_and_the_show_ends() {
    // A dolphin that finds the hoop taken is refused, one that comes later is served.
    let mut scored = std::collections::BTreeSet::new();
    for at in [
        [(2, 2), (2, 3)],
        [(2, 2), (2, 4)],
        [(2, 3), (3, 4)],
        [(3, 2), (3, 3)],
    ] {
        let (sums, seen) = play(&mut stage(&at), 2, &mut game());
        let served = seen.iter().filter(|d| d.tasks.contains(&USE)).count() as u32;
        assert_eq!(sums, (served, 4 * served), "{at:?}");
        assert!(seen.iter().all(|d| d.tasks.contains(&ENTRANCE)), "{at:?}");
        scored.insert(served);
    }
    assert!(scored.contains(&1) && scored.contains(&2), "{scored:?}");
}

#[test]
fn a_zoo_saved_in_the_middle_of_a_toy_trick_goes_on_with_it() {
    // Before the walk in, during it, and in the hoop before it takes the dolphin and after.
    for (stop, inside) in [
        (ENTRANCE, false),
        (ENTER_BUILDING, false),
        (USE, false),
        (USE, true),
    ] {
        let there = |w: &World| {
            let live = w.units.buildings.get(&TOY);
            task(w, 1) == stop && live.is_some_and(|l| !l.users.is_empty()) == inside
        };
        let (mut w, cat, mut s) = (stage(&[(3, 3)]), catalogue(), game());
        for _ in 0..1000 {
            if there(&w) {
                break;
            }
            s.step_with(&Sets::new(), &cat, &mut w, 67, |_, _, _| {});
        }
        assert!(there(&w), "task {stop}, inside {inside}");
        let mut zoo = w.saved(|_| true);
        w.finish_save(&mut zoo, &cat);
        let (mut w, mut s) = (opened(zoo), game());
        s.load(&mut w, &cat);
        assert_eq!(
            play(&mut w, 1, &mut s).0,
            (1, 4),
            "task {stop}, inside {inside}"
        );
    }
}

#[test]
fn a_swimmer_goes_into_a_shelter_on_the_floor_of_its_tank_and_out_again() {
    let mut zoo = stage(&[(2, 2)]).zoo.clone();
    let mut cave = entity("building", "hall", CAVE, centre((4, 3)), 0);
    cave.subtype = "cave".into();
    zoo.entities.push(cave);
    zoo.shows.infos = vec![None];
    let (mut w, mut s, cat) = (opened(zoo), game(), catalogue());
    let at = w.find(1).unwrap();
    w.place_unit(at, (2 * 64 + 32, 2 * 64 + 32, 48), 0);
    s.step_with(&Sets::new(), &cat, &mut w, 67, |_, _, _| {});
    if let crate::unit::Part::Animal(a) = &mut w.units.get_mut(1).unwrap().part {
        (a.building, a.need) = (CAVE, crate::guest::REST_NEED);
    }
    let mut tasks = vec![0];
    for _ in 0..1500 {
        s.step_with(&Sets::new(), &cat, &mut w, 67, |_, _, _| {});
        if *tasks.last().unwrap() != task(&w, 1) {
            tasks.push(task(&w, 1));
        }
        if tasks.ends_with(&[GO_BUILDING, ENTRANCE, ENTER_BUILDING, USE, EXIT_BUILDING, 0]) {
            assert_eq!(height(&w, 1).div_euclid(16), 0, "at the level of the cave");
            return;
        }
    }
    panic!("{tasks:?}");
}
