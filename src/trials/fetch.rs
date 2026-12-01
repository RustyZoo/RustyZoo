//! Downloading the two free trials and putting them in the user folder, in three steps the
//! launcher drives: [`fetch`] the installer (checked against its size and SHA-256), [`eula`] to
//! show its license text, and, once the player accepted it, [`extract`]. Nothing is executed.
//! Every step gives an error value and never ends the game.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use ring::digest;

use super::{cab, rtf};
use crate::update::{self, DOWNLOAD_SECONDS, Get};
use crate::userdir;

/// A trial and where to get it.
pub struct Trial {
    /// The folder it is extracted to.
    pub name: &'static str,
    /// The official download.
    pub url: &'static str,
    /// A byte-identical copy, tried when the official download fails.
    pub mirror: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// The two trials; `ci/fetch-trials.sh` holds the same sizes and hashes.
pub const TRIALS: [Trial; 2] = [
    Trial {
        name: "base-trial",
        url: "https://download.microsoft.com/download/zootycoon/Trial/2.0/W9X2KMeXP/EN-US/ZooTycoon.exe",
        mirror: "https://archive.org/download/zootycoondemo/ZooTycoon.exe",
        size: 27775034,
        sha256: "94d2af63c94a1f560acdc60fb6fa525d53594d8cdc2e5f902b6b6234b48283f7",
    },
    Trial {
        name: "expansion-trial",
        url: "https://download.microsoft.com/download/zootycoon/Trial/1.0b/WIN98XP/EN-US/mardinotrial.exe",
        mirror: "https://archive.org/download/mardinotrial/mardinotrial.exe",
        size: 87501504,
        sha256: "d038b659dad48367033e5a227c1743261697768e0cd53df7f614e7c9ea784460",
    },
];

/// The license text inside the installers.
const EULA: &str = "EULA.rtf";

/// The folder of the trials: `trials` in the user folder.
pub fn folder() -> Option<PathBuf> {
    userdir::dir().map(|d| d.join("trials"))
}

thread_local! {
    /// The flag that stops the steps run by this thread.
    static CANCEL: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

/// Makes the steps run by this thread stop (with an error, leaving no `.part`) once `flag` is set.
pub fn watch(flag: Arc<AtomicBool>) {
    CANCEL.with(|c| *c.borrow_mut() = Some(flag));
}

fn cancelled() -> bool {
    CANCEL.with(|c| {
        c.borrow()
            .as_ref()
            .is_some_and(|f| f.load(Ordering::Relaxed))
    })
}

/// Whether `trial` is already extracted in `dir` and the engine can open it.
pub fn done(dir: &Path, trial: &Trial) -> bool {
    let folder = dir.join(trial.name);
    folder.is_dir() && crate::install::usable(&folder)
}

/// Removes the `.part` files and folders that downloads and extractions leave in `dir`.
pub fn tidy(dir: &Path) {
    let parts = |folder: &Path| {
        fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "part"))
            .collect::<Vec<_>>()
    };
    for part in parts(&dir.join("download")).into_iter().chain(parts(dir)) {
        let _ = fs::remove_file(&part).or_else(|_| fs::remove_dir_all(&part));
    }
}

/// Downloads the installer of `trial` into `dir/download` and returns its path. The official URL
/// comes first, then the mirror. Each try goes to a `.part` file of its own and is renamed to
/// `<name>.exe` only when it has the size and the SHA-256 of the table, so the final name only ever
/// holds a verified file and two downloads of one trial never touch each other's bytes.
/// `progress` holds the bytes received so far. An installer already there with that size and
/// SHA-256 (kept after a declined license) is used without downloading.
pub fn fetch(trial: &Trial, dir: &Path, get: Get, progress: &AtomicU64) -> Result<PathBuf, String> {
    static PARTS: AtomicU64 = AtomicU64::new(0);
    let want = update::hex(trial.sha256)
        .and_then(|v| <[u8; 32]>::try_from(v).ok())
        .ok_or("the table has a bad sha256")?;
    let folder = dir.join("download");
    let dest = folder.join(format!("{}.exe", trial.name));
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    if fs::read(&dest).is_ok_and(|exe| matches(trial, &exe)) {
        progress.store(trial.size, Ordering::Relaxed);
        return Ok(dest);
    }
    let mut errors = Vec::new();
    for url in [trial.url, trial.mirror] {
        progress.store(0, Ordering::Relaxed);
        let part = folder.join(format!(
            "{}.{}.{}.part",
            trial.name,
            std::process::id(),
            PARTS.fetch_add(1, Ordering::Relaxed)
        ));
        let tried =
            update::download(get, url, &want, &part, Some(progress), &cancelled).and_then(|()| {
                let got = fs::metadata(&part).map_or(0, |m| m.len());
                if got != trial.size {
                    return Err(format!("the file has {got} bytes, not {}", trial.size));
                }
                fs::rename(&part, &dest).map_err(|e| e.to_string())
            });
        match tried {
            Ok(()) => return Ok(dest),
            Err(e) => {
                let _ = fs::remove_file(&part);
                errors.push(format!("{url}: {e}"));
                if cancelled() {
                    break;
                }
            }
        }
    }
    Err(errors.join("; "))
}

