use std::collections::HashMap;
use std::io::{Cursor, Read};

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

#[test]
fn the_license_is_read_as_text() {
    let dir = TempDir::new("trials-eula");
    dir.write(
        "a.exe",
        &installer(&[(b"EULA.rtf", RTF), (b"zoo.ini", b"[x]")]),
    );
    assert_eq!(eula(&dir.0.join("a.exe")).unwrap().trim(), "Terms of use.");
    dir.write("b.exe", &installer(&[(b"zoo.ini", b"[x]")]));
    eula(&dir.0.join("b.exe")).unwrap_err();
    dir.write("c.exe", b"not a PE file");
    eula(&dir.0.join("c.exe")).unwrap_err();
    eula(&dir.0.join("missing.exe")).unwrap_err();
}

#[test]
fn the_installer_is_extracted_through_part_and_deleted() {
    let dir = TempDir::new("trials-extract");
    dir.write(
        "a.exe",
        &installer(&[(b"zoo.ini", b"[x]"), (b"sub\\f.txt", b"f")]),
    );
    let t = trial(b"", 0);
    let target = extract(&t, &dir.0, &dir.0.join("a.exe")).unwrap();
    assert_eq!(target, dir.0.join("t-trial"));
    assert_eq!(fs::read(target.join("sub/f.txt")).unwrap(), b"f");
    assert!(!dir.0.join("t-trial.part").exists());
    assert!(!dir.0.join("a.exe").exists());
    assert!(done(&dir.0, &t));
}

#[test]
fn a_part_folder_left_by_an_earlier_run_is_replaced() {
    let dir = TempDir::new("trials-part");
    dir.write("t-trial.part/stale.txt", b"old");
    dir.write("a.exe", &installer(&[(b"zoodemo.ini", b"[x]")]));
    let t = trial(b"", 0);
    let target = extract(&t, &dir.0, &dir.0.join("a.exe")).unwrap();
    assert!(target.join("zoodemo.ini").is_file());
    assert!(!target.join("stale.txt").exists());
    assert!(!dir.0.join("t-trial.part").exists());
}

#[test]
fn an_extracted_folder_counts_as_done_and_is_left_alone() {
    let dir = TempDir::new("trials-done");
    dir.write("t-trial/zoo.ini", b"mine");
    let t = trial(b"", 0);
    assert!(done(&dir.0, &t));
    // The installer is not even read.
    let target = extract(&t, &dir.0, &dir.0.join("missing.exe")).unwrap();
    assert_eq!(fs::read(target.join("zoo.ini")).unwrap(), b"mine");
}

#[test]
fn a_bad_installer_leaves_no_folder() {
    let dir = TempDir::new("trials-bad");
    let t = trial(b"", 0);
    dir.write("a.exe", &installer(&[(b"other.txt", b"x")]));
    extract(&t, &dir.0, &dir.0.join("a.exe")).unwrap_err();
    dir.write("b.exe", b"junk");
    extract(&t, &dir.0, &dir.0.join("b.exe")).unwrap_err();
    assert!(!dir.0.join("t-trial").exists() && !dir.0.join("t-trial.part").exists());
    // The installer stays for another try.
    assert!(dir.0.join("a.exe").exists());
}

/// The real download, license and extraction of the base trial: needs the network and the
/// official site or its mirror (about 28 MB).
#[test]
#[ignore = "needs the network: downloads the base trial"]
fn the_real_base_trial_downloads_and_extracts() {
    let dir = TempDir::new("trials-real");
    let t = &TRIALS[0];
    let installer = download(t, &dir.0, &AtomicU64::new(0)).unwrap();
    assert!(!eula(&installer).unwrap().trim().is_empty());
    let target = extract(t, &dir.0, &installer).unwrap();
    assert!(target.join("zoodemo.ini").is_file());
}
