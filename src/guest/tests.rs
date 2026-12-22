//! The creation of a guest, the arrival table and ten minutes at the entrance.

use super::*;

mod reaction;
use crate::config::Config;
use crate::sim::drive::{Command, Run};
use crate::status::zoo::{Settings, Status};
use crate::unit::Kind;
use crate::unit::testing::{centre, entity, world_with};
use crate::zoo::StatusRecord;
use std::sync::Arc;

fn config(text: &str) -> Arc<Config> {
    Arc::new(Config::parse(text.as_bytes()).unwrap())
}

fn kind(class: &'static str, name: &str, text: &str, name_id: i32) -> EntityType {
    EntityType {
        class,
        type_name: name.as_bytes().to_vec(),
        subtype: Vec::new(),
        file: None,
        config: Some(config(text)),
        name_id,
        footprint: [1, 1, 1],
        height: 0,
    }
}

/// The keys of the shipped guest file that matter here, with a start stat for every second guest.
const GUESTS: &str = "[Global]\nDefaultSubtype=man\n\
    [Characteristics/Integers]\ncRandomStatNth=2\ncRandomHungerMin=41\ncRandomHungerMax=50\n\
    cRandomThirstMin=41\ncRandomThirstMax=50\ncRandomEnergyMin=0\ncRandomEnergyMax=0\n\
    [man/Characteristics/Integers]\ncInitialHappiness=50\ncHungerCheck=30\ncThirstyCheck=30\n\
    cBathroomCheck=30\ncLeaveZooCheck=20\ncBuySouvenirCheck=40\ncEnergyCheck=30\ncChaseCheck=5\n\
    cTrashCheck=30\ncLikeAnimalsCheck=20\ncViewingAreaCheck=20\ncEnvironmentEffectCheck=20\n\
    cSawAnimalReset=20\n\
    [woman/Characteristics/Integers]\ncInitialHappiness=55\n";

fn man() -> EntityType {
    kind("guests", "man", GUESTS, 9503)
}

/// The four guest types and a zebra of name id 5.
pub(crate) fn types() -> Catalogue {
    let mut cat = Catalogue::default();
    for (name, id) in [
        ("boy", 9505),
        ("girl", 9506),
        ("man", 9503),
        ("woman", 9504),
    ] {
        cat.push(kind("guests", name, GUESTS, id));
    }
    // The zebra neither starves nor falls ill: it is the occupied exhibit for the arrivals, and
    // its life must not depend on the draws the guests make.
    cat.push(kind(
        "animals",
        "zebra",
        "[Characteristics/Integers]\ncInitialHappiness=0\ncHungryHealthChange=0\n\
         cSickRandomChance=0\n",
        5,
    ));
    cat
}

fn date(month: u32, day: u32) -> Date {
    Date {
        month,
        day,
        ..crate::timing::Calendar::new().date()
    }
}

/// How many numbers the generator `after` has drawn since `before`.
fn drawn(before: &Rng, after: &Rng) -> usize {
    let mut r = before.clone();
    let mut n = 0;
    while r != *after && n < 100 {
        r.rand();
        n += 1;
    }
    n
}

fn seeded(seed: u32) -> Rng {
    let mut r = Rng::default();
    r.seed(seed);
    r
}

#[test]
fn the_keys_come_from_the_type_then_the_default_type_then_the_plain_section() {
    let k = Keys::of(&man());
    assert_eq!(
        (k.initial_happiness, k.max_energy, k.saw_animal_reset),
        (50, 100, 20)
    );
    assert_eq!(k.periods, [30, 30, 30, 20, 40, 30, 5, 30, 20, 20, 20]);
    assert_eq!(k.random_nth, 2);
    assert_eq!(k.random, [(41, 50), (41, 50), (0, 0), (0, 0)]);
    let woman = Keys::of(&kind("guests", "woman", GUESTS, 9504));
    assert_eq!((woman.initial_happiness, woman.periods[0]), (55, 30));
    // A type without a file has the program's values.
    let mut bare = man();
    bare.config = None;
    let k = Keys::of(&bare);
    assert_eq!((k.initial_happiness, k.random_nth), (40, 0));
    assert_eq!(k.periods, [5, 5, 10, 20, 20, 10, 2, 20, 10, 10, 10]);
}

#[test]
fn a_guest_draws_colours_the_start_stat_sex_countdowns_favourite_and_speed_in_order() {
    let ty = man();
    let k = Keys::of(&ty);
    // 4 colours, 1 for the count, a stat and its value when the count says so and the stat has a
    // valid range, 2 for sex and age, 11 countdowns, the favourite and the speed.
    let mut starts = Vec::new();
    for seed in 0..60 {
        let (before, mut rng) = (seeded(seed), seeded(seed));
        let g = Guest::create(&k, &ty, &[7, 9], date(3, 4), 0, &mut rng);
        let n = drawn(&before, &rng);
        assert_eq!(g.colours.len(), 4);
        let started = g.values[1..].iter().any(|&v| v != 0);
        assert!(
            n == 22 && started || n == 21 || n == 20 && !started,
            "{seed}: {n}"
        );
        starts.push((g.values[HUNGER] != 0, g.values[THIRST] != 0));
        let range = |v: i32| v == 0 || (41..50).contains(&v);
        assert!(range(g.values[HUNGER]) && range(g.values[THIRST]));
        assert_eq!(
            (g.values[ENERGY], g.values[BATHROOM], g.values[HAPPINESS]),
            (0, 0, 50)
        );
        assert!(g.speed_offset < 11 && g.favourite.is_some_and(|f| f == 7 || f == 9));
    }
    assert!(
        [(true, false), (false, true), (false, false)]
            .iter()
            .all(|s| starts.contains(s))
    );
    // Each countdown is its draw reduced by its period, in the order of the checks.
    let (mut rng, mut check) = (seeded(5), seeded(5));
    let one = Keys { random_nth: 0, ..k };
    let g = Guest::create(&one, &ty, &[], date(3, 4), 0, &mut rng);
    (0..6).for_each(|_| {
        check.rand();
    });
    let expected: Vec<i32> = one
        .periods
        .iter()
        .map(|&p| check.rand() as i32 % p)
        .collect();
    assert_eq!(g.countdowns.to_vec(), expected);
    assert_eq!((g.favourite, drawn(&seeded(5), &rng)), (None, 18));
    // A period of 0 never fires and draws nothing; a negative one draws.
    let zero = Keys {
        periods: [0, -7, 5, 5, 5, 5, 5, 5, 5, 5, 5],
        ..one
    };
    let mut rng = seeded(5);
    let g = Guest::create(&zero, &ty, &[], date(3, 4), 0, &mut rng);
    assert_eq!(
        (g.countdowns[0], (0..7).contains(&g.countdowns[1])),
        (-1, true)
    );
    assert_eq!(drawn(&seeded(5), &rng), 17);
}

