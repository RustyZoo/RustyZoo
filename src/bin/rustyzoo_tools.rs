//! The tools of the website, a second program beside the game: no window, no sound, no game files.
//! It is built for the browser only (`web/build.sh`, docs/web.md); elsewhere it does nothing. The page
//! calls it through `web/tools/api.js`.

use std::cell::RefCell;
use std::ffi::{CString, c_char};

thread_local! {
    /// The text of the last answer, kept until the next one.
    static ANSWER: RefCell<CString> = RefCell::default();
}

/// The report on a saved zoo, the `len` bytes at `bytes`, as JSON (`rustyzoo::zoo::report`): a text
/// ended by a NUL, good until the next call.
///
/// # Safety
/// `bytes` points to `len` bytes that nobody changes during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rustyzoo_save_report(bytes: *const u8, len: usize) -> *const c_char {
    // SAFETY: the caller's promise.
    let bytes = unsafe { std::slice::from_raw_parts(bytes, len) };
    // JSON writes a NUL as an escape, so the text holds none.
    let text = CString::new(rustyzoo::zoo::report(bytes)).unwrap_or_default();
    ANSWER.with_borrow_mut(|answer| {
        *answer = text;
        answer.as_ptr()
    })
}

fn main() {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    #[test]
    fn the_answer_is_the_report_even_on_no_bytes() {
        for bytes in [&b""[..], b"TZFB\x01\0\0\0"] {
            // SAFETY: a slice, and the text is read before the next call.
            let text = unsafe {
                CStr::from_ptr(rustyzoo_save_report(bytes.as_ptr(), bytes.len()))
            };
            assert_eq!(text.to_str(), Ok(&*rustyzoo::zoo::report(bytes)));
        }
    }
}
