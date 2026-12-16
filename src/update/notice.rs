//! How an install hears of a newer version ([`Channel`]). One that replaces itself reads the signed
//! feed and offers Install. A desktop install that cannot (a Flatpak, a Linux build outside an
//! AppImage, a macOS build outside an `.app`) reads the same feed, and its offer opens the page of
//! the latest release. A store build (feature `store`, macOS and iOS) asks the App Store which
//! version it serves ([`LOOKUP`], by bundle id), and its offer opens the store page of that answer;
//! no answer or no app found: nothing. An iOS build outside the store, the web build and a build
//! without a key never check. All of them keep the "Check for updates" box and Skip.

use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use super::{
    BASE, CHECK_SECONDS, FEED_MAX, Get, Offer, SECTION, SKIPPED, VERSION, enabled, find, fresh,
    http, json, key, platform, read_up_to, target,
};
use crate::userdir;

/// Apple's public lookup of the store version of an app, by its bundle id.
const LOOKUP: &str = "https://itunes.apple.com/lookup?bundleId=com.rustyzoo.game";
const BUNDLE: &str = "com.rustyzoo.game";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Channel {
    /// The signed feed, and the new version replaces this one.
    Install,
    /// The signed feed, and the offer opens the page of the latest release.
    Feed,
    /// The App Store's version, and the offer opens the store page.
    Store,
}

/// The channel of a build for `os`, a store build or not, with a key or not, with a place to put a
/// new version or not; `None`: no check.
pub(super) fn channel_of(os: &str, store: bool, key: bool, target: bool) -> Option<Channel> {
    match os {
        "macos" | "ios" if store => Some(Channel::Store),
        "ios" | "android" | "emscripten" => None,
        _ if !key => None,
        _ if target => Some(Channel::Install),
        _ => Some(Channel::Feed),
    }
}

fn channel() -> Option<Channel> {
    let os = std::env::consts::OS;
    channel_of(
        os,
        cfg!(feature = "store"),
        key().is_some(),
        target().is_some(),
    )
}

/// Whether this build checks for updates. The launcher then shows the "Check for updates" box.
pub fn asked() -> bool {
    channel().is_some()
}

/// The page of the latest release, where the downloads are: the folder of the feed without its
/// last part.
fn downloads() -> String {
    let base = BASE.trim_end_matches('/');
    base.strip_suffix("/download").unwrap_or(base).into()
}

/// The lookup for `os`: on macOS the Mac app, else the iOS one.
fn lookup(os: &str) -> String {
    match os {
        "macos" => format!("{LOOKUP}&entity=macSoftware"),
        _ => LOOKUP.into(),
    }
}

/// The version the App Store serves and its store page, from the answer of [`LOOKUP`]; `None`
/// when the app is not found or the answer is malformed.
fn store_offer(answer: &[u8]) -> Option<Offer> {
    let doc = json::parse(std::str::from_utf8(answer).ok()?).ok()?;
    let Some(json::Json::Arr(results)) = doc.get("results") else {
        return None;
    };
    let app = results
        .iter()
        .find(|r| r.get("bundleId").and_then(|b| b.as_str()) == Some(BUNDLE))?;
    let page = app.get("trackViewUrl")?.as_str()?;
    Some(Offer {
        version: app.get("version")?.as_str()?.into(),
        url: String::new(),
        sha256: [0; 32],
        changelog: Vec::new(),
        page: Some(page.strip_prefix("https://").map(|_| page.into())?),
    })
}

/// The offer of `channel` for the version `current` of `os`, unless `skipped`.
fn look(channel: Channel, get: Get, os: &str, versions: (&str, Option<&str>)) -> Option<Offer> {
    match channel {
        Channel::Install => find(key(), get, BASE, Some(&platform()), versions),
        Channel::Feed => find(key(), get, BASE, None, versions).map(|offer| Offer {
            page: Some(downloads()),
            ..offer
        }),
        Channel::Store => {
            let answer = read_up_to(get(&lookup(os)).ok()?, FEED_MAX).ok()?;
            fresh(store_offer(&answer)?, versions)
        }
    }
}

