//! The tools of the website with game files, a third program beside the game and the small tools: one
//! call, the report on a saved zoo with its `game` block, read from the game files that the page
//! mounted at `/zt` (`web/tools/game_worker.js`). It is built for the browser only (`web/build.sh`,
//! docs/web.md); elsewhere it does nothing.

use std::cell::RefCell;
use std::ffi::{CString, c_char};
use std::path::Path;
use std::ptr::null;

use rustyzoo::vfs::Vfs;

/// Where the page mounts the game files.
const GAME: &str = "/zt";

thread_local! {
    /// The text of the last answer, kept until the next one.
    static ANSWER: RefCell<CString> = RefCell::default();
}

/// The report on the saved zoo `bytes`, with the `game` block read from the game files in `dir`;
/// none when `dir` is not a game: no ini file that opens, or no `.ai` file (every install has
/// them, in its archives or loose), which a folder with only an ini file lacks.
fn report_in(bytes: &[u8], dir: &Path) -> Option<String> {
    let vfs = Vfs::open(dir).ok()?;
    if vfs.list(Some("*.ai")).is_empty() {
        return None;
    }
    Some(rustyzoo::zoo::report_with_game(bytes, &vfs))
}

/// [`report_in`] for the `len` bytes at `bytes` and the files at `/zt`, as a text ended by a NUL,
/// good until the next call; null when the game files do not open.
///
/// # Safety
/// `bytes` points to `len` bytes that nobody changes during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rustyzoo_save_report_game(bytes: *const u8, len: usize) -> *const c_char {
    // SAFETY: the caller's promise.
    let bytes = unsafe { std::slice::from_raw_parts(bytes, len) };
    let Some(text) = report_in(bytes, Path::new(GAME)) else {
        return null();
    };
    // JSON writes a NUL as an escape, so the text holds none.
    let text = CString::new(text).unwrap_or_default();
    ANSWER.with_borrow_mut(|answer| {
        *answer = text;
        answer.as_ptr()
    })
}

fn main() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_that_is_not_a_game_gives_no_report() {
        let dir = std::env::temp_dir().join(format!("rustyzoo-tools-game-{}", std::process::id()));
        assert_eq!(report_in(b"TZFB", &dir), None);
        assert_eq!(report_in(b"", Path::new("/")), None);
        // An ini file alone is no game; with a `.ai` file the report is the one with a `game` block.
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("zoo.ini"), "[x]\n").unwrap();
        assert_eq!(report_in(b"TZFB", &dir), None);
        std::fs::write(dir.join("a.ai"), "[x]\n").unwrap();
        let text = report_in(b"TZFB", &dir).unwrap();
        assert_eq!(
            text,
            rustyzoo::zoo::report_with_game(b"TZFB", &Vfs::open(&dir).unwrap())
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
