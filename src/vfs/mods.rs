//! The mods of a player, added to the sources of a [`Vfs`] before the folders of the search path.
//!
//! A mod is one archive (`.ztd` or `.zip`) or one folder. A folder is one element of the search
//! path: its loose files, then its archives in the order of any folder. Unlike the archives of the
//! game folder, a mod that cannot be used (not a ZIP file, unreadable, a system error) is left
//! out with one warning that names it, and the game goes on.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use super::{Failure, Source, Vfs, index_directory, le16, le32, normalise, open_archive};

/// The archives directly in a folder (`files` is its index), the greatest lower-cased name first.
pub(super) fn archives_of(files: &HashMap<String, PathBuf>) -> Vec<PathBuf> {
    let mut archives: Vec<(&String, &PathBuf)> = files
        .iter()
        .filter(|(name, _)| !name.contains('/') && is_archive(name))
        .collect();
    archives.sort_by(|a, b| b.0.cmp(a.0));
    archives.into_iter().map(|(_, p)| p.clone()).collect()
}

/// Whether the file name `name`, in any letter case, is that of an archive.
pub fn is_archive(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(".ztd") || name.ends_with(".zip")
}

/// Whether macOS added the file `name` of a mod by itself: its notes on another file, `._<name>`
/// beside it or in the folder `__MACOSX` of a ZIP file. The name often ends like a file of the game.
pub(crate) fn is_macos_note(name: &str) -> bool {
    (name.split('/')).any(|part| part.starts_with("._") || part.eq_ignore_ascii_case("__MACOSX"))
}

/// Why an archive cannot be used as a mod: its content is wrong, or the system could not read it.
#[derive(Debug, PartialEq, Eq)]
pub struct Unusable {
    pub system: bool,
    pub why: String,
}

/// Opens the archive at `path` as the game does and says whether it can be used.
pub fn check_archive(path: &Path) -> Result<(), Unusable> {
    match open_archive(path, &mut Vec::new(), true) {
        Ok(_) => Ok(()),
        Err(Failure::Damaged(why)) => Err(Unusable { system: false, why }),
        Err(Failure::Stop(why) | Failure::System(why)) => Err(Unusable { system: true, why }),
    }
}

/// Whether the archive at `path` holds a member that the 2001 game cannot read because it was
/// written in streaming mode (flag bit 3, sizes of 0 in its local header). This game reads it.
pub fn is_streamed(path: &Path) -> bool {
    let Ok(Source::Archive { members, .. }) = open_archive(path, &mut Vec::new(), true) else {
        return false;
    };
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    members.values().any(|member| {
        let mut header = [0u8; 30];
        file.seek(SeekFrom::Start(member.offset))
            .and_then(|_| file.read_exact(&mut header))
            .is_ok()
            && le16(&header, 6) & 8 != 0
            && (le32(&header, 18) == 0 || le32(&header, 22) == 0)
    })
}

impl Vfs {
    /// The files of the mod at `path` alone, with none of the game: what a check of the mod sees.
    /// A mod that cannot be used gives no file. No archive stays open, so that a check of many
    /// mods at once does not reach the limit of open files.
    pub fn of_mod(path: &Path) -> Vfs {
        let mut vfs = Vfs {
            root: path.to_path_buf(),
            ini: Vec::new(),
            sources: Vec::new(),
            warnings: Vec::new(),
            mods: Vec::new(),
            spans: Vec::new(),
            library_dirs: Vec::new(),
            patches: HashMap::new(),
            keep: 0,
        };
        vfs.add_mods(&[path.to_path_buf()], &mut 0);
        vfs
    }

    /// The mods in use, as the Mods page shows their names, in the order of use.
    pub fn mod_names(&self) -> impl Iterator<Item = &str> {
        self.spans.iter().map(|(shown, _)| shown.as_str())
    }

    /// The place in [`mod_names`](Vfs::mod_names) of the mod that owns the file `name`: the one
    /// whose copy the search serves, when no folder of the game holds a file of that name. A mod
    /// that only replaces a file of the game owns nothing.
    pub fn mod_owner(&self, name: &str) -> Option<usize> {
        let name = normalise(name);
        let first = self.sources.iter().position(|s| s.has(&name))?;
        let owner = self.spans.iter().position(|(_, end)| first < *end)?;
        let replaced = self.game_sources().iter().any(|s| s.has(&name));
        (!replaced).then_some(owner)
    }

    /// The sources of the game alone: those after the last mod's.
    fn game_sources(&self) -> &[Source] {
        &self.sources[self.spans.last().map_or(0, |(_, end)| *end)..]
    }

    /// The file `name` as the game alone has it, whatever the mods in use put in its place; `None`
    /// when it has none that can be read.
    pub(crate) fn read_game(&self, name: &str) -> Option<Vec<u8>> {
        let name = normalise(name);
        let mut sources = self.game_sources().iter();
        sources.find_map(|s| s.read(&name).ok().flatten())
    }

    /// Appends an archive. Only the first `keep` stay open (`kept` counts them).
    pub(super) fn push_archive(&mut self, mut source: Source, kept: &mut usize) {
        if let Source::Archive { file, .. } = &mut source
            && *kept >= self.keep
        {
            *file = None;
        }
        *kept += 1;
        self.sources.push(source);
    }

    /// Adds the mods in order. A mod that is a folder is added even when one of its archives is
    /// left out.
    pub(super) fn add_mods(&mut self, mods: &[PathBuf], kept: &mut usize) {
        for path in mods {
            let name = path.file_name().map_or_else(
                || path.display().to_string(),
                |n| crate::mods::composed(&n.to_string_lossy()),
            );
            let used = if path.is_dir() {
                self.add_folder(&name, path, kept);
                self.library_dirs.push(path.clone());
                true
            } else {
                self.add_archive(&name, path, kept)
            };
            if used {
                let shown = crate::mods::display(&name, path.is_dir()).to_string();
                self.spans.push((shown, self.sources.len()));
                self.mods.push(name);
            }
        }
    }

    fn add_folder(&mut self, name: &str, path: &Path, kept: &mut usize) {
        let mut files = index_directory(path, &mut self.warnings);
        files.retain(|name, _| !is_macos_note(name));
        let archives = archives_of(&files);
        self.sources.push(Source::Directory(files));
        for archive in archives {
            self.add_archive(name, &archive, kept);
        }
    }

    /// Whether the archive was added.
    fn add_archive(&mut self, name: &str, path: &Path, kept: &mut usize) -> bool {
        match open_archive(path, &mut self.warnings, true) {
            Ok(mut source) => {
                if let Source::Archive { members, .. } = &mut source {
                    members.retain(|name, _| !is_macos_note(name));
                }
                self.push_archive(source, kept);
                true
            }
            Err(Failure::Damaged(why) | Failure::Stop(why) | Failure::System(why)) => {
                let what = if path.file_name().is_some_and(|n| composed_is(n, name)) {
                    format!("mod {name}")
                } else {
                    format!("{} of mod {name}", path.display())
                };
                self.warnings.push(format!("{what} is left out: {why}"));
                false
            }
        }
    }
}

/// Whether the file name `n` composes to `name`.
fn composed_is(n: &std::ffi::OsStr, name: &str) -> bool {
    crate::mods::composed(&n.to_string_lossy()) == name
}
