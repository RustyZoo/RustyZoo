//! The use sound a building starts when a unit enters it or a load finds it in use (guest
//! buildings 6.4 point 3, 10.2: the letters are those of its test cases).

use super::*;
use crate::building::use_sound;
use crate::zoo::BuildingRecord;
use crate::zoo::fresh::building_new;

/// The types and a zoo with a fairground building 9 of the `[UseSound]` keys `sound`, heard from
/// its own place.
fn fair(sound: &str) -> (Catalogue, World) {
    let mut cat = types();
    let text = format!("{BOOTH}\n[UseSound]\n{sound}");
    cat.push(ty("building", "fair", &text));
    let mut w = zoo_of(Some("fair"));
    let c = w.zoo.entities[w.find(9).unwrap()].common.clone().unwrap();
    let (x, y) = crate::render::order::project(0, c.x, c.y, c.z);
    w.units.hearing.listener = (i64::from(x), i64::from(y));
    (cat, w)
}

const LOOP: &str = "name=f.wav\nloops=1\nattenuation=1500";

fn enter(cat: &Catalogue, w: &mut World) {
    assert!(with_cx(cat, w, |cx| cx.add_user(9, 0)));
}

/// `B + F` of the loop building 9 plays.
fn terms(w: &World) -> Option<i32> {
    let mut playing = w.units.use_loops.playing();
    playing.find(|l| l.0 == 9).map(|(_, l)| l.terms())
}

/// The one-shots asked for since the last call: the building, its voice and its base term.
fn shots(w: &mut World) -> Vec<(u32, String, i32)> {
    let sounds = w.units.take_sounds().into_iter();
    sounds.map(|(id, h)| (id, h.voice, h.base)).collect()
}

/// A step of `ms` of the whole simulation, with `users` users in building 9.
fn step(cat: &Catalogue, w: &mut World, users: u32, ms: u32) {
    let live = w.units.buildings.get_mut(&9).unwrap();
    live.users.clear();
    live.extra = users;
    let mut sim = Sim::new(b"");
    sim.start_game(16, crate::zoo::Clocks::default());
    sim.step_with(&crate::behaviour::NoData, cat, w, ms, |_, _, _| {});
}

#[test]
fn an_entering_starts_the_use_sound_once_at_the_building() {
    // h: `loops` other than 1, missing or no number: a one-shot with the attenuation as base.
    for (keys, base) in [
        ("loops=0\nattenuation=1000", 1000),
        ("loops=2", 0),
        ("loops=-1", 0),
        ("loops=99999999999", 0),
        ("loops=x", 0),
        ("attenuation=-5", -5),
    ] {
        let (cat, mut w) = fair(&format!("name=scenery/building/fair.wav\n{keys}"));
        enter(&cat, &mut w);
        let sounds = w.units.take_sounds();
        assert_eq!(sounds.len(), 1, "{keys}");
        assert_eq!(sounds[0].1.file, "scenery/building/fair.wav");
        assert_eq!((sounds[0].0, sounds[0].1.base), (9, base), "{keys}");
        // One voice for the building, so that a second one waits for it (g).
        assert_eq!(sounds[0].1.voice, "entered/9");
        assert_eq!(terms(&w), None, "{keys}");
    }
    // a: a looped one is a loop at the attenuation at once, no one-shot.
    let (cat, mut w) = fair(LOOP);
    enter(&cat, &mut w);
    assert!(shots(&mut w).is_empty());
    assert_eq!(terms(&w), Some(1500));
    // No name: silence.
    for keys in ["loops=1", "name=\nloops=0", ""] {
        let (cat, mut w) = fair(keys);
        enter(&cat, &mut w);
        assert!(shots(&mut w).is_empty(), "{keys}");
        assert_eq!(terms(&w), None, "{keys}");
    }
}

