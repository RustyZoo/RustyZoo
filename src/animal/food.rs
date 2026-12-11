//! Hunger, food and eating (animals-needs 4 and 5).
//!
//! The hunger check and `fEat` run among the checks of an animal's status tick ([`hunger`],
//! [`eat`]) on a [`Meal`]: what the eating reads of the food and of the animal's sets, and what it
//! asks of them (the bites, the set to start or queue, the goal to reset). [`apply`] does what the
//! meal asks once the checks are done; the keeper food goal calls [`feed`] for the first bite.
//!
//! A food entity of the class `food` keeps its units left in the `food` field of its common part
//! (zoo format 6.6) and shows `full`, `half` or `empty` by thirds of the type's `cMaxFoodUnits`.
//!
//! The log line `animal eat <animal> <food> <left> <state>` follows each bite.

use super::{Animal, Env, Keys, NO_FOOD, Out, Read, Reader, find, fire};
use crate::behaviour::{Data, Env as Sets};
use crate::build::number;
use crate::entity::Catalogue;
use crate::exhibit::{EXTERIOR, GROUNDS};
use crate::goal::Cx;
use crate::sim::Rng;
use crate::unit::{Ctx, Part, Unit};
use crate::world::World;
use crate::zoo::Entity;

/// The animations of a food entity by fullness (5.1).
pub(crate) const STATES: [&str; 3] = ["empty", "half", "full"];

/// The fullness of a pile: 0 below a third, 1 below two thirds, else 2 (5.1).
pub(crate) fn fullness(left: i32, max: i32) -> usize {
    let part = f64::from(left) / f64::from(max.max(1));
    match part {
        p if p < 0.3333 => 0,
        p if p < 0.6667 => 1,
        _ => 2,
    }
}

/// The full amount of a food type (`cMaxFoodUnits`, 0 when absent).
pub(crate) fn max_units(cat: &Catalogue, e: &Entity) -> i32 {
    find(cat, e)
        .and_then(|t| number(t, "cMaxFoodUnits"))
        .unwrap_or(0.0) as i32
}

/// The kind of food a type holds or an animal eats (`cKeeperFoodType`).
pub(crate) fn kind(cat: &Catalogue, e: &Entity) -> i32 {
    find(cat, e)
        .and_then(|t| number(t, "cKeeperFoodType"))
        .unwrap_or(0.0) as i32
}

/// What eating reads of the world and asks of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Meal {
    /// The units left in the food it aims at, 0 for none; it falls with each bite.
    pub left: i32,
    /// It stands on a water tile; the current set is `bEat`; the type has a set `bEat`.
    pub wet: bool,
    /// It cannot act here (animals-needs 2): the next `bEat` is not queued.
    pub cannot_act: bool,
    pub in_set: bool,
    pub has_set: bool,
    /// Asked of the world: the units taken, `bEat` started, `bEat` queued after the current set,
    /// and the goal reset with the queued set forgotten (5.4).
    pub bites: i32,
    pub start: bool,
    pub queue: bool,
    pub stop: bool,
    /// A keep-moving species took the bite: its task becomes the random walk (5.3 point 4).
    pub random: bool,
}

impl Animal {
    /// `stopEating` (5.4): the need flags of the reset goal go down too, and the escape walk ends
    /// (animals 11.3).
    pub(crate) fn stop_eating(&mut self, found: bool, meal: &mut Meal) {
        (self.no_food, self.eating) = (found, false);
        (self.wants_food, self.thirsty, self.walk) = (false, false, None);
        (meal.stop, meal.queue) = (true, false);
    }
}

/// `fEat` (5.3): a bite of the food it aims at. Its units fall, the pending hunger is set to the
/// bite's worth (an assignment: the increment of this tick is lost, 5.5).
pub(crate) fn eat(a: &mut Animal, k: &Keys, m: &mut Meal) {
    let bite = m.left.min(k.bite).max(0);
    if bite == 0 || m.wet || a.escaped {
        return a.stop_eating(false, m);
    }
    if !m.in_set {
        if !m.has_set {
            return;
        }
        (m.start, m.in_set) = (true, true);
    }
    // A species with `cKeepMoving` exactly 1 walks on and gets no eating flag (5.3 point 4).
    let keeps = k.keep_moving == 1;
    (a.no_food, m.random) = (false, keeps);
    a.eating |= !keeps;
    a.unmark(super::HUNGRY);
    m.left -= bite;
    m.bites += bite;
    // The bite that empties the pile stops the eater at once (5.1).
    if m.left <= 0 {
        a.stop_eating(false, m);
    }
    a.hunger_change = k.food_value.saturating_mul(bite).saturating_neg();
    m.queue = m.left > 0 && !m.cannot_act && !keeps;
}

