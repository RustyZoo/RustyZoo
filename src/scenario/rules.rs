//! What the rules of a simple goal read from the game (scenarios 6): the accounts, the zoo
//! status, the exhibits and the entity list.
//!
//! The figures that take a walk over the entities or the exhibits are made once per pass, the
//! first time a rule asks, and kept in the [`Env`].
//!
//! Not read yet, they give 0: rule 8 (research makes types available) and the rules and `ruleb`
//! values no shipped file uses. The interface rules 10 and 11 read the [`Gui`].

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::{Env, Gui};
use crate::animal::exhibit_animals;
use crate::animal::home::home;
use crate::build::{number, plain};
use crate::entity::Catalogue;
use crate::exhibit::members::{suitability, suitability_in};
use crate::exhibit::rating;
use crate::exhibit::rating::Likes;
use crate::money::{CATEGORIES, MONTHS, Money, YEARS};
use crate::research::Tree;
use crate::status::zoo::Status;
use crate::world::World;

/// The parts of the game the rules read.
#[derive(Clone, Copy)]
pub(crate) struct Game<'a> {
    pub world: &'a World,
    pub cat: &'a Catalogue,
    pub money: &'a Money,
    pub status: &'a Status,
    pub research: Option<&'a Tree>,
}

/// What an animal's type says, for the rules that count and average animals.
struct Animal {
    family: i32,
    genus: i32,
    /// The type's name id: the species key.
    species: i32,
    location: i32,
    habitat: i32,
    era: i32,
    expansion: i32,
    crated: bool,
    egg: bool,
    escaped: bool,
}

/// One entity of the list with a known type.
struct Fact {
    at: usize,
    name_id: i32,
    /// 0 to 3 for the subtypes `m`, `f`, `p` and `y`.
    subtype: Option<i32>,
    animal: Option<Animal>,
}

/// An exhibit as the goals count it.
struct Summary {
    animals: usize,
    keys: Vec<String>,
    families: Vec<i32>,
    attractiveness: i64,
}

/// The animals that stand in an exhibit, with the suitability the animal panel shows: an index
/// into the facts and the figure.
type Homes = BTreeMap<u32, Vec<(usize, i32)>>;

/// The figures made once per pass.
#[derive(Default)]
pub(super) struct Cache {
    facts: OnceCell<Vec<Fact>>,
    exhibits: OnceCell<Vec<Summary>>,
    homes: OnceCell<Homes>,
}

fn whole(v: i64) -> i32 {
    v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

fn bytes(s: &str) -> Vec<u8> {
    s.chars().map(|c| c as u8).collect()
}

fn facts<'e>(env: &'e Env, g: &Game) -> &'e [Fact] {
    env.cache.facts.get_or_init(|| {
        let int = |ty, key| number(ty, key).unwrap_or(0.0) as i32;
        let entities = g.world.zoo.entities.iter().enumerate();
        entities
            .filter_map(|(at, e)| {
                let ty = g
                    .cat
                    .find(&e.class, &bytes(&e.type_name), &bytes(&e.subtype))?;
                let unit = e.common.as_ref().and_then(|c| g.world.units.get(c.id));
                let state = match unit.map(|u| &u.part) {
                    Some(crate::unit::Part::Animal(a)) => (a.crated, a.egg, a.escaped),
                    _ => (false, false, false),
                };
                Some(Fact {
                    at,
                    name_id: ty.name_id,
                    subtype: match &ty.subtype[..] {
                        [c] => b"mfpy".iter().position(|s| s == c).map(|p| p as i32),
                        _ => None,
                    },
                    animal: (e.class == "animals").then(|| Animal {
                        family: int(ty, "cFamily"),
                        genus: int(ty, "cGenus"),
                        species: ty.name_id,
                        location: int(ty, "cLocation"),
                        habitat: int(ty, "cHabitat"),
                        era: int(ty, "cEra"),
                        expansion: plain(ty, "cExpansionID").unwrap_or(0.0) as i32,
                        crated: state.0,
                        egg: state.1,
                        escaped: state.2,
                    }),
                })
            })
            .collect()
    })
}