#[test]
fn a_looped_use_sound_fades_out_when_the_building_is_empty_and_comes_back_with_a_user() {
    let (cat, mut w) = fair(LOOP);
    enter(&cat, &mut w);
    step(&cat, &mut w, 1, 100);
    assert_eq!(terms(&w), Some(1500), "the fade stays at 0 with a user");
    // e: another unit changes nothing.
    step(&cat, &mut w, 0, 0);
    enter(&cat, &mut w);
    step(&cat, &mut w, 3, 100);
    assert_eq!(terms(&w), Some(1500));
    // b, c: 5 steps of fade-out, then an entering, and the same loop comes back.
    for want in [1800, 2100, 2400, 2700, 3000] {
        step(&cat, &mut w, 0, 100);
        assert_eq!(terms(&w), Some(want));
    }
    enter(&cat, &mut w);
    for want in [2700, 2400, 2100, 1800, 1500, 1500] {
        step(&cat, &mut w, 1, 100);
        assert_eq!(terms(&w), Some(want));
    }
    // b to its end: the 17th step stops it.
    (0..16).for_each(|_| step(&cat, &mut w, 0, 100));
    assert_eq!(terms(&w), Some(6300));
    step(&cat, &mut w, 0, 100);
    assert_eq!(terms(&w), None);
    // d: it starts again at the full level, by an entering, once the sweep has released it.
    enter(&cat, &mut w);
    assert_eq!(terms(&w), None, "still in the play list");
    step(&cat, &mut w, 1, 2001);
    assert_eq!(terms(&w), None, "the request before is forgotten");
    step(&cat, &mut w, 0, 100);
    enter(&cat, &mut w);
    assert_eq!(terms(&w), Some(1500));
}

#[test]
fn a_looped_use_sound_starts_and_stops_by_its_distance() {
    // B 1500: it starts up to X 4500 (1636 pixels) and stops over X 7500 (2727 pixels).
    let with = |dx: i64, global: i32| {
        let (cat, mut w) = fair(LOOP);
        w.units.hearing.listener.0 += dx;
        w.units.hearing.global = global;
        enter(&cat, &mut w);
        (cat, w)
    };
    assert_eq!(terms(&with(1636, 0).1), Some(1500));
    assert_eq!(terms(&with(1636, 15).1), None, "the main volume counts");
    // f: refused, it stays silent whatever the view does, until a later entering.
    let (cat, mut w) = with(1637, 0);
    assert_eq!(terms(&w), None);
    w.units.hearing.listener.0 -= 1637;
    step(&cat, &mut w, 1, 2001);
    assert_eq!(terms(&w), None);
    step(&cat, &mut w, 0, 100);
    enter(&cat, &mut w);
    assert_eq!(terms(&w), Some(1500));
    // Over 9000 it is released at once: the next entering starts it.
    w.units.hearing.listener.0 += 2727;
    step(&cat, &mut w, 1, 10);
    let heard = w.units.use_loops.playing().next().unwrap().1.heard;
    assert_eq!(heard, (7499, -10_000));
    w.units.hearing.listener.0 += 1;
    step(&cat, &mut w, 0, 10);
    assert_eq!(terms(&w), None);
    w.units.hearing.listener.0 -= 2728;
    enter(&cat, &mut w);
    assert_eq!(terms(&w), Some(1500));
}

#[test]
fn a_building_saved_with_users_asks_for_its_use_sound_once_at_the_load() {
    // i, j: 2 users are one request, looped or not; none is silence.
    let one = |keys: &str, users: u32| {
        let (cat, mut w) = fair(keys);
        let at = w.find(9).unwrap();
        w.zoo.entities[at].common.as_mut().unwrap().building = Some(BuildingRecord {
            users_now: users,
            ..building_new(0.0, 0)
        });
        use_sound::loaded(&mut w, &cat);
        (terms(&w), shots(&mut w))
    };
    assert_eq!(one(LOOP, 2), (Some(1500), vec![]));
    let shot = (9, "entered/9".to_string(), 700);
    let keys = "name=f.wav\nloops=0\nattenuation=700";
    assert_eq!(one(keys, 2), (None, vec![shot]));
    assert_eq!(one(LOOP, 0), (None, vec![]));
    assert_eq!(one(keys, 0), (None, vec![]));
}

#[test]
fn a_looped_use_sound_stops_at_once_when_its_building_is_picked_up_or_deleted() {
    let (cat, mut w) = fair(LOOP);
    enter(&cat, &mut w);
    let mut rng = Rng::default();
    let held = crate::building::lift(&mut w, &cat, 9, &mut rng).unwrap();
    assert_eq!(terms(&w), None);
    // Put down again, it waits for an entering.
    let fair_type = cat.types.last().unwrap();
    crate::building::set_down(&mut w, fair_type, held, centre3((5, 3)), 4);
    step(&cat, &mut w, 0, 100);
    assert_eq!(terms(&w), None);
    enter(&cat, &mut w);
    assert_eq!(terms(&w), Some(1500));
    assert!(w.remove(9));
    assert_eq!(terms(&w), None);
}

fn centre3(tile: (i32, i32)) -> (i32, i32, i32) {
    let (x, y) = (tile.0 * 64 + 32, tile.1 * 64 + 32);
    (x, y, 0)
}
