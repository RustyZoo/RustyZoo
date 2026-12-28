//! The ZIP files that wrap a mod: what they hold, which of it is the mod and which files are
//! options, and the unpacking, strictly (see `zipfile` for the checks on the structure): a path
//! that leaves the folder, a link, a name the system keeps, too many files or bytes.
//!
//! A ZIP file inside the ZIP file is opened too, one level deep, and its files count as lying in a
//! folder named like it. Everything is then one list of files with the folders they lie in.

use std::fs::File;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use super::zipfile::{Entry, leaves, parts, read_entries, read_member};
use super::{AddError, Budget};

/// The largest ZIP file read inside another one.
const MAX_INNER: u64 = 256 << 20;
/// The most text files kept with a mod, and the largest.
const MAX_TEXTS: usize = 5;
const MAX_TEXT: u64 = 1 << 20;

/// What a ZIP file is to be added as.
pub(super) enum Plan {
    /// Copied as it is.
    Plain,
    /// Unpacked.
    Wrapped(Wrapped),
}

/// What is unpacked from a ZIP file: the mod, and the `.ztd` files that are options.
pub(super) struct Wrapped {
    /// The ZIP files read: the file itself (no entry), then each one found inside it.
    zips: Vec<Option<Entry>>,
    /// The files that go directly in the folder of the mod.
    main: Vec<Item>,
    /// The options, each with what the player reads after the name of the ZIP file.
    options: Vec<(String, Item)>,
}

impl Wrapped {
    /// What names each option, in the order they are listed.
    pub(super) fn options(&self) -> impl Iterator<Item = &str> {
        self.options.iter().map(|o| o.0.as_str())
    }

    /// Unpacks the mod into the new folder `to` and each option into the file of the same place in
    /// `files`.
    pub(super) fn extract(
        &self,
        from: &Path,
        to: &Path,
        files: &[PathBuf],
    ) -> Result<(), AddError> {
        std::fs::create_dir(to)?;
        let mut jobs: Vec<(PathBuf, &Item)> = Vec::new();
        for item in &self.main {
            let at = item
                .path
                .iter()
                .fold(to.to_path_buf(), |dir, p| dir.join(p));
            jobs.push((at, item));
        }
        jobs.extend(files.iter().cloned().zip(self.options.iter().map(|o| &o.1)));
        // The files of one inner ZIP file together: it is unpacked once.
        jobs.sort_by_key(|(_, item)| item.zip);
        let mut file = File::open(from)?;
        let mut inner: Option<(usize, Cursor<Vec<u8>>)> = None;
        for (at, item) in jobs {
            if let Some(parent) = at.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut out = File::create(at)?;
            if item.zip == 0 {
                read_member(&mut file, &item.entry, &mut out)?;
                continue;
            }
            if inner.as_ref().is_none_or(|i| i.0 != item.zip) {
                let entry = self.zips[item.zip].as_ref().ok_or(AddError::Unsafe)?;
                let mut bytes = Vec::new();
                read_member(&mut file, entry, &mut bytes)?;
                inner = Some((item.zip, Cursor::new(bytes)));
            }
            if let Some((_, bytes)) = &mut inner {
                read_member(bytes, &item.entry, &mut out)?;
            }
        }
        Ok(())
    }
}

/// One file to unpack.
struct Item {
    /// The folders below the one of the mod, and the file name last.
    path: Vec<String>,
    entry: Entry,
    /// The ZIP file it is in: the number in [`Wrapped::zips`].
    zip: usize,
}

/// A file of the ZIP file, with the folders it lies in.
struct Node {
    folders: Vec<String>,
    file: String,
    zip: usize,
    entry: Entry,
}

impl Node {
    /// The folders it lies in, without the ones named `dlupdate` or `updates`, which the game
    /// does not tell apart, in lower case.
    fn level(&self) -> Vec<String> {
        let update =
            |f: &&String| !f.eq_ignore_ascii_case("dlupdate") && !f.eq_ignore_ascii_case("updates");
        let folders = self.folders.iter().filter(update);
        folders.map(|f| f.to_ascii_lowercase()).collect()
    }

