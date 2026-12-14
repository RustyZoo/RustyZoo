//! The iOS shell (docs/ios.md): the entry through SDL, which owns the application's run loop, and
//! the pick of the game folder, whose files are copied once into the app's own storage.

use std::ffi::{CStr, CString, c_char, c_int};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rustyzoo::{install, userdir};
use sdl3::sys::main::SDL_RunApp;

/// Where the launcher waits for the folder: `Some(None)` is a pick that gave nothing.
pub type Slot = Arc<Mutex<Option<Option<PathBuf>>>>;

static WAITING: Mutex<Option<Slot>> = Mutex::new(None);

unsafe extern "C" {
    /// `ios/picker.m`: shows the picker, which ends in [`rustyzoo_ios_picked`].
    fn rustyzoo_ios_pick_folder();
}

/// Runs the program under SDL's application delegate, which calls [`super::start`] once the system
/// has started the application, and gives its exit code.
pub fn run_app() -> u8 {
    let args: Vec<CString> = std::env::args_os()
        .filter_map(|arg| CString::new(arg.into_vec()).ok())
        .collect();
    let mut argv: Vec<*mut c_char> = args
        .iter()
        .map(|arg| arg.as_ptr().cast_mut())
        .chain([std::ptr::null_mut()])
        .collect();
    // SAFETY: `argv` holds NUL-terminated strings and a closing NULL that outlive the call, which
    // returns when the application ends.
    let code = unsafe {
        SDL_RunApp(
            args.len() as c_int,
            argv.as_mut_ptr(),
            Some(entry),
            std::ptr::null_mut(),
        )
    };
    u8::try_from(code).unwrap_or(1)
}

extern "C" fn entry(_argc: c_int, _argv: *mut *mut c_char) -> c_int {
    c_int::from(super::start())
}

/// Shows the folder picker; the folder copied into the app's storage (none when the player closed
/// the picker, or the folder holds no game) lands in `slot`.
pub fn pick_folder(slot: Slot) {
    if let Ok(mut waiting) = WAITING.lock() {
        *waiting = Some(slot);
    }
    // SAFETY: the function takes no argument; the picker runs on the main queue.
    unsafe { rustyzoo_ios_pick_folder() }
}

/// The answer of the picker, on the main thread: the path the player picked, or NULL.
#[unsafe(no_mangle)]
pub extern "C" fn rustyzoo_ios_picked(path: *const c_char) {
    let slot = WAITING.lock().ok().and_then(|mut waiting| waiting.take());
    let Some(slot) = slot else { return };
    // SAFETY: the picker passes a NUL-terminated string that lives for the call.
    let from = (!path.is_null()).then(|| {
        PathBuf::from(std::ffi::OsStr::from_bytes(
            unsafe { CStr::from_ptr(path) }.to_bytes(),
        ))
    });
    // The copy takes a while: the main thread goes on serving the window.
    std::thread::spawn(move || {
        let imported = from.and_then(|from| import(&from));
        if let Ok(mut slot) = slot.lock() {
            *slot = Some(imported);
        }
    });
}

/// Copies the files of the game folder `from` into the user folder; the copy's path. A failure is
/// a warning.
fn import(from: &Path) -> Option<PathBuf> {
    let Some(user) = userdir::dir() else {
        eprintln!("rustyzoo: warning: the system gives no user folder, the game is not imported");
        return None;
    };
    let to = user.join(install::IMPORTED);
    match install::import(from, &to) {
        Ok(bytes) => {
            eprintln!("rustyzoo: imported {bytes} bytes of the game folder");
            Some(to)
        }
        Err(e) => {
            eprintln!("rustyzoo: warning: the game folder is not imported: {e}");
            None
        }
    }
}