fn exhibits<'e>(env: &'e Env, g: &Game) -> &'e [Summary] {
    env.cache.exhibits.get_or_init(|| {
        let list = g.world.exhibits().list();
        let inputs = list.iter().map(|x| rating::input(g.world, g.cat, x.id));
        inputs
            .map(|i| Summary {
                animals: i.animals.len(),
                keys: i.species.iter().map(|l| l.key.clone()).collect(),
                families: i.species.iter().map(|l| l.ids[2]).collect(),
                attractiveness: (i.animals.iter())
                    .filter_map(|&a| i.species.get(a))
                    .map(|l| i64::from(l.attractiveness))
                    .sum(),
            })
            .collect()
    })
}

fn homes<'e>(env: &'e Env, g: &Game) -> &'e Homes {
    env.cache.homes.get_or_init(|| {
        let mut homes = Homes::new();
        let mut seen: HashMap<(u32, &str), i32> = HashMap::new();
        let facts = facts(env, g);
        // The exhibits whose animal count is not 0, each one's stored animal list (habitat rating
        // 5.1; the world manager of the step has recomputed every dirty exhibit before the
        // scenario pass). No state is tested: eggs and crated animals standing there count.
        for x in (g.world.exhibits().list().iter()).filter(|x| x.rating.counts.1 != 0) {
            for at in exhibit_animals(g.world, x.id) {
                let Some(i) = fact(facts, at).filter(|&i| facts[i].animal.is_some()) else {
                    continue;
                };
                let kind = g.world.zoo.entities[at].type_name.as_str();
                let shown = *seen
                    .entry((x.id, kind))
                    .or_insert_with(|| suitability(g.world, g.cat, at));
                homes.entry(x.id).or_default().push((i, shown));
            }
        }
        homes
    })
}

/// The index in `facts` (in entity order) of the entity at `at`.
fn fact(facts: &[Fact], at: usize) -> Option<usize> {
    facts.binary_search_by_key(&at, |f| f.at).ok()
}

/// The values of an animal that rules 4 to 6 compare: family, genus, species, location,
/// habitat type and era.
fn keys(a: &Animal) -> [i32; 6] {
    [a.family, a.genus, a.species, a.location, a.habitat, a.era]
}

/// Rule 4 (animal counts by type, state and expansion).
fn animals(env: &Env, g: &Game, rule: &[i32; 4]) -> i32 {
    let (b, x, y) = (rule[1], rule[2], rule[3]);
    // The pairs of rules 5 to 9: the key compared with `arga` and the one with `argb`.
    let pair = |a: usize, b: usize| move |k: [i32; 6]| k[a] == x && k[b] == y;
    let count = |keep: &dyn Fn(&Animal) -> bool| {
        let animals = facts(env, g).iter().filter_map(|f| f.animal.as_ref());
        animals.filter(|a| keep(a)).count() as i32
    };
    match b {
        0..=4 => count(&|a| keys(a)[b as usize] == x),
        5 => count(&|a| pair(0, 3)(keys(a))),
        6 => count(&|a| pair(1, 3)(keys(a))),
        7 => count(&|a| pair(0, 4)(keys(a))),
        8 => count(&|a| pair(1, 4)(keys(a))),
        9 => count(&|a| pair(4, 3)(keys(a))),
        10 => count(&|a| a.crated),
        11 => count(&|a| a.crated && a.family == x),
        12 => count(&|a| a.crated && a.genus == x),
        13 => count(&|a| a.egg),
        14 => count(&|a| a.egg && a.family == x),
        15 => count(&|a| a.egg && a.genus == x),
        16 => count(&|a| a.escaped),
        17 => count(&|a| a.escaped && a.family == x),
        18 => count(&|a| a.escaped && a.genus == x),
        19 => count(&|a| a.expansion == x),
        _ => 0,
    }
}