    fn extension(&self) -> String {
        let (_, ext) = self.file.rsplit_once('.').unwrap_or_default();
        ext.to_ascii_lowercase()
    }
}

/// Whether the file name is one of a wrapped mod: a `.ztd` or a language library.
fn is_wrapped_name(file: &str) -> bool {
    let lower = file.to_ascii_lowercase();
    lower.ends_with(".ztd") || (lower.starts_with("lang") && lower.ends_with(".dll"))
}

/// Whether a file name is safe to write on any system: plain letters, digits and a few signs, and
/// no name that Windows keeps for devices.
pub(super) fn safe_name(name: &str) -> bool {
    let plain = |c: char| c.is_alphanumeric() || " ._-()[]+,'&!".contains(c);
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let device = matches!(stem.trim_end(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit()));
    name.chars().all(plain) && !name.ends_with(['.', ' ']) && !name.starts_with('.') && !device
}

/// The folders at the root of the game's files. A ZIP file whose files all lie under one folder that
/// is not one of these has that folder taken off (see [`plan`]).
const GAME_FOLDERS: [&str; 24] = [
    "altsound", "ambient", "animals", "awards", "fences", "food", "freeform", "fringe", "guests",
    "items", "maps", "objects", "paths", "research", "scenario", "scenery", "sounds", "staff",
    "terrain", "ui", "water", "ztatb", "ztats", "ztst",
];

/// What a ZIP file of a mod does not hold at the root of the game's files: a saved zoo, pictures,
/// texts, other archives, programs. A file of any other kind is taken for part of a mod.
const NOT_MOD: [&str; 25] = [
    "zoo", "png", "jpg", "jpeg", "gif", "bmp", "ico", "txt", "md", "rtf", "doc", "docx", "pdf",
    "htm", "html", "url", "nfo", "lnk", "zip", "rar", "7z", "exe", "msi", "db", "",
];

/// Whether an entry is what a system adds to a ZIP file by itself: left out, never unpacked.
fn junk(folders: &[&str], file: &str) -> bool {
    folders
        .first()
        .is_some_and(|f| f.eq_ignore_ascii_case("__MACOSX"))
        || file.starts_with('.')
        || file.eq_ignore_ascii_case("Thumbs.db")
        || file.eq_ignore_ascii_case("desktop.ini")
}

/// An item for the files of `entry` below the folders `path`, or why not.
fn item(path: Vec<String>, entry: Entry, zip: usize) -> Result<Item, AddError> {
    if path.len() > super::MAX_DEPTH || !path.iter().all(|p| safe_name(p)) {
        return Err(AddError::Unsafe);
    }
    if entry.flags & 1 != 0 || !matches!(entry.method, 0 | 8) {
        return Err(AddError::Io(
            "this ZIP file is encrypted or packed in a way the game cannot read".into(),
        ));
    }
    Ok(Item { path, entry, zip })
}

/// Every file of the ZIP file and of those inside it.
struct Found {
    zips: Vec<Option<Entry>>,
    nodes: Vec<Node>,
    /// Whether any entry could write outside its folder, or is a link.
    leaves: bool,
}

