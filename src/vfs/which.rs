//! Where the copies of a name are.

use std::path::{Path, PathBuf};

use super::{MAX_NAME_LENGTH, Source, Vfs, VfsError, normalise};

/// One copy of a name, as reported by [`Vfs::which`].
#[derive(Debug, PartialEq, Eq)]
pub struct Location {
    /// The loose file, or the archive that holds the member, relative to the install folder when
    /// it lies inside it.
    pub path: PathBuf,
    /// Whether the copy is a member of the archive `path` (else `path` is the loose file).
    pub in_archive: bool,
    /// The size of the content in bytes. For a member that is the uncompressed size in the
    /// central directory of the archive; [`Vfs::read`] goes by the local header instead, so a
    /// damaged archive can read a different number of bytes.
    pub size: u64,
}

impl Source {
    /// The copy of the name in this source, its path relative to `root` when it lies in it.
    pub(super) fn locate(&self, name: &str, root: &Path) -> Result<Option<Location>, VfsError> {
        if !self.has(name) {
            return Ok(None);
        }
        let (path, in_archive, size) = match self {
            Source::Directory(files) => {
                let path = &files[name];
                let size = std::fs::metadata(path)
                    .map_err(|e| VfsError(format!("cannot read {}: {e}", path.display()), false))?
                    .len();
                (path, false, size)
            }
            Source::Archive { path, members, .. } => (path, true, members[name].size),
        };
        Ok(Some(Location {
            path: path.strip_prefix(root).unwrap_or(path).to_path_buf(),
            in_archive,
            size,
        }))
    }
}

impl Vfs {
    /// Every copy of the name, in search order: the first one is what [`read`](Vfs::read) serves
    /// (unless it fails), the others are shadowed by it. Empty if no source has the name or the
    /// name is too long or empty for `read` to look it up.
    ///
    /// Fails if the size of a loose file cannot be read. The sizes are without the patches (see
    /// [`patches_of`](Vfs::patches_of)).
    pub fn which(&self, name: &str) -> Result<Vec<Location>, VfsError> {
        let normalised = normalise(name);
        if !(1..=MAX_NAME_LENGTH).contains(&normalised.chars().count()) {
            return Ok(Vec::new());
        }
        (self.sources.iter())
            .filter_map(|s| s.locate(&normalised, &self.root).transpose())
            .collect()
    }
}
