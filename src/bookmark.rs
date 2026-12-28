//! Keeping access to the game folder in the macOS sandbox of the store build (feature `store`):
//! when the player picks the folder, a read-only, app-scoped security-scoped bookmark of it is
//! kept in the user settings (`dataBookmark`, base64), and each start resolves it and keeps the
//! access for the whole run. On every other build nothing is created and nothing is resolved.

use std::path::{Path, PathBuf};

use crate::install::SECTION;
use crate::userdir;

/// The key of the bookmark, next to the folder's path.
const KEY: &str = "dataBookmark";

/// Whether this build keeps a bookmark.
const ACTIVE: bool = cfg!(all(feature = "store", target_os = "macos"));

/// Keeps a bookmark of the folder `dir` the player picked, or clears the old one when none can be
/// made, so that it never leads to another folder. Failures are warnings.
pub fn picked(user: &Path, dir: &Path) {
    if !ACTIVE {
        return;
    }
    let bytes = sys::create(dir).unwrap_or_else(|e| {
        crate::sayln!("rustyzoo: warning: no access kept to the game folder: {e}");
        Vec::new()
    });
    if let Err(e) = save(user, &bytes) {
        crate::sayln!("rustyzoo: warning: the access to the game folder is not remembered: {e}");
    }
}

/// Resolves the kept bookmark, starts the access to its folder (kept until the process ends),
/// refreshes a stale bookmark and gives the folder; `None` without a bookmark or when it no longer
/// resolves (a warning), which leaves the player to pick the folder again.
pub fn resolve(user: &Path) -> Option<PathBuf> {
    if !ACTIVE {
        return None;
    }
    let (dir, stale) = match sys::resolve(&load(user)?) {
        Ok(found) => found,
        Err(e) => {
            crate::sayln!("rustyzoo: warning: the game folder is no longer reachable: {e}");
            return None;
        }
    };
    if stale {
        picked(user, &dir);
    }
    Some(dir)
}

/// Writes the bookmark `bytes` into the settings; none clears it.
pub fn save(user: &Path, bytes: &[u8]) -> Result<(), String> {
    userdir::save(user, SECTION, KEY, &encode(bytes))
}

/// The bookmark in the settings; none when missing, empty or not base64.
pub fn load(user: &Path) -> Option<Vec<u8>> {
    decode(&userdir::setting(user, SECTION, KEY)?).filter(|bytes| !bytes.is_empty())
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                char::from(ALPHABET[(n >> (18 - 6 * i) & 63) as usize])
            } else {
                '='
            });
        }
    }
    out
}

fn decode(text: &str) -> Option<Vec<u8>> {
    let text = text.trim().as_bytes();
    if !text.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    for (k, chunk) in text.chunks(4).enumerate() {
        let last = (k + 1) * 4 == text.len();
        let pad = chunk.iter().rev().take_while(|&&c| c == b'=').count();
        if pad > 2 || (pad > 0 && !last) {
            return None;
        }
        let mut n = 0u32;
        for &c in &chunk[..4 - pad] {
            n = n << 6 | ALPHABET.iter().position(|&a| a == c)? as u32;
        }
        n <<= 6 * pad;
        out.extend(&n.to_be_bytes()[1..4 - pad]);
    }
    Some(out)
}

/// The bookmark calls of CoreFoundation.
#[cfg(all(feature = "store", target_os = "macos"))]
mod sys {
    use std::ffi::{OsString, c_void};
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    use std::path::{Path, PathBuf};
    use std::ptr::null;

