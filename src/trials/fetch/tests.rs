use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use ring::digest;

use super::*;
use crate::fixtures::TempDir;
use crate::trials::cab::tests::{build, stored};

/// A trial whose installer is `data`, with the size `size`.
fn trial(data: &[u8], size: u64) -> Trial {
    let sum = digest::digest(&digest::SHA256, data);
    let hex: String = sum.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    Trial {
        name: "t-trial",
        url: "https://official/t.exe",
        mirror: "https://mirror/t.exe",
        size,
        sha256: Box::leak(hex.into_boxed_str()),
    }
}

/// A server that holds `files`; any other URL fails.
fn server(files: &[(&str, &[u8])]) -> impl Fn(&str) -> Result<Box<dyn Read>, String> {
    let files: HashMap<String, Vec<u8>> = files
        .iter()
        .map(|(u, b)| (u.to_string(), b.to_vec()))
        .collect();
    move |url| match files.get(url) {
        Some(bytes) => Ok(Box::new(Cursor::new(bytes.clone()))),
        None => Err(format!("{url}: 404")),
    }
}

fn run(t: &Trial, dir: &TempDir, files: &[(&str, &[u8])]) -> (Result<PathBuf, String>, u64) {
    let progress = AtomicU64::new(0);
    let got = fetch(t, &dir.0, &server(files), &progress);
    (got, progress.load(Ordering::Relaxed))
}

#[test]
fn the_table_has_both_trials_with_valid_hashes() {
    let names: Vec<_> = TRIALS.iter().map(|t| t.name).collect();
    assert_eq!(names, ["base-trial", "expansion-trial"]);
    for t in &TRIALS {
        assert!(update::hex(t.sha256).is_some_and(|h| h.len() == 32));
        assert!(t.url.starts_with("https://") && t.mirror.starts_with("https://"));
        assert!(t.size > 0);
    }
}

#[test]
fn the_official_download_is_kept_with_its_progress() {
    let dir = TempDir::new("trials-official");
    let t = trial(b"installer", 9);
    let (got, progress) = run(&t, &dir, &[(t.url, b"installer")]);
    assert_eq!(fs::read(got.unwrap()).unwrap(), b"installer");
    assert_eq!(progress, 9);
}

#[test]
fn a_wrong_size_is_refused_and_removed() {
    let dir = TempDir::new("trials-size");
    let t = trial(b"installer", 10);
    let (got, _) = run(&t, &dir, &[(t.url, b"installer"), (t.mirror, b"installer")]);
    let e = got.unwrap_err();
    assert!(e.contains("9 bytes, not 10"), "{e}");
    assert!(!dir.0.join("download/t-trial.exe").exists());
}

#[test]
fn a_wrong_sha256_is_refused_and_removed() {
    let dir = TempDir::new("trials-sha");
    let t = trial(b"installer", 9);
    let (got, _) = run(&t, &dir, &[(t.url, b"INSTALLER"), (t.mirror, b"INSTALLER")]);
    got.unwrap_err();
    assert!(!dir.0.join("download/t-trial.exe").exists());
}

#[test]
fn the_mirror_serves_when_the_official_url_fails_or_lies() {
    let t = trial(b"installer", 9);
    let dir = TempDir::new("trials-mirror");
    let (got, progress) = run(&t, &dir, &[(t.mirror, b"installer")]);
    assert_eq!(fs::read(got.unwrap()).unwrap(), b"installer");
    assert_eq!(progress, 9);
    let dir = TempDir::new("trials-mirror-lie");
    let (got, _) = run(&t, &dir, &[(t.url, b"tampered!"), (t.mirror, b"installer")]);
    assert_eq!(fs::read(got.unwrap()).unwrap(), b"installer");
}

#[test]
fn both_urls_failing_gives_an_error_naming_both() {
    let dir = TempDir::new("trials-both");
    let t = trial(b"installer", 9);
    let (got, _) = run(&t, &dir, &[]);
    let e = got.unwrap_err();
    assert!(e.contains(t.url) && e.contains(t.mirror), "{e}");
    assert!(!dir.0.join("download/t-trial.exe").exists());
}