/// `fEat` among the checks: the bite that empties the pile reads the exhibit's animal list at
/// once, which recomputes the exhibit with its draws inside the bite (5.1).
pub(crate) fn bite(
    a: &mut Animal,
    k: &Keys,
    env: &mut Env,
    rng: &mut Rng,
    out: &mut Out,
    read: Reader,
) {
    let left = out.meal.left;
    eat(a, k, &mut out.meal);
    if left > 0 && out.meal.left <= 0 {
        read(Read::Emptied, a, &out.meal, env, rng);
    }
}

/// The hunger check (4): the rise, and what a hungry animal does about food.
pub(crate) fn hunger(
    a: &mut Animal,
    k: &Keys,
    class: &super::Class,
    env: &mut Env,
    rng: &mut Rng,
    out: &mut Out,
    read: Reader,
) {
    if !fire(&mut a.counters[super::HUNGER], class.periods[super::HUNGER]) {
        return;
    }
    a.hunger_change = a.hunger_change.saturating_add(k.hunger_increment);
    // The test sees the hunger before this check's rise.
    if a.eating {
        // The enhanced build takes the one bite of the status tick only (issue 316).
        if !env.fixes {
            bite(a, k, env, rng, out, read);
        }
    } else if !a.sleeping
        && a.hunger >= k.hunger_threshold
        && !(a.wants_food || env.food_task || a.rampaging)
    {
        read(Read::Food, a, &out.meal, env, rng);
        match env.food_total >= 1 {
            true if !a.in_show => (a.wants_food, a.thirsty, a.drinking) = (true, false, false),
            true => {}
            false => no_food(a, k, out),
        }
    }
    // The dung meter is tested before its own rise, like the hunger (8.1, 18.2).
    out.dung = a.dung >= k.dirty_threshold;
    a.dung_change = a.dung_change.saturating_add(k.dirty_increment);
    // The pile is put down here, among the draws, before the later checks read the exhibit.
    if out.dung {
        env.piled = false;
        read(Read::Pile, a, &out.meal, env, rng);
        if env.piled {
            a.dung = 0;
        }
    }
}

/// 4.3: no food for a hungry animal.
fn no_food(a: &mut Animal, k: &Keys, out: &mut Out) {
    if !a.no_food {
        (a.no_food, a.eating) = (true, false);
    } else {
        // Whatever the show state; only the message is for an animal out of a show.
        a.mark(super::HUNGRY, true);
        if !a.in_show {
            out.messages.push(NO_FOOD);
        }
        if a.hunger >= 100 {
            a.change(k.no_food_change);
            a.health_change = a.health_change.saturating_sub(k.hungry_health);
        }
    }
    a.wants_food = false;
}

/// The exhibit a tile belongs to, if it is not the grounds or outside the zoo.
pub(crate) fn exhibit_of(world: &World, tile: usize) -> Option<u32> {
    let region = world.exhibits().region(tile)?;
    Some(region).filter(|&r| r != GROUNDS && r != EXTERIOR)
}

/// The exhibits whose food an animal in `x` eats: its own, and the amphibious neighbours for an
/// amphibious species (4.1).
pub(crate) fn near(world: &World, x: u32, k: &Keys) -> Vec<u32> {
    let neighbours = world.exhibits().get(x).map(|e| e.amphibious.clone());
    let neighbours = neighbours.filter(|_| k.amphibious).unwrap_or_default();
    std::iter::once(x).chain(neighbours).collect()
}

/// A piece of food: its id, its place in the entity list, the tile it was found on and its units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Piece {
    pub id: u32,
    pub at: usize,
    pub tile: usize,
    pub left: i32,
}

/// The pieces of food of the kind `wanted` in the exhibits `regions`, in the tile order of the exhibit and
/// the slot order of the tile (habitat rating 5.1).
pub(crate) fn pieces(world: &World, cat: &Catalogue, regions: &[u32], wanted: i32) -> Vec<Piece> {
    let mut found: Vec<Piece> = Vec::new();
    let tiles = regions.iter().filter_map(|&x| world.exhibits().get(x));
    for &tile in tiles.flat_map(|e| &e.order) {
        for e in (0..4).filter_map(|q| world.quadrant(tile, q)) {
            let entity = &world.zoo.entities[e];
            if entity.class != "food" || found.iter().any(|p| p.at == e) {
                continue;
            }
            if let Some(c) = entity
                .common
                .as_ref()
                .filter(|_| kind(cat, entity) == wanted)
            {
                found.push(Piece {
                    id: c.id,
                    at: e,
                    tile,
                    left: c.food,
                });
            }
        }
    }
    found
}

