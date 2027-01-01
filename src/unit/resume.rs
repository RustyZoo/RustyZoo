//! The units of a zoo just loaded go on with their saved behaviour set (behaviours 4.7): a mover,
//! a sleeper, a member of staff, whatever it was doing. A unit that was entering, using or leaving
//! a building that is gone is stopped instead. The saved path and pending set name come back with
//! the set, so a restored move call walks on, and so do the goal record (task, job, targets, done flags,
//! start, duration) and the 3D target name, whatever the task (behaviours 4.7), and the frightened
//! flag and the kept predator.

use crate::goal::{BUILDING, ENTER_BUILDING, EXIT_BUILDING, USE, stop_use};
use crate::unit::Part;
use crate::world::World;
use crate::zoo::UnitBlock;

mod goal;
use goal::goal_back;
#[cfg(test)]
mod moving;

/// The position in the entity list of the building on tile `t`: the one anchored there, else the
/// one a quarter of the tile holds.
fn building_on(world: &World, t: usize) -> Option<usize> {
    let is = |e: &usize| world.zoo.entities[*e].class == "building";
    let anchored = |e: &usize| {
        let c = world.zoo.entities[*e].common.as_ref();
        c.is_some_and(|c| world.tile_index(c.x.div_euclid(64), c.y.div_euclid(64)) == Some(t))
    };
    (0..world.zoo.entities.len())
        .find(|e| is(e) && anchored(e))
        .or_else(|| (0..4).filter_map(|q| world.quadrant(t, q)).find(is))
}

/// The building a guest's block aims at and the need being served (guest buildings 4.3). The building
/// is the one under the point stored inside the tile, two benches sharing one, else any of the tile.
/// A block whose target id names another building comes from an engine that wrote the id but kept
/// the tile, need and entrance it was loaded with: the id wins, with no need, so the walk ends.
fn guest_aim(world: &World, block: &UnitBlock) -> (Option<usize>, Option<&'static str>) {
    let is = |e: &usize| world.zoo.entities[*e].class == "building";
    let tile = world.tile_index(block.building[0], block.building[1]);
    let under = tile
        .filter(|_| block.w2 < 64 && block.w3 < 64)
        .and_then(|t| world.quadrant(t, (block.w3 / 32 * 2 + block.w2 / 32) as usize))
        .filter(is);
    let stored = under.or_else(|| building_on(world, tile?));
    let chain = u8::try_from(block.target.goal).is_ok_and(|t| BUILDING.contains(&t));
    let named = (world.find(block.target.words[0])).filter(|e| chain && is(e));
    if named.is_some() && named != stored {
        return (named, None);
    }
    let need = crate::guest::NEED_LIST.get(usize::from(block.need));
    (stored, need.copied())
}

/// Whether the record of building `b` lists the unit `id` as a user.
fn listed(world: &World, b: usize, id: u32) -> bool {
    let record = (world.zoo.entities[b].common.as_ref()).and_then(|c| c.building.as_ref());
    record.is_some_and(|r| r.users.iter().any(|u| u.0 == id))
}

/// A path, its levels and its destination.
type Way = (Vec<usize>, Vec<i32>, Option<(i32, i32, i32)>);

/// The way a unit record stores (zoo format 6.14), as saved: the path's tiles and, when a depth
/// search made it (from version 84), its levels, "none" being -1, the level 0 of a swimmer
/// included; and the destination point of the record, kept whatever the path (nothing at load
/// clears it, save games 15.8). A node off the map makes the whole way empty: nothing could walk it.
pub(crate) fn saved_way(world: &World, block: &UnitBlock) -> Way {
    let at = |n: u32| i32::try_from(n).ok();
    let tile = |r: &[u32; 3]| world.tile_index(at(r[0])?, at(r[1])?);
    let [x, y, z] = block.p3;
    let there = (x >= 0 && y >= 0).then_some((x, y, z));
    let Some(path) = (block.records.iter().map(tile)).collect::<Option<Vec<_>>>() else {
        return Default::default();
    };
    let levels = if world.zoo.version >= 84 {
        block.records.iter().map(|r| r[2] as i32).collect()
    } else {
        Vec::new()
    };
    (path, levels, there)
}