/// Reads the ZIP file and those inside it. `None`: not a ZIP file this reads.
fn collect(file: &mut File, budget: &mut Budget) -> Result<Option<Found>, AddError> {
    let Some(entries) = read_entries(file)? else {
        return Ok(None);
    };
    let mut found = Found {
        zips: vec![None],
        nodes: Vec::new(),
        leaves: false,
    };
    for entry in entries {
        found.leaves |= leaves(&entry);
        let (folders, name) = parts(&entry.name);
        if name.is_empty() || junk(&folders, name) {
            continue;
        }
        let folders: Vec<String> = folders.iter().map(|f| f.to_string()).collect();
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".zip")
            && !leaves(&entry)
            && let Some(inner) = open_inner(file, &entry, budget)?
        {
            let number = found.zips.len();
            let stem = name[..name.len() - ".zip".len()].to_string();
            for e in inner {
                found.leaves |= leaves(&e);
                let (inside, file_name) = parts(&e.name);
                if file_name.is_empty() || junk(&inside, file_name) {
                    continue;
                }
                let at = folders.iter().cloned().chain([stem.clone()]);
                found.nodes.push(Node {
                    folders: at.chain(inside.iter().map(|f| f.to_string())).collect(),
                    file: file_name.to_string(),
                    zip: number,
                    entry: e.clone(),
                });
            }
            found.zips.push(Some(entry));
            continue;
        }
        found.nodes.push(Node {
            folders,
            file: name.to_string(),
            zip: 0,
            entry,
        });
    }
    Ok(Some(found))
}

/// The entries of the ZIP file `entry` of `file`, read to look inside; its size counts against
/// the limits. `None` when it is not one this reads (the file is then just a file).
fn open_inner(
    file: &mut File,
    entry: &Entry,
    budget: &mut Budget,
) -> Result<Option<Vec<Entry>>, AddError> {
    if entry.flags & 1 != 0 || !matches!(entry.method, 0 | 8) {
        return Ok(None);
    }
    if entry.size > MAX_INNER {
        return Err(AddError::TooBig);
    }
    budget.take(entry.size)?;
    let mut bytes = Vec::new();
    if read_member(file, entry, &mut bytes).is_err() {
        return Ok(None);
    }
    Ok(read_entries(&mut Cursor::new(bytes)).ok().flatten())
}

/// How `path` is to be added: unpacked when it wraps a mod, else copied. It wraps a mod when it
/// holds `.ztd` or `lang*.dll` files (see [`layout`]), or when all its files lie under one same
/// outer folder that the game does not use at its root (`MyMod/animals/...`), which is taken off.
/// A ZIP file with no mod in it, or that is damaged, is refused.
pub(super) fn plan(path: &Path) -> Result<Plan, AddError> {
    let mut budget = Budget::default();
    let found = collect(&mut File::open(path)?, &mut budget)?.ok_or(AddError::Damaged)?;
    if found.nodes.iter().any(|n| is_wrapped_name(&n.file)) {
        if found.leaves {
            return Err(AddError::Unsafe);
        }
        return layout(found, budget);
    }
    if !found.nodes.iter().any(is_mod_file) {
        return Err(AddError::NoMod);
    }
    outer_folder(found, budget)
}

/// Whether a file is part of a mod: under a folder of the game, or of a kind a mod holds.
fn is_mod_file(node: &Node) -> bool {
    let game = |f: &String| GAME_FOLDERS.iter().any(|g| g.eq_ignore_ascii_case(f));
    node.folders.iter().any(game) || !NOT_MOD.contains(&node.extension().as_str())
}