/// Rule 3 (the exhibits).
fn exhibit_count(env: &Env, g: &Game, b: i32) -> i32 {
    let all = exhibits(env, g);
    let distinct = |f: &dyn Fn(&Summary) -> Vec<String>| {
        all.iter().flat_map(f).collect::<BTreeSet<_>>().len() as i32
    };
    match b {
        // The manager keeps the zoo grounds apart from its list (scenarios 10.4 point 6).
        0 => all.len() as i32,
        1 => all.iter().filter(|x| x.animals > 0).count() as i32,
        2 => distinct(&|x| x.keys.clone()),
        3 => distinct(&|x| x.families.iter().map(i32::to_string).collect()),
        4 => match all.len() {
            0 => 0,
            n => whole(all.iter().map(|x| x.attractiveness).sum::<i64>() / n as i64),
        },
        _ => 0,
    }
}

/// The rule 5 and 6 filter (`b`, `v`): whether the animal passes. A kind outside 1 to 6 filters
/// nothing, as 0.
fn passes(a: &Animal, b: i32, v: i32) -> bool {
    let k = keys(a);
    match b {
        1..=4 => k[b as usize - 1] == v,
        5 => k[5] == v,
        6 => k[4] == v,
        _ => true,
    }
}

/// The integer average of `shown`, or none when it is empty.
fn mean(shown: &[i64]) -> Option<i64> {
    (!shown.is_empty()).then(|| shown.iter().sum::<i64>() / shown.len() as i64)
}

/// Rule 5: `value` when at least one exhibit has a matching animal and every one that has
/// averages `value` or more.
fn all_suit(env: &Env, g: &Game, rule: &[i32; 4], value: i32) -> i32 {
    let facts = facts(env, g);
    let matching = |&&(i, _): &&(usize, i32)| {
        (facts[i].animal.as_ref()).is_some_and(|a| passes(a, rule[1], rule[2]))
    };
    let averages: Vec<i64> = (homes(env, g).values())
        .filter_map(|list| {
            let shown: Vec<i64> = (list.iter().filter(matching))
                .map(|&(_, s)| i64::from(s))
                .collect();
            mean(&shown)
        })
        .collect();
    let good = !averages.is_empty() && averages.iter().all(|&a| a >= i64::from(value));
    if good { value } else { 0 }
}

/// Rule 6: `value` when at least one exhibit, and at least `arga` of them, average `value` or
/// more. Each gathers the animals of its tiles and its amphibious and show neighbours', keeps
/// those whose home is it or that have none, and rates them against itself.
fn some_suit(env: &Env, g: &Game, rule: &[i32; 4], value: i32) -> i32 {
    let facts = facts(env, g);
    let list = g.world.exhibits().list();
    let good = list.iter().filter(|x| {
        // The exhibit's stored list, then those of its linked exhibits (one set).
        let mut near = vec![x.id];
        for &id in x.amphibious.iter().chain(&x.show_near) {
            if !near.contains(&id) {
                near.push(id);
            }
        }
        let mut seen: HashMap<&str, i32> = HashMap::new();
        let mut shown = Vec::new();
        for (h, at) in near.iter().flat_map(|&h| {
            exhibit_animals(g.world, h)
                .into_iter()
                .map(move |at| (h, at))
        }) {
            let Some(f) = fact(facts, at).map(|i| &facts[i]) else {
                continue;
            };
            if !(f.animal.as_ref()).is_some_and(|a| passes(a, rule[1], rule[3])) {
                continue;
            }
            let e = &g.world.zoo.entities[at];
            let Some(ty) = g
                .cat
                .find(&e.class, &bytes(&e.type_name), &bytes(&e.subtype))
            else {
                continue;
            };
            if home(g.world, g.cat, h, &Likes::of(ty)).is_some_and(|home| home != x.id) {
                continue;
            }
            let s = *seen
                .entry(e.type_name.as_str())
                .or_insert_with(|| suitability_in(g.world, g.cat, x.id, &e.type_name));
            shown.push(i64::from(s));
        }
        mean(&shown).is_some_and(|a| a >= i64::from(value))
    });
    // Whatever `arga` says, one exhibit has to be counted.
    if good.count() as i64 >= i64::from(rule[2]).max(1) {
        value
    } else {
        0
    }
}

