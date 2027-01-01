//! The patches of the mods: they change some keys of a configuration file, not the whole file.
//!
//! A patch is a file `<path>.patch` of a mod, in the dialect of the file `<path>` it changes: a key
//! it names replaces all the values of that key of that section, and a section or key that is not
//! there is added. It applies to the copy that [`Vfs::read`] serves, wherever that comes from. All
//! the mods that patch a file are applied; the first in the player's order wins a key they share.
//! A patch in the game's own folders is a file like any other.

use std::collections::{BTreeSet, HashMap};

use super::{Location, Source, Vfs, first_copy, normalise};
use crate::config::{Config, MAX_INPUT_LEN, TooLarge};

/// The endings of the files a patch can change: those that are read as a [`Config`]. The game reads
/// no `.ini` member, and the ini file next to the program is not found by the search.
const PATCHABLE: [&str; 8] = [
    ".ai", ".cfg", ".ani", ".scn", ".lyt", ".uca", ".ucb", ".ucs",
];

/// The file that the patch `name` changes, `None` when `name` is no patch.
pub(crate) fn patch_target(name: &str) -> Option<&str> {
    name.strip_suffix(".patch")
}

/// Whether the file `name` is of a kind that a patch can change.
pub(crate) fn patchable(name: &str) -> bool {
    PATCHABLE.iter().any(|ending| name.ends_with(ending))
}

/// What the mods in use change in one file.
#[derive(Default)]
pub(super) struct Patch {
    change: Config,
    /// The patches it is made of, the one that wins first.
    from: Vec<Location>,
}

impl Vfs {
    /// Applies the patches of the mods to every [`read`](Vfs::read) from now on (the Enhanced
    /// version only: nothing is patched until this is called). They are all read here, so that a
    /// read costs one lookup more. Gives the warnings: a patch that cannot be read is left out.
    pub fn apply_patches(&mut self) -> Vec<String> {
        let mut warnings = Vec::new();
        let mut patches: HashMap<String, Patch> = HashMap::new();
        let mut start = 0;
        for (shown, end) in &self.spans {
            let own = &self.sources[start..*end];
            start = *end;
            let names: BTreeSet<&String> = own.iter().flat_map(Source::names).collect();
            for name in names {
                let Some(target) = patch_target(name).filter(|target| patchable(target)) else {
                    continue;
                };
                let config = match first_copy(own, name) {
                    Ok(bytes) => Config::parse(&bytes.unwrap_or_default())
                        .map_err(|e| format!("{name}: {e}")),
                    Err(e) => Err(e.to_string()),
                };
                match config {
                    Ok(config) if config.is_empty() => {}
                    Ok(mut config) => {
                        let patch = patches.entry(target.to_string()).or_default();
                        config.patch(&patch.change);
                        patch.change = config;
                        let at = own.iter().find_map(|s| s.locate(name, &self.root).ok()?);
                        patch.from.extend(at);
                    }
                    Err(why) => {
                        warnings.push(format!("a patch of mod {shown} is left out: {why}"));
                    }
                }
            }
        }
        self.patches = patches;
        warnings
    }

    /// The patches applied to the file `name`, the one that wins first.
    pub fn patches_of(&self, name: &str) -> &[Location] {
        let patch = self.patches.get(&normalise(name));
        patch.map_or(&[], |patch| patch.from.as_slice())
    }

    /// The content `data` of the file `name` (normalised) with its patches: `data` itself when it
    /// has none.
    pub(super) fn patched(&self, name: &str, data: Vec<u8>) -> Vec<u8> {
        let Some(patch) = self.patches.get(name) else {
            return data;
        };
        // A file that is too large is refused by its reader, with the reason.
        let Ok(mut config) = Config::parse(&data) else {
            return data;
        };
        config.patch(&patch.change);
        let bytes = config.to_bytes();
        if bytes.len() > MAX_INPUT_LEN {
            let e = TooLarge { len: bytes.len() };
            crate::sayln!("rustyzoo: warning: {name} is used without its patches: {e}");
            return data;
        }
        bytes
    }
}
