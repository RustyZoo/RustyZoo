use super::*;
use crate::mcp::json;

/// The items of an envelope: each item's header and payload.
fn items(envelope: &[u8]) -> Vec<(Json, Vec<u8>)> {
    let line = |at: &mut usize| {
        let end = envelope[*at..].iter().position(|&b| b == b'\n').unwrap();
        let text = envelope[*at..*at + end].to_vec();
        *at += end + 1;
        text
    };
    let mut at = 0;
    let _envelope_header = line(&mut at);
    let mut out = vec![];
    while at < envelope.len() {
        let head = json::parse(std::str::from_utf8(&line(&mut at)).unwrap()).unwrap();
        let payload = match head.get("length").and_then(Json::as_f64) {
            Some(n) => {
                let bytes = envelope[at..at + n as usize].to_vec();
                at += n as usize + 1;
                bytes
            }
            None => line(&mut at),
        };
        out.push((head, payload));
    }
    out
}

fn kind(item: &(Json, Vec<u8>)) -> &str {
    item.0.get("type").and_then(Json::as_str).unwrap()
}

fn json_of(item: &(Json, Vec<u8>)) -> Json {
    json::parse(std::str::from_utf8(&item.1).unwrap()).unwrap()
}

fn report() -> Report {
    Report {
        text: "  The keeper walks into a wall\nagain  ".into(),
        email: "ann@example.org".into(),
        ..Report::default()
    }
}

#[test]
fn the_envelope_holds_an_info_event_and_a_user_report() {
    let all = items(&envelope(
        &report(),
        (&[], install::Data::Full),
        "abc123",
        12.0,
    ));
    assert_eq!(
        all.iter().map(kind).collect::<Vec<_>>(),
        ["event", "user_report"]
    );
    let event = json_of(&all[0]);
    let text = |v: &Json, k: &str| v.get(k).and_then(Json::as_str).unwrap().to_string();
    assert_eq!(text(&event, "event_id"), "abc123");
    assert_eq!(text(&event, "level"), "info");
    assert_eq!(text(&event, "message"), "Player bug report");
    let tags = event.get("tags").unwrap();
    assert_eq!(text(tags, "version"), env!("CARGO_PKG_VERSION"));
    assert!(text(tags, "system").contains(std::env::consts::OS));
    let extra = event.get("extra").unwrap();
    assert_eq!(text(extra, "report"), "The keeper walks into a wall\nagain");
    assert_eq!(text(event.get("user").unwrap(), "email"), "ann@example.org");
    let feedback = json_of(&all[1]);
    assert_eq!(text(&feedback, "event_id"), "abc123");
    assert_eq!(text(&feedback, "email"), "ann@example.org");
    assert_eq!(
        text(&feedback, "comments"),
        "The keeper walks into a wall\nagain"
    );
}

#[test]
fn the_report_says_which_data_is_in_use() {
    let tag = |data| {
        let all = items(&envelope(&report(), (&[], data), "id", 0.0));
        let event = json_of(&all[0]);
        let tags = event.get("tags").unwrap();
        tags.get("data").and_then(Json::as_str).unwrap().to_string()
    };
    assert_eq!(tag(install::Data::Full), "full");
    assert_eq!(tag(install::Data::BaseTrial), "base trial");
    assert_eq!(tag(install::Data::ExpansionTrial), "expansion trial");
}

#[test]
fn no_email_is_no_user() {
    let report = Report {
        email: String::new(),
        ..report()
    };
    let all = items(&envelope(&report, (&[], install::Data::Full), "id", 0.0));
    let event = json_of(&all[0]);
    assert_eq!(event.get("user"), Some(&Json::Obj(vec![])));
    assert_eq!(
        json_of(&all[1]).get("email").and_then(Json::as_str),
        Some("")
    );
}

