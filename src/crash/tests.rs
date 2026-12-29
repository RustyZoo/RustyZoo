use std::cell::Cell;

use super::*;
use crate::fixtures::TempDir;
use crate::mcp::json;

fn dsn() -> Dsn {
    Dsn::parse("https://abc@errors.example.org/7").unwrap()
}

#[test]
fn a_dsn_gives_the_envelope_url_and_the_key() {
    assert_eq!(dsn().key, "abc");
    assert_eq!(dsn().url, "https://errors.example.org/api/7/envelope/");
    let p = Dsn::parse("http://k:secret@localhost:8000/sub/path/12/").unwrap();
    assert_eq!(p.key, "k");
    assert_eq!(p.url, "http://localhost:8000/sub/path/api/12/envelope/");
    for bad in [
        "",
        "abc",
        "ftp://k@h/1",
        "https://@h/1",
        "https://k@h",
        "https://k@h/",
        "https://k@/1",
    ] {
        assert_eq!(Dsn::parse(bad), None, "{bad}");
    }
}

#[test]
fn paths_of_the_player_are_left_out_of_the_text() {
    let roots = vec![
        "/u/bob/My Games/Zoo".to_string(),
        "C:\\Users\\Bob".to_string(),
    ];
    let text = "No such file: /u/bob/My Games/Zoo/Saved Games/a.zoo, \"/var/x/y.dat\" at \
        C:\\Users\\Bob\\AppData\\z.ini, /rustc/abc123/library/std/src/panic.rs:12:5\n(/u/bob/.cargo/src/app.rs:3) ok";
    let clean = strip_paths(text, &roots);
    for secret in [
        "bob", "Bob", "My Games", "var", "x/y", "a.zoo", "abc123", ".cargo",
    ] {
        assert!(!clean.contains(secret), "{secret} in {clean}");
    }
    assert!(clean.contains("<path>/panic.rs:12:5"), "{clean}");
    assert!(clean.contains("(<path>/app.rs:3)"), "{clean}");
    assert!(clean.ends_with(" ok"));
    assert_eq!(
        strip_paths("a/b and 1/2 and src/app.rs:3", &[]),
        "a/b and 1/2 and src/app.rs:3"
    );
    assert_eq!(strip_paths("", &[]), "");
}

#[test]
fn the_wait_grows_with_the_body() {
    assert_eq!(timeout(0), 10);
    assert_eq!(timeout((256 << 10) - 1), 10);
    assert_eq!(timeout(5 << 20), 30);
    let max = if cfg!(target_pointer_width = "64") {
        u32::MAX
    } else {
        10 + (u32::MAX >> 18)
    };
    assert_eq!(timeout(usize::MAX), max);
}

#[test]
fn an_envelope_goes_out_with_the_key_of_the_server_and_a_wait_for_its_size() {
    let dsn = Dsn::parse("https://abc123@errors.example.com/7").unwrap();
    let (headers, seconds) = envelope_request(&dsn, 5 << 20);
    assert_eq!(headers[0], "Content-Type: application/x-sentry-envelope");
    assert!(headers[1].starts_with("X-Sentry-Auth: Sentry sentry_version=7, sentry_key=abc123, "));
    assert_eq!(seconds, timeout(5 << 20));
}

