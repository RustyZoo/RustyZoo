//! A check of the mods that are on: what is wrong in them and what clashes between them, each as
//! a typed [`Finding`] (the `check-mods` command prints them, the Mods page can show them).
//!
//! It refuses and changes nothing, and reports only what the mods cause: what the game alone
//! already shows (a shipped definition that lacks a picture) is not listed. A mod that replaces a
//! file of the game is normal, so it is only counted.
//!
//! Each mod is looked at alone ([`Vfs::of_mod`]) to know what it adds and holds, then all of them
//! together as the game uses them, to know what wins.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::anim::AnimSet;
use crate::build::icons;
use crate::config::Config;
use crate::entity::{Catalogue, EntityType, is_of_class, is_registry, who};
use crate::mods::Mod;
use crate::scenario::extra_pattern;
use crate::strings::{StringTables, is_user_id};
use crate::vfs::{Vfs, check_archive, normalise};

/// The longest path of a picture the original takes (entity-types 9.2, `mods` 18).
const MAX_PICTURE_PATH: usize = 63;

/// Files that mods carry along and the game never reads, so that two mods holding the same one
/// clash with nothing.
const NOT_GAME_FILES: [&str; 17] = [
    "txt", "doc", "docx", "rtf", "pdf", "htm", "html", "url", "nfo", "db", "md", "jpg", "jpeg",
    "png", "ds_store", "lnk", "dll",
];

/// The files the game reads as definitions: the first copy replaces every other, nothing merges.
const DEFINITIONS: [&str; 9] = [
    ".ai", ".cfg", ".ani", ".scn", ".lyt", ".uca", ".ucb", ".ucs", ".ini",
];

/// What a mod holds, for the line each mod gets.
#[derive(Debug, PartialEq, Eq)]
pub struct ModSummary {
    pub name: String,
    pub files: usize,
    /// How many of its files have the name of a file of the game.
    pub replaces: usize,
}

/// What kind of file two mods share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Clash {
    /// A registry: the other mod's types do not exist.
    Registry,
    /// A definition or other configuration file: the other mod's version is not used.
    Definition,
    /// Any other file: pictures, sounds.
    Other,
}

/// What is wrong with a definition file of a mod.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Problem {
    /// No animation section: the original crashes when the object is made.
    NoAnimation { who: String },
    /// No icon, for a type a panel lists: the original crashes when the tab opens.
    NoIcon { who: String },
    MissingPictures { count: usize, first: String },
    /// Behaviour calls of an operation nobody knows: they fail when they run.
    UnknownOperations { count: usize, first: String },
    /// Rows of an ambient table that name a behaviour set that is not there.
    MissingSets { count: usize, first: String },
    /// Picture paths over [`MAX_PICTURE_PATH`] characters, which break the 2001 game only.
    LongPaths { count: usize, first: String },
}

impl Problem {
    /// Which kind of problem, so that the same kind is not listed twice for one file.
    fn kind(&self) -> u8 {
        match self {
            Problem::NoAnimation { .. } => 0,
            Problem::NoIcon { .. } => 1,
            Problem::MissingPictures { .. } => 2,
            Problem::UnknownOperations { .. } => 3,
            Problem::MissingSets { .. } => 4,
            Problem::LongPaths { .. } => 5,
        }
    }
}

/// One thing the check found. Mods are named as the Mods page shows them.
#[derive(Debug, PartialEq, Eq)]
pub enum Finding {
    /// The mod cannot be used and is left out.
    Unusable { name: String, why: String },
    /// Files in two or more mods, the first mod's version winning.
    SameFile {
        mods: Vec<String>,
        clash: Clash,
        files: Vec<String>,
    },
    /// Added types with the same three names: only the first is used.
    SameType { mods: Vec<String>, types: Vec<String> },
    /// Added types that share one string number: they share a name (and a species).
    SameId { mods: Vec<String>, types: Vec<String> },
    /// Added things whose name is in no language library.
    NoName { name: String, ids: Vec<i32> },
    Broken {
        name: String,
        file: String,
        problem: Problem,
    },
    /// A goal file that sorts before goal files of the game: the goal states of saved zoos shift.
    GoalOrder {
        name: String,
        file: String,
        after: usize,
    },
}

