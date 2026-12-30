//! The sounds of a building (guest buildings 10.2, sound 8.2). The use sound starts when a unit
//! enters and at the end of the load of a building with users: a one-shot, or, for `loops` 1, a
//! loop that plays while the building has users and fades out once it is empty. The ambient sound
//! loops while the building stands within earshot, whoever is in it. The sound of a random use is
//! [`super::random_use`]'s.

use crate::behaviour::Heard;
use crate::config::to_int;
use crate::entity::{Catalogue, EntityType, type_of};
use crate::music::{REFRESH_LIMIT, START_LIMIT};
use crate::staff::rotor::Hearing;
use crate::world::World;
use std::collections::BTreeMap;

/// The fade term at which an empty building's loop stops, and what it moves by per millisecond.
const FADE_END: i32 = 5000;
const FADE_PER_MS: i32 = 3;
/// The play list is swept once more than this of simulated time has gone by, in milliseconds
/// (sound 9.2).
const SWEEP_MS: u32 = 2000;

/// The looped use sounds by building id, and the time since the last sweep.
#[derive(Debug, Default)]
pub(crate) struct Loops {
    list: BTreeMap<u32, Loop>,
    since: u32,
}

impl Loops {
    /// The loops that play.
    pub(crate) fn playing(&self) -> impl Iterator<Item = (u32, &Loop)> {
        (self.list.iter()).filter_map(|(&id, l)| l.playing.then_some((id, l)))
    }

    /// Building `id` is off the map: its loop stops at once.
    pub(crate) fn remove(&mut self, id: u32) {
        self.list.remove(&id);
    }
}

/// The looped use sound of a building in the play list: one that does not play (it faded out, or
/// was too far away to start) waits there for the sweep, and takes no start before (point 3).
#[derive(Debug)]
pub(crate) struct Loop {
    pub file: String,
    playing: bool,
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

/// The sound of `section` of type `ty`: its `name`, with its `attenuation` as the base term; none
/// without a name.
pub(super) fn heard(ty: &EntityType, section: &str, voice: String) -> Option<Heard> {
    let section = ty.config.as_deref()?.section(section)?;
    let name = section.get("name").filter(|v| !v.is_empty())?;
    Some(Heard {
        file: ty.sound_member(name),
        base: section.get("attenuation").and_then(to_int).unwrap_or(0),
        voice,
    })
}

/// A unit entered building `id`, or the zoo was loaded with users in it: its use sound starts at the
/// building, unless its voice is still in the play list. One whose sum is over the limit of a
/// start is not tried again before the next request.
pub(crate) fn entered(world: &mut World, cat: &Catalogue, id: u32) {
    let Some(e) = world.find(id).map(|at| &world.zoo.entities[at]) else {
        return;
    };
    let (Some(ty), Some(c)) = (type_of(cat, e), e.common.as_ref()) else {
        return;
    };
    let Some(sound) = heard(ty, "UseSound", format!("entered/{id}")) else {
        return;
    };
    let section = ty.config.as_deref().and_then(|c| c.section("UseSound"));
    let loops = section.and_then(|s| s.get("loops")).and_then(to_int);
    if loops != Some(1) {
        return world.units.push_sound(id, Some(sound));
    }
    let hear = world.units.hearing;
    let at = (c.x, c.y, c.z);
    world.units.use_loops.list.entry(id).or_insert_with(|| {
        let mut l = Loop {
            file: sound.file,
            playing: true,
            base: sound.base,
            fade: 0,
            heard: hear.of(at),
        };
        l.playing = l.within(START_LIMIT, &hear);
        l
    });
}

/// The zoo is loaded: each building saved with users asks for its use sound once (point 2).
pub(crate) fn loaded(world: &mut World, cat: &Catalogue) {
    let used = (world.zoo.entities.iter()).filter_map(|e| e.common.as_ref());
    let used: Vec<u32> = used
        .filter(|c| c.building.as_ref().is_some_and(|b| b.users_now > 0))
        .map(|c| c.id)
        .collect();
    used.into_iter().for_each(|id| entered(world, cat, id));
}

/// The turn of the loops in a step of `step` ms: the fade goes up while the building has no users
/// and down while it has some, and the place is heard anew. A loop faded out stops and stays in
/// the play list until the sweep; one too far away is released.
pub(crate) fn update(world: &mut World, step: u32) {
    let mut loops = std::mem::take(&mut world.units.use_loops);
    loops.since = loops.since.saturating_add(step);
    let sweep = loops.since > SWEEP_MS;
    if sweep {
        loops.since = 0;
    }
    let by = i32::try_from(step)
        .unwrap_or(i32::MAX)
        .saturating_mul(FADE_PER_MS);
    let hear = world.units.hearing;
    loops.list.retain(|id, l| {
        if !l.playing {
            return !sweep;
        }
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
        l.playing = l.fade < FADE_END;
        l.within(REFRESH_LIMIT, &hear)
    });
    world.units.use_loops = loops;
}

/// The ambient sounds of the buildings on the map, in entity list order (points 7 to 11): which of
/// them play is the shell's to say, by the real clock ([`crate::music::play_list`]).
pub(crate) fn ambient(world: &World, cat: &Catalogue) -> impl Iterator<Item = (u32, Heard)> {
    let buildings = (world.zoo.entities.iter()).filter(|e| e.class == "building");
    buildings.filter_map(|e| {
        let id = e.common.as_ref()?.id;
        let sound = heard(type_of(cat, e)?, "AmbientSound", format!("ambient {id}"));
        Some((id, sound?))
    })
}
