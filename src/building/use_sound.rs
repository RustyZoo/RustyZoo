//! The use sound of a building when a unit enters it (guest buildings 6.4 point 3, 10.2, sound
//! 8.2): a one-shot, or, for a type that loops it, a loop that plays while the building has users
//! and fades out once it is empty. The sound of a random use is [`super::random_use`]'s.

use crate::config::to_int;
use crate::entity::{Catalogue, type_of};
use crate::music::{REFRESH_LIMIT, START_LIMIT};
use crate::staff::rotor::Hearing;
use crate::world::World;

/// The fade term at which an empty building's loop stops, and what it moves by per millisecond.
const FADE_END: i32 = 5000;
const FADE_PER_MS: i32 = 3;

/// The loop a building plays; one that stopped is dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Loop {
    pub file: String,
    /// `B`, the type's attenuation, and `F`, the fade term.
    base: i32,
    fade: i32,
    /// The distance term and the pan of the last update.
    pub heard: (i32, i32),
}

impl Loop {
    /// `B + F`, to which the shell adds the global and the distance terms.
    pub(crate) fn terms(&self) -> i32 {
        self.base.saturating_add(self.fade)
    }

    /// Whether the sum heard is not over `limit`.
    fn within(&self, limit: i32, hear: &Hearing) -> bool {
        let sum = hear.global.saturating_add(self.terms());
        sum.saturating_add(self.heard.0) <= limit
    }
}

/// A unit entered building `id`: its use sound starts at the building. A loop that still plays
/// goes on, and one whose sum is over the limit of a start is not started before the next entering.
pub(crate) fn entered(world: &mut World, cat: &Catalogue, id: u32) {
    let Some(e) = world.find(id).map(|at| &world.zoo.entities[at]) else {
        return;
    };
    let (Some(ty), Some(c)) = (type_of(cat, e), e.common.as_ref()) else {
        return;
    };
    let Some(heard) = super::random_use::sound(ty, id) else {
        return;
    };
    let section = ty.config.as_deref().and_then(|c| c.section("UseSound"));
    let loops = section.and_then(|s| s.get("loops")).and_then(to_int);
    if loops.unwrap_or(0) == 0 {
        return world.units.push_sound(id, Some(heard));
    }
    let hear = world.units.hearing;
    let started = Loop {
        file: heard.file,
        base: heard.base,
        fade: 0,
        heard: hear.of((c.x, c.y, c.z)),
    };
    if started.within(START_LIMIT, &hear) {
        world.units.use_loops.entry(id).or_insert(started);
    }
}

/// The turn of the loops in a step of `step` ms: the fade goes up while the building has no users
/// and down while it has some, and the place is heard anew. A loop faded out, too far away or
/// whose building is gone stops.
pub(crate) fn update(world: &mut World, step: u32) {
    if world.units.use_loops.is_empty() {
        return;
    }
    let by = i32::try_from(step)
        .unwrap_or(i32::MAX)
        .saturating_mul(FADE_PER_MS);
    let hear = world.units.hearing;
    let mut loops = std::mem::take(&mut world.units.use_loops);
    loops.retain(|id, l| {
        let at = world.find(*id);
        let Some(c) = at.and_then(|at| world.zoo.entities[at].common.as_ref()) else {
            return false;
        };
        let live = world.units.buildings.get(id);
        let by = match live.is_some_and(|l| l.users_now() > 0) {
            true => -by,
            false => by,
        };
        l.fade = l.fade.saturating_add(by).clamp(0, FADE_END);
        l.heard = hear.of((c.x, c.y, c.z));
        l.fade < FADE_END && l.within(REFRESH_LIMIT, &hear)
    });
    world.units.use_loops = loops;
}
