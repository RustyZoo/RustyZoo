//! A user leaving a building (guest buildings 6.6, 6.7 and 11.1): what a guest pays and is given,
//! and the forced leave of every user when the building is taken off the map. The guest's own
//! leave (task 0x69) is [`crate::goal`]'s and uses [`pay`] too.

use super::{Kind, Mood, Species, exit_of, kind_of};
use crate::entity::Catalogue;
use crate::goal::{ENTER_BUILDING, EXIT_BUILDING, USE};
use crate::guest::{BATHROOM, ENERGY, HAPPINESS, HUNGER, THIRST};
use crate::render::order::ground_height;
use crate::show::event::FAILED;
use crate::sim::{Event, UNIT_CHANNEL};
use crate::unit::{Part, Unit};
use crate::world::World;
use crate::zoo::Entity;

/// The thoughts of a price that is really low and too high (guests 9.4).
const CHEAP: i32 = 10072;
const EXPENSIVE: i32 = 10073;

/// Guests 5.4: the change record is added to the guest's pending values.
pub(crate) fn apply(unit: &mut Unit, record: [i32; 6]) {
    if let Part::Guest(g) = &mut unit.part {
        let happy = if g.child { record[1] } else { record[0] };
        for (v, change) in [
            (HAPPINESS, happy),
            (HUNGER, record[2]),
            (THIRST, record[3]),
            (BATHROOM, record[4]),
            (ENERGY, record[5]),
        ] {
            g.pending[v] = g.pending[v].saturating_add(change);
        }
    }
}

/// The price reaction of the guest `unit`, whose position in the entity list is `at` (guests
/// 9.4): the happiness changes by the class key, and the thought is about the building.
pub(crate) fn react(
    world: &mut World,
    cat: &Catalogue,
    at: usize,
    unit: &mut Unit,
    mood: Mood,
    building: u32,
) {
    let Some(k) = crate::guest::keys(world, cat, at) else {
        return;
    };
    let change = match mood {
        Mood::Happy => k.price[0],
        Mood::Angry => k.price[1],
        Mood::Fair => 0,
    };
    let text = match mood {
        Mood::Happy => Some(CHEAP),
        Mood::Angry => Some(EXPENSIVE),
        Mood::Fair => None,
    };
    if let Some(text) = text {
        world.units.think(unit.id, text, Some(building), None);
    }
    if let Part::Guest(g) = &mut unit.part {
        g.pending[HAPPINESS] = g.pending[HAPPINESS].saturating_add(change);
    }
}

/// Guest buildings 6.6 points 2 and 3: the guest `unit` has left building `id` of kind `kind`. A
/// charging building books its price times its factor as concessions (a building that sells
/// nothing first makes the price reaction), then the type's change record is given. An animal
/// that leaves a shelter gets the change record only (animals 6).
pub(crate) fn pay(
    world: &mut World,
    cat: &Catalogue,
    at: usize,
    unit: &mut Unit,
    id: u32,
    kind: &Kind,
) {
    // The current upgrade's changes replace the type's adult and child ones (research 6.3).
    let mut change = kind.change;
    if let Some(u) = super::upgrade::current(&world.units, kind.name_id, id) {
        (change[0], change[1]) = (u.adult, u.child);
    }
    if let Part::Animal(a) = &mut unit.part {
        // Animals 6: an adult gets the adult happiness change, a young one the young one, any other
        // subtype none; hunger and energy change for all. No money.
        let happy = match world.zoo.entities[at].subtype.as_str() {
            "m" | "f" => change[0],
            "y" => change[1],
            _ => 0,
        };
        a.happiness_change = a.happiness_change.saturating_add(happy);
        a.hunger_change = a.hunger_change.saturating_add(change[2]);
        a.energy_change = a.energy_change.saturating_add(change[5]);
        return;
    }
    if !matches!(unit.part, Part::Guest(_)) {
        return;
    }
    if kind.commerce {
        if kind.sells.is_empty() {
            let mood = super::mood(world, id, kind);
            react(world, cat, at, unit, mood, id);
        }
        if let Some(live) = world.units.buildings.get_mut(&id) {
            // A hostile factor or price books nothing.
            let income = (kind.factor * live.price).max(0.0);
            // The shop income cheat doubles it (cheats 3).
            let income = match world.units.cheat.shop_income_double {
                true => income + income,
                false => income,
            };
            live.income[0] += income;
            live.income[2] += income;
            // A grandstand of a show booked the show's income when the guest came in (shows 7.3).
            if live.show_id == 0 {
                world.units.concessions.push(income);
            }
        }
    }
    // A return building gives the change record only to a returning guest (12.2 point 9).
    let fresh = matches!(&unit.part, Part::Guest(g) if g.returning.is_none());
    if !(kind.ret.building && fresh) {
        apply(unit, change);
    }
}

