//! Downloading the two free trials and putting them in the user folder, in three steps the
//! launcher drives: [`fetch`] the installer (checked against its size and SHA-256), [`eula`] to
//! show its license text, and, once the player accepted it, [`extract`]. Nothing is executed.
//! Every step gives an error value and never ends the game.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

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

/// Whether `trial` is already extracted in `dir`.
pub fn done(dir: &Path, trial: &Trial) -> bool {
    dir.join(trial.name).is_dir()
}

/// Downloads the installer of `trial` into `dir/download` and returns its path. The official URL
/// comes first, then the mirror; a file that does not have the size and the SHA-256 of the table
/// is deleted and counts as a failure. `progress` holds the bytes received so far.
pub fn fetch(trial: &Trial, dir: &Path, get: Get, progress: &AtomicU64) -> Result<PathBuf, String> {
    let want = update::hex(trial.sha256)
        .and_then(|v| <[u8; 32]>::try_from(v).ok())
        .ok_or("the table has a bad sha256")?;
    let dest = dir.join("download").join(format!("{}.exe", trial.name));
    fs::create_dir_all(dir.join("download")).map_err(|e| e.to_string())?;
    let mut errors = Vec::new();
    for url in [trial.url, trial.mirror] {
        progress.store(0, Ordering::Relaxed);
        let tried = update::download(get, url, &want, &dest, Some(progress)).and_then(|()| {
            let got = fs::metadata(&dest).map_or(0, |m| m.len());
            if got == trial.size {
                return Ok(());
            }
            let _ = fs::remove_file(&dest);
            Err(format!("the file has {got} bytes, not {}", trial.size))
        });
        match tried {
            Ok(()) => return Ok(dest),
            Err(e) => errors.push(format!("{url}: {e}")),
        }
    }
    Err(errors.join("; "))
}

/// [`fetch`] over the network, with the stall timeout of the updater.
pub fn download(trial: &Trial, dir: &Path, progress: &AtomicU64) -> Result<PathBuf, String> {
    fetch(trial, dir, &update::http(DOWNLOAD_SECONDS, true), progress)
}

/// Reads the cabinet of the installer file and gives it to `with`.
fn with_cab<T>(
    installer: &Path,
    with: impl FnOnce(&cab::Cab) -> Result<T, cab::CabError>,
) -> Result<T, String> {
    let exe = fs::read(installer).map_err(|e| format!("{}: {e}", installer.display()))?;
    let data = cab::from_installer(&exe).map_err(|e| e.to_string())?;
    let cab = cab::Cab::new(data).map_err(|e| e.to_string())?;
    with(&cab).map_err(|e| e.to_string())
}

/// The license text of a verified installer, as plain text.
pub fn eula(installer: &Path) -> Result<String, String> {
    with_cab(installer, |cab| {
        cab.file(EULA).map(|rtf| rtf::to_text(&rtf))
    })
}

/// Extracts a verified installer into `dir/<name>`, through `dir/<name>.part` so that a folder
/// that exists is complete, and deletes the installer. A folder that already exists counts as
/// done and nothing is read.
pub fn extract(trial: &Trial, dir: &Path, installer: &Path) -> Result<PathBuf, String> {
    let (target, part) = (
        dir.join(trial.name),
        dir.join(format!("{}.part", trial.name)),
    );
    if target.is_dir() {
        return Ok(target);
    }
    let _ = fs::remove_dir_all(&part);
    let made = with_cab(installer, |cab| cab.extract_to(&part)).and_then(|_| {
        if !part.join("zoo.ini").is_file() && !part.join("zoodemo.ini").is_file() {
            return Err(format!("{}: no game ini in the installer", trial.name));
        }
        fs::rename(&part, &target).map_err(|e| format!("{}: {e}", target.display()))
    });
    if let Err(e) = made {
        let _ = fs::remove_dir_all(&part);
        return Err(e);
    }
    let _ = fs::remove_file(installer);
    Ok(target)
}

#[cfg(test)]
mod tests;