#[test]
fn the_type_name_sets_sex_and_age_and_new_year_makes_a_guest_sick() {
    let k = Keys::of(&man());
    let make = |name: &str, d: Date| {
        let ty = kind("guests", name, GUESTS, 1);
        Guest::create(&k, &ty, &[], d, 0, &mut seeded(3))
    };
    let flags = |name| {
        let g = make(name, date(6, 1));
        (g.female, g.child)
    };
    assert_eq!(
        [flags("man"), flags("woman"), flags("boy"), flags("girl")],
        [(false, false), (true, false), (false, true), (true, true)]
    );
    // Another name keeps the draws.
    let other = make("other", date(6, 1));
    assert_eq!((other.female, other.child), (flags("other")));
    assert!(make("man", date(1, 1)).sick && !make("man", date(1, 2)).sick);
    assert!(!make("man", date(12, 1)).sick);
    let g = make("man", date(2, 3));
    assert_eq!(
        (g.reset, g.saw_animal, g.arrived),
        (0, 20, Some(date(2, 3)))
    );
}

#[test]
fn the_favourite_is_drawn_among_the_species_that_are_not_special() {
    let mut cat = Catalogue::default();
    for (name, id, special) in [("a", 30, 0), ("b", 10, 1), ("c", 20, 0), ("d", 20, 0)] {
        let text = format!("[Characteristics/Integers]\ncIsSpecialAnimal={special}\n");
        cat.push(kind("animals", name, &text, id));
    }
    cat.push(kind("guests", "man", GUESTS, 3));
    assert_eq!(favourites(&cat), [20, 30]);
    assert!(favourites(&Catalogue::default()).is_empty());
}

/// A map with one stored man at the centre of a tile, with the record `record`, and the guest
/// types and three species of `types()` besides: name ids 5 (zebra), and the given ones.
fn stored(record: crate::zoo::GuestRecord) -> (World, Catalogue, u32) {
    let mut cat = types();
    for (name, id, special) in [("a", 30, 0), ("b", 10, 1), ("c", 20, 0)] {
        let text = format!("[Characteristics/Integers]\ncIsSpecialAnimal={special}\n");
        cat.push(kind("animals", name, &text, id));
    }
    let mut world = world_with((4, 4), |zoo| {
        zoo.entities
            .push(entity("guests", "man", 1, centre((2, 2)), 0));
    });
    let c = world.zoo.entities[0].common.as_mut().unwrap();
    c.guest = Some(Box::new(record));
    let id = c.id;
    (world, cat, id)
}

const RECORD: crate::zoo::GuestRecord = crate::zoo::GuestRecord {
    values: [1, 2, 3, 4, 5],
    countdowns: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
    arrived: 0,
    favourite: 10,
    sick: false,
    saw_animal: 14,
    female: true,
    child: true,
    items: [0, 6491, 0, 6319, 6310],
    leave: true,
    afraid: true,
    ret: 0,
    gift: false,
    wandered: true,
    stand: true,
    in_group: true,
    listening: true,
    guide: 77,
};

fn guest_of(world: &World, id: u32) -> Guest {
    match &world.units.get(id).unwrap().part {
        Part::Guest(g) => g.clone(),
        _ => unreachable!(),
    }
}

#[test]
fn a_loaded_guest_is_created_with_its_draws_and_then_takes_its_saved_fields() {
    let (mut world, cat, id) = stored(RECORD);
    let ty = man();
    let k = Keys::of(&ty);
    let mut rng = seeded(1);
    let today = date(5, 6);
    load(&mut world, &cat, &mut rng, 0, today, 9);
    // The draws of a creation, with the favourite of the record a loaded species: none more.
    let mut check = seeded(1);
    let made = Guest::create(&k, &ty, &favourites(&cat), today, 9, &mut check);
    assert_eq!(rng, check);
    let g = guest_of(&world, id);
    assert_eq!(
        (g.values, g.countdowns, g.favourite, g.sick),
        (RECORD.values, RECORD.countdowns, Some(10), false)
    );
    // The record overwrites the sex and age the type name chose, and the saw-animal countdown;
    // what it does not hold is the creation's: the speed offset, the reset countdown, the pending
    // changes.
    assert_eq!(
        (g.female, g.child, g.saw_animal),
        (RECORD.female, RECORD.child, 14)
    );
    assert_eq!(
        (g.speed_offset, g.reset, g.pending),
        (made.speed_offset, 9, [0; 5])
    );
    // The arrival date is the record's (a file time), not today.
    assert_eq!(g.arrived, Some(Date::from_file_time(0)));
    // The sick flag is the record's, whatever the date.
    let (mut world, cat, id) = stored(crate::zoo::GuestRecord {
        sick: true,
        ..RECORD
    });
    load(&mut world, &cat, &mut seeded(1), 0, date(1, 1), 0);
    assert!(guest_of(&world, id).sick);
    let (mut world, cat, id) = stored(RECORD);
    load(&mut world, &cat, &mut seeded(1), 0, date(1, 1), 0);
    assert!(!guest_of(&world, id).sick);
}

#[test]
fn a_loaded_guest_takes_its_items_flags_and_guide() {
    let (mut world, cat, id) = stored(RECORD);
    load(&mut world, &cat, &mut seeded(1), 0, date(5, 6), 0);
    let g = guest_of(&world, id);
    assert_eq!(g.items, [None, Some(6491), None, Some(6319), Some(6310)]);
    assert_eq!((g.leave, g.gift, g.stand), (true, false, true));
    assert_eq!((g.guide, g.listening), (77, true));
    // A saved wish for a gift stays, unless the guest holds a gift (slot 3): the load clears it.
    for (slot3, wish) in [(0, true), (6319, false)] {
        let wants = crate::zoo::GuestRecord {
            items: [0, 6491, 0, slot3, 6310],
            gift: true,
            ..RECORD
        };
        let (mut world, cat, id) = stored(wants);
        load(&mut world, &cat, &mut seeded(1), 0, date(5, 6), 0);
        assert_eq!(guest_of(&world, id).gift, wish);
    }
    assert!(world.units.get(id).unwrap().goal.wandered);
    // Nothing set, and the extremes: an item id above `i32::MAX` and a guide that is no unit.
    let none = crate::zoo::GuestRecord {
        items: [0; 5],
        leave: false,
        gift: false,
        wandered: false,
        stand: false,
        listening: false,
        guide: 0,
        ..RECORD
    };
    let (mut world, cat, id) = stored(none);
    load(&mut world, &cat, &mut seeded(1), 0, date(5, 6), 0);
    let g = guest_of(&world, id);
    assert_eq!(g.items, [None; 5]);
    assert_eq!(
        (g.leave, g.gift, g.stand, g.guide, g.listening),
        (false, false, false, 0, false)
    );
    assert!(!world.units.get(id).unwrap().goal.wandered);
    let wild = crate::zoo::GuestRecord {
        items: [u32::MAX; 5],
        guide: u32::MAX,
        ..none
    };
    let (mut world, cat, id) = stored(wild);
    load(&mut world, &cat, &mut seeded(1), 0, date(5, 6), 0);
    let g = guest_of(&world, id);
    assert_eq!((g.items, g.guide), ([Some(-1); 5], u32::MAX));
    assert_eq!(g.record(&wild, false, wild.afraid), wild);
}