#[test]
fn the_log_and_the_save_go_only_when_ticked() {
    let ticked = Report {
        log: Some(vec!["first".into(), "second".into()]),
        save: Some(b"SAVE\nBYTES\0".to_vec()),
        ..report()
    };
    let all = items(&envelope(&ticked, (&[], install::Data::Full), "id", 0.0));
    assert_eq!(
        all.iter().map(kind).collect::<Vec<_>>(),
        ["event", "user_report", "attachment", "attachment"]
    );
    assert_eq!(all[2].1, b"first\nsecond");
    assert_eq!(
        all[2].0.get("filename").and_then(Json::as_str),
        Some("warnings.txt")
    );
    assert_eq!(all[3].1, b"SAVE\nBYTES\0");
    assert_eq!(
        all[3].0.get("filename").and_then(Json::as_str),
        Some("zoo.zoo")
    );

    let log_only = Report {
        log: Some(vec![]),
        ..report()
    };
    let all = items(&envelope(&log_only, (&[], install::Data::Full), "id", 0.0));
    assert_eq!(all.len(), 3);
    assert_eq!(all[2].1, b"(no warnings)");
    let save_only = Report {
        save: Some(vec![7; 10]),
        ..report()
    };
    let all = items(&envelope(&save_only, (&[], install::Data::Full), "id", 0.0));
    assert_eq!(
        all.iter().map(kind).collect::<Vec<_>>(),
        ["event", "user_report", "attachment"]
    );
    assert_eq!(all[2].1, vec![7; 10]);
}

#[test]
fn a_save_over_the_limit_is_left_out() {
    let at_limit = Report {
        save: Some(vec![1; SAVE_MAX]),
        ..report()
    };
    assert_eq!(
        items(&envelope(&at_limit, (&[], install::Data::Full), "id", 0.0)).len(),
        3
    );
    let over = Report {
        save: Some(vec![1; SAVE_MAX + 1]),
        ..report()
    };
    assert_eq!(
        items(&envelope(&over, (&[], install::Data::Full), "id", 0.0)).len(),
        2
    );
}

#[test]
fn local_paths_are_left_out_of_the_text_and_the_log() {
    let roots = vec!["/home/bob".to_string()];
    let report = Report {
        text: "It crashed after loading /home/bob/Saved Games/a.zoo and C:\\Users\\Bob\\x.zoo"
            .into(),
        email: "bob@example.org".into(),
        log: Some(vec!["warning: cannot read /home/bob/zoo.ini: gone".into()]),
        save: None,
    };
    let bytes = envelope(&report, (&roots, install::Data::Full), "id", 0.0);
    let text = String::from_utf8(bytes).unwrap();
    for secret in [
        "/home/bob",
        "Saved Games",
        "a.zoo",
        "Users",
        "x.zoo",
        "zoo.ini",
    ] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
    assert!(text.contains("<path>"));
    assert!(text.contains("bob@example.org"), "the email is kept");
}

#[test]
fn an_email_is_empty_or_has_an_at_sign() {
    for ok in ["", "  ", "a@b", "ann@example.org"] {
        assert!(email_ok(ok), "{ok}");
    }
    for bad in ["ann", "@b", "a@", "a b@c.d", "a@b c"] {
        assert!(!email_ok(bad), "{bad}");
    }
}

#[test]
fn a_build_without_a_server_sends_nothing() {
    if crash::DSN.is_some() {
        return;
    }
    assert_eq!(unavailable(), Some("Reports are off in this build."));
    let sent = send(&report(), Path::new("game"));
    assert_eq!(sent, Err("Reports are off in this build.".into()));
}

#[test]
fn the_language_comes_from_the_libraries_and_is_kept_without_opening_the_game() {
    use crate::fixtures::TempDir;
    use crate::pe::tests::library;
    // A folder with libraries and no zoo.ini cannot be opened as a game: the language must still
    // come from its libraries, as when the game is open and no more files may be opened.
    for (language, french) in [("1036", true), ("1033", false)] {
        let dir = TempDir::new("french-kept");
        dir.write("lang0.dll", &library(&[(22015, language)], &[]));
        assert_eq!(super::french(&dir.0), french, "{language}");
        // Found once: the files are not read again.
        std::fs::remove_file(dir.0.join("lang0.dll")).unwrap();
        assert_eq!(super::french(&dir.0), french, "{language} kept");
    }
}

#[test]
fn a_game_folder_without_libraries_has_the_shipped_language_whatever_the_locale() {
    use crate::fixtures::TempDir;
    let dir = TempDir::new("french-no-library");
    // Not a game yet: the system locale decides, and that is not kept.
    assert!(super::french_with(&dir.0, Some("fr_CH.UTF-8")));
    assert!(!super::french_with(&dir.0, Some("en_US.UTF-8")));
    dir.write("zoo.ini", b"");
    assert!(!super::french_with(&dir.0, Some("fr_CH.UTF-8")));
    assert!(!super::french_with(&dir.0, None));
}