/// 11.8: the piece the keeper food goal goes to. `groups` holds the pieces of each exhibit, the
/// home exhibit first; the neighbours are searched only when the home exhibit has none. The
/// draws come first, whether or not there is a piece: a first `rand & 3` not 0 gives the nearest
/// by `distance` of its tile; a first 0 and a second `rand & 3` not 0 the one with the least left;
/// two 0s a random one of the first exhibit with a piece, by a third draw `rand % n` made only for
/// `n >= 1`. The first of equals wins.
pub(crate) fn choose(
    groups: &[Vec<Piece>],
    distance: impl Fn(usize) -> i64,
    rng: &mut Rng,
) -> Option<Piece> {
    let first = rng.rand() & 3;
    let second = if first == 0 { rng.rand() & 3 } else { 1 };
    let home = groups.first().is_some_and(|g| !g.is_empty());
    let searched = if home { &groups[..1] } else { groups };
    let all = searched.iter().flatten();
    if first != 0 {
        return all.min_by_key(|p| distance(p.tile)).copied();
    }
    if second != 0 {
        return all.min_by_key(|p| p.left).copied();
    }
    let group = searched.iter().find(|g| !g.is_empty())?;
    group.get(rng.pick(group.len() as u32) as usize).copied()
}

/// What eating reads of the animal at position `at`: the food it aims at and its place.
pub(crate) fn meal(
    unit: &Unit,
    world: &World,
    cat: &Catalogue,
    data: &dyn Data,
    at: usize,
) -> Meal {
    let entity = &world.zoo.entities[at];
    let Part::Animal(a) = &unit.part else {
        return Meal::default();
    };
    let food = world.find(a.food).map(|i| &world.zoo.entities[i]);
    let tile = entity
        .common
        .as_ref()
        .and_then(|c| world.tile_index(c.x.div_euclid(64), c.y.div_euclid(64)));
    Meal {
        left: (food.filter(|f| f.class == "food"))
            .map_or(0, |f| f.common.as_ref().map_or(0, |c| c.food)),
        wet: tile.is_some_and(|t| world.is_water(t)),
        cannot_act: !super::life::can_act(unit, world, cat, at),
        in_set: unit.runner.top() == Some("bEat"),
        has_set: data.set(entity, "bEat").is_some(),
        ..Meal::default()
    }
}

/// The end of `stopEating` for the unit at `at`: the queued set is forgotten, the goal reset.
pub(super) fn halt(unit: &mut Unit, world: &mut World, ctx: &mut Ctx, at: usize, data: &dyn Data) {
    unit.runner.forget();
    let mut cx = Cx {
        unit,
        world,
        ctx,
        at,
        data,
    };
    cx.reset();
    cx.unit.goal.wants_to_decide = true;
}

/// The tile of the entity at position `at`, if it stands on the map.
fn tile_at(world: &World, at: usize) -> Option<usize> {
    let c = world.zoo.entities.get(at)?.common.as_ref()?;
    world.tile_index(c.x.div_euclid(64), c.y.div_euclid(64))
}

/// A pile was emptied: every other animal of the eater's exhibit that aims at it stops eating and
/// resets its goal in the same bite (5.1). The animals are the exhibit's stored list, which the
/// bite recomputed; an amphibious animal swimming in a neighbour exhibit keeps its goal.
pub(super) fn stop_others(
    world: &mut World,
    ctx: &mut Ctx,
    data: &dyn Data,
    food: u32,
    (eater, at): (u32, usize),
) {
    let Some(area) = tile_at(world, at).and_then(|t| exhibit_of(world, t)) else {
        return;
    };
    let listed = world.exhibits().get(area).map(|e| e.rating.animals.clone());
    let aiming: Vec<u32> = (listed.into_iter().flatten())
        .filter(|&id| id != eater)
        .filter(|&id| matches!(world.units.get(id).map(|u| &u.part), Some(Part::Animal(a)) if a.food == food))
        .collect();
    for id in aiming {
        let (Some(at), Some(slot)) = (world.find(id), world.units.get_mut(id)) else {
            continue;
        };
        let mut unit = std::mem::replace(slot, Unit::new(id, slot.kind));
        if let Part::Animal(a) = &mut unit.part {
            a.stop_eating(false, &mut Meal::default());
        }
        halt(&mut unit, world, ctx, at, data);
        if let Some(slot) = world.units.get_mut(id) {
            *slot = unit;
        }
    }
}

/// The bites of the tick so far take their units from the pile, once: the exhibit is marked
/// where the bite is, before the checks that read it.
pub(crate) fn settle(world: &mut World, a: &Animal, m: &Meal) {
    let Some(i) = world.find(a.food).filter(|_| m.bites > 0) else {
        return;
    };
    if world.zoo.entities[i].common.as_ref().map(|c| c.food) != Some(m.left) {
        world.set_food(i, m.left);
    }
}

