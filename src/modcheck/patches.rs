//! The check of the patches of the mods (`<path>.patch`, see `vfs/patches.rs`).

use std::collections::{BTreeMap, BTreeSet};

use super::{Finding, Idle, Report};
use crate::config::Config;
use crate::vfs::{Vfs, patch_target, patchable};

/// The patches of the mods `alone` (their files are `files`) that change nothing, what they
/// add to a file, and the keys that two of them give different values. `base` is the game alone,
/// `with` the game with all the mods.
pub(super) fn check(
    (base, with): (&Vfs, &Vfs),
    alone: &[Vfs],
    files: &[BTreeSet<String>],
    names: &dyn Fn(&[usize]) -> Vec<String>,
    report: &mut Report,
) {
    let mut by_target: BTreeMap<&str, Vec<(usize, Config)>> = BTreeMap::new();
    let mut idle: BTreeMap<(usize, Idle), Vec<String>> = BTreeMap::new();
    for (i, held) in files.iter().enumerate() {
        for name in held {
            let Some(target) = patch_target(name) else {
                continue;
            };
            let why = if !patchable(target) {
                Idle::Kind
            } else if with.which(target).is_ok_and(|copies| copies.is_empty()) {
                Idle::NoFile
            } else {
                // One that cannot be read is among the damaged files.
                let bytes = alone[i].read(name).ok();
                match bytes.and_then(|bytes| Config::parse(&bytes).ok()) {
                    Some(config) if config.is_empty() => Idle::NoSection,
                    Some(config) => {
                        by_target.entry(target).or_default().push((i, config));
                        continue;
                    }
                    None => continue,
                }
            };
            idle.entry((i, why)).or_default().push(name.clone());
        }
    }
    for ((i, why), files) in idle {
        let name = names(&[i]).remove(0);
        report
            .findings
            .push(Finding::IdlePatch { name, why, files });
    }
    let mut new: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let mut same: BTreeMap<Vec<usize>, Vec<String>> = BTreeMap::new();
    for (target, patches) in by_target {
        // The file without its patches: the copy of the first mod that holds it, else the game's.
        let holder = files.iter().position(|held| held.contains(target));
        let old = holder.map_or(base, |i| &alone[i]).read(target).ok();
        if let Some(old) = old.and_then(|bytes| Config::parse(&bytes).ok()) {
            for (i, patch) in &patches {
                let found = added(target, patch, &old);
                if !found.is_empty() {
                    new.entry(*i).or_default().extend(found);
                }
            }
        }
        for (section, key, mods) in differing(&patches) {
            let [section, key] = [section, key].map(String::from_utf8_lossy);
            let key = format!("{target} [{section}] {key}");
            same.entry(mods).or_default().push(key);
        }
    }
    for (i, keys) in new {
        let name = names(&[i]).remove(0);
        report.findings.push(Finding::NewKeys { name, keys });
    }
    for (ixs, keys) in same {
        let mods = names(&ixs);
        report.findings.push(Finding::SameKey { mods, keys });
    }
}

/// The sections and keys of `patch` that the file `target`, which holds `old`, does not have.
fn added(target: &str, patch: &Config, old: &Config) -> Vec<String> {
    let mut out = Vec::new();
    for (section, keys) in patch.sections() {
        let at = format!("{target} [{}]", String::from_utf8_lossy(section));
        let Some(own) = old.section(section) else {
            out.push(at);
            continue;
        };
        // A patch of a list of bare words, such as `[Member]`, can only mean to add one.
        if own.keys().all(|key| own.get_all(key).is_empty()) {
            continue;
        }
        let lost = keys.keys().filter(|key| !own.has(key));
        out.extend(lost.map(|key| format!("{at} {}", String::from_utf8_lossy(key))));
    }
    out
}

/// The keys that a patch gives other values than the first patch (the one that wins) that names
/// them: the section, the key, and the mods, the winner first.
fn differing(patches: &[(usize, Config)]) -> Vec<(&[u8], &[u8], Vec<usize>)> {
    let mut first = BTreeMap::new();
    for (i, config) in patches {
        for (section, keys) in config.sections() {
            for key in keys.keys() {
                let values = keys.get_all(key);
                let (won, mods) = (first.entry((section, key))).or_insert((values, vec![*i]));
                if *won != values {
                    mods.push(*i);
                }
            }
        }
    }
    let first = first.into_iter().filter(|(_, (_, mods))| mods.len() > 1);
    first.map(|((s, k), (_, mods))| (s, k, mods)).collect()
}
