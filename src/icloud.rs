//! Whether the app's iCloud container can be used (docs/ios.md): the shim `ios/icloud.m` asks the
//! system at launch, when the app comes back to the foreground and when the account changes, and
//! its answer waits here. Only iOS has one; an unsigned build, no account or iCloud Drive off for
//! the app leave it off. While it is on, and the launcher's "Sync saves with iCloud" box is ticked
//! (`[RustyZoo] icloudSync`, on by default), the saves of the local folder and of the container's
//! `Documents` are synced at each answer and after each save, in the background. Each answer
//! carries a hash of the account (never its token): when it differs from the one of the last
//! sync, the manifest of the old account goes and the saves are synced by date. What the last sync
//! could not do waits in [`fault`] until a sync without a failure.

use std::ffi::{CStr, c_char, c_int};
use std::io;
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

/// The shim's last answer, with the hash of its account (empty when off).
static ANSWER: Mutex<Option<(Icloud, String)>> = Mutex::new(None);

/// What a sync could not do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Fault {
    /// iCloud (or the device) is full.
    Full,
    /// iCloud cannot be reached.
    Offline,
    /// Anything else.
    Failed,
}

/// What the last sync could not do; `None` after a sync without a failure.
static FAULT: Mutex<Option<Fault>> = Mutex::new(None);

/// The settings key of the "Sync saves with iCloud" box.
const KEY: &str = "icloudSync";

/// The name of the file that keeps the account of the last sync, in the user folder.
const ACCOUNT: &str = "icloud-account.txt";

#[cfg(target_os = "ios")]
unsafe extern "C" {
    /// `ios/icloud.m`: asks now, at each return to the foreground and at each change of account;
    /// each answer ends in [`rustyzoo_icloud_status`].
    fn rustyzoo_icloud_start();
    /// `ios/icloud.m`: the coordinated copy of a file over another, keeping its date; 0 when
    /// done, else a copy code ([`copied`]). It waits for the coordinator (and the download of a
    /// container file): never on the main thread.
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
        copied(unsafe { rustyzoo_icloud_copy(from.as_ptr(), to.as_ptr()) })
    }

    fn download(&self, path: &Path) {
        use std::os::unix::ffi::OsStrExt;
        if let Ok(path) = std::ffi::CString::new(path.as_os_str().as_bytes()) {
            // SAFETY: the string is NUL-terminated and lives for the call.
            unsafe { rustyzoo_icloud_download(path.as_ptr()) }
        }
    }
}

/// The shim's copy codes (the same numbers in `ios/icloud.m`): 0 done, else why not.
#[cfg(any(target_os = "ios", test))]
const COPY_FULL: c_int = 1;
#[cfg(any(target_os = "ios", test))]
const COPY_OFFLINE: c_int = 2;

/// The copy code `code` of the shim as a result.
#[cfg(any(target_os = "ios", test))]
fn copied(code: c_int) -> io::Result<()> {
    match code {
        0 => Ok(()),
        COPY_FULL => Err(io::ErrorKind::StorageFull.into()),
        COPY_OFFLINE => Err(io::ErrorKind::NetworkDown.into()),
        _ => Err(io::Error::other("the coordinated copy failed")),
    }
}

/// Syncs the saves with the container, on a thread of its own, when iCloud is on (iOS only); it
/// returns at once.
pub(crate) fn sync() {
    let (state, account) = answer();
    if !matches!(state, Icloud::Ready(_)) {
        return;
    }
    let (Some(local), Some(user)) = (rustyzoo::userdir::saved_games(), rustyzoo::userdir::dir())
    else {
        return;
    };
    std::thread::spawn(move || sync_now((&state, &account), &local, &user, &Coordinated));
}

/// When `state` is on with `account` and the box is ticked in the settings of the user folder
/// `user`, `local` and the container's `Documents` are synced with `copier` ([`savesync::sync`]),
/// noted in the manifest of `user`; failures are warnings, and the worst is kept in [`fault`].
fn sync_now((state, account): (&Icloud, &str), local: &Path, user: &Path, copier: &dyn Copier) {
    let Icloud::Ready(container) = state else {
        return;
    };
    if !enabled(Some(user)) {
        return;
    }
    let _one = SYNCING.lock();
    let manifest = user.join(MANIFEST);
    let remote = container.join("Documents");
    let failed = match same_account(account, local, user) {
        Ok(()) => savesync::sync(local, &remote, &manifest, copier),
        Err(failed) => vec![failed],
    };
    for (name, why) in &failed {
        eprintln!("rustyzoo: warning: iCloud: {name} not copied: {why}");
    }
    let worst = failed.iter().map(|(_, e)| fault_of(e)).min();
    if let Ok(mut slot) = FAULT.lock() {
        *slot = worst;
    }
}