#[test]
fn a_guest_slot_is_loaded_and_saved_as_the_unit_byte_and_ff_is_none() {
    use crate::guest::NO_SLOT;
    // A created guest has none; a loaded one takes the byte, whatever it is; a record with no
    // unit block has none.
    let ty = man();
    let made = Guest::create(&Keys::of(&ty), &ty, &[], date(5, 6), 0, &mut seeded(1));
    assert_eq!(made.slot, NO_SLOT);
    for (byte, want) in [
        (None, NO_SLOT),
        (Some(0), 0),
        (Some(7), 7),
        (Some(255), NO_SLOT),
    ] {
        let (mut world, cat, id) = stored(RECORD);
        let at = world.find(id).unwrap();
        let c = world.zoo.entities[at].common.as_mut().unwrap();
        c.unit = byte.map(|b| {
            let mut u = crate::zoo::fresh::unit_new(Some(1));
            u.slot = b;
            Box::new(u)
        });
        load(&mut world, &cat, &mut seeded(1), 0, date(5, 6), 0);
        assert_eq!(guest_of(&world, id).slot, want, "{byte:?}");
        // The started guest writes its live slot back; a slot above a byte is none.
        world.units.get_mut(id).unwrap().started = true;
        for (live, saved) in [(want, byte.unwrap_or(255)), (3, 3), (1 << 20, 255)] {
            if let Part::Guest(g) = &mut world.units.get_mut(id).unwrap().part {
                g.slot = live;
            }
            let mut zoo = world.saved(|_| true);
            world.finish_save(&mut zoo, &cat);
            let block = zoo.entities[at]
                .common
                .as_ref()
                .unwrap()
                .unit
                .clone()
                .unwrap();
            assert_eq!(block.slot, saved, "{byte:?} {live}");
        }
    }
}

#[test]
fn a_loaded_guest_holds_a_return_building_when_the_low_bits_of_its_word_are_set() {
    // 0 and the recovering bit alone: none; a name id, the extremes and a changed building.
    for (ret, want) in [
        (0, None),
        (0x8_0000, None),
        (0xfff0_0000, None),
        (0x1f7d, Some(0x1f7d)),
        (0x8_1f7b, Some(0x1f7b)),
        (u32::MAX, Some(0x7_ffff)),
    ] {
        let rec = crate::zoo::GuestRecord { ret, ..RECORD };
        let (mut world, cat, id) = stored(rec);
        load(&mut world, &cat, &mut seeded(1), 0, date(5, 6), 0);
        let mut g = guest_of(&world, id);
        assert_eq!(g.returning, want, "{ret:#x}");
        assert_eq!(g.record(&rec, true, rec.afraid), rec, "{ret:#x}");
        g.returning = None;
        assert_eq!(
            g.record(&rec, true, rec.afraid).ret,
            ret & !0x7_ffff,
            "{ret:#x}"
        );
        g.returning = Some(0x1f7d);
        assert_eq!(
            g.record(&rec, true, rec.afraid).ret,
            ret & !0x7_ffff | 0x1f7d
        );
        g.returning = Some(0);
        assert_eq!(g.record(&rec, true, rec.afraid).ret, ret & !0x7_ffff);
    }
}

#[test]
fn a_guest_gives_back_its_record_with_what_changed() {
    let (mut world, cat, id) = stored(RECORD);
    load(&mut world, &cat, &mut seeded(1), 0, date(5, 6), 0);
    let mut g = guest_of(&world, id);
    // The afraid flag is the unit's.
    assert!(RECORD.afraid && world.units.get(id).unwrap().afraid);
    assert_eq!(g.record(&RECORD, true, true), RECORD);
    assert!(!g.record(&RECORD, true, false).afraid);
    g.values = [-100, 100, 0, 7, 8];
    g.countdowns = [-1; 11];
    g.items = [Some(1), None, None, None, None];
    g.guide = 0;
    g.listening = false;
    g.stand = false;
    g.favourite = None;
    g.arrived = Some(date(2, 3));
    let r = g.record(&RECORD, false, RECORD.afraid);
    assert_eq!((r.values, r.countdowns), ([-100, 100, 0, 7, 8], [-1; 11]));
    assert_eq!(
        (r.items, r.guide, r.in_group, r.listening),
        ([1, 0, 0, 0, 0], 0, false, false)
    );
    assert_eq!((r.wandered, r.stand, r.afraid), (false, false, true));
    // No favourite keeps the stored one; the arrival is a file time.
    assert_eq!(r.favourite, RECORD.favourite);
    assert_eq!(
        Date::from_file_time(r.arrived).game_ms(),
        date(2, 3).game_ms()
    );
}

#[test]
fn a_guest_made_in_play_is_saved_with_the_countdowns_it_drew() {
    let mut cat = types();
    cat.push(kind("animals", "a", "[Characteristics/Integers]\n", 30));
    let mut world = world_with((4, 4), |zoo| {
        zoo.entities
            .push(entity("guests", "man", 1, centre((2, 2)), 0));
    });
    let ty = man();
    let made = Guest::create(&Keys::of(&ty), &ty, &[30], date(5, 6), 0, &mut seeded(3));
    world.units.get_mut(1).unwrap().part = Part::Guest(Guest {
        items: [None, None, Some(6310), None, None],
        guide: 9,
        ..made.clone()
    });
    let mut zoo = world.saved(|_| true);
    world.finish_save(&mut zoo, &cat);
    let r = zoo.entities[0]
        .common
        .as_ref()
        .unwrap()
        .guest
        .as_deref()
        .unwrap();
    assert_ne!(made.countdowns, [0; 11]);
    assert_eq!((r.countdowns, r.values), (made.countdowns, made.values));
    assert_eq!(
        (r.items, r.guide, r.in_group),
        ([0, 0, 6310, 0, 0], 9, true)
    );
    assert_eq!(
        Date::from_file_time(r.arrived).game_ms(),
        date(5, 6).game_ms()
    );
}

#[test]
fn an_unknown_favourite_is_drawn_again_in_file_order() {
    let (mut world, cat, id) = stored(crate::zoo::GuestRecord {
        favourite: 99,
        ..RECORD
    });
    let ty = man();
    let mut rng = seeded(1);
    load(&mut world, &cat, &mut rng, 0, date(5, 6), 0);
    let mut check = seeded(1);
    Guest::create(
        &Keys::of(&ty),
        &ty,
        &favourites(&cat),
        date(5, 6),
        0,
        &mut check,
    );
    // One draw more than a creation, and a species that is not special.
    assert_eq!(drawn(&check, &rng), 1);
    assert!(matches!(guest_of(&world, id).favourite, Some(5 | 20 | 30)));
    // A guest of an unknown type, or without a record, draws nothing and stays as it is.
    let mut world = world_with((4, 4), |zoo| {
        zoo.entities
            .push(entity("guests", "man", 1, centre((2, 2)), 0));
    });
    let mut rng = seeded(1);
    load(&mut world, &cat, &mut rng, 0, date(5, 6), 0);
    assert_eq!(rng, seeded(1));
    let (mut world, _, _) = stored(RECORD);
    load(
        &mut world,
        &Catalogue::default(),
        &mut rng,
        0,
        date(5, 6),
        0,
    );
    assert_eq!(rng, seeded(1));
}

#[test]
fn a_start_with_a_reset_sets_the_arrival_of_every_guest_to_the_game_date() {
    let (mut world, _cat, id) = stored(RECORD);
    world.units.get_mut(id).unwrap().part = Part::Guest(Guest {
        arrived: Some(date(1, 2)),
        ..Guest::default()
    });
    arrive_all(&mut world, date(7, 8));
    assert_eq!(guest_of(&world, id).arrived, Some(date(7, 8)));
}