impl Finding {
    /// Whether the mod itself is broken, not only in conflict or odd.
    pub fn is_error(&self) -> bool {
        match self {
            Finding::Unusable { .. } => true,
            Finding::Broken { problem, .. } => !matches!(problem, Problem::LongPaths { .. }),
            _ => false,
        }
    }
}

/// The result of [`check`].
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub mods: Vec<ModSummary>,
    pub findings: Vec<Finding>,
}

/// What the check does to `mods` (the ones that are on, in order, as `mods::list` gives them):
/// `base` is the game alone, `with` the game with those mods.
pub fn check(base: &Vfs, with: &Vfs, mods: &[Mod]) -> Result<Report, String> {
    let mods: Vec<&Mod> = mods.iter().filter(|m| m.on).collect();
    let shown: Vec<String> = mods.iter().map(|m| m.shown().to_string()).collect();
    let names = |ixs: &[usize]| ixs.iter().map(|&i| shown[i].clone()).collect::<Vec<_>>();
    let base_names: BTreeSet<String> = base.list(None).into_iter().collect();
    let mut report = Report::default();

    // What each mod holds alone.
    let (mut alone, mut files) = (Vec::new(), Vec::new());
    for (m, name) in mods.iter().zip(&shown) {
        let used = m.folder || with.mods().contains(&m.name);
        if !used {
            let why = check_archive(&m.path).err().map(|u| u.why);
            report.findings.push(Finding::Unusable {
                name: name.clone(),
                why: why.unwrap_or_else(|| "it cannot be used".into()),
            });
        }
        let vfs = Vfs::of_mod(&m.path);
        let held: BTreeSet<String> = (vfs.list(None).into_iter())
            .filter(|n| used && !NOT_GAME_FILES.contains(&n.rsplit('.').next().unwrap_or("")))
            .collect();
        report.mods.push(ModSummary {
            name: name.clone(),
            files: held.len(),
            replaces: held.iter().filter(|n| base_names.contains(*n)).count(),
        });
        alone.push(vfs);
        files.push(held);
    }
    // The first mod that holds a name is the one the game reads it from.
    let file_owner = |name: &str| files.iter().position(|held| held.contains(name));

    same_files(&files, &names, &mut report);

    // The types: what each mod adds, and what the game makes of them all.
    let (base_cat, cat) = (
        Catalogue::load(base).map_err(|e| e.to_string())?,
        Catalogue::load(with).map_err(|e| e.to_string())?,
    );
    let key = |ty: &EntityType| who(ty.class, &ty.type_name, &ty.subtype);
    let known: BTreeSet<String> = base_cat.types.iter().map(key).collect();
    let mut added: Vec<BTreeSet<String>> = Vec::new();
    let mut twice: BTreeMap<Vec<usize>, Vec<String>> = BTreeMap::new();
    for (i, vfs) in alone.iter().enumerate() {
        let own = Catalogue::load(vfs).map_err(|e| e.to_string())?;
        added.push(own.types.iter().map(key).filter(|k| !known.contains(k)).collect());
        // Listed again in a registry of the same mod, with another file.
        let again = own.repeated.iter().filter(|k| !known.contains(*k));
        again.for_each(|k| twice.entry(vec![i]).or_default().push(k.clone()));
    }
    let mut by_type: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, set) in added.iter().enumerate() {
        set.iter().for_each(|k| by_type.entry(k).or_default().push(i));
    }
    for (k, ixs) in by_type.into_iter().filter(|(_, ixs)| ixs.len() > 1) {
        twice.entry(ixs).or_default().push(k.to_string());
    }
    for (ixs, types) in twice {
        let mods = names(&ixs);
        report.findings.push(Finding::SameType { mods, types });
    }

    // Who made a type: the mod that holds its definition file, else the first that adds it.
    let owner = |ty: &EntityType| {
        let held = ty.file.as_deref().and_then(file_owner);
        held.or_else(|| added.iter().position(|set| set.contains(&key(ty))))
    };
    same_ids(&cat, &added, &key, &names, &mut report);
    no_names(with, &cat, &owner, &shown, &mut report);

    // Definition files that a mod supplies, minus what the game's own version of the file shows.
    let mut old = BTreeSet::new();
    let mut seen = BTreeMap::new();
    for ty in &base_cat.types {
        if ty.file.as_deref().and_then(file_owner).is_some() {
            for p in problems(base, &base_cat, ty, &mut seen) {
                old.insert((key(ty), p.kind()));
            }
        }
    }
    let mut found: BTreeMap<(usize, String), BTreeMap<_, Problem>> = BTreeMap::new();
    let mut seen = BTreeMap::new();
    for ty in &cat.types {
        let Some((file, i)) = (ty.file.as_deref()).and_then(|f| Some((f, file_owner(f)?))) else {
            continue;
        };
        for p in problems(with, &cat, ty, &mut seen) {
            let kind = p.kind();
            if !old.contains(&(key(ty), kind)) {
                found.entry((i, file.to_string())).or_default().entry(kind).or_insert(p);
            }
        }
    }
    for ((i, file), found) in found {
        for problem in found.into_values() {
            let (name, file) = (shown[i].clone(), file.clone());
            report.findings.push(Finding::Broken { name, file, problem });
        }
    }

    goal_order(base, &base_names, &files, &shown, &mut report);
    Ok(report)
}

