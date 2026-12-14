//! The crate (animals 7, unit placing 9): an escaped animal the player picks up or a keeper
//! retrieves is crated, and the crate's own check opens it in an exhibit, takes its quadrants where
//! it fits or shakes it. The dart of the keeper's capture is here too.

use super::{Animal, ENERGY, Keys, fire};
use crate::behaviour::{Animation, Data, Runner};
use crate::exhibit::{EXTERIOR, GROUNDS};
use crate::place::{Class, fenced, snap as grid, uneven};
use crate::unit::{Ctx, Part, Unit, movement, swim};
use crate::world::World;

/// Crates the animal (unit placing 9.1): it is no longer escaped nor darted, no keeper has a
/// claim on it, and the status reset drops its escape walk and its need flags.
pub(crate) fn crate_up(a: &mut Animal) {
    a.crated = true;
    (a.escaped, a.tranq, a.claim) = (false, false, 0);
    (a.walk, a.drinking, a.wants_food, a.thirsty) = (None, false, false, false);
}

/// Snaps the unit at `at` to the tile grid where it stands (unit placing 9.1, 9.2): the position
/// of `placing.md` 4.2 for its footprint now (turned by the facing), the crate's while crated, and
/// the ground under it.
pub(crate) fn snap(world: &mut World, at: usize) {
    let Some(c) = world.zoo.entities[at].common.as_ref() else {
        return;
    };
    let (point, z, rotation) = ((c.x, c.y), c.z, c.rotation);
    let Some((fx, fy)) = world.unit_footprint(at) else {
        return;
    };
    // The footprint is turned by the facing (unit placing 9.1.1).
    let fp = if rotation % 4 == 0 {
        (fx, fy)
    } else {
        (fy, fx)
    };
    let (x, y) = grid(Class::Fixed, point, fp, 0);
    world.place_unit(at, (x, y, z), rotation);
    movement::snap(world, at);
}

/// The crating of the animal `id` where it stands (unit placing 9.1, staff 7.11): crated, snapped
/// with the crate footprint, stopped, and put on the map again, taking the
/// terrain mode of its tile; its chase stops, forced, and the animal that holds it lets go.
pub(crate) fn crate_in_place(world: &mut World, id: u32, data: &dyn Data) {
    let Some(at) = world.find(id) else {
        return;
    };
    let Some(unit) = world.units.get_mut(id) else {
        return;
    };
    if let Part::Animal(a) = &mut unit.part {
        crate_up(a);
    }
    snap(world, at);
    let Some(unit) = world.units.get_mut(id) else {
        return;
    };
    crate::goal::stop_all(unit);
    unit.animation = Animation::default();
    crate::goal::crate_stop(world, id);
    swim::put(world, id, data);
    // The stop of the crating installs the crate's picture, whatever the add did (unit placing 9.1 step 5).
    crate::place::unit::show_idle(world, id, data);
}

/// A keeper's dart (staff 7.11, animals 21.3): the animal is tranquilised, its goal stopped unless
/// it holds caught prey (the meal goes on) and its energy full with the sleep check due, so that it falls asleep
/// at the next one, which also clears the flag when it wakes.
pub(crate) fn tranquilise(unit: &mut Unit, k: &Keys) {
    let Part::Animal(a) = &mut unit.part else {
        return;
    };
    a.tranq = true;
    a.energy = k.max_energy;
    a.counters[ENERGY] = 0;
    if !a.caught_prey {
        crate::goal::stop_all(unit);
    }
}

/// The quadrants of a footprint `(fx, fy)` around `(x, y)` (map drawing 9.3.1) as (tile, quadrant);
/// `None` when one is off the map.
fn quads(world: &World, (x, y): (i32, i32), (fx, fy): (i32, i32)) -> Option<Vec<(usize, usize)>> {
    let mut found = Vec::new();
    for j in 0..fy {
        for i in 0..fx {
            let qx = (x - 16 * (fx - 1) + 32 * i).div_euclid(32);
            let qy = (y - 16 * (fy - 1) + 32 * j).div_euclid(32);
            let t = world.tile_index(qx.div_euclid(2), qy.div_euclid(2))?;
            found.push((t, (qy.rem_euclid(2) * 2 + qx.rem_euclid(2)) as usize));
        }
    }
    Some(found)
}