/// Guest buildings 6.6 point 4: the unit's own abort of a forced leave posts one event to itself
/// (type 0x2722, channel 0x55, delay 1), whatever the unit class.
fn post_abort(world: &mut World, unit: u32) {
    post_own(world, unit, FAILED);
}

/// An event of `kind` from the unit to itself, on its channel, read in the next step.
pub(crate) fn post_own(world: &mut World, unit: u32, kind: u16) {
    world.units.posts.push(Event {
        sender: unit,
        target: unit,
        data: 0,
        extra: 0,
        kind,
        delay: 1,
        sender_channel: UNIT_CHANNEL,
        channel: UNIT_CHANNEL,
    });
}

/// Guest buildings 11.1: building `id` is being taken off the map (deleted, or picked up), so
/// every user is removed as a forced leave, in entering order: it posts its abort event, pays, gets the change record
/// and is put at an exit (6.7), shown and with its goal stopped. The building keeps its figures.
/// A building that is no guest building has no users, and nothing happens.
pub(crate) fn push_out(world: &mut World, cat: &Catalogue, id: u32) {
    let Some(e) = world.find(id).map(|at| world.zoo.entities[at].clone()) else {
        return;
    };
    let Some(kind) = kind_of(cat, &e, world.units.prices.default) else {
        return;
    };
    let mut users = (world.units.buildings.get_mut(&id))
        .map(|l| std::mem::take(&mut l.users))
        .unwrap_or_default();
    // A unit only the record lists (the helicopter of a base made in play) leaves too.
    let record = (e.common.as_ref()).and_then(|c| c.building.as_ref());
    for &(unit, slot) in record.map_or(&[][..], |b| &b.users) {
        if !users.iter().any(|u| u.0 == unit) {
            users.push((unit, slot as usize, 0));
        }
    }
    // The building is left with no user: users now 0 (guest buildings 6.8).
    if let Some(b) =
        (world.find(id)).and_then(|at| world.zoo.entities[at].common.as_mut()?.building.as_mut())
    {
        (b.users, b.users_now) = (Vec::new(), 0);
    }
    if let Some(l) = world.units.buildings.get_mut(&id) {
        (l.extra, l.short) = (0, false);
        l.tops.clear();
    }
    for (unit, slot, _) in users {
        let Some(at) = world.find(unit) else {
            continue;
        };
        post_abort(world, unit);
        let Some(entry) = world.units.get_mut(unit) else {
            // A unit the table does not run (the helicopter): its stored goal is stopped.
            let block = world.zoo.entities[at]
                .common
                .as_mut()
                .and_then(|c| c.unit.as_mut());
            if let Some(b) = block {
                (b.target.goal, b.target.sub_goal) = (0, 0);
            }
            let mut u = Unit::new(unit, crate::unit::Kind::Worker);
            put_out(world, cat, at, &mut u, &e, &kind, slot);
            continue;
        };
        // The unit leaves the table for its leave, so that the world can be used freely.
        let mut u = std::mem::replace(entry, Unit::new(unit, entry.kind));
        u.snaps = true;
        pay(world, cat, at, &mut u, id, &kind);
        world.units.building_note(format!("push {id} {unit}"));
        crate::goal::stop_use(&mut u);
        put_out(world, cat, at, &mut u, &e, &kind, slot);
        super::ret::left(world, &mut u, id, &e, &kind, true);
        if let Some(entry) = world.units.get_mut(unit) {
            *entry = u;
        }
    }
}

