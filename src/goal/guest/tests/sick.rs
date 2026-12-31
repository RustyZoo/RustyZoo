//! A sick guest (goals 11.10, guests 8): the sickness never stops its walk.

use super::*;
use crate::entity::EntityType;
use crate::goal::{GO_BUILDING, HABITAT, NONE, SICK};
use crate::unit::Unit;

/// The sets of [`walks`], with a `bSick` of one play of two seconds.
struct Sickly(Walks, Vec<Call>);

impl Data for Sickly {
    fn set(&self, e: &crate::zoo::Entity, name: &str) -> Option<&[Call]> {
        match name {
            "bSick" => Some(&self.1),
            _ => self.0.set(e, name),
        }
    }
    fn ambient(&self, e: &crate::zoo::Entity, n: usize) -> &[Row] {
        self.0.ambient(e, n)
    }
    fn timing(&self, e: &crate::zoo::Entity, name: &str) -> Option<Timing> {
        let puke = Timing {
            count: 20,
            delay: 100,
        };
        match name {
            "puke" => Some(puke),
            _ => self.0.timing(e, name),
        }
    }
    fn number(&self, e: &crate::zoo::Entity, number: &Number) -> i32 {
        self.0.number(e, number)
    }
    fn sound(&self, e: &crate::zoo::Entity, key: &str) -> Option<Heard> {
        self.0.sound(e, key)
    }
}

fn sickly() -> Sickly {
    Sickly(walks(), vec![parse_call(b"fPlay(puke)").unwrap().0])
}

/// The man, sick with this chance at each update, who never leaves, and a drink stand.
fn cat(chance: i32) -> Catalogue {
    let mut cat = types_with(&format!(
        "[Global]\nDefaultSubtype=man\n[man/Characteristics/Integers]\ncSickChance={chance}\n\
         cLeaveChanceDone=0\n"
    ));
    let stand = "[Characteristics/Integers]\ncCapacity=2\ncTimeInside=3\n[Satisfies]\nbuilding\n\
        drink\n[slots]\nname=slot\n[slot]\nslotpos=0\nslotpos=0\nentrpos=0\nentrpos=48\n\
        exitpos=0\nexitpos=48\ncapacity=2\n";
    cat.push(EntityType {
        class: "building",
        type_name: b"stand".to_vec(),
        subtype: Vec::new(),
        file: None,
        config: Some(std::sync::Arc::new(
            crate::config::Config::parse(stand.as_bytes()).unwrap(),
        )),
        name_id: 6,
        footprint: [2, 2, 1],
        height: 0,
    });
    cat
}

/// Guest 1, sick for good, at (2, 5) of a map of 24 by 24 tiles with stand 7 at (12, 4).
fn zoo() -> World {
    let mut w = world_with((24, 24), |zoo| {
        zoo.entrance = (23, 23);
        zoo.entities
            .push(entity("guests", "man", 1, centre((2, 5)), 0));
        zoo.entities
            .push(entity("building", "stand", 7, centre((12, 4)), 4));
    });
    w.units.get_mut(1).unwrap().part = Part::Guest(Guest {
        sick: true,
        countdowns: [1000; 11],
        saw_animal: 1000,
        ..Guest::default()
    });
    w
}

struct Game(World, Catalogue, Sim, Money);

impl Game {
    fn new(chance: i32) -> Game {
        Game(zoo(), cat(chance), sim(), Money::default())
    }
    fn run(&mut self, n: usize) {
        let Game(w, cat, s, money) = self;
        for _ in 0..n {
            s.step_game(&sickly(), cat, w, money, 67, |_, _, _| {});
        }
    }
    fn unit(&mut self) -> &mut Unit {
        self.0.units.get_mut(1).unwrap()
    }
    /// One goal update of the guest.
    fn update(&mut self, f: impl FnOnce(&mut Cx)) {
        with_cx_in(&self.1, &sickly(), &mut self.0, &mut Rng::default(), f);
    }
    fn at(&self) -> (i32, i32) {
        let c = self.0.zoo.entities[self.0.find(1).unwrap()]
            .common
            .as_ref()
            .unwrap();
        (c.x, c.y)
    }
    /// The guest under way: well until it walks, then sick at each update.
    fn walking(start: impl FnOnce(&mut Cx)) -> Game {
        let mut g = Game::new(0);
        g.update(start);
        g.run(20);
        assert!(g.unit().moving && g.unit().path.len() > 4);
        g.1 = cat(100);
        g
    }
}

