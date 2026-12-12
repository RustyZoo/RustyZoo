//! The player changelog: one `changelog/<version>.en.md` and `.fr.md` per release (sections New,
//! Fixed, Improved; Nouveau, Corrigé, Amélioré), embedded in the program at build time, and the
//! recent ones also carried by the signed update feed (see [`crate::update`]). The launcher shows
//! those newer than the installed version before an update, and all of them on its Changelog page.

use crate::mcp::json::Json;
use crate::update::newer;

include!(concat!(env!("OUT_DIR"), "/changelog.rs"));

/// The most versions the feed carries.
pub const FEED_VERSIONS: usize = 10;

/// The notes of one version, in the two languages (raw markdown).
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub version: String,
    pub en: String,
    pub fr: String,
}

impl Entry {
    /// The notes in French or English; English when the French is missing.
    pub fn text(&self, french: bool) -> &str {
        if french && !self.fr.trim().is_empty() {
            &self.fr
        } else {
            &self.en
        }
    }
}

/// A line of a changelog.
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    /// A line of plain text (the intro).
    Text(String),
    /// A `## ` section title.
    Heading(String),
    /// A `- ` item.
    Bullet(String),
}

/// The notes of a feed: the entries that have a version and an English text, at most
/// [`FEED_VERSIONS`] (a missing or malformed list gives none).
pub(crate) fn of_feed(doc: &Json) -> Vec<Entry> {
    let Some(Json::Arr(list)) = doc.get("changelog") else {
        return Vec::new();
    };
    let text = |e: &Json, k| e.get(k).and_then(Json::as_str).map(String::from);
    list.iter()
        .filter_map(|e| {
            Some(Entry {
                version: text(e, "version")?,
                en: text(e, "en")?,
                fr: text(e, "fr").unwrap_or_default(),
            })
        })
        .take(FEED_VERSIONS)
        .collect()
}

/// The changelog files of this build, newest first.
pub fn embedded() -> Vec<Entry> {
    let mut all: Vec<Entry> = FILES
        .iter()
        .map(|&(version, en, fr)| Entry {
            version: version.into(),
            en: en.into(),
            fr: fr.into(),
        })
        .collect();
    sort(&mut all);
    all
}

