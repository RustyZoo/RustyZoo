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
use crate::strings::{StringTables, is_user_id};
use crate::vfs::{
    Vfs, check_archive, is_archive, is_macos_note, is_streamed, normalise, patch_target,
};
pub use hints::Hint;

/// The longest path of a picture the original takes (entity-types 9.2, `mods` 18).
const MAX_PICTURE_PATH: usize = 63;

/// Files that mods carry along and the game never reads, so that two mods holding the same one
/// clash with nothing.
const NOT_GAME_FILES: [&str; 23] = [
    "txt", "doc", "docx", "rtf", "pdf", "htm", "html", "url", "nfo", "db", "md", "jpg", "jpeg",
    "png", "ds_store", "lnk", "dll", "toml", "json", "xml", "log", "bak", "tmp",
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
    /// How many of its files are patches, which change some keys of a file.
    pub patches: usize,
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

/// Why a patch changes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Idle {
    /// Neither the game nor a mod that is on has the file it patches.
    NoFile,
    /// It holds no section.
    NoSection,
    /// The file it patches is not one that is read by sections and keys.
    Kind,
}

/// What is wrong with a definition file of a mod.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Problem {
    /// No animation section: the original crashes when the object is made.
    NoAnimation { who: String },
    /// No icon, for a type a panel lists: the original crashes when the tab opens.
    NoIcon { who: String },
    MissingPictures {
        count: usize,
        first: String,
        /// Whether these are all the pictures of the type: nothing of it is ever drawn.
        all: bool,
    },
    /// Behaviour calls of an operation nobody knows: they fail when they run.
    UnknownOperations { count: usize, first: String },
    /// Rows of an ambient table that name a behaviour set that is not there.
    MissingSets { count: usize, first: String },
    /// Picture paths over [`MAX_PICTURE_PATH`] characters, which break the 2001 game only.
    LongPaths { count: usize, first: String },
    /// A mistake that only the maker of the mod can see to.
    Hint(Hint),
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
            Problem::Hint(hint) => 6 + hint.kind(),
        }
    }
}

/// One thing the check found. Mods are named by the `name` given to [`check`].
#[derive(Debug, PartialEq, Eq)]
pub enum Finding {
    /// The mod cannot be used and is left out.
    Unusable { name: String, why: String },
    /// Archives or definition files of the mod that cannot be read, and why the first cannot.
    Damaged {
        name: String,
        files: Vec<String>,
        why: String,
    },
    /// The mod holds no file that the game reads.
    Empty { name: String },
    /// Files in two or more mods, the first mod's version winning.
    SameFile {
        mods: Vec<String>,
        clash: Clash,
        files: Vec<String>,
    },
    /// Keys that the patches of two or more mods give different values, the first mod's winning.
    /// Each key is `<file> [<section>] <key>`.
    SameKey {
        mods: Vec<String>,
        keys: Vec<String>,
    },
    /// Patches that change nothing.
    IdlePatch {
        name: String,
        why: Idle,
        files: Vec<String>,
    },
    /// Sections (`<file> [<section>]`) and keys (`<file> [<section>] <key>`) of patches that the
    /// file they change does not have: they are added, which may be a slip.
    NewKeys { name: String, keys: Vec<String> },
    /// An archive of the mod written in streaming mode (a Mac's ZIP file): this game reads it, the
    /// 2001 game cannot.
    Streamed { name: String },
    /// Files with `.txt` after an ending that the game reads.
    TextEnding { name: String, files: Vec<String> },
    /// Added types with the same three names: only the first is used.
    SameType {
        mods: Vec<String>,
        types: Vec<String>,
    },
    /// Added types that share one string number: they share a name (and a species).
    SameId {
        mods: Vec<String>,
        types: Vec<String>,
    },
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
        /// How many scenarios of the game list goal files after it.
        scenarios: usize,
    },
}