/// [`fetch`] over the network, with the stall timeout of the updater.
pub fn download(trial: &Trial, dir: &Path, progress: &AtomicU64) -> Result<PathBuf, String> {
    fetch(trial, dir, &update::http(DOWNLOAD_SECONDS, true), progress)
}

/// A verified installer whose license was read: only [`eula`] makes one, and [`extract`] takes it.
pub struct Licensed {
    path: PathBuf,
    exe: Vec<u8>,
}

/// Whether `exe` has the size and the SHA-256 of the table.
fn matches(trial: &Trial, exe: &[u8]) -> bool {
    update::hex(trial.sha256).is_some_and(|w| digest::digest(&digest::SHA256, exe).as_ref() == w)
        && exe.len() as u64 == trial.size
}

/// Reads the cabinet of the installer bytes and gives it to `with`.
fn with_cab<T>(
    exe: &[u8],
    with: impl FnOnce(&cab::Cab) -> Result<T, cab::CabError>,
) -> Result<T, String> {
    let data = cab::from_installer(exe).map_err(|e| e.to_string())?;
    let cab = cab::Cab::new(data).map_err(|e| e.to_string())?;
    with(&cab).map_err(|e| e.to_string())
}

/// Reads the installer file once, checks it against the table and returns the license text, as
/// plain text, with the token that [`extract`] needs once the player accepted it.
pub fn eula(trial: &Trial, installer: &Path) -> Result<(String, Licensed), String> {
    let exe = fs::read(installer).map_err(|e| format!("{}: {e}", installer.display()))?;
    if !matches(trial, &exe) {
        return Err(format!(
            "{}: not the {} installer",
            installer.display(),
            trial.name
        ));
    }
    let text = with_cab(&exe, |cab| cab.file(EULA).map(|rtf| rtf::to_text(&rtf)))?;
    Ok((
        text,
        Licensed {
            path: installer.to_path_buf(),
            exe,
        },
    ))
}

/// Extracts a licensed installer into `dir/<name>`, through `dir/<name>.part` so that a folder
/// that exists is complete, and deletes the installer file. It checks the size and the SHA-256
/// again. A folder the engine can open counts as done and nothing is read; any other folder of
/// that name is replaced.
pub fn extract(trial: &Trial, dir: &Path, licensed: Licensed) -> Result<PathBuf, String> {
    let (target, part) = (
        dir.join(trial.name),
        dir.join(format!("{}.part", trial.name)),
    );
    if done(dir, trial) {
        return Ok(target);
    }
    if !matches(trial, &licensed.exe) {
        return Err(format!("not the {} installer", trial.name));
    }
    let _ = fs::remove_dir_all(&part);
    let _ = fs::remove_dir_all(&target);
    let made = with_cab(&licensed.exe, |cab| cab.extract_to(&part, &cancelled)).and_then(|_| {
        if !part.join("zoo.ini").is_file() && !part.join("zoodemo.ini").is_file() {
            return Err(format!("{}: no game ini in the installer", trial.name));
        }
        fs::rename(&part, &target).map_err(|e| format!("{}: {e}", target.display()))
    });
    if let Err(e) = made {
        let _ = fs::remove_dir_all(&part);
        return Err(e);
    }
    let _ = fs::remove_file(&licensed.path);
    Ok(target)
}

#[cfg(test)]
mod tests;