#[test]
fn rev1708_the_words_after_a_path_stay() {
    let roots = vec!["/u/bob/My Games/Zoo".to_string()];
    for (text, kept, secrets) in [
        (
            "loading /u/bob/My Games/Zoo/Saved Games/a.zoo and then the keepers froze",
            "loading <path> and then the keepers froze",
            &["bob", "My Games", "Saved", "a.zoo"][..],
        ),
        (
            "in /u/bob/My Games/Zoo the zoo froze",
            "in <path> the zoo froze",
            &["bob", "Games"],
        ),
        (
            "opened C:\\Games\\Ann Lee\\a b.zoo, then froze.\nnext /tmp/x/y.dat ok",
            "opened <path>, then froze.\nnext <path> ok",
            &["Ann", "Lee", "y.dat"],
        ),
        (
            "see \"/x/My Zoo.zoo\" and (/y/z.zoo) it froze",
            "see \"<path>\" and (<path>) it froze",
            &["My Zoo", "z.zoo"],
        ),
        ("loading /u/zoos", "loading <path>", &["zoos"]),
        ("a lone / stays", "a lone / stays", &[]),
    ] {
        let clean = strip_paths_in_text(text, &roots);
        assert_eq!(clean, kept, "{text}");
        for secret in secrets {
            assert!(!clean.contains(secret), "{secret} in {clean}");
        }
    }
    assert_eq!(strip_paths_in_text("", &[]), "");
    // Crash reports still cut to the end of the line.
    assert_eq!(
        strip_paths("loading /u/bob/a.zoo and more", &[]),
        "loading <path>"
    );
}

#[test]
fn a_path_with_spaces_is_left_out_whole() {
    let roots = vec!["/data/bob".to_string(), "C:\\Users\\Bob Smith".to_string()];
    for (text, secrets) in [
        (
            "/data/bob/Saved Games/Bob Smith Zoo.zoo: bad",
            &["Smith", "Zoo.zoo"][..],
        ),
        (
            "cannot read C:\\Games\\Ann Lee\\a b.zoo: bad",
            &["Lee", "b.zoo"],
        ),
        (
            "c:\\users\\bob smith\\Saved Games\\x.zoo: bad",
            &["smith", "x.zoo"],
        ),
        ("open \\\\nas\\Ann Lee\\z.zoo: bad", &["Lee", "z.zoo"]),
        ("/Users/ann/Library/My Zoo.zoo", &["ann", "Zoo.zoo"]),
        (
            "a \"/x/My Zoo.zoo\" b, /y/Ann Lee.zoo, c (/z/A B.zoo) d",
            &["Zoo", "Lee", "B.zoo"],
        ),
    ] {
        let clean = strip_paths(text, &roots);
        for secret in secrets {
            assert!(!clean.contains(secret), "{secret} in {clean}");
        }
    }
    assert_eq!(strip_paths("/data/bob/a b.zoo: bad", &roots), "<path>: bad");
    assert_eq!(
        strip_paths("a lone / and \\ stay", &[]),
        "a lone / and \\ stay"
    );
}

#[test]
fn the_variable_turns_reports_off() {
    use std::ffi::OsString;
    assert!(!is_off(None));
    assert!(!is_off(Some(OsString::new())));
    for on in ["1", "0", "-1", "99999999999999999999", "x"] {
        assert!(is_off(Some(on.into())), "{on}");
    }
}

#[test]
fn the_envelope_has_the_report_and_no_path() {
    let roots = vec!["/u/bob".to_string()];
    let report = Report {
        message:
            "panicked at /u/bob/RustyZoo/src/app.rs:1:2:\nbad \"zoo\" in /u/bob/Saved Games/z.zoo"
                .into(),
        backtrace: "   0: rustyzoo::app::x\n             at /u/bob/RustyZoo/src/app.rs:1:2".into(),
        log: vec!["rustyzoo: warning: /u/bob/Saved Games/z.zoo: bad".into()],
    };
    let text = envelope(&report, &roots, "0123456789abcdef0123456789abcdef", 1.5e9);
    assert!(!text.contains("bob") && !text.contains("z.zoo"), "{text}");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(
        json::parse(lines[1])
            .unwrap()
            .get("type")
            .and_then(Json::as_str),
        Some("event")
    );
    let event = json::parse(lines[2]).unwrap();
    let get = |k: &str| {
        event
            .get(k)
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_string()
    };
    assert_eq!(get("event_id").len(), 32);
    assert!(get("message").contains("bad \"zoo\""));
    assert_eq!(
        get("release"),
        format!("rustyzoo@{}", env!("CARGO_PKG_VERSION"))
    );
    assert!(["debug", "release"].contains(&get("environment").as_str()));
    let tags = event.get("tags").unwrap();
    assert_eq!(
        tags.get("os").and_then(Json::as_str),
        Some(std::env::consts::OS)
    );
    assert_eq!(
        tags.get("arch").and_then(Json::as_str),
        Some(std::env::consts::ARCH)
    );
    let extra = event.get("extra").unwrap();
    assert!(
        extra
            .get("backtrace")
            .and_then(Json::as_str)
            .unwrap()
            .contains("rustyzoo::app::x")
    );
    assert!(extra.to_string().contains("warning: <path>: bad"));
    assert_eq!(event.get("level").and_then(Json::as_str), Some("fatal"));
}