/// Rule 16: the tanks whose wall height compares with `arga` as `ruleb` says.
fn tanks(g: &Game, rule: &[i32; 4]) -> i32 {
    let heights = (g.world.exhibits().list().iter()).filter_map(|x| x.tank.as_ref());
    let test = |h: i32| match rule[1] {
        0 => h <= rule[2],
        1 => h >= rule[2],
        2 => h == rule[2],
        _ => false,
    };
    heights.filter(|t| test(t.steps().0)).count() as i32
}

/// The chop store (scenarios 6.2 point 7, 6.4): truncated toward 0 into a 64-bit integer of which
/// the low 32 bits are returned; outside the 64-bit range, and NaN, it gives 0.
fn chop(v: f32) -> i32 {
    let t = v.trunc();
    let limit = 2.0f32.powi(63);
    if (-limit..limit).contains(&t) {
        t as i64 as i32
    } else {
        0
    }
}

/// Rule 0: a figure of the accounts, truncated.
fn account(m: &Money, rule: &[i32; 4]) -> i32 {
    let Some(c) = usize::try_from(rule[1]).ok().filter(|&c| c < CATEGORIES) else {
        return 0;
    };
    let month = (m.month as usize).clamp(1, MONTHS) - 1;
    let year = (m.year as usize).min(YEARS - 1);
    let figure = match rule[2] {
        0 => m.monthly[c][month],
        1 => m.yearly[c][year],
        2 => m.total[c],
        _ => 0.0,
    };
    figure as i32
}

/// Rule 1: a figure of the zoo status, 0 before month `arga`.
fn status(env: &Env, g: &Game, rule: &[i32; 4], gui: &Gui) -> i32 {
    if rule[2] > env.total_months() {
        return 0;
    }
    let (s, sums) = (g.status, &g.status.sums);
    let rating = |average: i32| whole((i64::from(average) + 100) * 100 / 200);
    match rule[1] {
        0 => rating(sums.animal_average()),
        1 => rating(sums.guest_average()),
        2 => s.rating,
        3 => sums.guests,
        4 => sums.animals,
        5 => sums.sick,
        6 => sums.species,
        7 => chop(g.money.cash),
        // The awards held, whether or not they have a definition (`awards.md` 4.3), and those a
        // goal earlier in this pass has just given.
        11 => {
            let mut all: BTreeSet<i32> = g.world.zoo.awards.iter().copied().collect();
            all.extend(gui.given());
            i32::try_from(all.len()).unwrap_or(i32::MAX)
        }
        _ => 0,
    }
}

/// Rule 13: the number of listed research ids that are complete (scenarios 6.1); an id listed twice
/// counts twice. Without a research tree none is.
pub(super) fn research(ids: &[i32], env: &Env) -> i32 {
    let tree = env.game.and_then(|g| g.research);
    let fixes = env.game.is_some_and(|g| g.world.fixes);
    let done = ids
        .iter()
        .filter(|&&id| tree.is_some_and(|t| t.id_complete(id, fixes)));
    done.count() as i32
}