/// An installer with a cabinet of the license and the game ini.
fn installer(files: &[(&[u8], &[u8])]) -> Vec<u8> {
    let data: Vec<u8> = files.iter().flat_map(|f| f.1.to_vec()).collect();
    let mut at = 0;
    let list: Vec<_> = files
        .iter()
        .map(|(name, bytes)| {
            let file = (*name, 0, 0, at as u32, bytes.len() as u32);
            at += bytes.len();
            file
        })
        .collect();
    let cab = build(&[stored(&data, 1000)], &list);
    crate::pe::tests::library(&[], &[("CABFILE", &cab)])
}

const RTF: &[u8] = b"{\\rtf1 Terms of use.\\par}";

/// Writes `a.exe` and returns the trial whose table has its size and hash.
fn written(dir: &TempDir, name: &str, exe: &[u8]) -> (Trial, PathBuf) {
    dir.write(name, exe);
    (trial(exe, exe.len() as u64), dir.0.join(name))
}

#[test]
fn the_license_is_read_as_text() {
    let dir = TempDir::new("trials-eula");
    let (t, a) = written(
        &dir,
        "a.exe",
        &installer(&[(b"EULA.rtf", RTF), (b"zoo.ini", b"[x]")]),
    );
    assert_eq!(eula(&t, &a).unwrap().0.trim(), "Terms of use.");
    let (t, b) = written(&dir, "b.exe", &installer(&[(b"zoo.ini", b"[x]")]));
    eula(&t, &b).map(|_| ()).unwrap_err();
    let (t, c) = written(&dir, "c.exe", b"not a PE file");
    eula(&t, &c).map(|_| ()).unwrap_err();
    eula(&t, &dir.0.join("missing.exe"))
        .map(|_| ())
        .unwrap_err();
}

#[test]
fn a_file_that_is_not_the_table_installer_gives_no_license() {
    let dir = TempDir::new("trials-eula-swap");
    let (_, a) = written(
        &dir,
        "a.exe",
        &installer(&[(b"EULA.rtf", RTF), (b"zoo.ini", b"[x]")]),
    );
    let other = trial(b"some other bytes", 16);
    eula(&other, &a).map(|_| ()).unwrap_err();
    // The right hash with the wrong size is refused too.
    let exe = fs::read(&a).unwrap();
    eula(&trial(&exe, 1), &a).map(|_| ()).unwrap_err();
}

#[test]
fn extract_checks_the_installer_against_its_own_table_entry() {
    let dir = TempDir::new("trials-extract-check");
    let (t, a) = written(
        &dir,
        "a.exe",
        &installer(&[(b"EULA.rtf", RTF), (b"zoo.ini", b"[x]")]),
    );
    let (_, licensed) = eula(&t, &a).unwrap();
    extract(&trial(b"some other bytes", 16), &dir.0, licensed).unwrap_err();
    assert!(!dir.0.join("t-trial").exists() && !dir.0.join("t-trial.part").exists());
    assert!(a.exists());
}

#[test]
fn the_installer_is_extracted_through_part_and_deleted() {
    let dir = TempDir::new("trials-extract");
    let (t, a) = written(
        &dir,
        "a.exe",
        &installer(&[
            (b"EULA.rtf", RTF),
            (b"zoo.ini", b"[x]"),
            (b"sub\\f.txt", b"f"),
        ]),
    );
    let (_, licensed) = eula(&t, &a).unwrap();
    let target = extract(&t, &dir.0, licensed).unwrap();
    assert_eq!(target, dir.0.join("t-trial"));
    assert_eq!(fs::read(target.join("sub/f.txt")).unwrap(), b"f");
    assert!(!dir.0.join("t-trial.part").exists());
    assert!(!a.exists());
    assert!(done(&dir.0, &t));
}

#[test]
fn a_part_folder_left_by_an_earlier_run_is_replaced() {
    let dir = TempDir::new("trials-part");
    dir.write("t-trial.part/stale.txt", b"old");
    let (t, a) = written(
        &dir,
        "a.exe",
        &installer(&[(b"EULA.rtf", RTF), (b"zoodemo.ini", b"[x]")]),
    );
    let (_, licensed) = eula(&t, &a).unwrap();
    let target = extract(&t, &dir.0, licensed).unwrap();
    assert!(target.join("zoodemo.ini").is_file());
    assert!(!target.join("stale.txt").exists());
    assert!(!dir.0.join("t-trial.part").exists());
}

