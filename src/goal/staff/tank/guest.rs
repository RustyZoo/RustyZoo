//! The way out of a tank for a guest (tank staff 4.2), on the 4 by 3 tank from (2, 2) whose gate is
//! on the north side of its first tile.

use super::nested::Sets;
use super::*;
use crate::entity::Catalogue;
use crate::fixtures::unit_ty;
use crate::goal::{DROWN, EXIT_TANK, NONE};
use crate::guest::Guest;
use crate::money::Money;
use crate::sim::Sim;
use crate::unit::testing::{centre, entity, still_water, tank_world_with};
use crate::unit::{Part, Unit};
use crate::zoo::Clocks;

struct Game(World, Catalogue, Sim, Money, Sets);

impl Game {
    /// Guest 1, just loaded with no task, under water at tile (4, 3); a sick one is sick at each draw.
    fn new(guest: Guest) -> Game {
        let mut man = entity("guests", "man", 1, centre((4, 3)), 0);
        man.common.as_mut().unwrap().z = 32;
        let mut w = tank_world_with(5, 4, &[], vec![man]);
        still_water(&mut w);
        w.units.get_mut(1).unwrap().part = Part::Guest(Guest {
            countdowns: [1000; 11],
            saw_animal: 1000,
            ..guest
        });
        let mut cat = Catalogue::default();
        cat.push(unit_ty("guests", "man", "", 9503, "cSickChance=100"));
        let mut sim = Sim::new(b"");
        sim.set_seed(1);
        sim.start_game(12 * 8, Clocks::default());
        Game(w, cat, sim, Money::default(), Sets::new())
    }
    /// Runs `n` steps; the tasks and jobs the log names.
    fn run(&mut self, n: usize) -> Vec<String> {
        let Game(w, cat, s, money, data) = self;
        let mut log = Vec::new();
        for _ in 0..n {
            s.step_game(data, cat, w, money, 67, |_, _, _| {});
            log.extend(w.units.take_lines());
        }
        log.retain(|l| l.starts_with("goal 1") || l.starts_with("job 1"));
        log
    }
    fn unit(&self) -> &Unit {
        self.0.units.get(1).unwrap()
    }
    fn at(&self) -> (i32, i32) {
        let c = self.0.zoo.entities[self.0.find(1).unwrap()].common.as_ref();
        c.map(|c| (c.x / 64, c.y / 64)).unwrap()
    }
    /// Takes the gate off the tank.
    fn without_gate(mut self) -> Game {
        let x = self.0.tank_at(2 * 12 + 2).unwrap();
        self.0.exhibits_mut().get_mut(x).unwrap().gate = None;
        assert!(Ladder::of(&self.0, x).is_none());
        self
    }
}

#[test]
fn a_guest_a_map_holds_in_a_tank_climbs_out_by_the_gate() {
    let mut g = Game::new(Guest {
        sick: true,
        ..Guest::default()
    });
    g.run(1);
    let r = &g.unit().goal.record;
    assert_eq!((r.task, r.job), (EXIT_TANK, TO_INSIDE_LADDER));
    let mut log = Vec::new();
    for _ in 0..3000 {
        log.extend(g.run(1));
        if g.unit().goal.record.task != EXIT_TANK {
            break;
        }
    }
    // Never sick on the way, on the ground outside the gate, calm and ready to choose.
    assert!(log.iter().all(|l| !l.contains("sick")), "{log:?}");
    let u = g.unit();
    assert_eq!((g.at(), u.goal.record.task), ((2, 1), NONE), "{log:?}");
    assert!(!u.goal.wandered && !u.frightened && u.own_tile.is_none());
    g.run(1);
    let c = g.0.zoo.entities[g.0.find(1).unwrap()].common.as_ref();
    assert_eq!(c.map(|c| (c.movement_mode, c.z)), Some((2, 0)));
}

#[test]
fn a_guest_with_no_way_to_the_gate_drowns_or_is_put_on_land() {
    let mut g = Game::new(Guest::default()).without_gate();
    g.run(1);
    assert_eq!(g.unit().goal.record.task, DROWN);
    g.run(1);
    let thoughts = g.0.units.thoughts.of(1);
    assert!(thoughts.iter().any(|t| t.text == 10566), "he drowns");
    let woman = Guest {
        female: true,
        ..Guest::default()
    };
    let mut g = Game::new(woman).without_gate();
    g.run(3);
    assert!(g.0.tank_at((g.at().1 * 12 + g.at().0) as usize).is_none());
    assert_ne!(g.unit().goal.record.task, EXIT_TANK);
}

#[test]
fn a_held_guest_in_a_tank_is_not_refused_the_walk_of_the_ladder_job() {
    // Tank staff 4.2: the job's walk start does not test the hold; he treads water, held, with
    // the job kept, and does not drown.
    let mut g = Game::new(Guest::default());
    g.0.units.get_mut(1).unwrap().held = true;
    g.run(3);
    let r = &g.unit().goal.record;
    assert_eq!((r.task, r.job), (EXIT_TANK, TO_INSIDE_LADDER));
    assert!(g.unit().held && g.unit().runner.top() == Some("bWalk"));
}