#[test]
fn the_known_folders_are_never_in_a_report() {
    let install = Path::new("/mnt/Games/Zoo Tycoon/");
    let roots = private_roots(install);
    assert!(roots.contains(&"/mnt/Games/Zoo Tycoon".to_string()));
    assert!(roots.windows(2).all(|w| w[0].len() >= w[1].len()));
    assert!(roots.iter().all(|r| r.len() > 1));
}

/// What `offer` did: whether it asked, and whether it sent.
fn run_offer(dsn: Option<&Dsn>, dir: Option<&Path>, answer: Option<bool>) -> (bool, bool) {
    let (asked, sent) = (Cell::new(false), Cell::new(false));
    offer(
        dsn,
        dir,
        (KEY, "crash report"),
        || {
            asked.set(true);
            answer
        },
        |_| {
            sent.set(true);
            Ok(())
        },
    );
    (asked.get(), sent.get())
}

#[test]
fn without_a_server_address_nothing_is_asked_or_sent() {
    let dir = TempDir::new("crash-none");
    assert_eq!(run_offer(None, Some(&dir.0), Some(true)), (false, false));
    assert!(!dir.0.join("zoo.ini").exists());
    // The panic hook is not armed either: no address in the build, or one that is no address.
    let ask: fn(&str, bool) -> Option<bool> = |_, _| Some(true);
    assert!(!install(None, None, Path::new("/x"), ask));
    assert!(!install(Some("nonsense"), None, Path::new("/x"), ask));
    assert!(!install(Some(""), None, Path::new("/x"), ask));
}

#[test]
fn the_first_crash_asks_and_keeps_the_answer() {
    let dsn = dsn();
    let yes = TempDir::new("crash-yes");
    assert_eq!(
        run_offer(Some(&dsn), Some(&yes.0), Some(true)),
        (true, true)
    );
    assert_eq!(consent(&yes.0, KEY), Some(true));
    assert_eq!(
        run_offer(Some(&dsn), Some(&yes.0), Some(false)),
        (false, true)
    );
    let no = TempDir::new("crash-no");
    assert_eq!(
        run_offer(Some(&dsn), Some(&no.0), Some(false)),
        (true, false)
    );
    assert_eq!(consent(&no.0, KEY), Some(false));
    assert_eq!(
        run_offer(Some(&dsn), Some(&no.0), Some(true)),
        (false, false)
    );
    // A box that could not be shown or was closed keeps nothing and sends nothing.
    let closed = TempDir::new("crash-closed");
    assert_eq!(run_offer(Some(&dsn), Some(&closed.0), None), (true, false));
    assert_eq!(consent(&closed.0, KEY), None);
    assert_eq!(run_offer(Some(&dsn), None, Some(true)), (true, true));
}

#[test]
fn the_setting_is_read_like_a_flag() {
    let dsn = dsn();
    for (value, expect) in [
        ("1", Some(true)),
        ("2", Some(true)),
        ("-1", Some(true)),
        ("0", Some(false)),
        ("yes", Some(false)),
        ("", None),
        ("0x", None),
        ("-5", Some(true)),
    ] {
        let dir = TempDir::new("crash-flag");
        userdir::save(&dir.0, SECTION, KEY, value).unwrap();
        assert_eq!(consent(&dir.0, KEY), expect, "{value:?}");
        let (asked, sent) = run_offer(Some(&dsn), Some(&dir.0), Some(true));
        assert_eq!(
            (asked, sent),
            (expect.is_none(), expect.is_none() || expect == Some(true)),
            "{value:?}"
        );
    }
}