#[test]
fn a_bonus_moves_the_rating_to_the_row_it_makes() {
    let check = |rating: i32, bonus: i32, price: f32| {
        let mut s = Status::start(&StatusRecord::default(), None);
        s.settings.limits = [49.0, 29.0, 19.0, 9.0];
        s.settings.create_chance = [100; 5];
        (s.rating, s.price) = (rating, price);
        s.new_guest_check(true, bonus, &mut seeded(1))
    };
    for price in [49.01, 29.0, 19.0, 9.0] {
        for rating in [-5, 0, 29, 30, 59, 60, 80, 81, 100] {
            for bonus in [0, 30, -30] {
                assert_eq!(
                    check(rating, bonus, price),
                    check(rating + bonus, 0, price),
                    "{rating} {bonus} {price}"
                );
            }
        }
    }
    // The bonus really changes the answer, and a huge one wraps around as the 32-bit sum does.
    assert_ne!(check(50, 0, 49.01), check(50, 31, 49.01));
    assert_eq!(check(i32::MAX, 30, 9.0), check(i32::MIN + 29, 0, 9.0));
    assert_eq!(check(0, i32::MAX, 49.01), check(81, 0, 49.01));
    assert_eq!(check(50, i32::MAX, 49.01), check(i32::MIN + 49, 0, 49.01));
    assert_eq!(check(i32::MIN, -30, 9.0), check(i32::MAX - 29, 0, 9.0));
}

#[test]
fn every_cell_of_the_arrival_table_has_its_chance_and_its_advice() {
    // Rows: 81 and above, 60 to 80, 30 to 59, below 30; columns: the price against 49, 29, 19, 9.
    #[rustfmt::skip]
    let table = [
        [Some((0, false)), Some((2, false)), Some((3, false)), Some((3, true)), Some((4, true))],
        [None, Some((1, false)), Some((2, false)), Some((3, false)), Some((4, true))],
        [None, Some((0, false)), Some((2, false)), Some((2, false)), Some((3, true))],
        [None, None, Some((0, false)), Some((1, false)), Some((2, false))],
    ];
    #[rustfmt::skip]
    let rows = [(i32::MAX, 0), (81, 0), (80, 1), (60, 1), (59, 2), (30, 2), (29, 3), (-5, 3), (i32::MIN, 3)];
    #[rustfmt::skip]
    let prices = [(49.01, 0), (49.0, 1), (29.01, 1), (29.0, 2), (19.01, 2), (19.0, 3), (9.01, 3), (9.0, 4), (0.0, 4), (-1.0, 4), (f32::MAX, 0), (f32::NAN, 4)];
    for (rating, r) in rows {
        for (price, column) in prices {
            for key in 0..5 {
                let mut s = Status::start(&StatusRecord::default(), None);
                s.settings.limits = [49.0, 29.0, 19.0, 9.0];
                s.settings.create_chance = [0; 5];
                s.settings.create_chance[key] = 100;
                (s.rating, s.price) = (rating, price);
                let mut rng = seeded(1);
                let got = s.new_guest_check(true, 0, &mut rng);
                let want = table[r][column]
                    .filter(|&(k, _)| k == key)
                    .map(|(_, advice)| advice);
                assert_eq!(got, want, "rating {rating} price {price} key {key}");
                assert_eq!(s.column, column as i32);
                // A chance of 0 draws nothing; any other chance one number.
                assert_eq!(
                    drawn(&seeded(1), &rng),
                    usize::from(table[r][column].is_some_and(|(k, _)| k == key))
                );
            }
        }
    }
    let mut s = Status::start(&StatusRecord::default(), None);
    assert_eq!(s.column, 2, "the column starts at 2");
    s.timers[2] = 5;
    assert_eq!(s.new_guest_check(false, 0, &mut seeded(1)), None);
    assert_eq!(
        (s.column, s.timers[2]),
        (2, 0),
        "no occupied exhibit: nothing, no column"
    );
}

#[test]
fn the_economy_file_gives_the_chances_the_multiple_and_the_limits() {
    let knobs = |s: &Settings| (s.limits, s.create_chance, s.admission_multiple);
    let mut s = Status::start(&StatusRecord::default(), None).settings;
    assert_eq!(knobs(&s), ([50.0, 20.0, 10.0, 5.0], [1; 5], 1.0));
    let mut file =
        "[Characteristics]\ncadmissionmultiple=3.5\ncCreateGuestChanceVeryLow=3\n".to_string();
    file += "cCreateGuestChanceVeryHigh=40\n";
    file += "CADULTADMISSION = 49\nCADULTADMISSION = 29\nCADULTADMISSION = 19\n\
              CADULTADMISSION = 9\nCADULTADMISSION = 0\n";
    s.apply(&Config::parse(file.as_bytes()).unwrap());
    assert_eq!(knobs(&s), ([49.0, 29.0, 19.0, 9.0], [3, 1, 1, 1, 40], 3.5));
    // Four values, six values or none keep the limits.
    for n in [0, 4, 6] {
        let mut s = Status::start(&StatusRecord::default(), None).settings;
        let file = "cAdultAdmission = 7\n".repeat(n);
        s.apply(&Config::parse(format!("[characteristics]\n{file}").as_bytes()).unwrap());
        assert_eq!(s.limits, [50.0, 20.0, 10.0, 5.0], "{n} values");
    }
}

/// A pen of 3 by 3 tiles from (1, 1) with a zebra of id 500 in it, and a zoo entrance at (7, 7);
/// the zebra is left out of an empty one.
pub(crate) fn zoo(zebra: bool) -> World {
    world_with((8, 8), |zoo| {
        zoo.entrance = (7, 7);
        for i in 1..=3 {
            for (at, d) in [((i, 1), 0), ((i, 3), 4), ((1, i), 6), ((3, i), 2)] {
                let id = 100 + zoo.entities.len() as u32;
                zoo.entities.push(entity("fences", "", id, centre(at), d));
            }
        }
        if zebra {
            zoo.entities
                .push(entity("animals", "zebra", 500, centre((2, 2)), 0));
        }
    })
}

const ECONOMY: &[u8] = b"[checks]\nrating=100000000\nnewguest=2000\n[characteristics]\n\
    cAdultAdmission=49\ncAdultAdmission=29\ncAdultAdmission=19\ncAdultAdmission=9\n\
    cAdultAdmission=0\ncAdmissionMultiple=3.5\ncCreateGuestChanceVeryLow=3\n\
    cCreateGuestChanceLow=5\ncCreateGuestChanceMed=25\ncCreateGuestChanceHigh=30\n\
    cCreateGuestChanceVeryHigh=40\n";

/// A game on the pen from the ini text `ini`, with the rating and the price given.
fn game(ini: &str, zebra: bool) -> Run {
    let cat = (types(), Default::default());
    let run = Run::new(
        (ini.as_bytes(), ECONOMY),
        cat,
        zoo(zebra),
        Money::default(),
        1,
    );
    assert_eq!(run.world.exhibits().list().len(), 1);
    run
}