/// Does what a meal asked: `bEat` started or queued, the goal reset, the food's units taken.
pub(crate) fn apply(
    unit: &mut Unit,
    world: &mut World,
    ctx: &mut Ctx,
    at: usize,
    data: &dyn Data,
    m: Meal,
) {
    if m.start {
        let env = Sets {
            data,
            unit: &world.zoo.entities[at],
            rng: &mut *ctx.rng,
        };
        unit.runner
            .start(&mut unit.animation, &env, "bEat", true, false, true);
    }
    if m.queue {
        unit.runner.queue("bEat", false, true);
    }
    if m.random {
        let mut cx = Cx {
            unit,
            world,
            ctx,
            at,
            data,
        };
        cx.set_task(crate::goal::RANDOM, 0, 0, None);
    }
    if m.stop {
        halt(unit, world, ctx, at, data);
    }
    let Part::Animal(a) = &unit.part else {
        return;
    };
    let Some(i) = world.find(a.food).filter(|_| m.bites > 0) else {
        return;
    };
    let (id, max) = (a.food, max_units(ctx.cat, &world.zoo.entities[i]));
    // At 0 the food goes at the next removal pass.
    settle(world, a, &m);
    if m.left <= 0 {
        ctx.remove(world, id);
        stop_others(world, ctx, data, id, (unit.id, at));
    }
    let line = format!(
        "eat {} {id} {} {}",
        unit.id,
        m.left,
        STATES[fullness(m.left, max)]
    );
    world.units.tell(line);
}

/// `fEat` outside the checks, from the goal that reached the food.
pub(crate) fn feed(cx: &mut Cx) {
    let k = super::keys(cx.world, cx.ctx.cat, cx.at);
    let mut m = meal(cx.unit, cx.world, cx.ctx.cat, cx.data, cx.at);
    let left = m.left;
    if let Part::Animal(a) = &mut cx.unit.part {
        eat(a, &k, &mut m);
        // The bite that empties the pile recomputes the exhibit under the eater (5.1).
        let area = tile_at(cx.world, cx.at).and_then(|t| exhibit_of(cx.world, t));
        if let Some(x) = area.filter(|_| left > 0 && m.left <= 0) {
            settle(cx.world, a, &m);
            crate::exhibit::rating::refresh(cx.world, cx.ctx.cat, x, &mut || cx.ctx.rng.rand());
        }
    }
    apply(cx.unit, cx.world, cx.ctx, cx.at, cx.data, m);
}

/// The direction of the eight that is nearest to the offset `(dx, dy)` in tiles, as the
/// original's arc tangent gives it, by the signs and the slope (22.5 degrees is a slope of
/// 0.41421356). Both 0 gives none.
pub(crate) fn nearest_direction(dx: i32, dy: i32) -> Option<u32> {
    let (ax, ay) = (i64::from(dx).abs(), i64::from(dy).abs());
    let side = |long: i64, short: i64| short * 100_000_000 < long * 41_421_356;
    let step = match () {
        _ if side(ax, ay) => (dx.signum(), 0),
        _ if side(ay, ax) => (0, dy.signum()),
        _ => (dx.signum(), dy.signum()),
    };
    let all = [
        (0, -1),
        (1, -1),
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
    ];
    all.iter().position(|&d| d == step).map(|d| d as u32)
}

/// `fFaceTowardFood`: the animal turns to the tile of the food it aims at; nothing without one.
pub(crate) fn face(unit: &Unit, world: &mut World, at: usize) {
    let Part::Animal(a) = &unit.part else {
        return;
    };
    let food = world
        .find(a.food)
        .and_then(|i| tile_xy(&world.zoo.entities[i]));
    if let Some(food) = food {
        turn(unit, world, at, food);
    }
}

/// The tile `(x, y)` an entity stands on.
fn tile_xy(e: &Entity) -> Option<(i32, i32)> {
    e.common
        .as_ref()
        .map(|c| (c.x.div_euclid(64), c.y.div_euclid(64)))
}

/// Turns the unit at `at` to the nearest direction of tile `to` (movement 9); nothing when it
/// stands on that tile.
pub(crate) fn turn(unit: &Unit, world: &mut World, at: usize, to: (i32, i32)) {
    let me = &world.zoo.entities[at];
    let (Some(c), Some(here)) = (me.common.as_ref(), tile_xy(me)) else {
        return;
    };
    let Some(facing) = nearest_direction(to.0 - here.0, to.1 - here.1) else {
        return;
    };
    let (point, old) = ((c.x, c.y, c.z), c.rotation);
    world.place_unit(at, point, facing);
    if facing != old {
        world.units.note(format!("face {} {facing}", unit.id));
    }
}