#[test]
fn every_question_is_in_both_languages_with_the_policy_and_no_file_name() {
    let (path, why) = (
        Path::new("a.zoo"),
        Err::<(PathBuf, u64), _>("none".to_string()),
    );
    for (french, policy) in [(false, POLICY), (true, POLICY_FR)] {
        let first = question(&why, french);
        let second = save::question(path, 2048, french);
        for q in [&first, &second] {
            assert!(q.contains(policy) && !q.contains("zoo.ini"), "{q}");
        }
        assert_eq!(
            first.contains("RustyZoo Settings"),
            !french && !cfg!(target_os = "emscripten")
        );
        assert_eq!(
            first.contains("Réglages RustyZoo"),
            french && !cfg!(target_os = "emscripten")
        );
        assert!(first.contains("none") && second.contains("a.zoo"));
        assert!(second.contains(if french { "2 Ko" } else { "2 KB" }));
    }
    assert!(question(&Ok((PathBuf::new(), 1)), false).ends_with(&footer(false)));
    assert!(!question(&Ok((PathBuf::new(), 1)), true).contains("cannot"));
    assert!(question(&why, true).contains(" Votre sauvegarde ne peut pas être envoyée : none."));
    assert!(question(&why, false).contains(" Your save file cannot be sent: none."));
}

#[test]
fn the_reasons_for_no_save_are_in_both_languages() {
    let (user, install) = (TempDir::new("crash-why-u"), TempDir::new("crash-why-i"));
    let why = |french| save::candidate(Some(&user.0), &install.0, french).unwrap_err();
    assert!(why(false).contains("no saved game") && why(true).contains("aucune partie"));
    user.write("zoo.ini", b"[user]\nlastfile=gone.zoo\n");
    assert!(why(false).contains("not there") && why(true).contains("introuvable"));
    install.write("gone.zoo", &vec![0; crate::bugreport::SAVE_MAX + 1]);
    assert!(why(false).contains("MB") && why(true).contains("Mo"));
}

#[test]
fn the_log_keeps_the_last_lines() {
    for n in 0..LOG_LINES + 5 {
        log(format_args!("crash-test line {n}"));
    }
    let log = LOG.lock().unwrap();
    assert!(log.len() <= LOG_LINES);
    assert!(log.iter().all(|l| !l.is_empty()));
}

/// A one-shot plain-HTTP server: reads one request, answers `reply` (nothing: stays silent),
/// and gives the request text.
fn serve(reply: Option<&'static str>) -> (String, std::thread::JoinHandle<String>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/api/7/envelope/", listener.local_addr().unwrap());
    let thread = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut got = Vec::new();
        let mut buf = [0u8; 1024];
        while !got.windows(4).any(|w| w == b"\r\n\r\n") || !got.ends_with(b"body!") {
            match stream.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => got.extend_from_slice(&buf[..n]),
            }
        }
        match reply {
            Some(reply) => {
                let _ = stream.write_all(reply.as_bytes());
            }
            None => std::thread::sleep(Duration::from_secs(3)),
        }
        String::from_utf8_lossy(&got).into_owned()
    });
    (url, thread)
}

#[test]
fn a_post_sends_the_request_and_a_2xx_is_ok() {
    let (url, server) = serve(Some("HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n"));
    let headers = ["X-Test: one".to_string(), "User-Agent: probe/1".to_string()];
    assert_eq!(post(&url, &headers, 5, "body!"), Ok(()));
    let request = server.join().unwrap().to_lowercase();
    assert!(
        request.starts_with("post /api/7/envelope/ http/1.1\r\n"),
        "{request}"
    );
    assert!(request.contains("\r\nx-test: one\r\n"), "{request}");
    assert!(request.contains("\r\nuser-agent: probe/1\r\n"), "{request}");
    assert!(request.contains("\r\ncontent-length: 5\r\n"), "{request}");
    assert!(request.ends_with("\r\n\r\nbody!"), "{request}");
}

