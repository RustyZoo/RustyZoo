//! The mistakes of the maker of a mod that leave an object without a button, a shop tab or a name.
//! Nothing breaks, so only the `check-mods` command says them, not the Mods page.

use std::collections::BTreeMap;
use std::fmt;

use super::{DEFINITIONS, picture_usable, plural};
use crate::build::icons;
use crate::entity::EntityType;
use crate::strings::is_user_id;
use crate::vfs::Vfs;

/// The words under `[Member]` that a tab of a purchase panel lists (the tabs of `ui/buldhab.lyt`,
/// `ui/buyobj.lyt` and `ui/buya.lyt`).
const TABS: [&str; 10] = [
    "fence",
    "paths",
    "foliage",
    "rocks",
    "scenery",
    "structures",
    "animals",
    "shelters",
    "toys",
    "showtoys",
];

/// The texts that a user file holds (localisation 8.2).
const TEXTS: [&str; 3] = ["cName", "cLongHelp", "cTheString"];

/// A mistake in the definition of a type.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Hint {
    /// Icons of a type that a tab lists are not there or cannot be read.
    MissingIcons { count: usize, first: String },
    /// A user file without a word of [`TABS`]; `tab` is one that would do.
    NotForSale { tab: &'static str },
    /// A user file with texts, or without any number, whose name number is not one of a user type.
    NotUserId { id: i32 },
    /// A user file without `cName`.
    NoUserName,
    /// Texts of a user file that are written in UTF-8.
    Utf8 { count: usize, first: String },
}

impl Hint {
    /// Which kind of hint, as [`Problem::kind`](super::Problem::kind).
    pub(super) fn kind(&self) -> u8 {
        match self {
            Hint::MissingIcons { .. } => 0,
            Hint::NotForSale { .. } => 1,
            Hint::NotUserId { .. } => 2,
            Hint::NoUserName => 3,
            Hint::Utf8 { .. } => 4,
        }
    }
}

/// The mistakes in the definition of `ty`. `seen` remembers which pictures were looked at.
pub(super) fn of_type(vfs: &Vfs, ty: &EntityType, seen: &mut BTreeMap<String, bool>) -> Vec<Hint> {
    let mut out = Vec::new();
    let Some(config) = ty.config.as_deref() else {
        return out;
    };
    let member = config.section("Member");
    let on_tab = member.is_some_and(|m| TABS.iter().any(|t| m.has(t)));
    // How many of its icons a panel shows: one for each rotation, and none of the gates, the tank
    // walls of the `g` subtype and the young. Fences of the game name more icons than they have.
    let shown = match (ty.class, &ty.subtype[..]) {
        ("fences" | "tankwall", b"f") => 1,
        ("fences" | "tankwall", _) | ("animals", b"y") | ("ambient", _) => 0,
        _ => 4,
    };
    if on_tab {
        let lost: Vec<String> = (icons(ty).iter().take(shown))
            .map(|name| icon_file(name))
            .filter(|file| {
                !*(seen.entry(file.clone())).or_insert_with(|| match is_image(file) {
                    true => vfs.contains(file),
                    false => picture_usable(vfs, file),
                })
            })
            .collect();
        if let Some(first) = lost.first() {
            let (count, first) = (lost.len(), first.clone());
            out.push(Hint::MissingIcons { count, first });
        }
    }
    // Types of a registry can be out of the panels, and nameless, on purpose: gates, effects, props.
    let file = ty.file.as_deref().unwrap_or_default();
    if ![".ucs", ".ucb", ".uca"].iter().any(|e| file.ends_with(e)) {
        return out;
    }
    // The word of the hidden panel of the developers is meant.
    if !on_tab && !member.is_some_and(|m| m.has("developer")) {
        let tab = match ty.class {
            "animals" => "animals",
            "building" => "structures",
            _ => "scenery",
        };
        out.push(Hint::NotForSale { tab });
    }
    let named = (config.sections()).any(|(_, section)| section.get("cName").is_some());
    let id = ty.name_id;
    if is_user_id(id) {
        if !named {
            out.push(Hint::NoUserName);
        }
    } else if id == 0 || named {
        // Without a `cName` another number is meant: the name is in a language library.
        out.push(Hint::NotUserId { id });
    }
    let texts = config.sections().flat_map(|(name, section)| {
        let name = String::from_utf8_lossy(name);
        TEXTS.map(|key| (format!("[{name}] {key}"), section.get(key)))
    });
    let utf8: Vec<String> = texts
        .filter(|(_, text)| text.is_some_and(|t| !t.is_ascii() && str::from_utf8(t).is_ok()))
        .map(|(at, _)| at)
        .collect();
    if let Some(first) = utf8.first() {
        let (count, first) = (utf8.len(), first.clone());
        out.push(Hint::Utf8 { count, first });
    }
    out
}

fn is_image(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".tga")
}

/// The file that the icon `name` names, as the panels look for it.
fn icon_file(name: &str) -> String {
    match is_image(name) || name.contains(".ani") {
        true => name.to_string(),
        false => format!("{name}.ani"),
    }
}

/// The files of `all` (sorted) that the game would read if their names did not go on with `.txt`.
/// One that lies beside the file without `.txt` is a copy to read.
pub(super) fn text_endings(all: &[String]) -> Vec<String> {
    let read = |name: &str| {
        // The game reads no `.ini` file of a mod.
        name.ends_with(".patch")
            || DEFINITIONS
                .iter()
                .any(|e| *e != ".ini" && name.ends_with(e))
    };
    let meant = |name: &str| all.binary_search_by(|n| n.as_str().cmp(name)).is_err() && read(name);
    (all.iter())
        .filter(|name| name.strip_suffix(".txt").is_some_and(meant))
        .cloned()
        .collect()
}

impl fmt::Display for Hint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Hint::MissingIcons { count, first } => write!(
                f,
                "{} missing or unusable, first {first}: the button in the panel is empty",
                plural(*count, "icon")
            ),
            Hint::NotForSale { tab } => {
                write!(f, "no tab under [Member], such as {tab}: no panel sells it")
            }
            Hint::NotUserId { id: 0 } => {
                write!(f, "no cNameID: it has no name, write cNameID = 19000")
            }
            Hint::NotUserId { id } => write!(
                f,
                "cNameID is {id}, not 19000: the cName in the file is not used"
            ),
            Hint::NoUserName => write!(f, "no cName in a section such as [1033]: it has no name"),
            Hint::Utf8 { count, first } => write!(
                f,
                "{} saved as UTF-8, first {first}: letters with accents show as two wrong ones, save the file as ANSI (Windows-1252)",
                plural(*count, "text")
            ),
        }
    }
}
