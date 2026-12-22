use super::*;
use crate::fixtures::TempDir;

pub(crate) const TOKEN: &str = "0123456789abcdef0123456789abcdef";

/// Sends the raw request `head` (its lines without the blank one) and `body`; the answer's status.
pub(crate) fn ask(port: u16, head: &str, body: &str) -> String {
    let answer = whole_answer(port, head, body);
    answer.lines().next().unwrap_or("").to_string()
}

/// As [`ask`], but the answer with its head and body.
pub(crate) fn whole_answer(port: u16, head: &str, body: &str) -> String {
    let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let length = format!("Content-Length: {}\r\n", body.len());
    let head = head
        .replace("PORT", &port.to_string())
        .replace('\n', "\r\n");
    write!(client, "{head}{length}\r\n{body}").unwrap();
    let mut answer = String::new();
    client.read_to_string(&mut answer).unwrap();
    answer
}

/// Opens a feed and reads the head of its answer.
pub(crate) fn feed(stream: &Stream) -> BufReader<TcpStream> {
    let mut client = TcpStream::connect(("127.0.0.1", stream.port)).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let host = format!("Host: 127.0.0.1:{}\r\n", stream.port);
    let auth = format!("Authorization: Bearer {TOKEN}\r\n");
    write!(client, "GET /events HTTP/1.1\r\n{host}{auth}\r\n").unwrap();
    let mut feed = BufReader::new(client);
    let mut line = String::new();
    while line != "\r\n" {
        line.clear();
        assert!(feed.read_line(&mut line).unwrap() > 0, "no feed");
    }
    feed
}

/// A good intent request, with `extra` header lines.
pub(crate) fn post(extra: &str) -> String {
    format!("POST /intent HTTP/1.1\nHost: 127.0.0.1:PORT\n{extra}")
}

/// A server whose user folder is `dir`.
pub(crate) fn start_in(dir: &Path) -> Stream {
    let secrets = Secrets {
        token: TOKEN.into(),
        overlay: KEY_OF_OVERLAY.into(),
    };
    Stream::start(0, secrets, Viewers::open(dir, now()), false).unwrap()
}

/// A server without a user folder.
pub(crate) fn start() -> Stream {
    start_in(&TempDir::absent("stream").0)
}

/// The intents received since the last call.
fn intents(stream: &Stream) -> Vec<Intent> {
    stream.intents.try_iter().collect()
}

const BOB: &str = r#"{"intent":"name","id":7,"text":"Bob"}"#;

#[test]
fn a_request_without_the_token_or_from_a_page_is_refused() {
    let stream = start();
    let port = stream.port;
    let auth = format!("Authorization: Bearer {TOKEN}\n");
    for (head, status) in [
        (post(""), "401"),
        (post("Authorization: Bearer 0123\n"), "401"),
        (
            post(&format!("Authorization: Bearer {}\n", &TOKEN[1..])),
            "401",
        ),
        (post(&format!("Authorization: Bearer {TOKEN}0\n")), "401"),
        (post(&format!("Authorization: {TOKEN}\n")), "401"),
        (post(&format!("{auth}Origin: null\n")), "403"),
        (
            post(&format!("{auth}Origin: http://127.0.0.1:{port}\n")),
            "403",
        ),
        (
            format!("POST /intent HTTP/1.1\nHost: localhost:PORT\n{auth}"),
            "403",
        ),
        (
            format!("POST /intent HTTP/1.1\nHost: 0.0.0.0:PORT\n{auth}"),
            "403",
        ),
        (
            format!("POST /intent HTTP/1.1\nHost: 127.0.0.1\n{auth}"),
            "403",
        ),
        (format!("POST /intent HTTP/1.1\n{auth}"), "403"),
    ] {
        let answer = ask(port, &head, BOB);
        assert!(answer.contains(status), "{head:?}: {answer}");
    }
    assert_eq!(intents(&stream), []);
    assert!(ask(port, &post(&auth), BOB).contains("202"));
    assert_eq!(intents(&stream), [Intent::Name(7, "Bob".into())]);
}

