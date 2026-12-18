//! The start questions: which answers the settings folder keeps, and whether the launcher shows.

use std::path::Path;

use rustyzoo::profile::{self, Profile};
use rustyzoo::{crash, userdir};

use super::{KEYS, SHOW};

/// The profile kept in the settings folder `user`: Original when missing or not a profile.
pub(super) fn kept_profile(user: Option<&Path>) -> Profile {
    let setting = user.and_then(|dir| userdir::setting(dir, profile::SECTION, profile::KEY));
    profile::resolve(None, setting.as_deref())
}

/// Whether a question asked has no answer.
pub(super) fn unanswered(answers: [Option<bool>; 2], asks: [bool; 2]) -> bool {
    answers
        .iter()
        .zip(asks)
        .any(|(a, asked)| asked && a.is_none())
}

/// Whether the player keeps the launcher shown at a start (the default) in the settings folder.
pub(super) fn shown_at_start(user: Option<&Path>) -> bool {
    user.and_then(|dir| crash::consent(dir, SHOW))
        .unwrap_or(true)
}

/// Whether the launcher's main window shows: `--setup` or Shift always; otherwise not with
/// `ZT_DATA_DIR` (`env`), and else when the box is ticked (`show`) or something is `needed`.
pub(super) fn wanted(setup: bool, env: bool, show: bool, needed: bool) -> bool {
    setup || (!env && (show || needed))
}

/// Whether a start needs the launcher: no folder found or a question asked without an answer.
pub(super) fn needed(folder: Option<&Path>, answers: [Option<bool>; 2], asks: [bool; 2]) -> bool {
    folder.is_none() || unanswered(answers, asks)
}

/// The answers kept in the settings folder `user`.
pub(super) fn answers(user: Option<&Path>) -> [Option<bool>; 2] {
    KEYS.map(|key| user.and_then(|dir| crash::consent(dir, key)))
}
