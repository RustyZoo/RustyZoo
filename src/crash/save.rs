//! The save a crash report may carry, when the player agrees. The game is never written in the
//! panic: the file is one that is already on disk, the zoo the player last loaded or saved
//! (`[user] lastfile` of the settings). Nothing of it is read before the player says Yes.

use std::path::{Path, PathBuf};

use crate::bugreport::{SAVE_MAX, attach_save};
use crate::userdir;

/// The save that could go with a report and its size, or why none can.
pub type Candidate = Result<(PathBuf, u64), String>;

/// The file of the zoo last loaded or saved, when it is there and not over [`SAVE_MAX`].
/// The reason is in French when `french`.
pub fn candidate(dir: Option<&Path>, install: &Path, french: bool) -> Candidate {
    let say = |en: String, fr: String| if french { fr } else { en };
    let last = dir.and_then(|dir| userdir::setting(dir, "user", "lastfile"));
    let last = last
        .map(|l| l.trim().replace('\\', "/"))
        .unwrap_or_default();
    if last.is_empty() {
        return Err(say(
            "no saved game was loaded or saved".into(),
            "aucune partie sauvegardée n'a été chargée ni enregistrée".into(),
        ));
    }
    let path = install.join(last);
    let size = match std::fs::metadata(&path) {
        Ok(m) if m.is_file() => m.len(),
        _ => {
            return Err(say(
                "the last saved game is not there".into(),
                "la dernière partie sauvegardée est introuvable".into(),
            ));
        }
    };
    if size > SAVE_MAX as u64 {
        let mb = SAVE_MAX >> 20;
        return Err(say(
            format!("the last saved game is over {mb} MB"),
            format!("la dernière partie sauvegardée dépasse {mb} Mo"),
        ));
    }
    Ok((path, size))
}

/// The question about the save, shown once the player said Yes to the report.
pub fn question(path: &Path, size: u64, french: bool) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let n = size.div_ceil(1024);
    let policy = super::policy_line(french);
    if french {
        format!(
            "Envoyer aussi votre sauvegarde, {name} ({n} Ko) ?\n\n\
            C'est le dernier zoo que vous avez ouvert ou sauvegardé. Avec lui, nous pouvons \
            reproduire le plantage.\n{policy}"
        )
    } else {
        format!(
            "Also send your save, {name} ({n} KB)?\n\n\
            It is the zoo you last loaded or saved. With it, we can replay the crash.\n{policy}"
        )
    }
}

/// The file to send with the report: `ask` is put the question and must say Yes, and nothing is
/// asked when there is no `candidate`.
pub fn choose(
    candidate: &Candidate,
    french: bool,
    ask: impl FnOnce(&str) -> Option<bool>,
) -> Option<PathBuf> {
    let (path, size) = candidate.as_ref().ok()?;
    ask(&question(path, *size, french))?.then(|| path.clone())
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