/// Files that two or more mods hold, grouped by the mods and the kind of file.
fn same_files(
    files: &[BTreeSet<String>],
    names: &dyn Fn(&[usize]) -> Vec<String>,
    report: &mut Report,
) {
    let mut owners: BTreeMap<&String, Vec<usize>> = BTreeMap::new();
    for (i, held) in files.iter().enumerate() {
        held.iter().for_each(|n| owners.entry(n).or_default().push(i));
    }
    let mut groups: BTreeMap<(Vec<usize>, Clash), Vec<String>> = BTreeMap::new();
    for (name, ixs) in owners.into_iter().filter(|(_, ixs)| ixs.len() > 1) {
        let clash = match name {
            n if is_registry(n) => Clash::Registry,
            n if DEFINITIONS.iter().any(|e| n.ends_with(e)) => Clash::Definition,
            _ => Clash::Other,
        };
        groups.entry((ixs, clash)).or_default().push(name.clone());
    }
    for ((ixs, clash), files) in groups {
        let mods = names(&ixs);
        report.findings.push(Finding::SameFile { mods, clash, files });
    }
}

/// Added types of different species or kinds that carry one string number.
fn same_ids(
    cat: &Catalogue,
    added: &[BTreeSet<String>],
    key: &dyn Fn(&EntityType) -> String,
    names: &dyn Fn(&[usize]) -> Vec<String>,
    report: &mut Report,
) {
    let mut by_id: BTreeMap<i32, Vec<(&EntityType, usize)>> = BTreeMap::new();
    for ty in &cat.types {
        let adder = added.iter().position(|set| set.contains(&key(ty)));
        if let Some(i) = adder.filter(|_| ty.name_id != 0 && !is_user_id(ty.name_id)) {
            by_id.entry(ty.name_id).or_default().push((ty, i));
        }
    }
    let mut groups: BTreeMap<Vec<usize>, Vec<String>> = BTreeMap::new();
    for (id, types) in by_id {
        let species = |t: &EntityType| (t.class, t.type_name.clone());
        let Some(other) = types.iter().find(|(t, _)| species(t) != species(types[0].0)) else {
            continue;
        };
        let mut ixs: Vec<usize> = types.iter().map(|t| t.1).collect();
        ixs.dedup();
        let (a, b) = (key(types[0].0), key(other.0));
        groups.entry(ixs).or_default().push(format!("{a} and {b} ({id})"));
    }
    for (ixs, types) in groups {
        let mods = names(&ixs);
        report.findings.push(Finding::SameId { mods, types });
    }
}

