//! The use sound a building starts when a unit enters it (guest buildings 6.4 point 3, 10.2).

use super::*;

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

fn enter(cat: &Catalogue, w: &mut World) {
    assert!(with_cx(cat, w, |cx| cx.add_user(9, 0)));
}

/// `B + F` of the loop building 9 plays.
fn terms(w: &World) -> Option<i32> {
    w.units.use_loops.get(&9).map(|l| l.terms())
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
    let name = "name=scenery/building/fair.wav\n";
    // `loops` 0, missing or no number: a one-shot at each entering, with the attenuation as base.
    for (keys, base) in [
        ("loops=0\nattenuation=1000", 1000),
        ("attenuation=-5", -5),
        ("loops=x", 0),
    ] {
        let (cat, mut w) = fair(&format!("{name}{keys}"));
        enter(&cat, &mut w);
        let sounds = w.units.take_sounds();
        assert_eq!(sounds.len(), 1, "{keys}");
        let (id, heard) = &sounds[0];
        assert_eq!((*id, heard.base), (9, base), "{keys}");
        assert_eq!(heard.file, "scenery/building/fair.wav");
        assert_eq!(terms(&w), None, "{keys}");
    }
    // A looped one is a loop at the attenuation, no one-shot.
    for flag in ["1", "2", "-1"] {
        let (cat, mut w) = fair(&format!("{name}loops={flag}\nattenuation=1500"));
        enter(&cat, &mut w);
        assert!(w.units.take_sounds().is_empty(), "{flag}");
        assert_eq!(terms(&w), Some(1500), "{flag}");
    }
    // No name: silence.
    for keys in ["loops=1", "name=\nloops=0", ""] {
        let (cat, mut w) = fair(keys);
        enter(&cat, &mut w);
        assert!(w.units.take_sounds().is_empty(), "{keys}");
        assert_eq!(terms(&w), None, "{keys}");
    }
}

#[test]
fn a_looped_use_sound_fades_out_when_the_building_is_empty_and_comes_back_with_a_user() {
    let (cat, mut w) = fair("name=f.wav\nloops=1\nattenuation=1500");
    enter(&cat, &mut w);
    step(&cat, &mut w, 1, 100);
    assert_eq!(terms(&w), Some(1500), "the fade stays at 0 with a user");
    step(&cat, &mut w, 0, 100);
    assert_eq!(terms(&w), Some(1800), "3 per ms");
    step(&cat, &mut w, 2, 60);
    assert_eq!(terms(&w), Some(1620));
    step(&cat, &mut w, 1, 200);
    assert_eq!(terms(&w), Some(1500));
    // At 5000 it stops, and only an entering starts it again.
    step(&cat, &mut w, 0, 1666);
    assert_eq!(terms(&w), Some(6498));
    step(&cat, &mut w, 0, 1);
    assert_eq!(terms(&w), None);
    step(&cat, &mut w, 1, 100);
    assert_eq!(terms(&w), None);
    step(&cat, &mut w, 0, 100);
    enter(&cat, &mut w);
    assert_eq!(terms(&w), Some(1500));
    // A building that is gone is silent.
    assert!(w.remove(9));
    crate::building::use_sound::update(&mut w, 1);
    assert_eq!(terms(&w), None);
}

#[test]
fn a_looped_use_sound_starts_and_stops_by_its_distance() {
    // B 1500: it starts up to X 4500 (1636 pixels) and stops over X 7500 (2727 pixels).
    let with = |dx: i64, global: i32| {
        let (cat, mut w) = fair("name=f.wav\nloops=1\nattenuation=1500");
        w.units.hearing.listener.0 += dx;
        w.units.hearing.global = global;
        enter(&cat, &mut w);
        (cat, w)
    };
    assert_eq!(terms(&with(1636, 0).1), Some(1500));
    assert_eq!(terms(&with(1637, 0).1), None);
    assert_eq!(terms(&with(1636, 15).1), None, "the main volume counts");
    let (cat, mut w) = with(0, 0);
    w.units.hearing.listener.0 += 2727;
    step(&cat, &mut w, 1, 10);
    assert_eq!(w.units.use_loops[&9].heard, (7499, -10_000));
    w.units.hearing.listener.0 += 1;
    step(&cat, &mut w, 1, 10);
    assert_eq!(terms(&w), None);
}