/// The mod and the options of a ZIP file that holds `.ztd` or `lang*.dll` files. The mod is made
/// of those at the shallowest level, under outer folders and folders named `dlupdate` or `updates`
/// (a level is a folder; of several at the same depth, the first in name order). Every other
/// `.ztd` is an option. The text files at the level of the mod come along.
fn layout(found: Found, mut budget: Budget) -> Result<Plan, AddError> {
    let wrapped = || found.nodes.iter().filter(|n| is_wrapped_name(&n.file));
    let main = wrapped()
        .map(|n| n.level())
        .min_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)));
    let main = main.unwrap_or_default();
    let mut texts: Vec<&Node> = found
        .nodes
        .iter()
        .filter(|n| n.extension() == "txt" && n.level() == main)
        .filter(|n| safe_name(&n.file) && n.entry.size <= MAX_TEXT)
        .collect();
    texts.sort_by_key(|n| n.file.to_ascii_lowercase());
    texts.dedup_by_key(|n| n.file.to_ascii_lowercase());
    texts.truncate(MAX_TEXTS);
    let mut made = Vec::new();
    for node in wrapped().filter(|n| n.level() == main).chain(texts) {
        let entry = node.entry.clone();
        let made_item = item(vec![node.file.clone()], entry, node.zip);
        // A text that cannot be read is left out; a mod file that cannot be read is an error.
        match made_item {
            Ok(it) => made.push(it),
            Err(_) if node.extension() == "txt" => {}
            Err(e) => return Err(e),
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    for it in &made {
        if !seen.insert(it.path.join("/").to_ascii_lowercase()) {
            return Err(AddError::Io(
                "this ZIP file holds one file name twice".into(),
            ));
        }
        budget.take(it.entry.size)?;
    }
    let mut others: Vec<&Node> = wrapped()
        .filter(|n| n.extension() == "ztd" && n.level() != main)
        .collect();
    others.sort_by_key(|n| (n.level(), n.file.to_ascii_lowercase()));
    let mut options = Vec::new();
    for node in others {
        budget.take(node.entry.size)?;
        let it = item(Vec::new(), node.entry.clone(), node.zip)?;
        options.push((option_words(node, &main), it));
    }
    Ok(Plan::Wrapped(Wrapped {
        zips: found.zips,
        main: made,
        options,
    }))
}

/// What the player reads for an option: the folders of the file that the mod's folder does not
/// have, then the file name without its ending; a folder is left out where the next word starts
/// with it (`FRex` and `FRex 2` give `FRex 2`).
fn option_words(node: &Node, main: &[String]) -> String {
    let kept = node
        .folders
        .iter()
        .filter(|f| !f.eq_ignore_ascii_case("dlupdate") && !f.eq_ignore_ascii_case("updates"))
        .collect::<Vec<_>>();
    let shared = kept
        .iter()
        .zip(main)
        .take_while(|(a, b)| a.eq_ignore_ascii_case(b))
        .count();
    let stem = &node.file[..node.file.len() - ".ztd".len()];
    let mut words: Vec<&str> = kept[shared..].iter().map(|f| f.as_str()).collect();
    words.push(stem);
    let mut out: Vec<&str> = Vec::new();
    for (i, word) in words.iter().enumerate() {
        let next = words.get(i + 1);
        let repeated = next.is_some_and(|n| {
            n.to_ascii_lowercase()
                .starts_with(&word.to_ascii_lowercase())
        });
        if !repeated {
            out.push(word);
        }
    }
    out.join(" ")
}

/// The plan for a ZIP file whose files all lie under one outer folder of no use to the game.
fn outer_folder(found: Found, mut budget: Budget) -> Result<Plan, AddError> {
    let mut outer: Option<&str> = None;
    for node in &found.nodes {
        let Some(first) = node.folders.first() else {
            return Ok(Plan::Plain);
        };
        if outer.is_some_and(|o| !o.eq_ignore_ascii_case(first)) {
            return Ok(Plan::Plain);
        }
        outer = Some(first);
    }
    let Some(outer) = outer else {
        return Ok(Plan::Plain);
    };
    if GAME_FOLDERS.iter().any(|g| g.eq_ignore_ascii_case(outer)) {
        return Ok(Plan::Plain);
    }
    if found.nodes.iter().any(|n| leaves(&n.entry)) {
        return Err(AddError::Unsafe);
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut main = Vec::new();
    for node in &found.nodes {
        let inside = node.folders[1..].iter().chain([&node.file]);
        let it = item(inside.cloned().collect(), node.entry.clone(), node.zip)?;
        if !seen.insert(it.path.join("/").to_ascii_lowercase()) {
            return Err(AddError::Io(
                "this ZIP file holds one file name twice".into(),
            ));
        }
        budget.take(it.entry.size)?;
        main.push(it);
    }
    Ok(Plan::Wrapped(Wrapped {
        zips: found.zips,
        main,
        options: Vec::new(),
    }))
}
