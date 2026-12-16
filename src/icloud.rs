//! Whether the app's iCloud container can be used (docs/ios.md): the shim `ios/icloud.m` asks the
//! system at launch and again when the account changes, and its answer waits here. Only iOS has
//! one; an unsigned build, no account or iCloud Drive off for the app leave it off. Nothing is
//! copied there yet.

use std::ffi::{CStr, c_char, c_int};
use std::path::PathBuf;
use std::sync::Mutex;

/// The state of iCloud for this app.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Icloud {
    Off(Why),
    /// The folder of the container.
    Ready(PathBuf),
}

/// Why iCloud is off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Why {
    /// Not iOS.
    Platform,
    /// No answer from the system yet.
    Checking,
    /// No account, or iCloud Drive off for the app.
    NoAccount,
    /// The system gives no container: an unsigned build, or iCloud unreachable.
    NoContainer,
}

/// The states of the shim's answer (the same numbers in `ios/icloud.m`).
const NO_ACCOUNT: c_int = 1;
const READY: c_int = 3;

/// The shim's last answer.
static ANSWER: Mutex<Option<Icloud>> = Mutex::new(None);

#[cfg(target_os = "ios")]
unsafe extern "C" {
    /// `ios/icloud.m`: asks now and at each change of account; each answer ends in
    /// [`rustyzoo_icloud_status`].
    fn rustyzoo_icloud_start();
}

/// Asks the system for the container, in the background (iOS only).
#[cfg(target_os = "ios")]
pub(crate) fn start() {
    // SAFETY: the function takes no argument; it runs its work on the main and background queues.
    unsafe { rustyzoo_icloud_start() }
}

/// The state now.
pub(crate) fn status() -> Icloud {
    current(cfg!(target_os = "ios"))
}

fn current(ios: bool) -> Icloud {
    if !ios {
        return Icloud::Off(Why::Platform);
    }
    let answer = ANSWER.lock().ok().and_then(|answer| answer.clone());
    answer.unwrap_or(Icloud::Off(Why::Checking))
}

/// The shim's answer, from any thread: `state` and the container's path (NULL when there is none).
#[unsafe(no_mangle)]
extern "C" fn rustyzoo_icloud_status(state: c_int, path: *const c_char) {
    // SAFETY: the shim passes NULL or a NUL-terminated string that lives for the call.
    let path = (!path.is_null()).then(|| unsafe { CStr::from_ptr(path) });
    let path = path.and_then(|p| p.to_str().ok()).map(PathBuf::from);
    let answer = match (state, path) {
        (READY, Some(path)) => Icloud::Ready(path),
        (NO_ACCOUNT, _) => Icloud::Off(Why::NoAccount),
        _ => Icloud::Off(Why::NoContainer),
    };
    eprintln!("rustyzoo: iCloud: {answer:?}");
    if let Ok(mut slot) = ANSWER.lock() {
        *slot = Some(answer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    #[test]
    fn off_off_ios_and_the_shim_answers_on_ios() {
        assert_eq!(current(false), Icloud::Off(Why::Platform));
        assert_eq!(status(), Icloud::Off(Why::Platform));
        assert_eq!(current(true), Icloud::Off(Why::Checking));
        let dir = CString::new("/private/var/Mobile Documents/iCloud~com~rustyzoo~game").unwrap();
        rustyzoo_icloud_status(READY, dir.as_ptr());
        let ready = Icloud::Ready("/private/var/Mobile Documents/iCloud~com~rustyzoo~game".into());
        assert_eq!(current(true), ready);
        assert_eq!(current(false), Icloud::Off(Why::Platform));
        rustyzoo_icloud_status(NO_ACCOUNT, std::ptr::null());
        assert_eq!(current(true), Icloud::Off(Why::NoAccount));
        // Ready without a path, unknown, negative and huge states: no container.
        for state in [READY, 0, 2, -1, c_int::MAX, c_int::MIN] {
            rustyzoo_icloud_status(state, std::ptr::null());
            assert_eq!(current(true), Icloud::Off(Why::NoContainer), "{state}");
        }
    }
}