impl Finding {
    /// Whether the mod itself is broken (it cannot be used, the original crashes on it, a call
    /// fails), not only in conflict or odd.
    pub fn is_error(&self) -> bool {
        match self {
            Finding::Unusable { .. } | Finding::Damaged { .. } => true,
            Finding::Broken { problem, .. } => matches!(
                problem,
                Problem::NoAnimation { .. }
                    | Problem::NoIcon { .. }
                    | Problem::UnknownOperations { .. }
            ),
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
/// `base` is the game alone, `with` the game with those mods, `name` how the report names a mod.
pub fn check(
    base: &Vfs,
    with: &Vfs,
    mods: &[Mod],
    name: fn(&Mod) -> &str,
) -> Result<Report, String> {
    let mods: Vec<&Mod> = mods.iter().filter(|m| m.on).collect();
    let shown: Vec<String> = mods.iter().map(|m| name(m).to_string()).collect();
    let names = |ixs: &[usize]| ixs.iter().map(|&i| shown[i].clone()).collect::<Vec<_>>();
    let base_names: BTreeSet<String> = base.list(None).into_iter().collect();
    let mut report = Report::default();

    // What each mod holds alone.
    let (mut alone, mut files) = (Vec::new(), Vec::new());
    let mut unread: BTreeSet<(usize, String)> = BTreeSet::new();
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
        let all = vfs.list(None);
        let held: BTreeSet<String> = (all.iter())
            .filter(|n| !NOT_GAME_FILES.contains(&n.rsplit('.').next().unwrap_or("")))
            .cloned()
            .collect();
        report.mods.push(ModSummary {
            name: name.clone(),
            files: all.len(),
            replaces: held.iter().filter(|n| base_names.contains(*n)).count(),
            patches: held.iter().filter(|n| patch_target(n).is_some()).count(),
        });
        if used {
            let bad = damaged(m, &vfs, &held);
            // A language library is of use alone; an archive inside an archive is never opened.
            let of_use = |n: &String| n.ends_with(".dll") || (held.contains(n) && !is_archive(n));
            let (empty, name) = (!all.iter().any(of_use), name.clone());
            if let Some((_, why)) = bad.first() {
                let why = why.clone();
                let files: Vec<String> = bad.into_iter().map(|b| b.0).collect();
                unread.extend(files.iter().map(|f| (alone.len(), f.clone())));
                report.findings.push(match empty {
                    true => Finding::Unusable { name, why },
                    false => Finding::Damaged { name, files, why },
                });
            } else if empty {
                report.findings.push(Finding::Empty { name });
            }
        }
        if mod_archives(m).iter().any(|(_, path)| is_streamed(path)) {
            report
                .findings
                .push(Finding::Streamed { name: name.clone() });
        }
        let files_as_text = hints::text_endings(&all);
        if !files_as_text.is_empty() {
            let (name, files) = (name.clone(), files_as_text);
            report.findings.push(Finding::TextEnding { name, files });
        }
        alone.push(vfs);
        files.push(held);
    }
    // The first mod that holds a name is the one the game reads it from.
    let file_owner = |name: &str| files.iter().position(|held| held.contains(name));

    // The mod to blame for a definition: the one it comes from, else the first that patches it.
    let changed_by = |name: &str| file_owner(name).or_else(|| file_owner(&format!("{name}.patch")));

    let registries = same_files(&alone, &files, &names, &mut report);
    patches::check((base, with), &alone, &files, &names, &mut report);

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
        added.push(
            own.types
                .iter()
                .map(key)
                .filter(|k| !known.contains(k))
                .collect(),
        );
        // Listed again in a registry of the same mod, with another file.
        let again = own.repeated.iter().filter(|k| !known.contains(*k));
        again.for_each(|k| twice.entry(vec![i]).or_default().push(k.clone()));
    }
    let mut by_type: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, set) in added.iter().enumerate() {
        set.iter()
            .for_each(|k| by_type.entry(k).or_default().push(i));
    }
    for (k, ixs) in by_type.into_iter().filter(|(_, ixs)| ixs.len() > 1) {
        twice.entry(ixs).or_default().push(k.to_string());
    }
    for (ixs, types) in twice {
        // Mods with a registry of the same name add the same types: that line says it all.
        if registries.iter().any(|r| ixs.iter().all(|i| r.contains(i))) && ixs.len() > 1 {
            continue;
        }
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
        if ty.file.as_deref().and_then(changed_by).is_some() {
            for p in problems(base, &base_cat, ty, &mut seen) {
                old.insert((key(ty), p.kind()));
            }
        }
    }
    let mut found: BTreeMap<(usize, String), BTreeMap<_, Problem>> = BTreeMap::new();
    let mut seen = BTreeMap::new();
    for ty in &cat.types {
        let Some((file, i)) = (ty.file.as_deref()).and_then(|f| Some((f, changed_by(f)?))) else {
            continue;
        };
        // A file that cannot be read is said to be so, not what it seems to lack.
        if unread.contains(&(i, file.to_string())) {
            continue;
        }
        for p in problems(with, &cat, ty, &mut seen) {
            let kind = p.kind();
            // What the game has already is not checked for the slips of its maker.
            let slip = matches!(p, Problem::Hint(_)) && known.contains(&key(ty));
            if !slip && !old.contains(&(key(ty), kind)) {
                found
                    .entry((i, file.to_string()))
                    .or_default()
                    .entry(kind)
                    .or_insert(p);
            }
        }
    }
    for ((i, file), found) in found {
        for problem in found.into_values() {
            let (name, file) = (shown[i].clone(), file.clone());
            report.findings.push(Finding::Broken {
                name,
                file,
                problem,
            });
        }
    }

