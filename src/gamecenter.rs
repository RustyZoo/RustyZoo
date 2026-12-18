//! Game Center sign-in of the Apple store builds (iOS, and the Mac App Store build: feature
//! `store`), opt-in: the launcher's "Game Center" box (`[RustyZoo] gameCenter`, off by default).
//! While it is off nothing calls GameKit. On, at a start or when the box is ticked, the shim
//! `apple/gamecenter.m` signs the local player in, once per run, and its answer waits here for the
//! launcher's line. Only the player's alias is shown; nothing of the player is kept.

use std::ffi::{CStr, c_char, c_int};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// Whether this build has Game Center: iOS, and the Mac App Store build.
pub(crate) const BUILT: bool = cfg!(any(
    target_os = "ios",
    all(target_os = "macos", feature = "store")
));

/// The settings key of the box.
const KEY: &str = "gameCenter";

/// Where the sign-in stands in this run.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Status {
    /// Not asked.
    Off,
    /// Asked, no answer yet.
    Checking,
    /// Signed in, with the player's alias (empty when Game Center gives none).
    SignedIn(String),
    /// The player is not signed in (cancelled, or no account).
    NotSignedIn,
    /// Game Center answered with an error (an unsigned build, offline...).
    Failed,
}

/// The shim's answers (the same numbers in `apple/gamecenter.m`).
const SIGNED_IN: c_int = 1;
const NOT_SIGNED_IN: c_int = 2;

static STATUS: Mutex<Status> = Mutex::new(Status::Off);

/// The sign-in was asked in this run.
static ASKED: AtomicBool = AtomicBool::new(false);

#[cfg(any(target_os = "ios", all(target_os = "macos", feature = "store")))]
unsafe extern "C" {
    /// `apple/gamecenter.m`: sets the authentication handler of the local player; each answer
    /// ends in [`rustyzoo_gamecenter_status`].
    fn rustyzoo_gamecenter_sign_in();
}

/// Asks the shim to sign in, and waits for its answer.
fn sign_in() {
    set(Status::Checking);
    // SAFETY: the function takes no argument; GameKit answers later on the main thread.
    #[cfg(any(target_os = "ios", all(target_os = "macos", feature = "store")))]
    unsafe {
        rustyzoo_gamecenter_sign_in()
    }
}

/// Whether the box is ticked in the settings of the folder `user`: no unless it says 1.
pub(crate) fn enabled(user: Option<&Path>) -> bool {
    user.and_then(|dir| rustyzoo::crash::consent(dir, KEY))
        .unwrap_or(false)
}

/// At a start: signs in when this build has Game Center and the box is ticked.
pub(crate) fn start(user: Option<&Path>) {
    ask(BUILT && enabled(user), &ASKED, sign_in);
}

/// Keeps the box in the settings of the folder `user` (none: kept nowhere); ticked, signs in.
pub(crate) fn set_enabled(user: Option<&Path>, on: bool) -> Result<(), String> {
    ask(BUILT && on, &ASKED, sign_in);
    user.map_or(Ok(()), |dir| rustyzoo::crash::keep(dir, KEY, on))
}

/// Calls `sign_in` when `on`, once: `asked` remembers it.
fn ask(on: bool, asked: &AtomicBool, sign_in: impl FnOnce()) {
    if on && !asked.swap(true, Ordering::SeqCst) {
        sign_in();
    }
}

/// The state now.
pub(crate) fn status() -> Status {
    STATUS.lock().map_or(Status::Off, |s| s.clone())
}

fn set(status: Status) {
    if let Ok(mut now) = STATUS.lock() {
        *now = status;
    }
}

/// The shim's answer, on the main thread: `state` and the player's alias (NULL when not signed in).
#[unsafe(no_mangle)]
extern "C" fn rustyzoo_gamecenter_status(state: c_int, alias: *const c_char) {
    // SAFETY: the shim passes NULL or a NUL-terminated string that lives for the call.
    let alias = (!alias.is_null()).then(|| unsafe { CStr::from_ptr(alias) });
    set(answer(state, alias.map(|a| a.to_string_lossy())));
}

/// What the shim's answer means: an alias keeps its first 64 printable characters.
fn answer(state: c_int, alias: Option<std::borrow::Cow<str>>) -> Status {
    match state {
        SIGNED_IN => {
            let alias = alias.unwrap_or_default();
            let alias = alias.chars().filter(|c| !c.is_control()).take(64);
            Status::SignedIn(alias.collect::<String>().trim().to_string())
        }
        NOT_SIGNED_IN => Status::NotSignedIn,
        _ => Status::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn the_sign_in_is_asked_only_when_on_and_once() {
        let calls = Cell::new(0);
        let asked = AtomicBool::new(false);
        let call = || calls.set(calls.get() + 1);
        ask(false, &asked, call);
        ask(false, &asked, call);
        assert_eq!(calls.get(), 0, "off: GameKit is never called");
        ask(true, &asked, call);
        ask(true, &asked, call);
        ask(false, &asked, call);
        assert_eq!(calls.get(), 1, "once per run");
        // The box is kept; a build without Game Center never asks.
        let user = std::env::temp_dir().join(format!("rustyzoo-gc-{}", std::process::id()));
        std::fs::create_dir_all(&user).unwrap();
        assert!(!enabled(Some(&user)) && !enabled(None), "off by default");
        set_enabled(Some(&user), true).unwrap();
        assert!(enabled(Some(&user)));
        start(Some(&user));
        assert!(BUILT || !ASKED.load(Ordering::SeqCst));
        set_enabled(Some(&user), false).unwrap();
        assert!(!enabled(Some(&user)));
        assert!(set_enabled(None, true).is_ok());
        std::fs::remove_dir_all(&user).unwrap();
    }

    #[test]
    fn the_answers_of_the_shim() {
        let alias = |a: &str| Some(std::borrow::Cow::Owned(a.to_string()));
        assert_eq!(
            answer(SIGNED_IN, alias(" Zoo\nKeeper ")),
            Status::SignedIn("ZooKeeper".into())
        );
        assert_eq!(answer(SIGNED_IN, None), Status::SignedIn(String::new()));
        let long = "x".repeat(1000);
        assert_eq!(
            answer(SIGNED_IN, alias(&long)),
            Status::SignedIn("x".repeat(64))
        );
        assert_eq!(answer(NOT_SIGNED_IN, alias("A")), Status::NotSignedIn);
        for state in [0, 3, -1, c_int::MAX] {
            assert_eq!(answer(state, None), Status::Failed);
        }
    }
}
