//! The loops of the tank filters through the pass, on the map of the bulldozer tests.

use super::bulldozer_tests::{Session, with_game};
use crate::zoo::Filter;

/// Gives the filter `id` this health.
fn health(s: &mut Session, id: u32, health: u32) {
    let world = &mut s.app.game.as_mut().unwrap().world;
    let at = world.find(id).unwrap();
    let c = world.zoo.entities[at].common.as_mut().unwrap();
    c.filter = Some(Filter {
        health,
        timers: None,
        ..Filter::default()
    });
}

/// What the last pass asked the shell to loop: filter, file, base term.
fn looped(s: &Session) -> Vec<(u32, String, i32)> {
    (s.app.loop_sounds().iter())
        .map(|l| (l.id, l.file.clone(), l.base))
        .collect()
}

#[test]
fn the_loops_of_the_filters_are_placed_in_the_view_and_follow_their_health_and_the_removal() {
    with_game("filter-loops", "", |s| {
        // 256 view pixels to the right and to the left of the middle of the view.
        let (right, left) = (s.add(18, 1536, 1536, 0), s.add(18, 1024, 1024, 0));
        s.add(0, 1280, 1280, 0);
        health(s, right, 10);
        health(s, left, 10);
        s.pass(&[]);
        let want = |id, file: &str, base| (id, file.to_string(), base);
        assert_eq!(
            looped(s),
            [want(right, "h.wav", 1700), want(left, "h.wav", 1700)]
        );
        let sounds = s.app.loop_sounds();
        assert_eq!(sounds[0].voice, format!("filter {right}"));
        assert_eq!(sounds[0].distance, sounds[1].distance);
        assert!(sounds[0].distance > 0);
        assert!(sounds[0].pan * sounds[1].pan < 0, "one on each side");
        // At or below the decayed health, the decayed loop; a broken filter is silent.
        health(s, left, 5);
        health(s, right, 0);
        s.pass(&[]);
        assert_eq!(looped(s), [want(left, "d.wav", 1800)]);
        health(s, right, 1);
        s.pass(&[]);
        assert_eq!(
            looped(s),
            [want(right, "d.wav", 1800), want(left, "d.wav", 1800)]
        );
        // Only a filter in the zoo plays: a removed one stops. (This map has no water, so by now
        // the other has been switched off by a step and is silent.)
        assert!(s.app.game.as_mut().unwrap().world.remove(right));
        s.pass(&[]);
        assert!(looped(s).iter().all(|l| l.0 != right));
    });
}

#[test]
fn the_rotor_of_a_helicopter_is_asked_for_as_its_sound_object_holds_it() {
    use crate::staff::rotor::Rotor;
    use crate::unit::Part;
    with_game("rotor-loops", "", |s| {
        let keeper = s.add(12, 1280, 1280, 0);
        s.pass(&[]);
        assert!(looped(s).is_empty());
        // The program hands the sound rules where the view's centre is.
        let game = s.app.game.as_mut().unwrap();
        let hearing = game.hearing();
        assert_eq!(game.world.units.hearing, hearing);
        // A helicopter (a staff member with the helicopter words) in the air with its sound.
        let Part::Staff(staff) = &mut game.world.units.get_mut(keeper).unwrap().part else {
            panic!("not staff");
        };
        staff.heli.flying = true;
        staff.heli.rotor =
            Rotor::start(Some(("r.wav".into(), 1200)), (1280, 1280, 0), &hearing).into();
        for _ in 0..10 {
            s.pass(&[]);
        }
        let sounds = s.app.loop_sounds();
        assert_eq!(sounds.len(), 1);
        assert_eq!(sounds[0].voice, format!("rotor {keeper}"));
        assert_eq!(sounds[0].file, "r.wav");
        // The fade runs: B + F, and no distance term while it does.
        assert!(
            (1200..4200).contains(&sounds[0].base),
            "the fade ran: {}",
            sounds[0].base
        );
        assert_eq!(sounds[0].distance, 0);
    });
}