    goal_order(base, &base_names, &files, &shown, &mut report);
    Ok(report)
}

/// The archives of the mod `m` that the game opens, each with its file name: the mod itself when it
/// is an archive, else those directly in its folder.
fn mod_archives(m: &Mod) -> Vec<(String, std::path::PathBuf)> {
    if !m.folder {
        return vec![(m.name.clone(), m.path.clone())];
    }
    let entries = std::fs::read_dir(&m.path).into_iter().flatten().flatten();
    let paths = entries.map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()));
    (paths.filter(|(name, path)| is_archive(name) && !is_macos_note(name) && path.is_file()))
        .collect()
}

/// What the mod `m` holds that cannot be read, each with why: the archives of a folder that the
/// game leaves out, then the definition files of `held` that the copy of the mod (`vfs`) gives no
/// text for.
fn damaged(m: &Mod, vfs: &Vfs, held: &BTreeSet<String>) -> Vec<(String, String)> {
    let mut bad: Vec<(String, String)> = mod_archives(m)
        .into_iter()
        .filter_map(|(name, path)| Some((name, check_archive(&path).err()?.why)))
        .collect();
    bad.sort();
    let read_by_keys = |n: &str| DEFINITIONS.iter().any(|e| n.ends_with(e));
    let definitions = (held.iter()).filter(|n| read_by_keys(patch_target(n).unwrap_or(n)));
    bad.extend(definitions.filter_map(|n| {
        let read = vfs.read(n).map_err(|e| e.to_string());
        let why = read.and_then(|b| Config::parse(&b).map_err(|e| e.to_string()));
        Some((n.clone(), why.err()?))
    }));
    bad
}