/// The fit test of a crate that waits on the ground (unit placing 9.2.1 point 3) for the animal at
/// `at`, `swims` its `cSwims`: its plain footprint's quadrants are on the map, in the zoo, free and
/// on land (water only for a swimmer); no other unit's rectangle meets the crate's; the tiles of
/// the box footprint are flat at one height; and no fence or cliff lies inside a plain footprint
/// above 2.
pub(crate) fn fits(world: &World, at: usize, swims: bool) -> bool {
    let (Some(shape), Some(c)) = (world.shape(at), world.zoo.entities[at].common.as_ref()) else {
        return false;
    };
    let turn = |(x, y): (i32, i32)| match c.rotation % 4 {
        0 => (x, y),
        _ => (y, x),
    };
    let ((px, py), (fx, fy)) = (
        turn(shape.footprint),
        turn(world.box_footprint(at).unwrap_or_default()),
    );
    let (Some(plain), Some(boxed)) = (
        quads(world, (c.x, c.y), (px, py)),
        quads(world, (c.x, c.y), (fx, fy)),
    ) else {
        return false;
    };
    let ground = |&(t, q): &(usize, usize)| {
        world.in_zoo(t) && (swims || !world.is_water(t)) && world.quadrant(t, q).is_none()
    };
    if !plain.iter().all(ground) {
        return false;
    }
    // Nobody else's blocking rectangle meets the crate's, whatever the unit lets through.
    let mut tiles: Vec<usize> = plain.iter().map(|q| q.0).collect();
    tiles.dedup();
    let (bx, by) = world.box_footprint(at).unwrap_or_default();
    let half = match c.rotation % 4 {
        0 => (16 * bx, 16 * by),
        _ if c.rotation % 2 != 0 => (16 * bx.max(by), 16 * bx.max(by)),
        _ => (16 * by, 16 * bx),
    };
    let meets = |&(i, x, y, (ox, oy)): &(usize, i32, i32, (i32, i32))| {
        i != at
            && !world.holds(i)
            && i64::from((c.x - x).abs()) < i64::from(half.0) + i64::from(ox)
            && i64::from((c.y - y).abs()) < i64::from(half.1) + i64::from(oy)
    };
    if crate::place::unit::units_on(world, &tiles)
        .iter()
        .any(meets)
    {
        return false;
    }
    let flat: Vec<usize> = boxed.iter().map(|q| q.0).collect();
    if (fx > 1 || fy > 1) && uneven(world, &flat) {
        return false;
    }
    !((px > 2 || py > 2) && fenced(world, c.x - 16 * (px - 1), c.y - 16 * (py - 1), (px, py)))
}

/// The crate at `at` takes its quadrants when the fit test passes and the slots are free (unit
/// placing 9.2.1 points 1 and 4.5): the flag is up, or down when it did not fit. Returns whether
/// it holds them.
fn take(world: &mut World, at: usize, swims: bool) -> bool {
    let held = fits(world, at, swims) && world.hold_crate(at);
    world.set_crate_flag(at, held);
    if held && let Some(t) = tile_of(world, at) {
        world.mark_rating(t);
    }
    held
}

fn tile_of(world: &World, at: usize) -> Option<usize> {
    let c = world.zoo.entities[at].common.as_ref()?;
    world.tile_index(c.x.div_euclid(64), c.y.div_euclid(64))
}

/// The drop or the cancel of a carried crate that held quadrants (unit placing 9.2.1 point 4.5): it
/// takes them back at once where it fits, else it stays a unit and tries at its next check.
pub(crate) fn retake(world: &mut World, id: u32) {
    let Some(at) = world.find(id) else {
        return;
    };
    let swims = world.units.get(id).is_some_and(|u| u.mover.swims);
    let crated = matches!(world.units.get(id).map(|u| &u.part), Some(Part::Animal(a)) if a.crated);
    if crated && world.crate_flag(at) {
        take(world, at, swims);
    }
}

/// The crate's own check (unit placing 9.2), first of the status checks and only for a crated
/// animal: every `cBoxedCheck` ticks the crate opens where it stands in an exhibit (a tank holding
/// water, else a land exhibit for a species that does not live only under water); otherwise it
/// takes its quadrants if it holds none and fits, and one draw queues `bRattle` with the chance
/// `cRattleChance`.
pub(crate) fn check(unit: &mut Unit, world: &mut World, ctx: &mut Ctx, at: usize, data: &dyn Data) {
    let period = world.units.class.boxed;
    let Part::Animal(a) = &mut unit.part else {
        return;
    };
    if !a.crated || !fire(&mut a.crate_count, period) {
        return;
    }
    let tile = (world.zoo.entities[at].common.as_ref())
        .and_then(|c| world.tile_index(c.x.div_euclid(64), c.y.div_euclid(64)));
    let exhibit = (tile.and_then(|t| world.exhibits().region(t)))
        .filter(|&r| r != GROUNDS && r != EXTERIOR)
        .and_then(|x| world.exhibits().get(x));
    let opens = exhibit.is_some_and(|e| match e.tank {
        Some(t) => t.filled && t.level >= 1,
        None => !unit.mover.only_underwater,
    });
    if !opens {
        if !world.holds(at) {
            take(world, at, unit.mover.swims);
        }
        if ctx.rng.chance(world.units.class.rattle) {
            unit.runner.queue_if_new("bRattle", false, true);
        }
        return;
    }
    // Opened, it stops everything and is put on the map again as a placed animal.
    a.crated = false;
    unit.runner = Runner::default();
    unit.animation = Animation::default();
    (unit.moving, unit.destination) = (false, None);
    unit.path.clear();
    // Opening frees the quadrants and lowers the flag (unit placing 9.2.1 point 4.1).
    world.free_crate(at);
    world.set_crate_flag(at, false);
    snap(world, at);
    swim::added(unit, world, data, at);
    swim::add_to_map(unit, world, at);
    if let Some(t) = tile {
        world.mark_rating(t);
    }
    world.units.tell(format!("open {}", unit.id));
}
