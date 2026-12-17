//! Whether the app's iCloud container can be used (docs/ios.md): the shim `ios/icloud.m` asks the
//! system at launch, when the app comes back to the foreground and when the account changes, and
//! its answer waits here. Only iOS has one; an unsigned build, no account or iCloud Drive off for
//! the app leave it off. While it is on, the saves of the local folder and of the container's
//! `Documents` are synced at each answer and after each save, in the background.

use std::ffi::{CStr, c_char, c_int};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rustyzoo::savesync::{self, Copier};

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
    /// `ios/icloud.m`: asks now, at each return to the foreground and at each change of account;
    /// each answer ends in [`rustyzoo_icloud_status`].
    fn rustyzoo_icloud_start();
    /// `ios/icloud.m`: the coordinated copy of a file over another, keeping its date; 0 when
    /// done. It waits for the coordinator (and the download of a container file): never on the
    /// main thread.
    fn rustyzoo_icloud_copy(from: *const c_char, to: *const c_char) -> c_int;
    /// `ios/icloud.m`: starts the download of a file of the container; failures are logged.
    fn rustyzoo_icloud_download(path: *const c_char);
}

/// The name of the manifest of the syncs, in the user folder.
const MANIFEST: &str = "icloud-sync.txt";

/// One sync at a time.
static SYNCING: Mutex<()> = Mutex::new(());

/// Copies through the shim's file coordinator (iOS only: nothing is synced elsewhere).
#[cfg(target_os = "ios")]
struct Coordinated;
#[cfg(not(target_os = "ios"))]
use savesync::StdCopier as Coordinated;

#[cfg(target_os = "ios")]
impl Copier for Coordinated {
    fn copy(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        use std::os::unix::ffi::OsStrExt;
        let c = |p: &Path| std::ffi::CString::new(p.as_os_str().as_bytes());
        let (from, to) = (c(from)?, c(to)?);
        // SAFETY: both strings are NUL-terminated and live for the call, made off the main thread.
        match unsafe { rustyzoo_icloud_copy(from.as_ptr(), to.as_ptr()) } {
            0 => Ok(()),
            _ => Err(std::io::Error::other("the coordinated copy failed")),
        }
    }

    fn download(&self, path: &Path) {
        use std::os::unix::ffi::OsStrExt;
        if let Ok(path) = std::ffi::CString::new(path.as_os_str().as_bytes()) {
            // SAFETY: the string is NUL-terminated and lives for the call.
            unsafe { rustyzoo_icloud_download(path.as_ptr()) }
        }
    }
}

/// Syncs the saves with the container, on a thread of its own, when iCloud is on (iOS only); it
/// returns at once.
pub(crate) fn sync() {
    let state = status();
    if !matches!(state, Icloud::Ready(_)) {
        return;
    }
    let (Some(local), Some(user)) = (rustyzoo::userdir::saved_games(), rustyzoo::userdir::dir())
    else {
        return;
    };
    std::thread::spawn(move || sync_now(&state, &local, &user.join(MANIFEST), &Coordinated));
}

/// When `state` is on, `local` and the container's `Documents` are synced with `copier`
/// ([`savesync::sync`]), noted in the manifest file `manifest`; failures are warnings.
fn sync_now(state: &Icloud, local: &Path, manifest: &Path, copier: &dyn Copier) {
    let Icloud::Ready(container) = state else {
        return;
    };
    let _one = SYNCING.lock();
    let remote = container.join("Documents");
    for (name, why) in savesync::sync(local, &remote, manifest, copier) {
        eprintln!("rustyzoo: warning: iCloud: {name} not copied: {why}");
    }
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
    sync();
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

    #[test]
    fn a_sync_copies_both_ways_with_the_documents_of_the_container_only_when_on() {
        let root = std::env::temp_dir().join(format!("rustyzoo-icloud-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (local, container) = (root.join("Saved Games"), root.join("container"));
        let manifest = root.join(MANIFEST);
        std::fs::create_dir_all(&local).unwrap();
        std::fs::write(local.join("A.zoo"), "a").unwrap();
        for off in [
            Why::Platform,
            Why::Checking,
            Why::NoAccount,
            Why::NoContainer,
        ] {
            sync_now(&Icloud::Off(off), &local, &manifest, &Coordinated);
            assert!(!container.exists() && !manifest.exists(), "{off:?}");
        }
        sync_now(
            &Icloud::Ready(container.clone()),
            &local,
            &manifest,
            &Coordinated,
        );
        let copied = std::fs::read_to_string(container.join("Documents/A.zoo"));
        assert_eq!(copied.unwrap(), "a");
        assert!(savesync::Manifest::load(&manifest).0.contains_key("A.zoo"));
        // A save of another device comes back.
        std::fs::write(container.join("Documents/B.zoo"), "b").unwrap();
        sync_now(
            &Icloud::Ready(container.clone()),
            &local,
            &manifest,
            &Coordinated,
        );
        assert_eq!(std::fs::read_to_string(local.join("B.zoo")).unwrap(), "b");
        // A container that cannot be written: a warning, and nothing noted.
        std::fs::remove_file(&manifest).unwrap();
        let file = root.join("file");
        std::fs::write(&file, "").unwrap();
        sync_now(&Icloud::Ready(file), &local, &manifest, &Coordinated);
        assert!(!manifest.exists());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