/// Files that two or more mods hold, grouped by the mods and the kind of file. Gives the groups of
/// mods that hold a registry of the same name, its bytes the same or not.
fn same_files(
    alone: &[Vfs],
    files: &[BTreeSet<String>],
    names: &dyn Fn(&[usize]) -> Vec<String>,
    report: &mut Report,
) -> Vec<Vec<usize>> {
    let mut owners: BTreeMap<&String, Vec<usize>> = BTreeMap::new();
    for (i, held) in files.iter().enumerate() {
        // The patches of one file are all used.
        (held.iter().filter(|n| patch_target(n).is_none()))
            .for_each(|n| owners.entry(n).or_default().push(i));
    }
    let mut groups: BTreeMap<(Vec<usize>, Clash), Vec<String>> = BTreeMap::new();
    let mut registries = BTreeSet::new();
    for (name, ixs) in owners.into_iter().filter(|(_, ixs)| ixs.len() > 1) {
        let clash = match name {
            n if is_registry(n) => Clash::Registry,
            n if DEFINITIONS.iter().any(|e| n.ends_with(e)) => Clash::Definition,
            _ => Clash::Other,
        };
        // The same bytes in every copy change nothing for the player.
        let copies: Vec<_> = ixs.iter().map(|&i| alone[i].read(name).ok()).collect();
        let same = copies[0].is_some() && copies.iter().all(|c| *c == copies[0]);
        if clash == Clash::Registry {
            registries.insert(ixs.clone());
        }
        if !same {
            groups.entry((ixs, clash)).or_default().push(name.clone());
        }
    }
    for ((ixs, clash), files) in groups {
        let mods = names(&ixs);
        report
            .findings
            .push(Finding::SameFile { mods, clash, files });
    }
    registries.into_iter().collect()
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
        let Some(other) = (types.iter()).find(|(t, _)| !same_kind(t, types[0].0)) else {
            continue;
        };
        let mut ixs: Vec<usize> = types.iter().map(|t| t.1).collect();
        ixs.dedup();
        let (a, b) = (key(types[0].0), key(other.0));
        groups
            .entry(ixs)
            .or_default()
            .push(format!("{a} and {b} ({id})"));
    }
    for (ixs, types) in groups {
        let mods = names(&ixs);
        report.findings.push(Finding::SameId { mods, types });
    }
}