/// Types of a mod whose name is in no language library: a mod folder needs its own `lang*.dll`.
fn no_names(
    with: &Vfs,
    cat: &Catalogue,
    owner: &dyn Fn(&EntityType) -> Option<usize>,
    shown: &[String],
    report: &mut Report,
) {
    let Ok(tables) = StringTables::of(with) else {
        return;
    };
    let mut ids: BTreeMap<usize, BTreeSet<i32>> = BTreeMap::new();
    for ty in &cat.types {
        let id = ty.name_id;
        if id > 0 && !is_user_id(id) && tables.string(id as u32).is_empty() {
            if let Some(i) = owner(ty) {
                ids.entry(i).or_default().insert(id);
            }
        }
    }
    for (i, ids) in ids {
        let name = shown[i].clone();
        report.findings.push(Finding::NoName { name, ids: ids.into_iter().collect() });
    }
}

/// What is wrong with the definition of `ty` (`mods` 16.2, 18 point 2). `seen` remembers which
/// pictures were looked at.
fn problems(
    vfs: &Vfs,
    cat: &Catalogue,
    ty: &EntityType,
    seen: &mut BTreeMap<String, bool>,
) -> Vec<Problem> {
    let (mut out, name) = (Vec::new(), who(ty.class, &ty.type_name, &ty.subtype));
    let animations = ty.animations();
    // Units start from their behaviours; every other class from its first animation.
    if animations.is_empty() && !is_of_class(ty.class, "unit") {
        out.push(Problem::NoAnimation { who: name.clone() });
    }
    let listed = (ty.config.as_deref())
        .and_then(|c| c.section("Member"))
        .is_some_and(|m| m.keys().next().is_some());
    let icons = icons(ty);
    if icons.is_empty() && listed {
        out.push(Problem::NoIcon { who: name });
    }
    let (mut missing, mut long) = (Vec::new(), Vec::new());
    let icon = icons.iter().map(|i| normalise(&format!("{i}.ani")));
    let own = animations.iter().filter_map(|a| a.member.clone());
    for member in own.clone().chain(icon.filter(|_| listed)) {
        let usable = *seen.entry(member.clone()).or_insert_with(|| picture_usable(vfs, &member));
        if !usable {
            missing.push(member);
        }
    }
    long.extend(own.filter(|m| m.chars().count() > MAX_PICTURE_PATH));
    let first = |v: &[String]| v.first().cloned().unwrap_or_default();
    if !missing.is_empty() {
        out.push(Problem::MissingPictures { count: missing.len(), first: first(&missing) });
    }
    if !long.is_empty() {
        out.push(Problem::LongPaths { count: long.len(), first: first(&long) });
    }
    if let Some(b) = cat.behaviours(ty) {
        if let Some(e) = b.unknown.first() {
            let (count, first) = (b.unknown.len(), e.to_string());
            out.push(Problem::UnknownOperations { count, first });
        }
        let rows = (0..b.tables.len()).flat_map(|t| cat.ambient(ty, t));
        let lost: Vec<&str> = rows
            .filter(|r| cat.behaviour_set(ty, r.set.as_bytes()).is_none())
            .map(|r| r.set.as_str())
            .collect();
        if let Some(set) = lost.first() {
            let (count, first) = (lost.len(), set.to_string());
            out.push(Problem::MissingSets { count, first });
        }
    }
    out
}

/// Whether the `.ani` file `member` is there, can be read, and so are its sprite files.
fn picture_usable(vfs: &Vfs, member: &str) -> bool {
    AnimSet::load(vfs, member).is_ok_and(|set| set.files.iter().all(|f| vfs.contains(f)))
}