    type Ref = *const c_void;
    /// With the security scope, read access only.
    const CREATE: usize = 1 << 11 | 1 << 12;
    /// With the security scope.
    const RESOLVE: usize = 1 << 10;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFURLCreateFromFileSystemRepresentation(a: Ref, p: *const u8, n: isize, dir: u8) -> Ref;
        fn CFURLCreateBookmarkData(a: Ref, url: Ref, o: usize, k: Ref, r: Ref, e: *mut Ref) -> Ref;
        fn CFURLCreateByResolvingBookmarkData(
            a: Ref,
            data: Ref,
            o: usize,
            r: Ref,
            k: Ref,
            stale: *mut u8,
            e: *mut Ref,
        ) -> Ref;
        fn CFURLStartAccessingSecurityScopedResource(url: Ref) -> u8;
        fn CFURLGetFileSystemRepresentation(url: Ref, base: u8, buf: *mut u8, max: isize) -> u8;
        fn CFDataCreate(a: Ref, bytes: *const u8, n: isize) -> Ref;
        fn CFDataGetLength(data: Ref) -> isize;
        fn CFDataGetBytePtr(data: Ref) -> *const u8;
        fn CFRelease(object: Ref);
    }

    /// An owned CoreFoundation object.
    struct Owned(Ref);

    impl Owned {
        fn new(object: Ref, what: &str, error: Ref) -> Result<Self, String> {
            if !error.is_null() {
                unsafe { CFRelease(error) };
            }
            if object.is_null() {
                Err(format!("{what} failed"))
            } else {
                Ok(Self(object))
            }
        }
    }

    impl Drop for Owned {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) }
        }
    }

    fn url_of(path: &Path) -> Result<Owned, String> {
        let bytes = path.as_os_str().as_bytes();
        let url = unsafe {
            CFURLCreateFromFileSystemRepresentation(null(), bytes.as_ptr(), bytes.len() as isize, 1)
        };
        Owned::new(url, "the folder's address", null())
    }

    /// The read-only app-scoped bookmark of the folder `dir`.
    pub fn create(dir: &Path) -> Result<Vec<u8>, String> {
        let url = url_of(dir)?;
        let mut error = null();
        let data =
            unsafe { CFURLCreateBookmarkData(null(), url.0, CREATE, null(), null(), &mut error) };
        let data = Owned::new(data, "the bookmark", error)?;
        // SAFETY: the pointer and the length are those of `data`, alive here.
        Ok(unsafe {
            std::slice::from_raw_parts(CFDataGetBytePtr(data.0), CFDataGetLength(data.0) as usize)
        }
        .to_vec())
    }

    /// The folder of `bookmark`, with its access started for the rest of the run, and whether the
    /// bookmark is stale.
    pub fn resolve(bookmark: &[u8]) -> Result<(PathBuf, bool), String> {
        let data = Owned::new(
            unsafe { CFDataCreate(null(), bookmark.as_ptr(), bookmark.len() as isize) },
            "the bookmark data",
            null(),
        )?;
        let (mut stale, mut error) = (0u8, null());
        let url = unsafe {
            CFURLCreateByResolvingBookmarkData(
                null(),
                data.0,
                RESOLVE,
                null(),
                null(),
                &mut stale,
                &mut error,
            )
        };
        let url = Owned::new(url, "resolving the bookmark", error)?;
        if unsafe { CFURLStartAccessingSecurityScopedResource(url.0) } == 0 {
            return Err("the access was refused".into());
        }
        // The access is never stopped: the URL stays alive until the process ends.
        let url = std::mem::ManuallyDrop::new(url);
        let mut buf = vec![0u8; 4096];
        if unsafe { CFURLGetFileSystemRepresentation(url.0, 1, buf.as_mut_ptr(), 4096) } == 0 {
            return Err("the folder has no path".into());
        }
        buf.truncate(buf.iter().position(|&b| b == 0).unwrap_or(buf.len()));
        let dir = PathBuf::from(OsString::from_vec(buf));
        Ok((dir, stale != 0))
    }
}

/// No bookmark outside the store build on macOS.
#[cfg(not(all(feature = "store", target_os = "macos")))]
mod sys {
    use std::path::{Path, PathBuf};

    pub fn create(_: &Path) -> Result<Vec<u8>, String> {
        Err("no bookmarks on this build".into())
    }

    pub fn resolve(_: &[u8]) -> Result<(PathBuf, bool), String> {
        Err("no bookmarks on this build".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::TempDir;

    #[test]
    fn the_settings_keep_a_bookmark_and_give_it_back() {
        let tree = TempDir::new("bookmark-settings");
        let user = tree.0.as_path();
        assert_eq!(load(user), None);
        for len in [1, 2, 3, 4, 700, 100_000] {
            let bytes: Vec<u8> = (0..len).map(|i| (i * 7 + 3) as u8).collect();
            save(user, &bytes).unwrap();
            assert_eq!(load(user), Some(bytes));
        }
        // Another key and the folder's path are left alone.
        userdir::save(user, SECTION, "data", "/some/dir").unwrap();
        assert_eq!(
            userdir::setting(user, SECTION, "data").as_deref(),
            Some("/some/dir")
        );
        assert!(load(user).is_some());
        // Cleared, empty, or not base64: no bookmark.
        save(user, &[]).unwrap();
        assert_eq!(load(user), None);
        for text in [
            "0", "-1", "A", "AAA", "AA=A", "=AAA", "AAAA====", "é", "AA\u{0}A",
        ] {
            userdir::save(user, SECTION, KEY, text).unwrap();
            assert_eq!(load(user), None, "{text:?}");
        }
        assert_eq!(decode("aGk="), Some(b"hi".to_vec()));
        assert_eq!(encode(b"hi"), "aGk=");
    }

    #[cfg(not(all(feature = "store", target_os = "macos")))]
    #[test]
    fn other_builds_make_and_resolve_nothing() {
        let tree = TempDir::new("bookmark-off");
        picked(&tree.0, &tree.0);
        assert_eq!(load(&tree.0), None);
        save(&tree.0, b"x").unwrap();
        assert_eq!(resolve(&tree.0), None);
    }
}