#[test]
fn an_extracted_folder_counts_as_done_and_is_left_alone() {
    let dir = TempDir::new("trials-done");
    let (t, a) = written(
        &dir,
        "a.exe",
        &installer(&[(b"EULA.rtf", RTF), (b"zoo.ini", b"[x]")]),
    );
    let (_, licensed) = eula(&t, &a).unwrap();
    dir.write("t-trial/zoo.ini", b"mine");
    assert!(done(&dir.0, &t));
    let target = extract(&t, &dir.0, licensed).unwrap();
    assert_eq!(fs::read(target.join("zoo.ini")).unwrap(), b"mine");
}

#[test]
fn a_bad_installer_leaves_no_folder() {
    let dir = TempDir::new("trials-bad");
    let (t, a) = written(
        &dir,
        "a.exe",
        &installer(&[(b"EULA.rtf", RTF), (b"other.txt", b"x")]),
    );
    let (_, licensed) = eula(&t, &a).unwrap();
    extract(&t, &dir.0, licensed).unwrap_err();
    assert!(!dir.0.join("t-trial").exists() && !dir.0.join("t-trial.part").exists());
    // The installer stays for another try.
    assert!(a.exists());
}

#[test]
fn the_final_name_only_holds_a_verified_file() {
    use std::sync::{Arc, atomic::AtomicBool};
    struct Probe(Cursor<Vec<u8>>, PathBuf, Arc<AtomicBool>);
    impl Read for Probe {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            if self.1.exists() {
                self.2.store(true, Ordering::Relaxed);
            }
            self.0.read(b)
        }
    }
    let dir = TempDir::new("trials-final");
    let t = trial(b"installer", 9);
    let seen = Arc::new(AtomicBool::new(false));
    let (path, flag) = (dir.0.join("download/t-trial.exe"), seen.clone());
    let get = move |_: &str| -> Result<Box<dyn Read>, String> {
        Ok(Box::new(Probe(
            Cursor::new(b"installer".to_vec()),
            path.clone(),
            flag.clone(),
        )))
    };
    fetch(&t, &dir.0, &get, &AtomicU64::new(0)).unwrap();
    assert!(
        !seen.load(Ordering::Relaxed),
        "unverified bytes at the final name"
    );
    let left: Vec<_> = fs::read_dir(dir.0.join("download")).unwrap().collect();
    assert_eq!(left.len(), 1);
}

#[test]
fn a_failing_second_download_leaves_the_first_alone() {
    struct Nested(Cursor<Vec<u8>>, Option<Box<dyn FnOnce()>>);
    impl Read for Nested {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            if let Some(f) = self.1.take() {
                f();
            }
            self.0.read(b)
        }
    }
    let dir = TempDir::new("trials-twice");
    let t = trial(b"installer", 9);
    let root = dir.0.clone();
    let get = move |_: &str| -> Result<Box<dyn Read>, String> {
        let root = root.clone();
        let inner = move || {
            let t2 = trial(b"installer", 9);
            let bad = [(t2.url, &b"BAD"[..]), (t2.mirror, &b"BAD"[..])];
            let _ = fetch(&t2, &root, &server(&bad), &AtomicU64::new(0));
        };
        Ok(Box::new(Nested(
            Cursor::new(b"installer".to_vec()),
            Some(Box::new(inner)),
        )))
    };
    let got = fetch(&t, &dir.0, &get, &AtomicU64::new(0)).unwrap();
    assert_eq!(fs::read(got).unwrap(), b"installer");
}