/// Whether two types are of one kind of thing (one species, one fence), not only of the same
/// class: the classes that make one type of each registry key name the thing by its subtype.
fn same_kind(a: &EntityType, b: &EntityType) -> bool {
    let by_type = |t: &EntityType| {
        matches!(t.class, "animals" | "guests" | "fences" | "tankwall")
            || is_of_class(t.class, "staff")
    };
    a.class == b.class && a.type_name == b.type_name && (by_type(a) || a.subtype == b.subtype)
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
        let nameless = id > 0 && !is_user_id(id) && tables.string(id as u32).is_empty();
        if let Some(i) = owner(ty).filter(|_| nameless) {
            ids.entry(i).or_default().insert(id);
        }
    }
    for (i, ids) in ids {
        let name = shown[i].clone();
        report.findings.push(Finding::NoName {
            name,
            ids: ids.into_iter().collect(),
        });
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
    // A panel lists the types with a tag; the gates and the tank walls of the `g` subtype and the
    // ambient animals are in none.
    let listed = (ty.config.as_deref())
        .and_then(|c| c.section("Member"))
        .is_some_and(|m| m.keys().next().is_some())
        && ty.class != "ambient"
        && (!matches!(ty.class, "fences" | "tankwall") || ty.subtype == b"f");
    // What the icons name is among the hints.
    if icons(ty).is_empty() && listed {
        out.push(Problem::NoIcon { who: name });
    }
    let (mut missing, mut long) = (Vec::new(), Vec::new());
    let own = animations.iter().filter_map(|a| a.member.clone());
    for member in own.clone() {
        let usable = *seen
            .entry(member.clone())
            .or_insert_with(|| picture_usable(vfs, &member));
        if !usable {
            missing.push(member);
        }
    }
    long.extend(own.clone().filter(|m| m.chars().count() > MAX_PICTURE_PATH));
    let first = |v: &[String]| v.first().cloned().unwrap_or_default();
    if !missing.is_empty() {
        out.push(Problem::MissingPictures {
            count: missing.len(),
            first: first(&missing),
            all: missing.len() == own.count(),
        });
    }
    if !long.is_empty() {
        out.push(Problem::LongPaths {
            count: long.len(),
            first: first(&long),
        });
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
    out.extend(hints::of_type(vfs, ty, seen).into_iter().map(Problem::Hint));
    out
}

/// Whether the `.ani` file `member` is there, can be read, and so are its sprite files.
fn picture_usable(vfs: &Vfs, member: &str) -> bool {
    AnimSet::load(vfs, member).is_ok_and(|set| set.files.iter().all(|f| vfs.contains(f)))
}

/// The `extragoals` patterns of a kind of scenario, the goal files of the game each lists, and how
/// many scenarios have them.
struct GoalKind {
    patterns: Vec<(String, String)>,
    lists: Vec<Vec<String>>,
    count: usize,
}

impl GoalKind {
    /// Whether the goal file `file` would come before a goal file of the game in these scenarios.
    fn lists_after(&self, file: &str) -> bool {
        let matches = |(prefix, suffix): &(String, String)| {
            file.starts_with(prefix.as_str()) && file.ends_with(suffix.as_str())
        };
        (self.patterns.iter().position(matches)).is_some_and(|at| {
            self.lists[at].iter().any(|n| n.as_str() > file)
                || self.lists[at + 1..].iter().any(|l| !l.is_empty())
        })
    }
}

/// Goal files of mods that sort before goal files of the game (`mods` 14.2): a scenario lists the
/// files of each `extragoals` pattern in byte order, one pattern after the other, and the goal
/// states of a saved zoo are read back by position.
fn goal_order(
    base: &Vfs,
    base_names: &BTreeSet<String>,
    files: &[BTreeSet<String>],
    shown: &[String],
    report: &mut Report,
) {
    // The patterns of each kind of scenario, and how many scenarios have them.
    let mut scenarios: BTreeMap<Vec<(String, String)>, usize> = BTreeMap::new();
    for scenario in base.list(Some("*.scn")) {
        let config = (base.read(&scenario).ok()).and_then(|b| Config::parse(&b).ok());
        let values = config.as_ref().and_then(|c| c.section("start"));
        let values = values.map_or(&[][..], |s| s.get_all("extragoals"));
        let patterns: Vec<(String, String)> = (values.iter())
            .filter_map(|v| {
                // The text before the last dot and the dot with the rest (`scenarios` 4.1).
                let value = String::from_utf8_lossy(v);
                let dot = value.rfind('.').filter(|dot| dot + 1 < value.len())?;
                Some((normalise(&value[..dot]), normalise(&value[dot..])))
            })
            .collect();
        if !patterns.is_empty() {
            *scenarios.entry(patterns).or_default() += 1;
        }
    }
    let kinds: Vec<GoalKind> = scenarios
        .into_iter()
        .map(|(patterns, count)| GoalKind {
            lists: (patterns.iter())
                .map(|(prefix, suffix)| base.listed(prefix, suffix))
                .collect(),
            patterns,
            count,
        })
        .collect();
    for (held, name) in files.iter().zip(shown) {
        for file in held.iter().filter(|n| !base_names.contains(*n)) {
            let affected: usize = (kinds.iter())
                .filter(|k| k.lists_after(file))
                .map(|k| k.count)
                .sum();
            if affected > 0 {
                let (name, file) = (name.clone(), file.clone());
                let scenarios = affected;
                report.findings.push(Finding::GoalOrder {
                    name,
                    file,
                    scenarios,
                });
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

/// `1 file`, `3 files`.
pub fn plural(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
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
            Finding::Unusable { name, why } => {
                write!(f, "{name}: left out, it cannot be used: {why}")
            }
            Finding::Damaged { name, files, why } => write!(
                f,
                "{name}: {} cannot be read ({}): {why}",
                plural(files.len(), "file"),
                some(files)
            ),
            Finding::Empty { name } => write!(f, "{name}: it holds no file that the game reads"),
            Finding::SameFile { mods, clash, files } => {
                let (first, all) = (&mods[0], join(mods));
                let both = if mods.len() == 2 { "both" } else { "all" };
                let n = plural(files.len(), "definition file");
                let others = plural(files.len(), "file");
                let list = some(files);
                match clash {
                    Clash::Registry => write!(
                        f,
                        "{all} {both} have the registry {list}: only {first}'s is used, so the types of the other mods do not exist"
                    ),
                    Clash::Definition => write!(
                        f,
                        "{all} {both} have {n} ({list}): only {first}'s version is used, the other mods' versions are not used"
                    ),
                    Clash::Other => {
                        write!(f, "{all} {both} have {others} ({list}): {first}'s are used")
                    }
                }
            }
            Finding::SameKey { mods, keys } => write!(
                f,
                "{} {} change {} ({}): only {}'s values are used",
                join(mods),
                if mods.len() == 2 { "both" } else { "all" },
                plural(keys.len(), "key"),
                some(keys),
                mods[0]
            ),
            Finding::IdlePatch { name, why, files } => write!(
                f,
                "{name}: {} without effect ({}): {}",
                plural(files.len(), "patch file"),
                some(files),
                match why {
                    Idle::NoFile => "the file to change is not in the game or in a mod that is on",
                    Idle::NoSection => "it holds no [section]",
                    Idle::Kind => "this kind of file cannot be patched",
                }
            ),
            Finding::NewKeys { name, keys } => write!(
                f,
                "{name}: {} {} that the patched file does not have ({}): added, check the spelling if you meant to change a line",
                keys.len(),
                if keys.len() == 1 {
                    "section or key"
                } else {
                    "sections or keys"
                },
                some(keys)
            ),
            Finding::Streamed { name } => write!(
                f,
                "{name}: written in streaming mode: the 2001 game cannot read it, this game can"
            ),
            Finding::TextEnding { name, files } => write!(
                f,
                "{name}: {} with .txt at the end of the name ({}): the game does not read them, take the .txt off",
                plural(files.len(), "file"),
                some(files)
            ),
            Finding::SameType { mods, types } => write!(
                f,
                "{}: {} with the same class, type and subtype names as another ({}): only the first is used",
                join(mods),
                plural(types.len(), "added type"),
                some(types)
            ),
            Finding::SameId { mods, types } => write!(
                f,
                "{}: added types share a string number ({}): they show one name, and animals count as one species",
                join(mods),
                some(types)
            ),
            Finding::NoName { name, ids } => {
                let ids: Vec<String> = ids.iter().map(i32::to_string).collect();
                write!(
                    f,
                    "{name}: no language library holds {} of added things ({}): they have no name, the lang*.dll of the mod is missing (an archive cannot hold one, use a folder)",
                    plural(ids.len(), "string number"),
                    some(&ids)
                )
            }
            Finding::Broken {
                name,
                file,
                problem,
            } => write!(f, "{name}: {file}: {problem}"),
            Finding::GoalOrder {
                name,
                file,
                scenarios,
            } => write!(
                f,
                "{name}: the goal file {file} sorts before goal files of the game in {}: zoos saved before get the wrong goal states (unlocks early, awards marked done)",
                plural(*scenarios, "scenario")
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
            Problem::MissingPictures { count, first, .. } => {
                write!(
                    f,
                    "{} missing or unusable, first {first}: the object is not drawn",
                    plural(*count, "picture")
                )
            }
            Problem::UnknownOperations { count, first } => {
                write!(
                    f,
                    "{} with an unknown operation, first {first}: the call fails when it runs",
                    plural(*count, "behaviour call")
                )
            }
            Problem::MissingSets { count, first } => write!(
                f,
                "{} naming a behaviour set that does not exist, first {first}",
                plural(*count, "ambient row")
            ),
            Problem::LongPaths { count, first } => write!(
                f,
                "{} over {MAX_PICTURE_PATH} characters, first {first}: the 2001 game crashes on them, this game does not",
                plural(*count, "picture path")
            ),
            Problem::Hint(hint) => hint.fmt(f),
        }
    }
}

mod hints;
mod patches;

#[cfg(test)]
mod tests;