/// Keeps `account` in the user folder `user`. When it replaces another, the manifest of that one
/// first gives way to one that syncs by date ([`savesync::Manifest::by_date`]): every save stays,
/// on both sides, and none becomes a conflict.
fn same_account(account: &str, local: &Path, user: &Path) -> Result<(), (String, io::Error)> {
    let kept = user.join(ACCOUNT);
    let before = std::fs::read_to_string(&kept).ok();
    if before.as_deref() == Some(account) {
        return Ok(());
    }
    if before.is_some() {
        eprintln!("rustyzoo: iCloud: another account, its saves are synced by date");
        let by_date = savesync::Manifest::by_date(local);
        by_date
            .save(&user.join(MANIFEST))
            .map_err(|e| (MANIFEST.to_string(), e))?;
    }
    std::fs::write(&kept, account).map_err(|e| (ACCOUNT.to_string(), e))
}

/// What a failed copy says to the player.
fn fault_of(error: &io::Error) -> Fault {
    use io::ErrorKind::*;
    match error.kind() {
        StorageFull | QuotaExceeded => Fault::Full,
        NetworkDown | NetworkUnreachable | HostUnreachable | NotConnected | TimedOut => {
            Fault::Offline
        }
        _ => Fault::Failed,
    }
}

/// What the last sync could not do, if anything.
pub(crate) fn fault() -> Option<Fault> {
    FAULT.lock().ok().and_then(|f| *f)
}

/// Whether the "Sync saves with iCloud" box is ticked in the settings of the folder `user`: yes
/// unless it says 0.
pub(crate) fn enabled(user: Option<&Path>) -> bool {
    user.and_then(|dir| rustyzoo::crash::consent(dir, KEY))
        .unwrap_or(true)
}

/// Keeps the box in the settings of the folder `user`; ticked, a sync starts.
pub(crate) fn set_enabled(user: &Path, on: bool) -> Result<(), String> {
    rustyzoo::crash::keep(user, KEY, on)?;
    if on {
        sync();
    }
    Ok(())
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
    answer().0
}

/// The state and its account, as the shim last answered.
fn answer() -> (Icloud, String) {
    let answer = ANSWER.lock().ok().and_then(|answer| answer.clone());
    answer.unwrap_or((Icloud::Off(Why::Checking), String::new()))
}