/// Goal files of mods that sort before goal files of the game (`mods` 14.2): the game lists the
/// files of each `extragoals` pattern in byte order and reads the goal states back by position.
fn goal_order(
    base: &Vfs,
    base_names: &BTreeSet<String>,
    files: &[BTreeSet<String>],
    shown: &[String],
    report: &mut Report,
) {
    let mut patterns: Vec<(String, String)> = Vec::new();
    for scenario in base.list(Some("*.scn")) {
        let config = base.read(&scenario).ok().and_then(|b| Config::parse(&b).ok());
        let values = config.as_ref().and_then(|c| c.section("start"));
        for value in values.map_or(&[][..], |s| s.get_all("extragoals")) {
            let value = String::from_utf8_lossy(value);
            if let Some((prefix, suffix)) = extra_pattern(&value) {
                let pattern = (normalise(prefix), normalise(suffix));
                if !patterns.contains(&pattern) {
                    patterns.push(pattern);
                }
            }
        }
    }
    let lists: Vec<Vec<String>> = (patterns.iter())
        .map(|(prefix, suffix)| base.listed(prefix, suffix))
        .collect();
    for (held, name) in files.iter().zip(shown) {
        for file in held.iter().filter(|n| !base_names.contains(*n)) {
            let Some(at) = (patterns.iter()).position(|(p, s)| file.starts_with(p) && file.ends_with(s))
            else {
                continue;
            };
            let later = lists[at + 1..].iter().map(Vec::len).sum::<usize>();
            let after = lists[at].iter().filter(|n| *n > file).count() + later;
            if after > 0 {
                let (name, file) = (name.clone(), file.clone());
                report.findings.push(Finding::GoalOrder { name, file, after });
            }
        }
    }
}

/// `a`, `a and b`, `a, b and c`.
fn join(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

/// The first three of `items`, and how many more there are.
fn some(items: &[String]) -> String {
    let mut text = items.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
    if items.len() > 3 {
        text += &format!(" and {} more", items.len() - 3);
    }
    text
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Finding::Unusable { name, why } => write!(f, "{name}: left out, it cannot be used: {why}"),
            Finding::SameFile { mods, clash, files } => {
                let (first, all) = (&mods[0], join(mods));
                let n = files.len();
                let list = some(files);
                match clash {
                    Clash::Registry => write!(
                        f,
                        "{all} both have the registry {list}: only {first}'s is used, so the types of the other mods do not exist"
                    ),
                    Clash::Definition => write!(
                        f,
                        "{all} both have {n} definition files ({list}): only {first}'s versions are used, the other mods' versions are not used"
                    ),
                    Clash::Other => {
                        write!(f, "{all} both have {n} files ({list}): {first}'s are used")
                    }
                }
            }
            Finding::SameType { mods, types } => write!(
                f,
                "{}: {} added types have the same class, type and subtype names as another ({}): only the first is used",
                join(mods),
                types.len(),
                some(types)
            ),
            Finding::SameId { mods, types } => write!(
                f,
                "{}: {} added types share a string number ({}): they show one name, and animals count as one species",
                join(mods),
                types.len(),
                some(types)
            ),
            Finding::NoName { name, ids } => {
                let ids: Vec<String> = ids.iter().map(i32::to_string).collect();
                write!(
                    f,
                    "{name}: {} string numbers of added things are in no language library ({}): they have no name, the lang*.dll of the mod is missing (an archive cannot hold one, use a folder)",
                    ids.len(),
                    some(&ids)
                )
            }
            Finding::Broken { name, file, problem } => write!(f, "{name}: {file}: {problem}"),
            Finding::GoalOrder { name, file, after } => write!(
                f,
                "{name}: the goal file {file} sorts before {after} goal files of the game: zoos saved before get the wrong goal states (unlocks early, awards marked done)"
            ),
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::NoAnimation { who } => write!(
                f,
                "{who} has no animation section: the original game crashes when it is placed"
            ),
            Problem::NoIcon { who } => write!(
                f,
                "{who} has no icon but a panel lists it: the original game crashes when the tab opens"
            ),
            Problem::MissingPictures { count, first } => {
                write!(f, "{count} pictures are missing or unusable, first {first}: the object is not drawn")
            }
            Problem::UnknownOperations { count, first } => {
                write!(f, "{count} behaviour calls with an unknown operation, first {first}: they fail when they run")
            }
            Problem::MissingSets { count, first } => write!(
                f,
                "{count} ambient rows name a behaviour set that does not exist, first {first}"
            ),
            Problem::LongPaths { count, first } => write!(
                f,
                "{count} picture paths over {MAX_PICTURE_PATH} characters, first {first}: the 2001 game crashes on them, this game does not"
            ),
        }
    }
}

#[cfg(test)]
mod tests;