#[test]
fn a_cancelled_download_stops_between_chunks_and_leaves_no_part() {
    struct Slow(Arc<AtomicBool>, usize);
    impl Read for Slow {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            self.0.store(true, Ordering::Relaxed);
            self.1 += 1;
            b[0] = 0;
            Ok(1)
        }
    }
    let dir = TempDir::new("trials-cancel");
    let t = trial(b"installer", 9);
    let flag = Arc::new(AtomicBool::new(false));
    watch(flag.clone());
    let tried = std::cell::Cell::new(0);
    let get = |_: &str| -> Result<Box<dyn Read>, String> {
        tried.set(tried.get() + 1);
        Ok(Box::new(Slow(flag.clone(), 0)))
    };
    fetch(&t, &dir.0, &get, &AtomicU64::new(0)).unwrap_err();
    assert_eq!(tried.get(), 1, "the mirror is not tried");
    assert_eq!(fs::read_dir(dir.0.join("download")).unwrap().count(), 0);
}

#[test]
fn a_cancelled_extraction_leaves_no_part_and_keeps_the_installer() {
    let dir = TempDir::new("trials-cancel-extract");
    let (t, a) = written(
        &dir,
        "a.exe",
        &installer(&[(b"EULA.rtf", RTF), (b"zoo.ini", b"[x]")]),
    );
    let (_, licensed) = eula(&t, &a).unwrap();
    watch(Arc::new(AtomicBool::new(true)));
    extract(&t, &dir.0, licensed).unwrap_err();
    assert!(!dir.0.join("t-trial").exists() && !dir.0.join("t-trial.part").exists());
    assert!(a.exists());
}

#[test]
fn tidy_removes_the_part_files_and_folders_only() {
    let dir = TempDir::new("trials-tidy");
    dir.write("download/t.1.0.part", b"x");
    dir.write("download/t.exe", b"x");
    dir.write("t.part/f", b"x");
    dir.write("t/zoo.ini", b"x");
    tidy(&dir.0);
    assert!(!dir.0.join("download/t.1.0.part").exists() && !dir.0.join("t.part").exists());
    assert!(dir.0.join("download/t.exe").exists() && dir.0.join("t/zoo.ini").exists());
}

#[test]
fn a_verified_installer_kept_after_a_declined_license_is_not_downloaded_again() {
    let dir = TempDir::new("trials-reuse");
    let t = trial(b"installer", 9);
    dir.write("download/t-trial.exe", b"installer");
    let progress = AtomicU64::new(0);
    let offline = |_: &str| -> Result<Box<dyn Read>, String> { Err("offline".into()) };
    let got = fetch(&t, &dir.0, &offline, &progress).unwrap();
    assert_eq!(got, dir.0.join("download/t-trial.exe"));
    assert_eq!(progress.load(Ordering::Relaxed), 9);
    // A file that does not match is downloaded again.
    dir.write("download/t-trial.exe", b"installer?");
    fetch(&t, &dir.0, &offline, &progress).unwrap_err();
    let (got, _) = run(&t, &dir, &[(t.url, b"installer")]);
    assert_eq!(fs::read(got.unwrap()).unwrap(), b"installer");
}

#[test]
fn a_folder_the_engine_cannot_open_is_not_done_and_is_replaced() {
    let dir = TempDir::new("trials-unusable");
    let (t, a) = written(
        &dir,
        "a.exe",
        &installer(&[(b"EULA.rtf", RTF), (b"zoo.ini", b"[x]")]),
    );
    dir.write("t-trial/foreign.txt", b"x");
    assert!(!done(&dir.0, &t));
    let (_, licensed) = eula(&t, &a).unwrap();
    let target = extract(&t, &dir.0, licensed).unwrap();
    assert!(target.join("zoo.ini").is_file() && !target.join("foreign.txt").exists());
    assert!(done(&dir.0, &t));
}

/// The real download, license and extraction of the base trial: needs the network and the
/// official site or its mirror (about 28 MB).
#[test]
#[ignore = "needs the network: downloads the base trial"]
fn the_real_base_trial_downloads_and_extracts() {
    let dir = TempDir::new("trials-real");
    let t = &TRIALS[0];
    let installer = download(t, &dir.0, &AtomicU64::new(0)).unwrap();
    let (text, licensed) = eula(t, &installer).unwrap();
    assert!(!text.trim().is_empty());
    let target = extract(t, &dir.0, licensed).unwrap();
    assert!(target.join("zoodemo.ini").is_file());
}