/// The same run for `ms` milliseconds of 67 ms steps, with the rating kept (the month change
/// checks it out of turn).
fn run_for(ms: u32, zebra: bool, (rating, price): (i32, f32)) -> (Run, Vec<String>) {
    let mut run = game("", zebra);
    run.sim.status.price = price;
    let mut log = Vec::new();
    for _ in 0..ms / 67 {
        run.sim.status.rating = rating;
        log.extend(run.step(67));
    }
    (run, log)
}

fn added(log: &[String]) -> Vec<&str> {
    log.iter()
        .filter_map(|l| l.strip_prefix("guest add "))
        .collect()
}

#[test]
fn ten_minutes_at_the_entrance_create_guests_at_the_rate_of_the_rating_and_the_price() {
    // Rating 85 and price 9 is the last column: 40 percent at each of the 298 checks.
    let (run, log) = run_for(600_000, true, (85, 9.0));
    let made = added(&log);
    assert!((90..150).contains(&made.len()), "{}", made.len());
    let adults = made.iter().filter(|l| l.ends_with(" adult")).count();
    let children = made.len() - adults;
    assert!(adults > 0 && children > 0);
    // The admissions are booked: a child pays half, the multiple is 3.5, and it is counted.
    let m = &run.money;
    let income = (adults as f32 + children as f32 / 2.0) * 9.0 * 3.5;
    assert!((m.total[money::ADMISSIONS_INCOME] - income).abs() < 0.5);
    assert!((m.cash - income).abs() < 0.5, "the cash is the income");
    assert_eq!(m.total[money::ADMISSIONS] as usize, made.len());
    assert_eq!(m.total[money::GUESTS_CREATED] as usize, made.len());
    assert_eq!(m.total[money::NET], m.total[money::ADMISSIONS_INCOME]);
    let months: f32 = m.monthly[money::ADMISSIONS].iter().sum();
    assert_eq!(
        months,
        m.total[money::ADMISSIONS],
        "a month changed in ten minutes"
    );
    assert!(m.monthly[money::ADMISSIONS][0] > 0.0 && m.monthly[money::ADMISSIONS][1] > 0.0);
    // Each guest stands in the entities with its values, a name and the entrance tile.
    let guests: Vec<_> = run
        .world
        .zoo
        .entities
        .iter()
        .filter(|e| e.class == "guests")
        .collect();
    assert_eq!(guests.len(), made.len());
    assert!(guests[0].common.as_ref().unwrap().name.ends_with(" 1"));
    assert_eq!(guests[1].common.as_ref().unwrap().name, "Guest 2");
    assert_eq!(run.sim.status.column, 4);
    // Two runs agree.
    let (again, log2) = run_for(600_000, true, (85, 9.0));
    assert!(log == log2 && run.hash() == again.hash());
}

#[test]
fn the_step_reports_a_guest_created_for_the_date_hooks() {
    let mut run = game("", true);
    (run.sim.status.rating, run.sim.status.price) = (85, 9.0);
    run.sim.status.settings.create_chance = [100; 5];
    let mut seen = (0, 0);
    for _ in 0..120 {
        let before = run.world.zoo.entities.len();
        let report = run.sim.step_game(
            &crate::behaviour::NoData,
            &run.cat,
            &mut run.world,
            &mut run.money,
            67,
            |_, _, _| {},
        );
        let made = run.world.zoo.entities.len() > before;
        assert_eq!(report.arrived, made);
        seen.0 += usize::from(made);
        seen.1 += usize::from(!made);
        run.sim.status.rating = 85;
    }
    assert!(seen.0 > 0 && seen.1 > 0, "{seen:?}");
}

#[test]
fn the_date_hook_runs_inside_the_guest_creation_so_its_flight_moves_in_that_step() {
    let mut run = game("", true);
    (run.sim.status.rating, run.sim.status.price) = (85, 9.0);
    run.sim.status.settings.create_chance = [100; 5];
    run.cat.push(kind(
        "ambient",
        "sleigh",
        "[Characteristics/Integers]\ncSpeed=100\n",
        5083,
    ));
    let mut flights = 0;
    for _ in 0..120 {
        let guests = |w: &crate::world::World| {
            w.zoo
                .entities
                .iter()
                .filter(|e| e.class == "guests")
                .count()
        };
        let before = guests(&run.world);
        let mut told = Vec::new();
        let report = run.sim.step_hooked(crate::sim::Step {
            data: &crate::behaviour::NoData,
            cat: &run.cat,
            world: &mut run.world,
            money: &mut run.money,
            ms: 67,
            update: &mut |_, _, _| {},
            created: &mut |sim, world| {
                let ty = crate::flight::ambient(&run.cat, 5083).unwrap();
                told.push((
                    guests(world),
                    crate::flight::launch(world, &run.cat, ty, 5, &mut sim.rng),
                ));
            },
        });
        run.sim.status.rating = 85;
        // The hook runs once per guest created, with the guest already in the world.
        assert_eq!(told.len(), usize::from(report.arrived));
        for (count, id) in told {
            assert_eq!(count, before + 1);
            // The flight stood on the corner of a tile and has moved since: it made its first
            // move in the very step of its creation.
            let flight = run
                .world
                .zoo
                .entities
                .iter()
                .find(|e| e.class == "ambient")
                .unwrap();
            let at = flight.common.as_ref().unwrap();
            assert!(id.is_some() && (at.x % 64 != 0 || at.y % 64 != 0), "{at:?}");
            flights += 1;
            run.world.zoo.entities.retain(|e| e.class != "ambient");
        }
    }
    assert!(flights > 0);
}