/// Guest buildings 11.2: the unit `id`, about to be picked up by hand, leaves its building first.
/// A guest whose task is entering, using or leaving a building that exists is removed as a normal
/// leave when it is listed (it pays, gets the change record, and is put at the exit or shown); one
/// that is not listed (still walking in) is taken out unserved. Its goal then stops. Any other
/// unit is untouched.
pub(crate) fn pick_up(world: &mut World, cat: &Catalogue, id: u32) {
    let (Some(at), Some(u)) = (world.find(id), world.units.get(id)) else {
        return;
    };
    let task = u.goal.record.task;
    let building = u.goal.record.target.id;
    if !matches!(u.part, Part::Guest(_)) || ![ENTER_BUILDING, EXIT_BUILDING, USE].contains(&task) {
        return;
    }
    let Some(e) = world.find(building).map(|b| world.zoo.entities[b].clone()) else {
        return;
    };
    let Some(kind) = kind_of(cat, &e, world.units.prices.default) else {
        return;
    };
    let listed = super::top::yank(world, building, id, None);
    let Some(entry) = world.units.get_mut(id) else {
        return;
    };
    let mut u = std::mem::replace(entry, Unit::new(id, entry.kind));
    u.snaps = true;
    if let Some(slot) = listed {
        pay(world, cat, at, &mut u, building, &kind);
        match kind.uses_exit {
            true => {
                put_out(world, cat, at, &mut u, &e, &kind, slot);
            }
            false => show(world, at, &mut u),
        }
        super::ret::left(world, &mut u, building, &e, &kind, false);
    }
    crate::goal::stop_use(&mut u);
    if let Some(entry) = world.units.get_mut(id) {
        *entry = u;
    }
}

/// A hidden user is shown again where it stands.
pub(crate) fn show(world: &mut World, at: usize, unit: &mut Unit) {
    if std::mem::take(&mut unit.hidden) {
        let c = world.zoo.entities[at].common.as_ref();
        if let Some((p, r)) = c.map(|c| ((c.x, c.y, c.z), c.rotation)) {
            world.place_unit(at, p, r);
        }
    }
}

/// Guest buildings 6.7: the user at position `at` of the entity list is put at the exit of its
/// slot ([`exit_of`]), on the ground there (in a tank at the height of the exit, 6.7 point 4) with
/// its own facing, and shown. With no exit it is only taken off its tile's unit list (6.7.1): it stays where it is, hidden or not, and false is
/// returned.
pub(crate) fn put_out(
    world: &mut World,
    cat: &Catalogue,
    at: usize,
    unit: &mut Unit,
    e: &Entity,
    kind: &Kind,
    slot: usize,
) -> bool {
    let Some(c) = world.zoo.entities[at].common.as_ref() else {
        return false;
    };
    let (z, facing) = (c.z, c.rotation);
    let egg = matches!(&unit.part, Part::Animal(a) if a.egg);
    let who = Species::of(cat, &world.zoo.entities[at], egg);
    let Some((x, y)) = exit_of(world, e, kind, slot, who.as_ref()) else {
        world.unlist_unit(at);
        return false;
    };
    let base = e.common.as_ref().map_or(z, |c| c.z);
    let rise = match kind.uses_exit {
        true => kind.slots[slot].exit_height,
        false => 0,
    };
    let z = match world.tile_index(x.div_euclid(64), y.div_euclid(64)) {
        Some(t) if world.tank_at(t).is_none() => {
            ground_height(&world.zoo.tiles[t], x.rem_euclid(64), y.rem_euclid(64))
        }
        _ => base.saturating_add(rise),
    };
    unit.hidden = false;
    world.place_unit(at, (x, y, z), facing);
    true
}
