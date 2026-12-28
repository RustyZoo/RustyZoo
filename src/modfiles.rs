//! What the Mods page of the launcher does to the files of the mods folder (see `mods`): it adds a
//! mod from a file or a folder the player picked, and removes one. The original is never changed.
//!
//! An archive (`.ztd` or `.zip`) is copied as it is, except a `.zip` that wraps a mod: one that
//! holds `.ztd` or `lang*.dll` files, at its root or in one folder, and possibly under a folder
//! named `dlupdate` or `updates`. The game opens no archive inside a ZIP file, so such a file is
//! unpacked to a folder named like the ZIP file, with those files directly in it (see [`wrapped`]).
//! A folder is copied with what is in it. Whatever is made is built in a hidden folder beside the
//! mod, with a name the list of mods leaves out, and renamed at the end: a failure leaves nothing.
//!
//! Nothing here goes outside the mods folder: a ZIP file with a path that leaves its folder, or a
//! link, is refused, and so is a folder with a link in it.

use std::fs;
use std::io;
use std::path::Path;

use crate::mods::listable;

mod wrapped;
use wrapped::Plan;

/// The most files one mod added from a folder or unpacked from a ZIP file may hold.
const MAX_FILES: usize = 2000;
/// The most bytes it may hold.
const MAX_BYTES: u64 = 1 << 30;
/// The deepest folder of a mod added from a folder.
const MAX_DEPTH: usize = 12;

/// Why a mod was not added.
#[derive(Debug, PartialEq, Eq)]
pub enum AddError {
    /// Neither a `.ztd` or `.zip` file nor a folder.
    NotAMod,
    /// The name cannot be kept in the list of mods, or starts with a dot.
    BadName,
    /// A mod of this name is in the folder already; the name is the one it would have.
    Taken(String),
    /// A path that leaves the folder, a link, or a name the system keeps for itself.
    Unsafe,
    /// More files or bytes than [`MAX_FILES`] and [`MAX_BYTES`].
    TooBig,
    /// The system or the content failed: the reason, in English.
    Io(String),
}

impl From<io::Error> for AddError {
    fn from(e: io::Error) -> Self {
        AddError::Io(e.to_string())
    }
}

/// What the files and bytes of a mod add up to, against the limits.
#[derive(Default)]
struct Budget {
    files: usize,
    bytes: u64,
}

impl Budget {
    fn take(&mut self, bytes: u64) -> Result<(), AddError> {
        self.files += 1;
        self.bytes = self.bytes.saturating_add(bytes);
        if self.files > MAX_FILES || self.bytes > MAX_BYTES {
            return Err(AddError::TooBig);
        }
        Ok(())
    }
}

/// Adds the mod at `source`, a `.ztd` or `.zip` file or a folder, to the folder `mods` (made if it
/// is missing), and gives the name of the mod made there. A mod of that name already there is
/// kept and gives [`AddError::Taken`], unless `replace`.
pub fn add(mods: &Path, source: &Path, replace: bool) -> Result<String, AddError> {
    let meta = fs::metadata(source)?;
    let from = source.file_name().and_then(|n| n.to_str());
    let lower = from.unwrap_or_default().to_ascii_lowercase();
    let archive = meta.is_file() && (lower.ends_with(".ztd") || lower.ends_with(".zip"));
    if !archive && !meta.is_dir() {
        return Err(AddError::NotAMod);
    }
    let from = from.ok_or(AddError::BadName)?;
    let plan = if lower.ends_with(".zip") && archive {
        wrapped::plan(source)?
    } else {
        Plan::Plain
    };
    // A ZIP file that wraps a mod becomes a folder of the name of the file without its ending.
    let name = match plan {
        Plan::Wrapped(_) => &from[..from.len() - ".zip".len()],
        Plan::Plain => from,
    };
    if name.is_empty() || name.starts_with('.') || !listable(name) {
        return Err(AddError::BadName);
    }
    let target = mods.join(name);
    if target.symlink_metadata().is_ok() {
        if same(&target, source) {
            return Ok(name.to_string());
        }
        if !replace {
            return Err(AddError::Taken(name.to_string()));
        }
    }
    if meta.is_dir() && holds(source, mods) {
        return Err(AddError::Io("that folder holds the Mods folder".into()));
    }
    fs::create_dir_all(mods)?;
    let temp = mods.join(format!(".{name}.adding"));
    remove_any(&temp);
    let made = match &plan {
        Plan::Wrapped(items) => wrapped::extract(source, items, &temp),
        Plan::Plain if meta.is_dir() => copy_folder(source, &temp, 0, &mut Budget::default()),
        Plan::Plain => fs::copy(source, &temp).map(drop).map_err(AddError::from),
    };
    made.and_then(|()| put(&temp, &target, mods, name))
        .inspect_err(|_| remove_any(&temp))?;
    Ok(name.to_string())
}

/// Whether the two paths are the same file or folder.
fn same(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Whether the folder `outer` holds the folder `inner`.
fn holds(outer: &Path, inner: &Path) -> bool {
    matches!((outer.canonicalize(), inner.canonicalize()), (Ok(o), Ok(i)) if i.starts_with(&o))
}

/// Deletes a file, a link or a folder, if there is one; a link is not followed.
fn remove_any(path: &Path) {
    let Ok(meta) = path.symlink_metadata() else {
        return;
    };
    // A link to a folder is a folder link on Windows, a file link elsewhere.
    let _ = if meta.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path).or_else(|_| fs::remove_dir(path))
    };
}

/// Puts the finished `temp` in the place of `target`. An old mod there is set aside first, and
/// back if the rename fails.
fn put(temp: &Path, target: &Path, mods: &Path, name: &str) -> Result<(), AddError> {
    let aside = mods.join(format!(".{name}.old"));
    let old = target.symlink_metadata().is_ok();
    if old {
        remove_any(&aside);
        fs::rename(target, &aside)?;
    }
    if let Err(e) = fs::rename(temp, target) {
        if old {
            let _ = fs::rename(&aside, target);
        }
        return Err(e.into());
    }
    remove_any(&aside);
    Ok(())
}

/// Copies the folder `from` to the new folder `to`. A link in it is refused.
fn copy_folder(from: &Path, to: &Path, depth: usize, budget: &mut Budget) -> Result<(), AddError> {
    if depth > MAX_DEPTH {
        return Err(AddError::TooBig);
    }
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let meta = entry.metadata()?;
        let at = to.join(entry.file_name());
        if meta.is_symlink() {
            return Err(AddError::Unsafe);
        } else if meta.is_dir() {
            copy_folder(&entry.path(), &at, depth + 1, budget)?;
        } else if meta.is_file() {
            budget.take(meta.len())?;
            fs::copy(entry.path(), at)?;
        }
    }
    Ok(())
}

/// Deletes the mod `name` of the folder `mods`: its file or folder, or a link to it, and never
/// what a link leads to. A name that is more than one plain name, or a mod that is gone, deletes
/// nothing.
pub fn remove(mods: &Path, name: &str) -> Result<(), String> {
    let mut parts = Path::new(name).components();
    let plain =
        matches!(parts.next(), Some(std::path::Component::Normal(_))) && parts.next().is_none();
    if !plain || name.contains(['/', '\\']) {
        return Err(format!("{name} is not the name of a mod"));
    }
    let target = mods.join(name);
    let Ok(meta) = target.symlink_metadata() else {
        return Ok(());
    };
    let done = if meta.is_dir() {
        fs::remove_dir_all(&target)
    } else {
        fs::remove_file(&target).or_else(|_| fs::remove_dir(&target))
    };
    done.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;
