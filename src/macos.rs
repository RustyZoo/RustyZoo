//! The macOS menu bar (`apple/menu.m`): SDL makes the application menu and a Window menu (Close,
//! Minimize, Zoom, full screen, and the system's list of windows); this adds a Help menu with a
//! link to the website and, in a build that updates itself (`update::asked`; never the store
//! build), "Check for Updates..." under About.
//!
//! The item asks the feed now, without waiting for the next start, and says the answer in an alert.
//! A newer version is not installed from a running game (it would end the game): the alert says it
//! is offered at the next start, and the check is turned on again and the skipped version
//! forgotten so that it is, whatever the launcher box said. The words are in French when the first
//! language of the system is, else in English.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use rustyzoo::{update, userdir};

const SITE: &str = "https://rustyzoo.com/";
const SITE_FR: &str = "https://rustyzoo.com/fr/";

/// The words of the menus, `(English, French)`.
const HELP: (&str, &str) = ("Help", "Aide");
const WEBSITE: (&str, &str) = ("RustyZoo Website", "Site web de RustyZoo");
const CHECK: (&str, &str) = ("Check for Updates...", "Rechercher des mises à jour...");
const FOUND: (&str, &str) = (
    "RustyZoo {} is available. It is offered the next time RustyZoo starts.",
    "RustyZoo {} est disponible. Il est proposé au prochain démarrage de RustyZoo.",
);
const NONE: (&str, &str) = (
    "No update found: RustyZoo is up to date, or the update server cannot be reached.",
    "Aucune mise à jour trouvée : RustyZoo est à jour, ou le serveur de mises à jour est inaccessible.",
);

fn say(words: (&'static str, &'static str), french: bool) -> &'static str {
    if french { words.1 } else { words.0 }
}

/// The text of the alert after a check that found `offer` (a version) or nothing.
fn verdict(offer: Option<&str>, french: bool) -> String {
    match offer {
        Some(version) => say(FOUND, french).replace("{}", version),
        None => say(NONE, french).into(),
    }
}

/// Makes the offered version come at the next start: the check on, nothing skipped. Failures are
/// warnings.
fn keep_offered() {
    let Some(dir) = userdir::dir() else { return };
    let kept = (update::enabled(Some(&dir)) || update::set_enabled(&dir, true).is_ok())
        && update::skip(&dir, "").is_ok();
    if !kept {
        rustyzoo::sayln!("rustyzoo: warning: the update is not offered at the next start");
    }
}

/// The check of the menu item: the same one as the start's, but at any time and without the
/// settings of the launcher.
fn check(french: bool) -> String {
    let found = update::pending(None);
    if found.is_some() {
        keep_offered();
    }
    verdict(found.as_ref().map(|o| o.version.as_str()), french)
}

#[cfg(target_os = "macos")]
mod sys {
    use std::ffi::{CString, c_char};
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    unsafe extern "C" {
        pub fn rustyzoo_macos_menu(
            help: *const c_char,
            site: *const c_char,
            url: *const c_char,
            check: *const c_char,
        );
        pub fn rustyzoo_macos_french() -> bool;
        pub fn rustyzoo_macos_notice(text: *const c_char);
    }

    static BUSY: AtomicBool = AtomicBool::new(false);

    /// Called by the menu item, on the main thread: the check takes a few seconds, so it runs on
    /// a thread, one at a time, and the alert comes from there.
    #[unsafe(no_mangle)]
    pub extern "C" fn rustyzoo_macos_check_updates() {
        if BUSY.swap(true, Ordering::SeqCst) {
            return;
        }
        let spawned = std::thread::Builder::new()
            .name("update-menu".into())
            .spawn(|| {
                // SAFETY: plain calls into apple/menu.m.
                let text = check(unsafe { rustyzoo_macos_french() });
                if let Ok(text) = CString::new(text) {
                    // SAFETY: the string is NUL-terminated and lives for the call.
                    unsafe { rustyzoo_macos_notice(text.as_ptr()) }
                }
                BUSY.store(false, Ordering::SeqCst);
            });
        if let Err(e) = spawned {
            rustyzoo::sayln!("rustyzoo: warning: no update check: {e}");
            BUSY.store(false, Ordering::SeqCst);
        }
    }

    /// Asks for the menus to be added once SDL has made the menu bar. Call it at the start, on the
    /// main thread, before any window.
    pub fn install() {
        // SAFETY: plain call into apple/menu.m, which copies the strings.
        let french = unsafe { rustyzoo_macos_french() };
        let c = |s: &str| CString::new(s).expect("a menu word has no NUL");
        let (help, site) = (c(say(HELP, french)), c(say(WEBSITE, french)));
        let url = c(if french { SITE_FR } else { SITE });
        let check = update::asked().then(|| c(say(CHECK, french)));
        // SAFETY: the strings are NUL-terminated and live for the call; NULL means no item.
        unsafe {
            rustyzoo_macos_menu(
                help.as_ptr(),
                site.as_ptr(),
                url.as_ptr(),
                check.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
            );
        }
    }
}

#[cfg(target_os = "macos")]
pub use sys::install;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_found_names_its_version_in_both_languages() {
        assert!(verdict(Some("1.4.2"), false).contains("RustyZoo 1.4.2 is available"));
        assert!(verdict(Some("1.4.2"), true).contains("RustyZoo 1.4.2 est disponible"));
        assert!(!verdict(Some("1.4.2"), false).contains("{}"));
    }

    #[test]
    fn no_update_found_says_so_in_both_languages() {
        assert!(verdict(None, false).starts_with("No update found"));
        assert!(verdict(None, true).starts_with("Aucune mise à jour"));
    }

    #[test]
    fn every_word_has_both_languages() {
        for (en, fr) in [HELP, WEBSITE, CHECK, FOUND, NONE] {
            assert!(!en.is_empty() && !fr.is_empty() && en != fr);
        }
        assert!(SITE.starts_with("https://") && SITE_FR.starts_with("https://"));
    }
}