/// The type of a ride with a looped use sound and a fountain with an ambient sound, over the types of
/// the bulldozer tests, with the positions of the two.
fn sounding() -> (crate::entity::Catalogue, usize, usize) {
    let mut cat = super::bulldozer_tests::catalogue();
    for (name, text) in [
        (
            "ride",
            "[UseSound]\nname=ride.wav\nloops=1\nattenuation=700\n",
        ),
        (
            "spring",
            "[AmbientSound]\nname=water.wav\nattenuation=900\n",
        ),
        ("dry", "[AmbientSound]\nname=\nattenuation=900\n"),
    ] {
        cat.push(crate::fixtures::ty("building", name, "", text));
    }
    let n = cat.types.len();
    (cat, n - 3, n - 2)
}

#[test]
fn the_use_sound_a_building_loops_plays_from_the_load_and_follows_the_view() {
    use super::bulldozer_tests::{ROOT, with_game_of};
    let (cat, ride, _) = sounding();
    with_game_of("use-loops", "", (cat, ROOT, &[]), |s| {
        let id = s.add(ride, 1280, 1280, 0);
        s.pass(&[]);
        assert!(looped(s).is_empty(), "nobody is in it");
        // The same zoo saved with 2 users in it, opened again.
        let mut zoo = s.app.game.as_ref().unwrap().world.zoo.clone();
        let common = zoo.entities.iter_mut().filter_map(|e| e.common.as_mut());
        let ride = common.filter(|c| c.id == id).last().unwrap();
        ride.building = Some(crate::zoo::BuildingRecord {
            users_now: 2,
            ..crate::zoo::fresh::building_new(0.0, 0)
        });
        s.app
            .open_game(zoo, crate::money::Money::default())
            .unwrap();
        let world = &mut s.app.game.as_mut().unwrap().world;
        assert_eq!(world.units.use_loops.playing().count(), 1);
        let live = crate::building::Live {
            extra: 2,
            ..Default::default()
        };
        world.units.buildings.insert(id, live);
        for _ in 0..10 {
            s.pass(&[]);
        }
        assert_eq!(looped(s), [(id, "ride.wav".to_string(), 700)]);
        let near = s.app.loop_sounds()[0].distance;
        assert_eq!(s.app.loop_sounds()[0].voice, format!("use {id}"));
        s.app.game.as_mut().unwrap().camera.scroll.0 += 300;
        for _ in 0..10 {
            s.pass(&[]);
        }
        assert!(s.app.loop_sounds()[0].distance > near);
    });
}

#[test]
fn the_ambient_sounds_are_offered_in_list_order_while_their_buildings_stand() {
    use super::bulldozer_tests::{ROOT, with_game_of};
    let (cat, ride, spring) = sounding();
    with_game_of("ambient-loops", "", (cat, ROOT, &[]), |s| {
        s.add(ride, 1280, 1280, 0);
        let (far, near) = (s.add(spring, 1536, 1536, 0), s.add(spring, 1280, 1280, 0));
        s.add(spring + 1, 1280, 1280, 0);
        s.pass(&[]);
        let want = |id| (id, "water.wav".to_string(), 900);
        assert_eq!(looped(s), [want(far), want(near)]);
        let sounds = s.app.loop_sounds();
        assert_eq!(sounds[0].voice, format!("ambient {far}"));
        assert!(sounds[0].distance > sounds[1].distance);
        // m: picked up during a pause, it is gone in that pass.
        let game = s.app.game.as_mut().unwrap();
        game.paused = true;
        let cat = sounding().0;
        let mut rng = crate::sim::Rng::default();
        assert!(crate::building::lift(&mut game.world, &cat, near, &mut rng).is_some());
        s.pass(&[]);
        assert_eq!(looped(s), [want(far)]);
    });
}
