//! Why a save failed (not in the original): in the enhanced profile the box of a failed save names
//! the cause when the player can act on it; any other cause keeps the game's own message.

use std::io::ErrorKind;

use super::*;

/// The causes the player can act on: the disk is full, the saves folder is missing, access is
/// denied, the name is not accepted. English and French.
const FULL: (&str, &str) = (
    "Zoo not saved: the disk is full. Free some space, then try again.",
    "Zoo non enregistré : le disque est plein. Libérez de la place, puis réessayez.",
);
const NO_FOLDER: (&str, &str) = (
    "Zoo not saved: the saves folder cannot be found.",
    "Zoo non enregistré : le dossier des sauvegardes est introuvable.",
);
const DENIED: (&str, &str) = (
    "Zoo not saved: access to the file is denied. Try another name.",
    "Zoo non enregistré : l'accès au fichier est refusé. Essayez un autre nom.",
);
const BAD_NAME: (&str, &str) = (
    "Zoo not saved: this name is not accepted. Try a shorter one.",
    "Zoo non enregistré : ce nom n'est pas accepté. Essayez un nom plus court.",
);
/// Every text of the box, for the tests.
#[cfg(test)]
pub(super) const ALL: [(&str, &str); 4] = [FULL, NO_FOLDER, DENIED, BAD_NAME];

/// A save that failed: the error of the system, whose kind is kept, or the words of a step before
/// the write.
#[derive(Debug)]
pub(super) enum Failed {
    Io(std::io::Error),
    Text(String),
}

impl From<String> for Failed {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => e.fmt(f),
            Self::Text(t) => f.write_str(t),
        }
    }
}

/// The words for a failed write of this `kind`, when the player can act on it.
fn reason(kind: ErrorKind, fr: bool) -> Option<&'static str> {
    let (en, fr_text) = match kind {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => FULL,
        ErrorKind::NotFound => NO_FOLDER,
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => DENIED,
        ErrorKind::InvalidFilename | ErrorKind::InvalidInput => BAD_NAME,
        _ => return None,
    };
    Some(if fr { fr_text } else { en })
}

impl App<'_> {
    /// What the box of a failed save says: the cause in the enhanced profile when the player can
    /// act on it, else the game's own message.
    pub(super) fn failed_text(&self, why: &Failed) -> String {
        let fr = crate::bugreport::french(self.renderer.vfs().root());
        let enhanced = self.options.profile == crate::profile::Profile::Enhanced;
        let kind = match why {
            Failed::Io(e) if enhanced => Some(e.kind()),
            _ => None,
        };
        let own = (self.ui.as_ref()).map(|ui| ui.string(super::saves::SAVE_FAILED));
        kind.and_then(|k| reason(k, fr))
            .map(str::to_string)
            .or(own)
            .unwrap_or_else(|| why.to_string())
    }
}

#[cfg(test)]
mod tests;
