//! The need seeks (guests 6.4 to 6.9): the bathroom, hunger, thirst and gift seeks store the target
//! and leave the guest's walk alone; the energy and trash seeks start the walk to the building.

use super::*;
use crate::building::items::LITTER;
use crate::entity::EntityType;
use crate::goal::{GAWK, GO_BUILDING, HABITAT};

/// A building of `name` that satisfies `need`, with a slot whose entrance is one tile below it.
fn building(name: &str, need: &str) -> EntityType {
    let text = format!(
        "[Characteristics/Integers]\ncCapacity=2\ncTimeInside=3\n[Removes]\ntrash\n\
         [Satisfies]\nbuilding\n{need}\n[slots]\nname=slot\n[slot]\nslotpos=0\nslotpos=0\n\
         entrpos=0\nentrpos=48\nexitpos=0\nexitpos=48\ncapacity=2\n"
    );
    EntityType {
        class: "building",
        type_name: name.as_bytes().to_vec(),
        subtype: Vec::new(),
        file: None,
        config: Some(std::sync::Arc::new(
            crate::config::Config::parse(text.as_bytes()).unwrap(),
        )),
        name_id: 6,
        footprint: [1, 1, 1],
        height: 0,
    }
}

const NEEDS: [(&str, &str); 6] = [
    ("bathroom", "restroom"),
    ("food", "stand"),
    ("drink", "kiosk"),
    ("gift", "shop"),
    ("energy", "bench"),
    ("trash", "can"),
];

fn cat() -> Catalogue {
    let mut cat = types();
    for (need, name) in NEEDS {
        cat.push(building(name, need));
    }
    cat
}

/// The zebra pen of [`visit`], the building 50 of `name` at (7, 6), and guest 1 out to see the
/// exhibit.
fn world(name: &str) -> World {
    let mut w = visit_with(50, &[("building", name, 50, (7, 6))]);
    if let Part::Guest(g) = &mut w.units.get_mut(1).unwrap().part {
        g.items[4] = Some(LITTER);
    }
    w
}

/// Runs `n` steps; the log.
fn run(cat: &Catalogue, w: &mut World, n: usize) -> Vec<String> {
    visit_run_in(cat, w, n)
}

fn task(w: &World) -> u8 {
    w.units.get(1).unwrap().goal.record.task
}

fn guest(w: &World) -> &Guest {
    match &w.units.get(1).unwrap().part {
        Part::Guest(g) => g,
        _ => panic!("a guest"),
    }
}

/// Steps until `stop` holds, at most 3000 times, returning the log.
fn until(cat: &Catalogue, w: &mut World, stop: impl Fn(&World) -> bool) -> Vec<String> {
    let mut log = Vec::new();
    for _ in 0..3000 {
        if stop(w) {
            return log;
        }
        log.extend(run(cat, w, 1));
    }
    panic!("not reached: {log:?}");
}

/// The seek of `need` for guest 1.
fn seek(cat: &Catalogue, w: &mut World, need: &'static str) {
    let at = w.find(1).unwrap();
    let mut u: Unit = w.units.get(1).unwrap().clone();
    let (events, mut removals, mut rng) = (Events::default(), Vec::new(), Rng::default());
    let mut ctx = Ctx {
        rng: &mut rng,
        events: &events,
        removals: &mut removals,
        step: 67,
        cat,
    };
    let mut cx = Cx {
        unit: &mut u,
        world: w,
        ctx: &mut ctx,
        at,
        data: &walks(),
    };
    match need {
        "trash" => cx.seek_trash(),
        _ => cx.seek(need),
    }
    *w.units.get_mut(1).unwrap() = u;
}

#[test]
fn the_bathroom_food_drink_and_gift_seeks_keep_the_walk_to_the_exhibit() {
    for (need, name) in &NEEDS[..4] {
        let (cat, mut w) = (cat(), world(name));
        until(&cat, &mut w, |w| task(w) == HABITAT);
        let path = w.units.get(1).unwrap().path.clone();
        seek(&cat, &mut w, need);
        let (u, g) = (w.units.get(1).unwrap(), guest(&w));
        assert_eq!((g.need, g.building), (Some(*need), 50), "{need}");
        assert_eq!((u.goal.record.task, &u.path), (HABITAT, &path), "{need}");
    }
}

#[test]
fn the_energy_and_trash_seeks_cut_the_walk_at_once() {
    for (need, name) in &NEEDS[4..] {
        let (cat, mut w) = (cat(), world(name));
        until(&cat, &mut w, |w| task(w) == HABITAT);
        seek(&cat, &mut w, need);
        assert_eq!((task(&w), guest(&w).building), (GO_BUILDING, 50), "{need}");
    }
}

#[test]
fn a_guest_with_a_stored_need_reaches_the_exhibit_and_goes_to_the_building_without_viewing() {
    for (need, name) in &NEEDS[..4] {
        let (cat, mut w) = (cat(), world(name));
        until(&cat, &mut w, |w| task(w) == HABITAT);
        seek(&cat, &mut w, need);
        let mut log = until(&cat, &mut w, |w| task(w) == GO_BUILDING);
        log.extend(run(&cat, &mut w, 1));
        // It arrived (the gawk was set), and nothing was seen.
        assert!(log.iter().any(|l| l.starts_with("goal 1 gawk")), "{need}");
        assert!(!log.iter().any(|l| l.starts_with("guest view")), "{need}");
        assert!(guest(&w).seen.is_empty(), "{need}");
    }
}

#[test]
fn a_viewing_cut_by_a_need_gives_no_time_and_no_donation_and_the_exhibit_stays_seen() {
    for (need, name) in &NEEDS[..4] {
        let (cat, mut w) = (cat(), world(name));
        let mut log = until(&cat, &mut w, |w| {
            task(w) == GAWK && !guest(w).seen.is_empty()
        });
        seek(&cat, &mut w, need);
        log.extend(until(&cat, &mut w, |w| task(w) == GO_BUILDING));
        log.extend(run(&cat, &mut w, 5));
        assert!(log.iter().any(|l| l.starts_with("guest view")), "{need}");
        assert!(!log.iter().any(|l| l.starts_with("guest donate")), "{need}");
        assert_eq!(w.exhibits().list()[0].stats.viewing, 0, "{need}");
        assert_eq!(guest(&w).seen.len(), 1, "{need}");
    }
}