#[test]
fn the_step_raises_the_trio_flag_when_an_exhibit_holds_a_lion_a_tiger_and_a_grizzly_bear() {
    let run_with = |names: &[(&'static str, i32)], by_step: bool| {
        let mut cat = types();
        let calm = "[Characteristics/Integers]\ncInitialHappiness=0\ncHungryHealthChange=0\n\
            cSickRandomChance=0\n";
        for &(name, id) in names {
            cat.push(kind("animals", name, calm, id));
        }
        let pen = world_with((8, 8), |zoo| {
            zoo.entrance = (7, 7);
            for i in 1..=3 {
                for (at, d) in [((i, 1), 0), ((i, 3), 4), ((1, i), 6), ((3, i), 2)] {
                    let id = 100 + zoo.entities.len() as u32;
                    zoo.entities.push(entity("fences", "", id, centre(at), d));
                }
            }
            for (i, &(name, _)) in names.iter().enumerate() {
                let id = 500 + i as u32;
                zoo.entities
                    .push(entity("animals", name, id, centre((2, 2)), 0));
            }
        });
        let mut run = Run::new(
            (b"", ECONOMY),
            (cat, Default::default()),
            pen,
            Money::default(),
            1,
        );
        if by_step {
            for _ in 0..150 {
                run.step(67);
            }
        } else {
            // A read of the exhibit's panel revises its list first.
            let id = run.world.exhibits().list()[0].id;
            let state = &mut run.world.exhibits_mut().list_mut()[0].rating;
            (state.dirty, state.revise) = (true, true);
            let rng = &mut run.sim.rng;
            crate::exhibit::rating::refresh(&mut run.world, &run.cat, id, &mut || rng.rand());
        }
        run.world.units.cheat.lions_tigers_bears
    };
    let (lion, tiger, bear) = (("lion", 5006), ("tiger", 5007), ("grizzly", 5016));
    for by_step in [true, false] {
        assert!(run_with(&[lion, tiger, bear], by_step));
        assert!(!run_with(&[lion, tiger], by_step));
        assert!(!run_with(&[lion, lion, bear], by_step));
        assert!(!run_with(&[], by_step));
    }
}

#[test]
fn the_marketing_benefit_joins_the_rating_of_the_check_doubled_by_its_flag_paid_or_not() {
    use crate::marketing::{Level, Marketing};
    // The guests a run of 50 s makes at a price of the second column, with the marketing and the
    // flags given and this rating. The same stream of draws makes the same guests for the same
    // effective rating.
    let guests = |marketing: Option<i32>, (double, wonderland): (bool, bool), rating: i32| {
        let mut run = game("", true);
        if let Some(benefit) = marketing {
            // A cost the cash can never cover: the benefit counts all the same.
            let cost = 1e12;
            let level = Level {
                name: 0,
                cost,
                benefit,
            };
            run.sim.set_marketing(Marketing::with_levels(vec![level]));
        }
        run.world.units.cheat.marketing_double = double;
        run.world.units.cheat.rating_bonus = wonderland;
        run.sim.status.price = 40.0;
        let mut log = Vec::new();
        for _ in 0..746 {
            run.sim.status.rating = rating;
            log.extend(run.step(67));
        }
        assert_eq!(run.money.total[money::MARKETING], 0.0);
        added(&log)
            .iter()
            .map(|l| l.to_string())
            .collect::<Vec<_>>()
    };
    let plain = |rating| guests(None, (false, false), rating);
    // Below 30 nothing comes in that column, from 81 up a quarter of the checks bring a guest.
    assert!(plain(0).is_empty());
    assert!(!plain(81).is_empty());
    assert!(guests(None, (true, false), 0).is_empty());
    for (benefit, set, rating, effective) in [
        (81, (false, false), 0, 81),
        (50, (true, false), 0, 100),
        (51, (false, true), 0, 81),
        (21, (true, true), 0, 72),
        (-50, (false, true), 100, 80),
        (7, (false, false), 74, 81),
        (i32::MAX, (true, false), 0, -2),
        (i32::MAX, (false, false), 0, i32::MAX),
        (i32::MIN, (true, false), 100, 100),
    ] {
        assert_eq!(
            guests(Some(benefit), set, rating),
            plain(effective),
            "{benefit} {set:?} {rating}"
        );
    }
    // Each part counts: the benefit alone, the flag that doubles it, the other flag after it.
    assert!(guests(Some(29), (false, false), 0).is_empty());
    assert!(!guests(Some(41), (true, false), 0).is_empty());
    assert!(!guests(Some(51), (false, true), 0).is_empty());
    // No configuration: the flag that doubles adds nothing, the other still adds 30.
    assert_eq!(guests(None, (true, true), 51), plain(81));
}

#[test]
fn no_guest_comes_while_no_exhibit_holds_an_animal() {
    let (run, log) = run_for(60_000, false, (85, 9.0));
    assert!(added(&log).is_empty());
    assert_eq!((run.money.cash, run.sim.status.column), (0.0, 2));
}

#[test]
fn the_last_sums_limit_the_guests_and_ten_guests_are_too_few_for_the_advice() {
    let run_with = |guests: i32, max: i32| {
        let mut run = game(&format!("[AI]\nmaxGuests={max}\n"), true);
        run.sim.status.settings.create_chance = [100; 5];
        (run.sim.status.rating, run.sim.status.price) = (85, 9.0);
        run.sim.status.sums.guests = guests;
        let log: Vec<String> = (0..31).flat_map(|_| run.step(67)).collect();
        (run.sim.take_messages(), log)
    };
    let (said, log) = run_with(11, 1000);
    assert_eq!(added(&log).len(), 1);
    assert_eq!(said, [(10017, None)]);
    assert!(log.contains(&"sim message 10017".to_string()));
    let (said, log) = run_with(10, 1000);
    assert!(
        added(&log).len() == 1 && said.is_empty(),
        "10 guests: no advice"
    );
    let (_, log) = run_with(5, 5);
    assert!(added(&log).is_empty(), "at the limit nobody comes");
    let (_, log) = run_with(4, 5);
    assert_eq!(added(&log).len(), 1);
    // A limit of 0 or less lets nobody in; a huge one every one.
    assert!(added(&run_with(0, 0).1).is_empty() && added(&run_with(0, -1).1).is_empty());
    assert_eq!(added(&run_with(999, i32::MAX).1).len(), 1);
}

#[test]
fn without_a_guest_type_or_an_entrance_tile_nothing_is_made_and_nothing_is_drawn() {
    let make = |cat: &Catalogue, entrance: (u32, u32)| {
        let mut world = zoo(true);
        world.zoo.entrance = entrance;
        let (mut rng, mut money) = (seeded(1), Money::default());
        let a = Arrival {
            price: 9.0,
            multiple: 3.5,
            guests: 0,
            max_guests: 1000,
            date: date(3, 4),
            reset: 0,
            real_halloween: false,
        };
        let made = arrive(&mut world, cat, &mut rng, &mut money, &a);
        (made.is_some(), drawn(&seeded(1), &rng), money.cash)
    };
    assert!(make(&types(), (7, 7)).0);
    assert_eq!(make(&Catalogue::default(), (7, 7)), (false, 0, 0.0));
    assert_eq!(make(&types(), (0, 0)), (false, 0, 0.0));
    assert_eq!(make(&types(), (8, 0)), (false, 0, 0.0), "off the map");
    assert_eq!(make(&types(), (u32::MAX, u32::MAX)), (false, 0, 0.0));
    // One creation: the type, 21 or 22 for the guest, the tile.
    let n = make(&types(), (7, 7)).1;
    assert!((1 + 20 + 1..=1 + 22 + 1).contains(&n), "{n}");
}

/// Runs the guest game until the first guest is in, and tells it to leave if `leave`.
fn leaver(leave: bool) -> Run {
    let mut run = game("", true);
    run.sim.status.settings.create_chance = [100; 5];
    (run.sim.status.rating, run.sim.status.price) = (85, 9.0);
    let mut log = Vec::new();
    while added(&log).is_empty() {
        log.extend(run.step(67));
    }
    let id = (run.world.units.iter())
        .find(|u| u.kind == Kind::Guest)
        .unwrap()
        .id;
    assert!(run.apply(&Command::Leave(id)));
    if !leave {
        let Some(Part::Guest(g)) = run.world.units.get_mut(id).map(|u| &mut u.part) else {
            panic!("no guest");
        };
        g.leave = false;
    }
    assert!(!run.apply(&Command::Leave(id + 100)), "no such guest");
    assert!(!run.apply(&Command::Leave(500)), "the zebra is no guest");
    run
}

#[test]
fn the_leave_command_raises_the_flag_of_a_guest_and_the_hash_follows() {
    let (a, b) = (leaver(true), leaver(true));
    assert_eq!(a.hash(), b.hash(), "two runs agree");
    assert_ne!(a.hash(), leaver(false).hash());
    let flagged = |run: &Run| {
        (run.world.units.iter())
            .filter(|u| matches!(&u.part, Part::Guest(g) if g.leave))
            .count()
    };
    assert_eq!(flagged(&a), 1);
}

#[test]
fn the_keys_of_the_checks_and_of_viewing_come_from_the_type_with_the_programs_fallbacks() {
    let text = "[Global]\nDefaultSubtype=man\n[man/Characteristics/Integers]\ncHungerIncrement=4\n\
        cLeaveChanceDone=60\ncAngryAnimalChange1=-10\ncGawkTime=10\ncGawkTime=15\ncGawkTime=bad\n\
        cGawkAttrTime=0\n[woman/Characteristics/Integers]\ncHungerThreshold=-3\n";
    let k = Keys::of(&kind("guests", "woman", text, 9504));
    assert_eq!(
        k.needs[0],
        [4, -3, -20],
        "the type, the default type, the program"
    );
    assert_eq!((k.leave, k.view.angry), ([10, 15, 20, 60], [-10, -10, -15]));
    assert_eq!(
        (k.gawk, k.gawk_attr),
        (vec![10, 15, 0], vec![0]),
        "a bad number reads as 0"
    );
    assert_eq!(
        (k.trash, k.souvenir, k.reactions),
        (-10, [60, 90], [10, 0, 0])
    );
    // No file: the program's values and no times.
    let mut bare = man();
    bare.config = None;
    let k = Keys::of(&bare);
    assert_eq!(
        (k.needs[3], k.view.crowd, k.gawk.len()),
        ([5, 70, -30], (70, -10), 0)
    );
}

#[test]
fn the_thought_list_keeps_a_thousand_newest_first_and_forgets_the_gone() {
    use thought::Thoughts;
    let mut list = Thoughts::default();
    assert!(list.is_empty());
    for i in 0..1100 {
        list.add(thought::Thought {
            text: i as i32,
            thinker: 1 + (i % 2),
            object: (i % 3 == 0).then_some(9),
            ..Default::default()
        });
    }
    assert_eq!(list.len(), thought::KEPT);
    // Newest first, five at most for a guest.
    let mine: Vec<i32> = list.of(1).iter().map(|t| t.text).collect();
    assert_eq!(mine, [1098, 1096, 1094, 1092, 1090]);
    assert!(list.of(7).is_empty());
    // A guest that is gone takes its thoughts, an object that is gone the thoughts about it.
    list.forget(2);
    assert!(list.of(2).is_empty() && !list.of(1).is_empty());
    list.forget(9);
    assert!(list.of(1).iter().all(|t| t.object != Some(9)));
}

#[test]
fn the_thoughts_about_an_animal_and_an_exhibit_are_the_five_and_twenty_newest() {
    use thought::{Thought, Thoughts};
    let mut list = Thoughts::default();
    for i in 0..30 {
        list.add(Thought {
            text: i,
            thinker: 1,
            object: (i % 2 == 0).then_some(7),
            exhibit: (i % 3 != 0).then_some(4),
            gate: (i % 3 != 0).then_some(12),
        });
    }
    let texts = |l: Vec<&Thought>| l.iter().map(|t| t.text).collect::<Vec<_>>();
    assert_eq!(texts(list.about(7)), [28, 26, 24, 22, 20]);
    assert_eq!(texts(list.in_exhibit(4)).len(), 20);
    assert_eq!(texts(list.in_exhibit(4))[..3], [29, 28, 26]);
    assert!(list.about(8).is_empty() && list.in_exhibit(5).is_empty());
    // An exhibit that is gone takes the thoughts about it with no object; the others lose it.
    list.drop_exhibit(4);
    assert!(list.in_exhibit(4).is_empty());
    assert_eq!(list.len(), 30 - 10);
    assert_eq!(texts(list.about(7))[..2], [28, 26], "the object stays");
    assert!(list.about(7).iter().all(|t| t.exhibit.is_none()));
}

#[test]
fn the_surroundings_check_pleases_annoys_and_sickens() {
    let k = Keys::of(&man());
    let cell = |guests, esthetic, stink| mega::Cell {
        guests,
        esthetic: [esthetic, 0.0, 0.0, 0.0],
        stink,
    };
    let mut g = Guest::default();
    // Beauty counts for the guest's own type, from the threshold up (shipped: 200, +5).
    let man = Keys {
        env: [200, 5, 2, -40, 20],
        ..k.clone()
    };
    assert!(mega::check(&mut g, &man, &cell(0, 199.0, 0.0)).is_empty());
    assert_eq!(mega::check(&mut g, &man, &cell(0, 200.0, 0.0)), [10103]);
    assert_eq!(g.pending[HAPPINESS], 5);
    let woman = Keys {
        name_id: 9504,
        ..man.clone()
    };
    assert!(mega::check(&mut g, &woman, &cell(0, 500.0, 0.0)).is_empty());
    // A crowd: 10 times the guests over 25 tiles against the threshold (75: 188 guests).
    let crowd = Keys {
        view: View {
            crowd: (75, -3),
            ..man.view.clone()
        },
        ..man.clone()
    };
    g.pending = [0; 5];
    assert!(mega::check(&mut g, &crowd, &cell(187, 0.0, 0.0)).is_empty());
    assert_eq!(mega::check(&mut g, &crowd, &cell(188, 0.0, 0.0)), [10104]);
    assert_eq!(g.pending[HAPPINESS], -3);
    // A smell makes a guest sick once and the clean air cures it.
    g.pending = [0; 5];
    assert_eq!(mega::check(&mut g, &man, &cell(0, 0.0, 2.0)), [10241]);
    assert!(g.sick && g.pending[HAPPINESS] == -40);
    assert!(mega::check(&mut g, &man, &cell(0, 0.0, 3.0)).is_empty());
    assert_eq!(g.pending[HAPPINESS], -40, "sick only once");
    assert!(mega::check(&mut g, &man, &cell(0, 0.0, 1.5)).is_empty() && !g.sick);
}

/// A map of 10 by 10 tiles with a guest on tile (2, 2) and a 2 by 2 building of a type with an
/// esthetic bonus of 400 for men and a smell of 2 on tile (6, 1).
fn smelly() -> (World, Catalogue) {
    let mut cat = Catalogue::default();
    cat.push(kind(
        "building",
        "dump",
        "[Characteristics/Integers]\ncStink=2\n[EstheticBonus]\nv=9503\nv=400\n",
        0,
    ));
    let w = world_with((10, 10), |zoo| {
        zoo.entities
            .push(entity("guests", "man", 1, centre((2, 2)), 0));
        zoo.entities
            .push(entity("building", "dump", 2, centre((6, 1)), 0));
    });
    (w, cat)
}

#[test]
fn the_megatiles_count_guests_and_spread_an_objects_values_once_every_seven_and_a_half_seconds() {
    let (mut w, cat) = smelly();
    let width = 10;
    let at = |w: &World, tx: usize, ty: usize| *w.units.mega.at(width, ty * width + tx).unwrap();
    mega::update(&mut w, &cat, 67);
    // The building holds the four quadrants of its tile, a fourth of its values in each.
    assert_eq!(at(&w, 2, 2).guests, 1);
    let dump = at(&w, 6, 1);
    assert_eq!(
        (dump.guests, dump.esthetic, dump.stink),
        (0, [400.0, 0.0, 0.0, 0.0], 2.0)
    );
    assert_eq!(at(&w, 6, 1), at(&w, 9, 4), "the same megatile");
    assert_eq!(at(&w, 2, 7), mega::Cell::default());
    // The guest walks to the building's megatile: seen after 7.5 s only.
    let (x, y) = centre((7, 3));
    w.place_unit(0, (x, y, 0), 0);
    mega::update(&mut w, &cat, 7000);
    assert_eq!((at(&w, 2, 2).guests, at(&w, 7, 3).guests), (1, 0));
    mega::update(&mut w, &cat, 499);
    assert_eq!((at(&w, 2, 2).guests, at(&w, 7, 3).guests), (1, 0));
    mega::update(&mut w, &cat, 1);
    assert_eq!((at(&w, 2, 2).guests, at(&w, 7, 3).guests), (0, 1));
    // A tile off the map has none.
    assert!(w.units.mega.at(width, 100).is_none());
}

#[test]
fn a_guest_off_its_tile_list_is_not_in_the_crowd_until_it_changes_tile() {
    let (mut w, cat) = smelly();
    let count = |w: &World| w.units.mega.at(10, 2 * 10 + 2).unwrap().guests;
    mega::update(&mut w, &cat, 7500);
    assert_eq!(count(&w), 1);
    w.unlist_unit(0);
    mega::update(&mut w, &cat, 7500);
    assert_eq!(count(&w), 0);
    // Moving inside its tile does not list it; entering another tile does.
    let (x, y) = centre((2, 2));
    w.place_unit(0, (x + 5, y, 0), 0);
    mega::update(&mut w, &cat, 7500);
    assert_eq!(count(&w), 0);
    let (x, y) = centre((3, 2));
    w.place_unit(0, (x, y, 0), 0);
    mega::update(&mut w, &cat, 7500);
    assert_eq!(w.units.mega.at(10, 2 * 10 + 3).unwrap().guests, 1);
}

#[test]
fn a_gone_exhibit_leaves_the_entrance_tile_of_a_thought_with_an_object() {
    use thought::{Thought, Thoughts};
    let mut list = Thoughts::default();
    list.add(Thought {
        text: 10098,
        thinker: 1,
        object: Some(7),
        exhibit: Some(4),
        gate: Some(12),
    });
    list.drop_exhibit(4);
    let kept = list.about(7);
    assert_eq!((kept[0].exhibit, kept[0].gate), (None, Some(12)));
}

#[test]
fn halloween_colours_are_the_orange_shirt_and_the_charcoal_trousers_or_skirt() {
    let mut g = Guest {
        colours: vec![3, 4, 5, 6],
        ..Guest::default()
    };
    g.halloween();
    assert_eq!(g.colours, [10, 2, 5, 6], "a man keeps hair and skin");
    g.female = true;
    g.halloween();
    assert_eq!(g.colours, [10, 11, 5, 6]);
    // Too few colours to change: nothing, and no panic.
    let mut few = Guest {
        colours: vec![3],
        ..Guest::default()
    };
    few.halloween();
    assert_eq!(few.colours, [3]);
}

/// The colours and the sex of the one guest an arrival on `game` date with the computer's date
/// flag `real` makes.
fn arrival_colours(game: Date, real: bool) -> (Vec<u8>, bool) {
    let mut world = zoo(true);
    let (mut rng, mut money) = (seeded(7), Money::default());
    let a = Arrival {
        price: 9.0,
        multiple: 3.5,
        guests: 0,
        max_guests: 1000,
        date: game,
        reset: 0,
        real_halloween: real,
    };
    assert!(arrive(&mut world, &types(), &mut rng, &mut money, &a).is_some());
    let e = world
        .zoo
        .entities
        .iter()
        .find(|e| e.class == "guests")
        .unwrap();
    let c = e.common.as_ref().unwrap();
    let female = matches!(world.units.get(c.id).map(|u| &u.part),
        Some(crate::unit::Part::Guest(g)) if g.female);
    (c.colors.clone(), female)
}

#[test]
fn a_guest_made_on_the_game_or_the_real_31_october_is_orange_and_black() {
    let (plain, female) = arrival_colours(date(3, 4), false);
    let legs = if female { 11 } else { 2 };
    let mut want = plain.clone();
    (want[0], want[1]) = (10, legs);
    assert_eq!(
        arrival_colours(date(10, 31), false).0,
        want,
        "the game date"
    );
    assert_eq!(arrival_colours(date(3, 4), true).0, want, "the real date");
    assert_eq!(arrival_colours(date(10, 30), false).0, plain);
    assert_eq!(arrival_colours(date(11, 31), false).0, plain);
}

/// The shirt colour of the first guest the entrance makes when the computer's date is `day`.
pub(crate) fn arrival_shirt(day: fn() -> (u32, u32)) -> u8 {
    let mut run = game("", true);
    run.sim.real_day = day;
    run.sim.status.settings.create_chance = [100; 5];
    (run.sim.status.rating, run.sim.status.price) = (85, 9.0);
    let mut log = Vec::new();
    while added(&log).is_empty() {
        log.extend(run.step(67));
    }
    let guest = run.world.zoo.entities.iter().find(|e| e.class == "guests");
    guest.unwrap().common.as_ref().unwrap().colors[0]
}

#[test]
fn the_step_passes_the_computers_date_to_the_arrival() {
    assert_eq!(arrival_shirt(|| (10, 31)), 10);
    assert_ne!(
        arrival_shirt(|| (10, 30)),
        10,
        "the draws of this seed are not orange"
    );
}

#[test]
fn a_run_started_on_the_computers_31_october_launches_the_permanent_witch_once() {
    let mut run = game("", true);
    run.sim.take_lines();
    run.game_started();
    assert_eq!(run.sim.take_lines(), Vec::<String>::new(), "another day");
    run.sim.real_day = || (10, 31);
    run.game_started();
    run.game_started();
    assert_eq!(run.sim.take_lines(), ["fly 5084 30"], "once per run");
}

/// The ambient flights of a run that stepped on the game date `month`/`day` until guests arrived.
fn flights_on(month: u32, day: u32) -> (usize, Run) {
    let mut run = game("", true);
    run.cat.push(kind(
        "ambient",
        "sleigh",
        "[Characteristics/Integers]\ncSpeed=100\n",
        5083,
    ));
    let date = Date {
        year: 2002,
        month,
        day,
        ..crate::timing::Calendar::new().date()
    };
    let clocks = crate::zoo::Clocks {
        calendar: date.game_ms(),
        ..Default::default()
    };
    run.sim.start_game(0, clocks);
    run.sim.status.settings.create_chance = [100; 5];
    // The first guest only: the flight leaves the small map soon after.
    let mut guests = 0;
    for _ in 0..120 {
        run.sim.status.rating = 85;
        guests += added(&run.step(67)).len();
        if guests > 0 {
            break;
        }
    }
    let flights = (run.world.zoo.entities.iter())
        .filter(|e| e.class == "ambient")
        .count();
    assert!(guests > 0);
    (flights, run)
}

#[test]
fn the_sim_driver_runs_the_date_hook_so_a_flight_comes_with_the_first_guest_of_25_december() {
    let (flights, run) = flights_on(12, 25);
    assert_eq!(flights, 1);
    assert_eq!(run.sim.spawns.ids(), [5083]);
    assert_eq!(flights_on(12, 24).0, 0, "no flight on another day");
}