/// Gives every loaded unit its saved set, path, pending set name, goal task with its target and
/// the 3D target name (whatever the task); or stops it when its saved task is in a building and
/// the stored tile of that building holds none (shown, goal reset, path emptied, set and pending
/// name cleared). A user its building lists is the building's: its users pair decides
/// ([`crate::building::users::restore`], which runs after this). A unit the building does not list
/// yet goes on with its own record, the building its target.
pub(crate) fn load(world: &mut World, now: u32) {
    for at in 0..world.zoo.entities.len() {
        let Some(c) = world.zoo.entities[at].common.as_ref() else {
            continue;
        };
        let Some(block) = c.unit.as_deref() else {
            continue;
        };
        let (id, set, tile) = (c.id, block.behaviour.clone(), block.building);
        let flier = world.zoo.entities[at].class == "helicopter";
        let (way, pending) = (saved_way(world, block), block.pending.clone());
        let (flag, held) = (block.pending_flag != 0, block.b7 != 0);
        let moving = (
            block.b8 != 0,
            block.w5,
            (world.zoo.version >= 98).then_some(block.short),
        );
        let [trick, show] = block.flags.map(|f| if f.0 == 1 { f.1 } else { 0 });
        let (goal, name) = (block.target.clone(), block.text.clone());
        let fright = (block.b1 != 0, block.w1, block.b2 != 0);
        let call = (block.b5, block.b6);
        let (cost, need, slot) = (block.w4, block.need, block.slot);
        let own = (block.p1, crate::unit::own::tile_under(world, block.p1));
        let task = u8::try_from(block.target.goal).ok();
        // A helicopter's building tasks are its own (staff 7.11.1): it is no user of the building here.
        let inside =
            !flier && task.is_some_and(|t| [ENTER_BUILDING, EXIT_BUILDING, USE].contains(&t));
        let here = tile
            .iter()
            .all(|&n| n >= 0)
            .then(|| world.tile_index(tile[0], tile[1]))
            .flatten();
        let guest = (world.zoo.entities[at].class == "guests").then(|| guest_aim(world, block));
        let entrance = (block.p2[0], block.p2[1]);
        let target = match guest {
            Some((building, _)) => building,
            None => here.and_then(|t| building_on(world, t)),
        };
        let target_id = target.and_then(|b| Some(world.zoo.entities[b].common.as_ref()?.id));
        // A unit on its way into the building is no user yet: its own record takes it on.
        let user = target.is_some_and(|b| listed(world, b, id));
        // The heal hold is the base block's first byte (staff 7.7, zoo format 6.14).
        if let Some(unit) = world.units.get_mut(id) {
            (unit.held, unit.show, unit.trick) = (held, show, trick);
            // The walk's live state is read as stored (behaviours 5.10.2 point 1); before version
            // 98 the animation speed keeps the creation value.
            (unit.moving, unit.speed) = (moving.0, moving.1);
            if let Some(percent) = moving.2 {
                unit.anim_speed = percent;
            }
            // The need being served comes back as it was saved (shows 32.1 point 3).
            if let Part::Animal(a) = &mut unit.part {
                (a.need, a.slot) = (need, usize::from(slot));
                a.building = target_id.unwrap_or(0);
                // The file has no entrance: the walk saved ends on its tile or the one before.
                a.entrance = (goal.target[0], goal.target[1]);
            }
            if let (Part::Guest(g), Some((_, need))) = (&mut unit.part, guest) {
                // With no need no building takes it: the goal ends. One sent out has none.
                let aims = need.is_some() || task == Some(EXIT_BUILDING);
                g.building = target_id.filter(|_| aims).unwrap_or(0);
                (g.need, g.entrance) = (need, entrance);
            }
            // The position is read; the tile is the one under it (shows 32.2 point 6, staff 19
            // point 3): nothing is claimed by it.
            (unit.own_pos, unit.own_tile) = (own.0, own.1);
            unit.own_loaded = true;
            (unit.called, unit.back) = (call.0 != 0, call.1 != 0);
            (unit.frightened, unit.predator, unit.caught) = fright;
            // A guest runs with the non-path cost it was saved with (pathfinding 6.5).
            if unit.kind == crate::unit::Kind::Guest {
                unit.mover.word = Some(cost);
            }
        }
        if inside && user {
            continue;
        }
        let Some(unit) = world.units.get_mut(id) else {
            continue;
        };
        if inside && target.is_none() {
            stop_use(unit);
            unit.hidden = false;
        } else {
            unit.runner.restore(&set);
            (unit.path, unit.levels, unit.destination) = way;
            // The pending call as saved: the hook starts it when no set runs (behaviours 4.6, 4.7).
            unit.runner.keep(&pending, flag);
            goal_back(world, id, now, &goal, world.zoo.version, &name);
            // A guest saved held with no caught set running was left so by an older save: he is
            // let go (animals 21.7 point 11).
            if let Some(u) = world
                .units
                .get_mut(id)
                .filter(|u| u.kind == crate::unit::Kind::Guest)
            {
                let caught =
                    u.runner.running() && u.runner.top().is_some_and(|n| n.contains("bCaughtBy"));
                u.held &= caught;
            }
        }
    }
}

/// The idle animation of every loaded unit before any step (behaviours 5.10.1 point 3): the add of
/// each, then the tank check of the load, which resets a unit in a tank only when its mode changes;
/// then the move reset of a unit saved moving (5.10.2 point 3).
/// The tank mode is not saved, so every unit starts in mode 0.
pub(crate) fn settle(world: &mut World, data: &dyn crate::behaviour::Data) {
    for at in 0..world.zoo.entities.len() {
        let Some(id) = world.zoo.entities[at].common.as_ref().map(|c| c.id) else {
            continue;
        };
        // A unit that already shows something was settled by an earlier load (the animals are made
        // again when the seed is told, the other units stay).
        let Some(slot) = world
            .units
            .get_mut(id)
            .filter(|u| u.animation.name.is_empty())
        else {
            continue;
        };
        let mut unit = std::mem::replace(slot, crate::unit::Unit::new(id, slot.kind));
        crate::unit::movement::read_type(&mut unit, data, &world.zoo.entities[at]);
        crate::unit::swim::added(&mut unit, world, data, at);
        if unit.moving {
            crate::unit::movement::reset(&mut unit, world, data, at);
        }
        if let Some(slot) = world.units.get_mut(id) {
            *slot = unit;
        }
    }
}

#[cfg(test)]
mod tests;