#[test]
fn a_post_sends_bytes_that_are_not_text() {
    let (url, server) = serve(Some("HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n"));
    assert_eq!(post(&url, &[], 5, b"\xff\0abody!"), Ok(()));
    let request = server.join().unwrap().to_lowercase();
    assert!(request.contains("\r\ncontent-length: 8\r\n"), "{request}");
}

#[test]
fn a_post_fails_on_a_500_and_on_a_bad_header_or_url() {
    let (url, server) = serve(Some("HTTP/1.1 500 Oops\r\nContent-Length: 0\r\n\r\n"));
    assert!(post(&url, &[], 5, "body!").unwrap_err().contains("500"));
    server.join().unwrap();
    assert!(post("http://127.0.0.1:1/", &["no colon".to_string()], 5, "").is_err());
    assert!(post("ftp://127.0.0.1/", &[], 5, "").is_err());
}

#[test]
fn a_post_gives_up_after_the_time_limit() {
    let (url, server) = serve(None);
    let start = std::time::Instant::now();
    assert!(post(&url, &[], 1, "body!").is_err());
    assert!(start.elapsed() < Duration::from_millis(2500));
    server.join().unwrap();
}

thread_local! {
    /// The answers the test gives to the next questions, and the questions asked.
    static ANSWERS: std::cell::RefCell<Vec<Option<bool>>> = const { std::cell::RefCell::new(Vec::new()) };
    static ASKED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

thread_local! {
    static FRENCH: Cell<bool> = const { Cell::new(false) };
}

fn scripted(question: &str, french: bool) -> Option<bool> {
    let tag = if french { "fr" } else { "en" };
    ASKED.with(|a| a.borrow_mut().push(format!("{tag}|{question}")));
    ANSWERS.with(|a| a.borrow_mut().remove(0))
}

/// Runs the report of a crash with the answers given (report, then save), the settings folder
/// `user` and the install folder `install`: the questions asked and the body sent, if any.
fn crash_with(
    answers: &[Option<bool>],
    user: &TempDir,
    install: &TempDir,
) -> (Vec<String>, Option<Vec<u8>>) {
    ANSWERS.with(|a| *a.borrow_mut() = answers.to_vec());
    ASKED.with(|a| a.borrow_mut().clear());
    let armed = Armed {
        dsn: dsn(),
        dir: Some(user.0.clone()),
        install: install.0.clone(),
        roots: vec![],
        french: FRENCH.with(Cell::get),
        ask: scripted,
    };
    let report = Report {
        message: "boom".into(),
        backtrace: String::new(),
        log: vec![],
    };
    let sent = Cell::new(None);
    deliver(&armed, &report, |_, body| {
        sent.set(Some(body));
        Ok(())
    });
    (ASKED.with(|a| a.borrow().clone()), sent.take())
}

#[test]
fn the_language_of_the_game_goes_to_both_questions() {
    let (user, install) = with_last("a.zoo", 10);
    for french in [false, true] {
        FRENCH.with(|f| f.set(french));
        let (asked, _) = crash_with(&[Some(true), Some(false)], &user, &install);
        let tag = if french { "fr|" } else { "en|" };
        assert!(asked.iter().all(|q| q.starts_with(tag)), "{asked:?}");
    }
    FRENCH.with(|f| f.set(false));
}

fn has_save(body: &[u8]) -> bool {
    String::from_utf8_lossy(body).contains("\"filename\":\"zoo.zoo\"")
}

/// A settings folder whose last file is `name` and an install folder, with the file of `size`.
fn with_last(name: &str, size: usize) -> (TempDir, TempDir) {
    let (user, install) = (TempDir::new("crash-user"), TempDir::new("crash-install"));
    user.write("zoo.ini", format!("[user]\nlastfile={name}\n").as_bytes());
    install.write(name, &vec![b'Z'; size]);
    (user, install)
}

#[test]
fn an_unticked_save_is_not_sent() {
    let (user, install) = with_last("a.zoo", 10);
    let (asked, body) = crash_with(&[Some(true), Some(false)], &user, &install);
    assert_eq!(asked.len(), 2);
    assert!(!has_save(&body.unwrap()));
    // A kept answer asks only about the save, and No sends none.
    keep(&user.0, KEY, true).unwrap();
    let (asked, body) = crash_with(&[Some(false)], &user, &install);
    assert_eq!(asked.len(), 1);
    assert!(asked[0].contains("your save, a.zoo"));
    assert!(!has_save(&body.unwrap()));
    // A kept 0 asks nothing and sends nothing.
    keep(&user.0, KEY, false).unwrap();
    let (asked, body) = crash_with(&[], &user, &install);
    assert_eq!((asked.len(), body), (0, None));
    // No to the report asks nothing about the save.
    std::fs::write(user.0.join("zoo.ini"), b"[user]\nlastfile=a.zoo\n").unwrap();
    let (asked, body) = crash_with(&[Some(false)], &user, &install);
    assert_eq!((asked.len(), body), (1, None));
}

#[test]
fn a_ticked_save_is_attached_as_the_last_file() {
    let (user, install) = with_last("a.zoo", 10);
    let (asked, body) = crash_with(&[Some(true), Some(true)], &user, &install);
    assert!(asked[1].contains("a.zoo") && asked[1].contains("1 KB"));
    let body = body.unwrap();
    assert!(has_save(&body));
    assert!(body.ends_with(b"ZZZZZZZZZZ\n"));
    // The answer kept before: the save question alone, and Yes attaches the file.
    let keep_dir = TempDir::new("crash-kept");
    keep_dir.write(
        "zoo.ini",
        b"[RustyZoo]\ncrashReports=1\n[user]\nlastfile=a.zoo\n",
    );
    let (asked, body) = crash_with(&[Some(true)], &keep_dir, &install);
    assert_eq!(asked.len(), 1);
    assert!(has_save(&body.unwrap()));
    // A closed box on the save question sends no save (the Yes above was kept).
    let (_, body) = crash_with(&[None], &user, &install);
    assert!(!has_save(&body.unwrap()));
}

#[test]
fn a_save_over_the_limit_is_refused_and_said() {
    let limit = crate::bugreport::SAVE_MAX;
    let (user, install) = with_last("big.zoo", limit + 1);
    let (asked, body) = crash_with(&[Some(true)], &user, &install);
    assert_eq!(asked.len(), 1);
    assert!(asked[0].contains("cannot be sent") && asked[0].contains("5 MB"));
    assert!(!has_save(&body.unwrap()));
    let (user, install) = with_last("fit.zoo", limit);
    let (_, body) = crash_with(&[Some(true), Some(true)], &user, &install);
    assert!(has_save(&body.unwrap()));
}

#[test]
fn no_save_to_send_is_said_and_asks_nothing_more() {
    for (user, install) in [
        (TempDir::new("crash-user"), TempDir::new("crash-install")),
        (with_last("a.zoo", 1).0, TempDir::new("crash-install")),
    ] {
        let (asked, body) = crash_with(&[Some(true)], &user, &install);
        assert_eq!(asked.len(), 1);
        assert!(asked[0].contains("Your save file cannot be sent"));
        assert!(!has_save(&body.unwrap()));
    }
    // A kept answer and no save: no box at all, the report goes alone.
    let (user, install) = (TempDir::new("crash-user"), TempDir::new("crash-install"));
    keep(&user.0, KEY, true).unwrap();
    let (asked, body) = crash_with(&[], &user, &install);
    assert!(asked.is_empty());
    assert!(!has_save(&body.unwrap()));
}
