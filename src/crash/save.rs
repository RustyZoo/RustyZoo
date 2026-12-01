//! The save a crash report may carry, when the player agrees. The game is never written in the
//! panic: the file is one that is already on disk, the zoo the player last loaded or saved
//! (`[user] lastfile` of the settings). Nothing of it is read before the player says Yes.

use std::path::{Path, PathBuf};

use crate::bugreport::{SAVE_MAX, attach_save};
use crate::userdir;

/// The save that could go with a report and its size, or why none can.
pub type Candidate = Result<(PathBuf, u64), String>;

/// The file of the zoo last loaded or saved, when it is there and not over [`SAVE_MAX`].
pub fn candidate(dir: Option<&Path>, install: &Path) -> Candidate {
    let last = dir.and_then(|dir| userdir::setting(dir, "user", "lastfile"));
    let last = last
        .map(|l| l.trim().replace('\\', "/"))
        .unwrap_or_default();
    if last.is_empty() {
        return Err("no saved game was loaded or saved".into());
    }
    let path = install.join(last);
    let size = match std::fs::metadata(&path) {
        Ok(m) if m.is_file() => m.len(),
        _ => return Err("the last saved game is not there".into()),
    };
    if size > SAVE_MAX as u64 {
        return Err(format!("the last saved game is over {} MB", SAVE_MAX >> 20));
    }
    Ok((path, size))
}

/// The question about the save, shown once the player said Yes to the report.
pub fn question(path: &Path, size: u64) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    format!(
        "Also send your save file, {name} ({} KB)? It is the zoo you last loaded or saved, so the \
        crash can be replayed. Policy: {}",
        size.div_ceil(1024),
        super::POLICY
    )
}

/// The file to send with the report: `ask` is put the question and must say Yes, and nothing is
/// asked when there is no `candidate`.
pub fn choose(candidate: &Candidate, ask: impl FnOnce(&str) -> Option<bool>) -> Option<PathBuf> {
    let (path, size) = candidate.as_ref().ok()?;
    ask(&question(path, *size))?.then(|| path.clone())
}

/// Adds the file `path` to the envelope `body` as `zoo.zoo`; one that cannot be read, or that grew
/// over [`SAVE_MAX`], is a warning and the report goes without it.
pub fn attach(body: &mut Vec<u8>, path: &Path) {
    match std::fs::read(path) {
        Ok(bytes) if bytes.len() <= SAVE_MAX => attach_save(body, &bytes),
        Ok(_) => crate::logln!(
            "rustyzoo: warning: save not sent: over {} MB",
            SAVE_MAX >> 20
        ),
        Err(e) => crate::logln!("rustyzoo: warning: save not sent: {e}"),
    }
}