fn set_off(cx: &mut Cx) {
    assert!(cx.path_to(5 * 24 + 12, false) && cx.start_walk(false, false, true));
    cx.set_task(HABITAT, 0, 0, Some(5 * 24 + 12));
}

#[test]
fn a_guest_sick_on_its_way_keeps_its_walk_and_bsick_waits() {
    let mut g = Game::walking(set_off);
    let (path, from) = (g.unit().path.clone(), g.at());
    g.run(1);
    let u = g.unit();
    assert_eq!(
        (u.goal.record.task, u.goal.wandered, u.moving),
        (NONE, true, true)
    );
    assert_eq!(
        (u.runner.top(), u.runner.queued()),
        (Some("bWalk"), Some("bSick"))
    );
    assert!(path.ends_with(&u.path) && u.path.len() + 1 >= path.len());
    g.run(3);
    assert_ne!(g.at(), from);
    // It is sick where its walk ends.
    let done = |g: &mut Game| g.unit().runner.top() == Some("bSick");
    for _ in 0..1500 {
        if done(&mut g) {
            break;
        }
        // No status tick: the wandered flag stays up, so no new site is chosen.
        g.unit().status_timer = 0;
        g.unit().goal.wandered = true;
        g.run(1);
    }
    assert!(done(&mut g));
    assert_eq!((g.at().0 / 64, g.at().1 / 64), (12, 5));
}

#[test]
fn a_guest_sick_on_its_way_to_a_stand_still_goes_there() {
    let mut g = Game::walking(|cx| cx.seek("drink"));
    let target = |g: &mut Game| match &g.unit().part {
        Part::Guest(guest) => (guest.building, guest.need),
        _ => unreachable!(),
    };
    assert_eq!(target(&mut g), (7, Some("drink")));
    g.run(1);
    assert_eq!(g.unit().goal.record.task, NONE);
    assert_eq!(target(&mut g), (7, Some("drink")));
    // The first update whose draw fails sends it on, bSick still waiting behind the walk.
    g.1 = cat(0);
    g.run(1);
    let u = g.unit();
    assert_eq!(u.goal.record.task, GO_BUILDING);
    assert!(!u.path.is_empty());
    assert_eq!(
        (u.runner.top(), u.runner.queued()),
        (Some("bWalk"), Some("bSick"))
    );
}

#[test]
fn a_guest_already_sick_keeps_the_task_with_no_thought_and_nothing_waiting() {
    let mut g = Game::new(100);
    g.update(|cx| assert!(cx.start_with("bSick", false, true)));
    g.update(|cx| crate::goal::update(cx.unit, cx.world, cx.ctx, cx.at, cx.data));
    let u = g.unit();
    assert_eq!(
        (u.goal.record.task, u.runner.top(), u.runner.queued()),
        (SICK, Some("bSick"), None)
    );
    assert!(g.0.units.thoughts.of(1).iter().all(|t| t.text != 10285));
    // Another set on top ends it.
    g.update(|cx| {
        assert!(cx.start_with("bWalk", true, true));
        crate::goal::update(cx.unit, cx.world, cx.ctx, cx.at, cx.data);
    });
    let u = g.unit();
    assert_eq!((u.goal.record.task, u.goal.wandered), (NONE, true));
}

#[test]
fn a_guest_sick_for_minutes_never_stays_on_its_tile() {
    let mut longest = 0;
    for seed in 1..=10 {
        let mut g = Game::new(20);
        g.2.set_seed(seed);
        let (mut tile, mut stay) = ((0, 0), 0);
        for _ in 0..4500 {
            g.run(1);
            let now = (g.at().0 / 64, g.at().1 / 64);
            stay = if now == tile { stay + 67 } else { 0 };
            tile = now;
            longest = longest.max(stay);
        }
    }
    assert!(longest < 60_000, "{longest} ms");
}

#[test]
fn eating_standing_and_the_scenery_gawk_end_with_the_wandered_flag_up() {
    for goal in [Goal::Eating, Goal::DoScenery] {
        let mut g = Game::new(0);
        g.update(|cx| goal.complete(cx));
        let u = g.unit();
        assert_eq!((u.goal.record.task, u.goal.wandered), (NONE, true));
    }
}