/// The shim's answer, from any thread: `state`, the container's path and the SHA-256 of the
/// account's token in hex (each NULL when there is none). On without both: no container.
#[unsafe(no_mangle)]
extern "C" fn rustyzoo_icloud_status(state: c_int, path: *const c_char, account: *const c_char) {
    // SAFETY: the shim passes NULL or NUL-terminated strings that live for the call.
    let text = |s: *const c_char| (!s.is_null()).then(|| unsafe { CStr::from_ptr(s) });
    let path = text(path).and_then(|p| p.to_str().ok()).map(PathBuf::from);
    let account = text(account).and_then(|a| a.to_str().ok());
    let account = account.filter(|a| a.len() == 64 && a.bytes().all(|b| b.is_ascii_hexdigit()));
    let answer = match (state, path, account) {
        (READY, Some(path), Some(account)) => (Icloud::Ready(path), account.to_string()),
        (NO_ACCOUNT, ..) => (Icloud::Off(Why::NoAccount), String::new()),
        _ => (Icloud::Off(Why::NoContainer), String::new()),
    };
    eprintln!("rustyzoo: iCloud: {:?}", answer.0);
    if let Ok(mut slot) = ANSWER.lock() {
        *slot = Some(answer);
    }
    sync();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;
    use std::fs;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "0123456789abcdef0123456789ABCDEF0123456789abcdef0123456789abcdef";

    /// The tests that sync, one at a time: each reads the last failure, which any sync sets.
    static ONE: Mutex<()> = Mutex::new(());

    /// A folder of its own for a test, empty.
    fn root(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("rustyzoo-icloud-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Writes `body` as `dir/name`, dated `secs` seconds after 1970.
    fn put(dir: &Path, name: &str, body: &str, secs: u64) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(name), body).unwrap();
        let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
        let file = fs::File::options().write(true).open(dir.join(name));
        file.unwrap().set_modified(t).unwrap();
    }

    fn read(dir: &Path, name: &str) -> String {
        fs::read_to_string(dir.join(name)).unwrap()
    }

    #[test]
    fn off_off_ios_and_the_shim_answers_on_ios() {
        assert_eq!(current(false), Icloud::Off(Why::Platform));
        assert_eq!(status(), Icloud::Off(Why::Platform));
        assert_eq!(current(true), Icloud::Off(Why::Checking));
        let dir = CString::new("/private/var/Mobile Documents/iCloud~com~rustyzoo~game").unwrap();
        let account = CString::new(B).unwrap();
        rustyzoo_icloud_status(READY, dir.as_ptr(), account.as_ptr());
        let ready = Icloud::Ready("/private/var/Mobile Documents/iCloud~com~rustyzoo~game".into());
        assert_eq!(current(true), ready);
        assert_eq!(answer().1, B);
        assert_eq!(current(false), Icloud::Off(Why::Platform));
        rustyzoo_icloud_status(NO_ACCOUNT, std::ptr::null(), std::ptr::null());
        assert_eq!(current(true), Icloud::Off(Why::NoAccount));
        assert_eq!(answer().1, "");
        // Ready without a path, unknown, negative and huge states: no container.
        for state in [READY, 0, 2, -1, c_int::MAX, c_int::MIN] {
            rustyzoo_icloud_status(state, std::ptr::null(), account.as_ptr());
            assert_eq!(current(true), Icloud::Off(Why::NoContainer), "{state}");
        }
        // Ready without an account hash, or with anything else: no container either.
        let long = format!("{B}0");
        for bad in ["", &B[1..], &long, &B.replace('a', "g"), "../../a"] {
            let bad = CString::new(bad).unwrap();
            rustyzoo_icloud_status(READY, dir.as_ptr(), bad.as_ptr());
            assert_eq!(current(true), Icloud::Off(Why::NoContainer), "{bad:?}");
        }
        rustyzoo_icloud_status(READY, dir.as_ptr(), std::ptr::null());
        assert_eq!(current(true), Icloud::Off(Why::NoContainer));
    }

    #[test]
    fn a_sync_copies_both_ways_with_the_documents_of_the_container_only_when_on() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let root = root("sync");
        let (local, container) = (root.join("Saved Games"), root.join("container"));
        let manifest = root.join(MANIFEST);
        put(&local, "A.zoo", "a", 1000);
        for off in [
            Why::Platform,
            Why::Checking,
            Why::NoAccount,
            Why::NoContainer,
        ] {
            sync_now((&Icloud::Off(off), A), &local, &root, &Coordinated);
            assert!(!container.exists() && !manifest.exists(), "{off:?}");
        }
        let on = Icloud::Ready(container.clone());
        sync_now((&on, A), &local, &root, &Coordinated);
        assert_eq!(read(&container.join("Documents"), "A.zoo"), "a");
        assert!(savesync::Manifest::load(&manifest).0.contains_key("A.zoo"));
        // A save of another device comes back.
        put(&container.join("Documents"), "B.zoo", "b", 1000);
        sync_now((&on, A), &local, &root, &Coordinated);
        assert_eq!(read(&local, "B.zoo"), "b");
        // A container that cannot be written: a warning, and nothing noted.
        fs::remove_file(&manifest).unwrap();
        let file = root.join("file");
        fs::write(&file, "").unwrap();
        sync_now((&Icloud::Ready(file), A), &local, &root, &Coordinated);
        assert!(!manifest.exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn another_account_drops_the_manifest_and_syncs_by_date_keeping_every_save() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let root = root("account");
        let local = root.join("Saved Games");
        let (first, second) = (root.join("a"), root.join("b"));
        put(&local, "Zoo.zoo", "mine", 1000);
        put(&local, "Old.zoo", "mine, old", 1000);
        sync_now(
            (&Icloud::Ready(first.clone()), A),
            &local,
            &root,
            &Coordinated,
        );
        assert_eq!(read(&root, ACCOUNT), A);
        assert_eq!(read(&first.join("Documents"), "Zoo.zoo"), "mine");
        // Signed out: nothing synced, every local save and the account kept.
        put(&second.join("Documents"), "Old.zoo", "theirs, newer", 2000);
        sync_now(
            (&Icloud::Off(Why::NoAccount), ""),
            &local,
            &root,
            &Coordinated,
        );
        assert_eq!(scan_names(&local), ["Old.zoo", "Zoo.zoo"]);
        assert_eq!(read(&root, ACCOUNT), A);
        // Another account: what the first one synced means nothing to its container. Each save
        // on both sides goes by date, with no conflict copy, and the others are copied over.
        put(&second.join("Documents"), "Zoo.zoo", "theirs, older", 500);
        put(&second.join("Documents"), "Theirs.zoo", "theirs", 500);
        let b = Icloud::Ready(second.clone());
        sync_now((&b, B), &local, &root, &Coordinated);
        assert_eq!(read(&local, "Old.zoo"), "theirs, newer");
        assert_eq!(read(&local, "Theirs.zoo"), "theirs");
        assert_eq!(read(&second.join("Documents"), "Zoo.zoo"), "mine");
        assert_eq!(scan_names(&local), ["Old.zoo", "Theirs.zoo", "Zoo.zoo"]);
        assert_eq!(scan_names(&second.join("Documents")), scan_names(&local));
        // Only the hash is kept, and the first account's container is untouched.
        assert_eq!(read(&root, ACCOUNT), B);
        assert_eq!(read(&first.join("Documents"), "Old.zoo"), "mine, old");
        let manifest = savesync::Manifest::load(&root.join(MANIFEST));
        assert!(manifest.0.values().all(|s| *s != savesync::UNKNOWN));
        assert_eq!(manifest.0.len(), 3);
        // The same account again: an ordinary sync, and a change on both sides is a conflict.
        put(&local, "Zoo.zoo", "mine again", 3000);
        put(&second.join("Documents"), "Zoo.zoo", "theirs again", 4000);
        sync_now((&b, B), &local, &root, &Coordinated);
        assert_eq!(scan_names(&local).len(), 4);
        // A user folder that cannot keep the account: nothing synced over the old manifest.
        fs::remove_file(root.join(ACCOUNT)).unwrap();
        fs::create_dir(root.join(ACCOUNT)).unwrap();
        put(&first.join("Documents"), "New.zoo", "new", 1);
        sync_now(
            (&Icloud::Ready(first.clone()), A),
            &local,
            &root,
            &Coordinated,
        );
        assert!(!local.join("New.zoo").exists());
        fs::remove_dir_all(&root).unwrap();
    }

    fn scan_names(dir: &Path) -> Vec<String> {
        savesync::scan(dir).into_keys().collect()
    }

    /// Copies with [`savesync::StdCopier`] unless told to fail.
    struct Failing(Option<io::ErrorKind>);

    impl Copier for Failing {
        fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
            match self.0 {
                Some(kind) => Err(kind.into()),
                None => savesync::StdCopier.copy(from, to),
            }
        }
    }

    #[test]
    fn the_last_failure_is_kept_until_a_sync_without_one() {
        use io::ErrorKind::*;
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let root = root("fault");
        let local = root.join("Saved Games");
        let on = Icloud::Ready(root.join("container"));
        put(&local, "A.zoo", "a", 1000);
        for (kind, want) in [
            (StorageFull, Fault::Full),
            (QuotaExceeded, Fault::Full),
            (NetworkDown, Fault::Offline),
            (TimedOut, Fault::Offline),
            (NotConnected, Fault::Offline),
            (PermissionDenied, Fault::Failed),
            (Other, Fault::Failed),
        ] {
            sync_now((&on, A), &local, &root, &Failing(Some(kind)));
            assert_eq!(fault(), Some(want), "{kind:?}");
            // Off, the box cleared: nothing runs, the last word stays.
            set_enabled(&root, false).unwrap();
            sync_now((&on, A), &local, &root, &Failing(None));
            assert_eq!(fault(), Some(want), "{kind:?}");
            set_enabled(&root, true).unwrap();
            sync_now((&on, A), &local, &root, &Failing(None));
            assert_eq!(fault(), None, "{kind:?}");
            fs::remove_file(root.join(MANIFEST)).unwrap();
            fs::remove_dir_all(root.join("container")).unwrap();
        }
        // The worst of several: full, then offline, then the rest.
        let failed = [Other, NetworkDown, StorageFull].map(|k| fault_of(&k.into()));
        assert_eq!(failed.into_iter().min(), Some(Fault::Full));
        // The shim's copy codes.
        assert!(copied(0).is_ok());
        assert_eq!(fault_of(&copied(COPY_FULL).unwrap_err()), Fault::Full);
        assert_eq!(fault_of(&copied(COPY_OFFLINE).unwrap_err()), Fault::Offline);
        for code in [-1, 3, c_int::MAX, c_int::MIN] {
            assert_eq!(
                fault_of(&copied(code).unwrap_err()),
                Fault::Failed,
                "{code}"
            );
        }
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_box_cleared_stops_the_sync() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let root = root("switch");
        let local = root.join("Saved Games");
        let container = root.join("container");
        let on = Icloud::Ready(container.clone());
        put(&local, "A.zoo", "a", 1000);
        // Missing, unreadable folder: on.
        assert!(enabled(None) && enabled(Some(&root)));
        for (value, synced) in [
            ("0", false),
            ("1", true),
            ("-1", true),
            ("2147483647", true),
            ("18446744073709551616", false),
            ("", true),
        ] {
            rustyzoo::userdir::save(&root, "RustyZoo", KEY, value).unwrap();
            assert_eq!(enabled(Some(&root)), synced, "{value}");
            sync_now((&on, A), &local, &root, &Coordinated);
            assert_eq!(container.exists(), synced, "{value}");
            let _ = fs::remove_dir_all(&container);
            let _ = fs::remove_file(root.join(MANIFEST));
        }
        set_enabled(&root, false).unwrap();
        assert!(!enabled(Some(&root)));
        set_enabled(&root, true).unwrap();
        assert!(enabled(Some(&root)));
        fs::remove_dir_all(&root).unwrap();
    }
}