/// Rule 15: the show figure `ruleb` of every show info (or of the species `arga`'s records),
/// summed in single precision and truncated toward 0 (scenarios 6.2).
fn shows(g: &Game, rule: &[i32; 4]) -> i32 {
    let mut infos: Vec<_> = g.world.zoo.shows.infos.iter().flatten().collect();
    infos.sort_by_key(|i| i.id);
    let money = |bits: u32| f32::from_bits(bits);
    let mut sum = 0.0f32;
    for i in infos {
        let b = rule[1];
        let term = if rule[2] <= 0 {
            match b {
                0 => money(i.receipts[1]),
                1 => money(i.receipts[2]),
                2 => money(i.receipts[1]) - money(i.upkeep[1]),
                3 => money(i.receipts[2]) - money(i.upkeep[2]),
                4 => i.attendance[2] as i32 as f32,
                _ => continue,
            }
        } else {
            // A plain find: it makes no record.
            let Some(r) = i.record(rule[2] as u32) else {
                continue;
            };
            let scripted = i.records.iter().filter(|r| !matches!(r.script, 0 | 0xffff));
            let n = scripted.count().max(1) as f32;
            match b {
                0 => money(r.receipts[1]),
                1 => money(r.receipts[2]),
                2 => money(r.receipts[1]) - money(i.upkeep[1]) / n,
                3 => money(r.receipts[2]) - money(i.upkeep[2]) / n,
                4 => r.attendance[2] as i32 as f32,
                _ => continue,
            }
        };
        sum += term;
    }
    chop(sum)
}

/// The value a rule reads: `rule` is `rulea`, `ruleb`, `arga`, `argb`; `value` the goal's own;
/// `states` the reported state of each goal of the list; `value` is also what the interface rules
/// answer when they hold.
pub(super) fn eval(rule: &[i32; 4], value: i32, env: &Env, states: &[u8], gui: &Gui) -> i32 {
    match rule[0] {
        7 => match rule[1] {
            0 => env.month,
            1 => env.year,
            2 => env.total_months(),
            _ => 0,
        },
        9 => states.iter().filter(|&&s| i32::from(s) == rule[1]).count() as i32,
        // The element `arga` is shown (`ruleb` 0) or was pressed since the last question (any other
        // `ruleb`).
        10 => {
            let hit = if rule[1] == 0 {
                gui.shown(rule[2])
            } else {
                gui.take_press(rule[2]).is_some()
            };
            if hit { value } else { 0 }
        }
        // A list box that was pressed: the row (`ruleb` 0), or 1 if the row's text is the string
        // `argb`; -2 for the rest.
        11 => {
            let text = (rule[1] != 0).then(|| gui.text(rule[3]));
            let row = gui.take_press(rule[2]).and_then(|p| p.row);
            match (row, text) {
                (Some((row, _)), None) => i32::try_from(row).unwrap_or(i32::MAX),
                (Some((_, shown)), Some(text)) if shown == text => 1,
                _ => -2,
            }
        }
        99 => rule[2],
        _ => {
            let Some(g) = env.game else { return 0 };
            match rule[0] {
                0 => account(g.money, rule),
                1 => status(env, &g, rule, gui),
                2 => {
                    let (id, sub) = (rule[2], rule[3]);
                    let by_name = |f: &Fact| f.name_id == id;
                    let by_sub = |f: &Fact| f.subtype == Some(sub);
                    let keep: &dyn Fn(&Fact) -> bool = match rule[1] {
                        0 => &by_name,
                        1 => &by_sub,
                        2 => &|f| by_name(f) && by_sub(f),
                        3 => &|f| by_name(f) || by_sub(f),
                        _ => &|_| false,
                    };
                    facts(env, &g).iter().filter(|f| keep(f)).count() as i32
                }
                3 => exhibit_count(env, &g, rule[1]),
                4 => animals(env, &g, rule),
                5 => all_suit(env, &g, rule, value),
                6 => some_suit(env, &g, rule, value),
                15 => shows(&g, rule),
                16 => tanks(&g, rule),
                _ => 0,
            }
        }
    }
}

#[cfg(test)]
mod tests;
