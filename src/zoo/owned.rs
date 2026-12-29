//! The mods a zoo uses, for the `MODS` section of a save (mods 26), and the mods a zoo read lacks.
//!
//! A mod is used when it owns a type of the zoo, a ground of its tiles, a goal file or the scenario
//! file: its copy of the definition file is the one the search serves and no folder of the game has
//! a file of that name. Nothing is looked at when no mod is on, and then a save costs nothing more
//! than before; with mods on, the types are those the entities have (one lookup for each different
//! definition file) and the ground is read from the tiles.

use std::collections::{HashMap, HashSet};

use super::{Extra, Goals, Zoo};
use crate::entity::Catalogue;
use crate::terrain;
use crate::vfs::{Vfs, normalise};

/// The mods that are on, and who owns a file among them.
pub(crate) struct Installed<'a> {
    /// The names of the mods as the Mods page shows them, in the order of use.
    pub names: &'a [String],
    /// The place in `names` of the mod that owns the file, if one does.
    pub owner: &'a dyn Fn(&str) -> Option<usize>,
}

/// The names of `listed` that are not in `now`, each once, in the order listed.
pub(crate) fn absent(listed: &[String], now: &[String]) -> Vec<String> {
    let mut seen: HashSet<&str> = now.iter().map(String::as_str).collect();
    let gone = listed.iter().filter(|n| seen.insert(n.as_str()));
    gone.cloned().collect()
}

/// Whether a tile of `zoo` has a ground no terrain type has. An install with no terrain type at
/// all has nothing to compare the tiles with.
pub(crate) fn ground_left(zoo: &Zoo, types: &[terrain::Type]) -> bool {
    let mut known = [false; 256];
    types.iter().for_each(|t| known[usize::from(t.kind)] = true);
    !types.is_empty() && zoo.tiles.iter().any(|t| !known[usize::from(t.terrain)])
}

/// The mods the zoo needs, then the names of the file that are not on and may still be needed
/// (mods 26 points 1 and 4), with the goals by name when the zoo has a scenario.
pub(crate) fn extra(
    zoo: &Zoo,
    cat: &Catalogue,
    types: &[terrain::Type],
    mods: &Installed,
    goals: Option<Goals>,
) -> Extra {
    let mut names: Vec<String> = Vec::new();
    if !mods.names.is_empty() {
        let mut on = vec![false; mods.names.len()];
        let mut mark = |file: &str| {
            if let Some(i) = (mods.owner)(file).filter(|&i| i < on.len()) {
                on[i] = true;
            }
        };
        let bytes = |s: &str| s.chars().map(|c| c as u8).collect::<Vec<u8>>();
        let mut used = vec![false; cat.types.len()];
        for e in &zoo.entities {
            let at = cat.position(&e.class, &bytes(&e.type_name), &bytes(&e.subtype));
            at.into_iter().for_each(|at| used[at] = true);
        }
        let mut asked: HashSet<&str> = HashSet::new();
        for file in (cat.types.iter().zip(&used))
            .filter_map(|(ty, used)| ty.file.as_deref().filter(|_| *used))
        {
            if asked.insert(file) {
                mark(file);
            }
        }
        let mut ground = [false; 256];
        zoo.tiles
            .iter()
            .for_each(|t| ground[usize::from(t.terrain)] = true);
        for ty in types.iter().filter(|t| ground[usize::from(t.kind)]) {
            if asked.insert(&ty.file) {
                mark(&ty.file);
            }
        }
        for file in goals.iter().flat_map(|g| &g.files) {
            if asked.insert(file) {
                mark(file);
            }
        }
        let mut seen = HashSet::new();
        for (name, _) in mods.names.iter().zip(&on).filter(|(_, on)| **on) {
            if seen.insert(name.as_str()) {
                names.push(name.clone());
            }
        }
    }
    // A name the file lists that is not on stays while something of a missing mod is still in the
    // zoo: a kept record, a parked goal or a ground no type has.
    let gone = absent(&zoo.carried.mods, mods.names);
    let parked = goals.as_ref().is_some_and(|g| !g.parked.is_empty());
    if !gone.is_empty() && (!zoo.carried.keep.is_empty() || parked || ground_left(zoo, types)) {
        names.extend(gone);
    }
    Extra {
        mods: names,
        goals,
        keep: zoo.carried.keep.clone(),
    }
}

/// The mods of an install as a run with no window keeps them: it has no `Vfs` at a save, so who owns
/// each definition file of the catalogue and of the terrain is found once, when the run starts.
#[derive(Debug, Default)]
pub(crate) struct Owned {
    names: Vec<String>,
    /// The normalised files a mod owns, with the place of the mod in `names`.
    files: HashMap<String, usize>,
    types: Vec<terrain::Type>,
}

impl Owned {
    /// What `vfs` has: nothing is looked up when no mod is on.
    pub(crate) fn of(vfs: &Vfs, cat: &Catalogue, types: &[terrain::Type]) -> Owned {
        let names: Vec<String> = vfs.mod_names().map(str::to_string).collect();
        let mut files = HashMap::new();
        if !names.is_empty() {
            let known = cat.types.iter().filter_map(|ty| ty.file.as_deref());
            for file in known.chain(types.iter().map(|t| t.file.as_str())) {
                let key = normalise(file);
                if !files.contains_key(&key)
                    && let Some(i) = vfs.mod_owner(file)
                {
                    files.insert(key, i);
                }
            }
        }
        Owned {
            names,
            files,
            types: types.to_vec(),
        }
    }

    /// What a save of `zoo` adds, without goals (a run has no scenario).
    pub(crate) fn extra(&self, zoo: &Zoo, cat: &Catalogue) -> Extra {
        let owner = |file: &str| self.files.get(&normalise(file)).copied();
        let mods = Installed {
            names: &self.names,
            owner: &owner,
        };
        extra(zoo, cat, &self.types, &mods, None)
    }
}

#[cfg(test)]
mod tests;