#[test]
fn an_intent_names_with_a_clean_text() {
    let name = |id, text: &str| Some(Intent::Name(id, text.into()));
    for (body, command) in [
        (
            r#"{"intent":"name","id":0,"text":" Ann\nSmith\u0007 "}"#,
            name(0, "AnnSmith"),
        ),
        (
            r#"{"intent":"name","id":4294967295,"text":"Leo Seventeen 17c"}"#,
            name(u32::MAX, "Leo Seventeen 17c"),
        ),
        (r#"{"intent":"name","id":-1,"text":"Bob"}"#, None),
        (r#"{"intent":"name","id":4294967296,"text":"Bob"}"#, None),
        (r#"{"intent":"name","id":1.5,"text":"Bob"}"#, None),
        (r#"{"intent":"name","text":"Bob"}"#, None),
        (r#"{"intent":"name","id":1}"#, None),
        (r#"{"intent":"name","id":1,"text":"\n "}"#, None),
        (
            r#"{"intent":"name","id":1,"text":"Bob Eighteen chars"}"#,
            None,
        ),
        (r#"{"intent":"vote","id":1,"text":"Bob"}"#, None),
        ("name 1 Bob", None),
        ("", None),
    ] {
        assert_eq!(intent(body.as_bytes(), Path::new("")), command, "{body}");
    }
}

#[test]
fn an_intent_about_a_viewer_needs_an_id_and_a_name_of_no_bot() {
    let ask = |kind, name: &str| {
        Some(Intent::Ask(Request {
            number: 0,
            kind,
            viewer: "12".into(),
            name: name.into(),
        }))
    };
    let ann = || ask(Kind::Guest, "Ann");
    let long = |n| format!(r#"{{"intent":"forget","viewer":"{}"}}"#, "x".repeat(n));
    for (body, wanted) in [
        (r#"{"intent":"join","viewer":"12","text":"Ann"}"#, ann()),
        (
            r#"{"intent":"join","viewer":" 12 ","text":" Ann\n"}"#,
            ann(),
        ),
        (
            r#"{"intent":"animal","viewer":"12","text":"Ann"}"#,
            ask(Kind::Animal, "Ann"),
        ),
        (
            r#"{"intent":"join","viewer":"12","text":"Leo Eighteen chars"}"#,
            ask(Kind::Guest, "Leo Eighteen char"),
        ),
        (
            r#"{"intent":"accept","request":0}"#,
            Some(Intent::Accept(0)),
        ),
        (
            r#"{"intent":"refuse","request":4294967295}"#,
            Some(Intent::Refuse(u32::MAX)),
        ),
        (r#"{"intent":"accept","request":-1}"#, None),
        (r#"{"intent":"accept","request":4294967296}"#, None),
        (r#"{"intent":"refuse","request":"7"}"#, None),
        (r#"{"intent":"accept"}"#, None),
        (r#"{"intent":"animal","text":"Ann"}"#, None),
        (r#"{"intent":"join","viewer":12,"text":"Ann"}"#, None),
        (r#"{"intent":"join","viewer":" ","text":"Ann"}"#, None),
        (r#"{"intent":"join","viewer":"1\n2","text":"Ann"}"#, None),
        (r#"{"intent":"join","text":"Ann"}"#, None),
        (r#"{"intent":"join","viewer":"12"}"#, None),
        (r#"{"intent":"join","viewer":"12","text":"é"}"#, None),
        (r#"{"intent":"join","viewer":"12","text":"nightBOT"}"#, None),
        (
            r#"{"intent":"join","viewer":"nightbot","text":"Ann"}"#,
            None,
        ),
        (r#"{"intent":"forget"}"#, None),
        (r#"{"intent":"restore"}"#, Some(Intent::Restore)),
    ] {
        assert_eq!(intent(body.as_bytes(), Path::new("")), wanted, "{body}");
    }
    assert!(intent(long(VIEWER_LIMIT).as_bytes(), Path::new("")).is_some());
    assert!(intent(long(VIEWER_LIMIT + 1).as_bytes(), Path::new("")).is_none());
}

#[test]
fn the_feed_gives_the_events_of_the_log() {
    let stream = start();
    let auth = format!("Authorization: Bearer {TOKEN}\r\n");
    let head = format!(
        "GET /events HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n{auth}\r\n",
        stream.port
    );
    let mut feed = TcpStream::connect(("127.0.0.1", stream.port)).unwrap();
    feed.write_all(head.as_bytes()).unwrap();
    while !stream.watched() {
        std::thread::yield_now();
    }
    stream.publish(&[
        "pass 3 t=210 animal escape 5".into(),
        "pass 3 t=210 animal likes 5".into(),
        "pass 4 t=280 sim donation 12".into(),
        "pass 9 t=630 sim scenario end won".into(),
        "pass 9 t=630 external name 1 \"Al\"".into(),
    ]);
    feed.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut feed = BufReader::new(feed);
    let mut lines: Vec<String> = Vec::new();
    while lines.len() < 8 {
        let mut line = String::new();
        feed.read_line(&mut line).unwrap();
        lines.push(line);
    }
    assert!(lines[0].starts_with("HTTP/1.1 200"), "{lines:?}");
    let body = lines[lines.len() - 4..].concat();
    assert_eq!(
        body,
        concat!(
            "{\"pass\":3,\"t\":210,\"event\":\"animal escape 5\"}\n",
            "{\"pass\":4,\"t\":280,\"event\":\"sim donation 12\"}\n",
            "{\"pass\":9,\"t\":630,\"event\":\"sim scenario end won\"}\n",
            "{\"pass\":9,\"t\":630,\"event\":\"external name 1 \\\"Al\\\"\"}\n",
        )
    );
}

#[test]
fn the_api_is_off_without_a_port() {
    assert_eq!(port(None), None);
    assert_eq!(port(Some("0")), None);
    assert_eq!(port(Some("")), None);
    assert_eq!(port(Some("-1")), None);
    assert_eq!(port(Some("65536")), None);
    assert_eq!(port(Some("99999999999999999999")), None);
    assert_eq!(port(Some(" 8090 ")), Some(8090));
}

#[test]
fn the_api_is_off_by_default() {
    let dir = std::env::temp_dir().join(format!("rustyzoo-stream-open-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    assert!(open(Profile::Enhanced, Some(&dir)).is_none());
    assert!(open(Profile::Enhanced, None).is_none());
    let free = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    std::fs::write(
        dir.join("zoo.ini"),
        format!("[RustyZoo]\nstreamApi={free}\n"),
    )
    .unwrap();
    assert!(open(Profile::Faithful, Some(&dir)).is_none());
    assert!(!dir.join(TOKEN_FILE).exists());
    let stream = open(Profile::Enhanced, Some(&dir)).unwrap();
    assert_eq!(stream.port, free);
    assert!(dir.join(TOKEN_FILE).exists());
    // The port is taken: a warning, no server.
    assert!(open(Profile::Enhanced, Some(&dir)).is_none());
    // A server that is dropped frees its port for the next game.
    drop(stream);
    assert!(open(Profile::Enhanced, Some(&dir)).is_some());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_token_is_kept_in_the_folder() {
    let dir = std::env::temp_dir().join(format!("rustyzoo-stream-token-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let first = token(&dir).unwrap();
    assert_eq!(first.len(), 32);
    assert_eq!(token(&dir).unwrap(), first);
    std::fs::write(dir.join(TOKEN_FILE), "short").unwrap();
    let second = token(&dir).unwrap();
    assert_ne!(second, first);
    assert_eq!(second.len(), 32);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_slow_client_holds_neither_the_others_nor_the_end() {
    let stream = start();
    let mut slow = TcpStream::connect(("127.0.0.1", stream.port)).unwrap();
    slow.write_all(b"G").unwrap();
    let auth = format!("Authorization: Bearer {TOKEN}\n");
    let started = std::time::Instant::now();
    assert!(ask(stream.port, &post(&auth), BOB).contains("202"));
    drop(stream);
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn the_feeds_of_gone_clients_are_closed() {
    let stream = start();
    let head =
        format!("GET /events HTTP/1.1\nHost: 127.0.0.1:PORT\nAuthorization: Bearer {TOKEN}\n");
    let feed = || {
        let mut feed = TcpStream::connect(("127.0.0.1", stream.port)).unwrap();
        let head = head
            .replace("PORT", &stream.port.to_string())
            .replace('\n', "\r\n");
        write!(feed, "{head}\r\n").unwrap();
        let mut line = String::new();
        BufReader::new(&feed).read_line(&mut line).unwrap();
        (feed, line)
    };
    for _ in 0..3 * MAX_FEEDS {
        assert!(feed().1.contains("200"));
    }
    // The client of the last one went too.
    let gone = std::time::Instant::now();
    while stream.watched() {
        assert!(gone.elapsed() < Duration::from_secs(5));
        std::thread::yield_now();
    }
    let kept: Vec<_> = (0..MAX_FEEDS).map(|_| feed()).collect();
    assert!(kept.iter().all(|f| f.1.contains("200")));
    assert!(feed().1.contains("503"));
    assert!(stream.watched());
}

#[cfg(unix)]
#[test]
fn the_token_file_is_private() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("rustyzoo-stream-mode-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(TOKEN_FILE), "short").unwrap();
    token(&dir).unwrap();
    let mode = std::fs::metadata(dir.join(TOKEN_FILE))
        .unwrap()
        .permissions()
        .mode();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(mode & 0o777, 0o600, "{mode:o}");
}

#[test]
fn streamer_mode_hides_the_folder_of_the_token() {
    let dir = Path::new("some").join("user folder");
    assert_eq!(
        token_place(&dir, false),
        dir.join(TOKEN_FILE).display().to_string()
    );
    assert_eq!(
        token_place(&dir, true),
        "stream-token.txt of the user folder"
    );
}