/// The newer version this start offers, if any: only a build that checks, with the check on.
/// Silent on any failure, and never longer than a few seconds.
pub fn pending(dir: Option<&Path>) -> Option<Offer> {
    let channel = channel()?;
    if !enabled(dir) {
        return None;
    }
    let skipped = dir.and_then(|d| userdir::setting(d, SECTION, SKIPPED));
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("update".into())
        .spawn(move || {
            let get = http(CHECK_SECONDS, true);
            let os = std::env::consts::OS;
            let _ = tx.send(look(channel, &get, os, (VERSION, skipped.as_deref())));
        })
        .ok()?;
    let wait = Duration::from_secs(CHECK_SECONDS.into()) + Duration::from_millis(500);
    rx.recv_timeout(wait).ok().flatten()
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Read};

    use super::*;

    /// A shortened answer of the lookup.
    const ANSWER: &str = r#"
{
 "resultCount":1,
 "results": [
{"isGameCenterEnabled":false, "kind":"mac-software", "averageUserRating":4.5,
"genres":["Games", "Simulation"], "description":"Build a zoo été.",
"trackViewUrl":"https://apps.apple.com/us/app/rustyzoo/id1234567890?mt=12&uo=4",
"bundleId":"com.rustyzoo.game", "trackId":1234567890, "version":"2026.12.1",
"currentVersionReleaseDate":"2026-12-10T08:00:00Z", "price":0.00}]
}
"#;

    fn answers(body: &'static str) -> impl Fn(&str) -> Result<Box<dyn Read>, String> {
        move |url: &str| {
            assert!(url.starts_with(LOOKUP), "{url}");
            Ok(Box::new(Cursor::new(body.as_bytes())))
        }
    }

    #[test]
    fn each_install_has_its_channel() {
        use Channel::*;
        for os in ["windows", "macos", "linux", "freebsd"] {
            assert_eq!(channel_of(os, false, true, true), Some(Install), "{os}");
            assert_eq!(channel_of(os, false, true, false), Some(Feed), "{os}");
            assert_eq!(channel_of(os, false, false, true), None, "{os}");
        }
        for key in [false, true] {
            assert_eq!(channel_of("macos", true, key, key), Some(Store));
            assert_eq!(channel_of("ios", true, key, key), Some(Store));
            assert_eq!(channel_of("ios", false, key, key), None);
            assert_eq!(channel_of("emscripten", false, key, key), None);
            assert_eq!(channel_of("android", false, key, key), None);
        }
    }

    #[test]
    fn the_store_answer_gives_its_version_and_page() {
        let offer = store_offer(ANSWER.as_bytes()).unwrap();
        assert_eq!(offer.version, "2026.12.1");
        let page = "https://apps.apple.com/us/app/rustyzoo/id1234567890?mt=12&uo=4";
        assert_eq!(offer.page.as_deref(), Some(page));
        // Not found, another app, no page, a page that is not HTTPS, not JSON.
        for bad in [
            r#"{"resultCount":0,"results":[]}"#,
            &ANSWER.replace("com.rustyzoo.game", "com.other.game"),
            &ANSWER.replace("trackViewUrl", "url"),
            &ANSWER.replace("https://apps", "http://apps"),
            &ANSWER.replace(r#""version""#, r#""v""#),
            "",
            "{",
            "[]",
        ] {
            assert!(store_offer(bad.as_bytes()).is_none(), "{bad}");
        }
    }

    #[test]
    fn the_store_version_is_offered_only_when_newer_and_not_skipped() {
        let get = answers(ANSWER);
        let found = |current, skipped| look(Channel::Store, &get, "ios", (current, skipped));
        assert_eq!(found("2026.12.0", None).unwrap().version, "2026.12.1");
        assert!(found("2026.12.1", None).is_none());
        assert!(found("2027.1.0", None).is_none());
        assert!(found("2026.12.0", Some("2026.12.1")).is_none());
        assert!(found("2026.12.0", Some("2026.12.0")).is_some());
        let failing = |_: &str| -> Result<Box<dyn Read>, String> { Err("offline".into()) };
        assert!(look(Channel::Store, &failing, "macos", ("0.0.1", None)).is_none());
    }

    #[test]
    fn the_mac_asks_for_the_mac_app() {
        assert_eq!(lookup("ios"), LOOKUP);
        assert_eq!(lookup("macos"), format!("{LOOKUP}&entity=macSoftware"));
    }

    #[test]
    fn the_feed_offer_opens_the_latest_release() {
        assert!(!downloads().ends_with('/') && !downloads().ends_with("/download"));
        if option_env!("RUSTYZOO_UPDATE_URL").is_none() {
            let latest = "https://github.com/RustyZoo/RustyZoo/releases/latest";
            assert_eq!(downloads(), latest);
        }
    }
}