fn sort(entries: &mut [Entry]) {
    entries.sort_by(|a, b| {
        if newer(&a.version, &b.version) {
            std::cmp::Ordering::Less
        } else if newer(&b.version, &a.version) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
}

/// `known` and `more` together, one entry per version (`known` wins), newest first.
pub fn merge(mut known: Vec<Entry>, more: &[Entry]) -> Vec<Entry> {
    for e in more {
        if !known.iter().any(|k| k.version == e.version) {
            known.push(e.clone());
        }
    }
    sort(&mut known);
    known
}

/// The entries newer than the `installed` version, newest first.
pub fn newer_than(entries: &[Entry], installed: &str) -> Vec<Entry> {
    let mut found: Vec<Entry> = entries
        .iter()
        .filter(|e| newer(&e.version, installed))
        .cloned()
        .collect();
    sort(&mut found);
    found
}

/// The blocks of a changelog: `## ` titles, `- ` items and any other non-empty line as text;
/// `**` marks are dropped.
pub fn parse(markdown: &str) -> Vec<Block> {
    markdown
        .lines()
        .map(|l| l.trim().replace("**", ""))
        .filter(|l| !l.is_empty())
        .map(|l| {
            if let Some(t) = l.strip_prefix("## ") {
                Block::Heading(t.trim().into())
            } else if let Some(t) = l.strip_prefix("- ") {
                Block::Bullet(t.trim().into())
            } else {
                Block::Text(l)
            }
        })
        .collect()
}

/// Whether the changelog is shown in French: the game language when there is one (a language
/// number, French is 0x0c in its low ten bits), else the system locale (`fr_FR.UTF-8`).
pub fn french(language: Option<u32>, locale: Option<&str>) -> bool {
    match language {
        Some(lcid) => lcid & 0x3ff == 0x0c,
        None => locale.is_some_and(|l| l.to_ascii_lowercase().starts_with("fr")),
    }
}

/// The system locale from the environment, if any.
pub fn system_locale() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(version: &str) -> Entry {
        Entry {
            version: version.into(),
            en: format!("en {version}"),
            fr: format!("fr {version}"),
        }
    }

    #[test]
    fn markdown_gives_text_headings_and_bullets_without_bold() {
        let md = "Intro **line**\n\n## New\n\n- **One**: a\n-   two  \n\n## Fixed\n- three\n";
        assert_eq!(
            parse(md),
            vec![
                Block::Text("Intro line".into()),
                Block::Heading("New".into()),
                Block::Bullet("One: a".into()),
                Block::Bullet("two".into()),
                Block::Heading("Fixed".into()),
                Block::Bullet("three".into()),
            ]
        );
        assert!(parse("").is_empty() && parse("\n  \n").is_empty());
    }

    #[test]
    fn only_versions_newer_than_the_installed_one_are_kept_newest_first() {
        let all = vec![
            entry("2026.12.0"),
            entry("2026.12.1201"),
            entry("2026.12.1101"),
            entry("2027.1.101"),
        ];
        let versions = |from: &str| -> Vec<String> {
            newer_than(&all, from)
                .into_iter()
                .map(|e| e.version)
                .collect()
        };
        assert_eq!(versions("2026.12.1101"), ["2027.1.101", "2026.12.1201"]);
        assert!(versions("2027.1.101").is_empty() && versions("9999.1.1").is_empty());
        assert_eq!(versions("2026.11.0").len(), 4);
        // Not a version: nothing is newer.
        assert!(versions("x").is_empty() && versions("").is_empty());
    }

    #[test]
    fn merging_keeps_each_version_once_and_the_known_text() {
        let mut other = entry("2026.12.1201");
        other.en = "changed".into();
        let merged = merge(
            vec![entry("2026.12.1101"), entry("2026.12.1201")],
            &[other, entry("2027.1.101")],
        );
        let got: Vec<_> = merged
            .iter()
            .map(|e| (e.version.as_str(), e.en.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("2027.1.101", "en 2027.1.101"),
                ("2026.12.1201", "en 2026.12.1201"),
                ("2026.12.1101", "en 2026.12.1101"),
            ]
        );
    }

    #[test]
    fn french_follows_the_game_language_else_the_system() {
        assert!(french(Some(1036), None) && french(Some(0x080c), Some("en_US")));
        assert!(!french(Some(1033), Some("fr_FR.UTF-8")));
        assert!(!french(Some(0), None));
        assert!(french(None, Some("fr_CA.UTF-8")) && french(None, Some("FR")));
        assert!(!french(None, Some("en_US.UTF-8")) && !french(None, Some("")));
        assert!(!french(None, None));
    }

    #[test]
    fn the_feed_changelog_is_optional_and_malformed_entries_are_left_out() {
        let of = |text: &str| of_feed(&crate::mcp::json::parse(text).unwrap());
        assert!(of(r#"{"version":"1.0.0"}"#).is_empty());
        let got = of(
            r#"{"changelog":[{"version":"1.3.0","en":"E","fr":"F"},{"version":"1.2.5","en":"E"},{"en":"x"},{"version":"1.2.4"},7]}"#,
        );
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].en.as_str(), got[0].fr.as_str()), ("E", "F"));
        assert_eq!((got[1].version.as_str(), got[1].fr.as_str()), ("1.2.5", ""));
        // Not a list: no notes.
        for bad in ["null", "5", r#""x""#, "{}", "[]"] {
            assert!(of(&format!(r#"{{"changelog":{bad}}}"#)).is_empty(), "{bad}");
        }
        let many: Vec<String> = (0..30)
            .map(|i| format!(r#"{{"version":"1.0.{i}","en":"e"}}"#))
            .collect();
        assert_eq!(
            of(&format!(r#"{{"changelog":[{}]}}"#, many.join(","))).len(),
            FEED_VERSIONS
        );
    }

    #[test]
    fn a_missing_french_text_falls_back_to_english() {
        let mut e = entry("1.0.0");
        assert_eq!(e.text(true), "fr 1.0.0");
        assert_eq!(e.text(false), "en 1.0.0");
        e.fr = " \n".into();
        assert_eq!(e.text(true), "en 1.0.0");
    }

    #[test]
    fn every_file_has_its_pair_the_sections_in_order_and_this_version_is_covered() {
        let all = embedded();
        for e in &all {
            for (text, titles) in [
                (&e.en, ["New", "Fixed", "Improved"]),
                (&e.fr, ["Nouveau", "Corrigé", "Amélioré"]),
            ] {
                let heads: Vec<String> = parse(text)
                    .into_iter()
                    .filter_map(|b| {
                        if let Block::Heading(h) = b {
                            Some(h)
                        } else {
                            None
                        }
                    })
                    .collect();
                let mut order: Vec<usize> = heads
                    .iter()
                    .map(|h| titles.iter().position(|t| t == h).unwrap_or(99))
                    .collect();
                assert!(
                    !order.is_empty() && order.iter().all(|&i| i < 3),
                    "{}: {heads:?}",
                    e.version
                );
                let sorted = order.clone();
                order.sort();
                order.dedup();
                assert_eq!(order, sorted, "{}: sections out of order", e.version);
                assert!(
                    !text.contains('\u{2014}') && !text.contains('`'),
                    "{}",
                    e.version
                );
            }
            assert_eq!(
                parse(&e.en)
                    .iter()
                    .filter(|b| matches!(b, Block::Heading(_)))
                    .count(),
                parse(&e.fr)
                    .iter()
                    .filter(|b| matches!(b, Block::Heading(_)))
                    .count(),
                "{}: the two languages differ",
                e.version
            );
        }
        let this = env!("CARGO_PKG_VERSION");
        assert!(
            all.iter().any(|e| e.version == this),
            "changelog/{this}.en.md and .fr.md are missing"
        );
    }
}
