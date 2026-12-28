use super::*;
use crate::fixtures::TempDir;

pub(crate) const TOKEN: &str = "0123456789abcdef0123456789abcdef";
pub(crate) const KEY: &str = "fedcba9876543210fedcba9876543210";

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
    let auth = format!("Authorization: Bearer {TOKEN}\r\n");
    open_feed(stream, "/events", &auth).expect("no feed")
}

/// The same for the feed of an overlay.
pub(crate) fn overlay_feed(stream: &Stream) -> BufReader<TcpStream> {
    open_feed(stream, &format!("/overlay/events?key={KEY}"), "").expect("no feed")
}

/// Opens the feed at `path` with the header lines `auth`; none when it is refused.
fn open_feed(stream: &Stream, path: &str, auth: &str) -> Option<BufReader<TcpStream>> {
    let mut client = TcpStream::connect(("127.0.0.1", stream.port)).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let host = format!("Host: 127.0.0.1:{}\r\n", stream.port);
    write!(client, "GET {path} HTTP/1.1\r\n{host}{auth}\r\n").unwrap();
    let mut feed = BufReader::new(client);
    let mut line = String::new();
    feed.read_line(&mut line).unwrap();
    let open = line.contains(" 200 ");
    while line != "\r\n" {
        line.clear();
        assert!(feed.read_line(&mut line).unwrap() > 0, "no head");
    }
    open.then_some(feed)
}

/// The token kept in `dir`.
fn token(dir: &Path) -> String {
    secrets(dir, 8090).unwrap().token
}

/// A good intent request, with `extra` header lines.
pub(crate) fn post(extra: &str) -> String {
    format!("POST /intent HTTP/1.1\nHost: 127.0.0.1:PORT\n{extra}")
}

/// A server whose user folder is `dir`.
pub(crate) fn start_in(dir: &Path) -> Stream {
    let secrets = Secrets {
        token: TOKEN.into(),
        overlay: KEY.into(),
    };
    let mut stream = idle_in(dir);
    stream.listen(0, secrets).unwrap();
    stream
}

/// No server yet, for a chat alone.
pub(crate) fn idle_in(dir: &Path) -> Stream {
    Stream::new(Viewers::open(dir, now()), false)
}

/// Reads the chat of `server` too, and its line to the game.
pub(crate) fn chat(stream: &mut Stream, server: &twitch::tests::Server) -> twitch::tests::Client {
    let ballot = stream.votes.ballot.clone();
    stream.chat = Some(server.chat(stream.viewers.dir(), ballot, twitch::SILENCE));
    server.client()
}

/// Makes what the viewers of `stream` were given and asked for `seconds` older.
pub(crate) fn age(stream: &mut Stream, seconds: u64) {
    stream.viewers.age(seconds);
}

/// The votes counted so far.
pub(crate) fn votes(stream: &Stream) -> [u32; votes::MOST] {
    stream.votes.ballot.votes()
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
        (r#"{"intent":"vote_start"}"#, Some(Intent::StartVote)),
        (r#"{"intent":"pause"}"#, Some(Intent::Pause(true))),
        (r#"{"intent":"resume"}"#, Some(Intent::Pause(false))),
        (r#"{"intent":"Pause"}"#, None),
        (
            r#"{"intent":"vote","viewer":" 12 ","choice":3}"#,
            Some(Intent::Vote("12".into(), 3)),
        ),
        (r#"{"intent":"vote","viewer":"12","choice":0}"#, None),
        (r#"{"intent":"vote","viewer":"12","choice":4}"#, None),
        (r#"{"intent":"vote","viewer":"12","choice":-1}"#, None),
        (
            r#"{"intent":"vote","viewer":"12","choice":4294967297}"#,
            None,
        ),
        (r#"{"intent":"vote","viewer":"12","choice":1.5}"#, None),
        (r#"{"intent":"vote","viewer":"12"}"#, None),
        (r#"{"intent":"vote","choice":1}"#, None),
        (
            r#"{"intent":"propose","viewer":" 12 ","text":" Leo\n the 1st "}"#,
            Some(Intent::Propose(Proposal {
                number: 0,
                viewer: "12".into(),
                by: String::new(),
                name: "Leo the 1st".into(),
            })),
        ),
        (r#"{"intent":"propose","viewer":"12","text":" "}"#, None),
        (
            r#"{"intent":"propose","viewer":"12","text":"Leo Eighteen chars"}"#,
            None,
        ),
        (
            r#"{"intent":"propose","viewer":"Nightbot","text":"Leo"}"#,
            None,
        ),
        (r#"{"intent":"propose","viewer":"12"}"#, None),
        (r#"{"intent":"propose","text":"Leo"}"#, None),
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
        "pass 9 t=630 external say Vote in the chat".into(),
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
    assert!(open(Profile::Enhanced, Some(&dir), false, true).0.is_none());
    assert!(open(Profile::Enhanced, None, false, true).0.is_none());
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
    assert!(open(Profile::Faithful, Some(&dir), false, true).0.is_none());
    assert!(!dir.join(TOKEN_FILE).exists() && !dir.join(OVERLAY_FILE).exists());
    let stream = open(Profile::Enhanced, Some(&dir), false, true).0.unwrap();
    assert_eq!(stream.port, free);
    assert!(dir.join(TOKEN_FILE).exists() && dir.join(OVERLAY_FILE).exists());
    // The port is taken: a warning, no server.
    assert!(open(Profile::Enhanced, Some(&dir), false, true).0.is_none());
    // A server that is dropped frees its port for the next game.
    drop(stream);
    assert!(open(Profile::Enhanced, Some(&dir), false, true).0.is_some());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_port_that_cannot_be_opened_gives_a_notice_for_a_player_in_each_language() {
    let dir = TempDir::new("stream-notice");
    let held = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = held.local_addr().unwrap().port();
    assert!(busy(port));
    dir.write(
        "zoo.ini",
        format!("[RustyZoo]\nstreamApi={port}\n").as_bytes(),
    );
    let opened = |french, player| open(Profile::Enhanced, Some(&dir.0), french, player);
    let (stream, notice) = opened(false, true);
    assert!(stream.is_none());
    let notice = notice.unwrap();
    assert!(notice.contains(&port.to_string()) && notice.starts_with("OBS and bots"));
    let french = opened(true, true).1.unwrap();
    assert!(french.contains(&port.to_string()) && french.starts_with("OBS et bots"));
    // A run with a script or a seed is no player's: nothing on its screen.
    assert_eq!(opened(false, false).1, None);
    // Other profile, no setting, 0, or a free port: nothing to say.
    assert_eq!(open(Profile::Faithful, Some(&dir.0), false, true).1, None);
    drop(held);
    assert!(!busy(port));
    let (stream, notice) = opened(false, true);
    assert!(stream.is_some() && notice.is_none());
    drop(stream);
    for none in [
        "",
        "streamApi=0\n",
        "streamApi=-5\n",
        "streamApi=99999999999\n",
    ] {
        dir.write("zoo.ini", format!("[RustyZoo]\n{none}").as_bytes());
        assert_eq!(opened(false, true).1, None, "{none:?}");
    }
}

/// Without the network: every case here is one where no line is opened.
#[test]
fn the_chat_is_off_without_a_channel_a_player_and_the_enhanced_profile() {
    let dir = TempDir::new("stream-chat-off");
    let opened = |value: &str, profile, player| {
        let ini = format!("[RustyZoo]\ntwitchChannel={value}\n");
        dir.write("zoo.ini", ini.as_bytes());
        open(profile, Some(&dir.0), false, player).0.is_some()
    };
    assert!(!opened("a_zoo", Profile::Faithful, true));
    assert!(!opened("a_zoo", Profile::Enhanced, false));
    for value in ["", "0", "-1", "a zoo", &"9".repeat(40)] {
        assert!(!opened(value, Profile::Enhanced, true), "{value:?}");
    }
}

#[test]
fn a_subscription_is_a_card_in_both_languages() {
    let sub = |kind, name: Option<&str>| Sub {
        kind,
        viewer: "id-12".into(),
        name: name.map(str::to_string),
    };
    let subs = ["sub", "resub", "subgift"].map(|kind| sub(kind, Some("<b>Ann")));
    let card = |text| {
        format!(
            "event: card\ndata: {{\"kind\":\"sub\",\"title\":\"<b>Ann\",\"text\":\"{text}\"}}\n\n"
        )
    };
    let english = [
        "just subscribed",
        "subscribed again",
        "gifted a subscription",
    ];
    assert_eq!(overlay::subs(&subs, false), english.map(card).concat());
    let french = [
        "vient de s'abonner",
        "a renouvelé son abonnement",
        "a offert un abonnement",
    ];
    assert_eq!(overlay::subs(&subs, true), french.map(card).concat());
    assert_eq!(overlay::subs(&[sub("sub", None)], false), "");
}

#[test]
fn the_token_is_kept_in_the_folder() {
    let dir = std::env::temp_dir().join(format!("rustyzoo-stream-token-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let first = token(&dir);
    assert_eq!(first.len(), 32);
    assert_eq!(token(&dir), first);
    std::fs::write(dir.join(TOKEN_FILE), "short").unwrap();
    let second = token(&dir);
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
    token(&dir);
    let mode = |file| {
        std::fs::metadata(dir.join(file))
            .unwrap()
            .permissions()
            .mode()
            & 0o777
    };
    let modes = [mode(TOKEN_FILE), mode(OVERLAY_FILE)];
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(modes, [0o600; 2], "{modes:?}");
}

#[test]
fn streamer_mode_hides_the_folder_of_the_secrets() {
    let dir = Path::new("some").join("user folder");
    for file in [TOKEN_FILE, OVERLAY_FILE] {
        let shown = dir.join(file).display().to_string();
        assert_eq!(place(&dir, file, false), shown);
        assert_eq!(
            place(&dir, file, true),
            format!("{file} of the user folder")
        );
    }
}

#[test]
fn the_address_of_the_overlay_keeps_its_key_when_the_port_changes() {
    let dir = TempDir::new("stream-overlay-key");
    let file = || std::fs::read_to_string(dir.0.join(OVERLAY_FILE)).unwrap();
    let first = secrets(&dir.0, 8090).unwrap();
    assert_ne!(first.token, first.overlay);
    let url = |port, key: &str| format!("http://127.0.0.1:{port}/overlay?key={key}\n");
    assert_eq!(file(), url(8090, &first.overlay));
    let second = secrets(&dir.0, 65535).unwrap();
    assert_eq!(second.overlay, first.overlay);
    assert_eq!(file(), url(65535, &first.overlay));
    dir.write(OVERLAY_FILE, b"http://127.0.0.1:8090/overlay?key=short");
    let third = secrets(&dir.0, 8090).unwrap();
    assert_eq!(third.overlay.len(), 32);
    assert_ne!(third.overlay, first.overlay);
    assert_eq!(
        (file(), third.token),
        (url(8090, &third.overlay), first.token)
    );
}

/// The answer to a GET of `path` with the header lines `extra`.
fn get(stream: &Stream, path: &str, extra: &str) -> String {
    let head = format!("GET {path} HTTP/1.1\nHost: 127.0.0.1:PORT\n{extra}");
    whole_answer(stream.port, &head, "")
}

#[test]
fn the_key_of_the_overlay_opens_the_overlay_only_and_the_token_does_not() {
    let stream = start();
    let port = stream.port;
    for path in ["/overlay", "/overlay.css", "/overlay/events"] {
        let status = |query: &str, extra: &str| {
            let answer = get(&stream, &format!("{path}{query}"), extra);
            answer.split(' ').nth(1).unwrap_or("").to_string()
        };
        let good = format!("?key={KEY}");
        let bearer = |secret| format!("Authorization: Bearer {secret}\n");
        for query in [
            "".into(),
            "?key=".into(),
            "?key=0123".into(),
            format!("?key={}", &KEY[1..]),
            format!("?key={KEY}0"),
            format!("?key={TOKEN}"),
            format!("?token={KEY}"),
        ] {
            assert_eq!(status(&query, ""), "401", "{path}{query}");
            assert_eq!(status(&query, &bearer(TOKEN)), "401", "{path}{query}");
        }
        assert_eq!(status("", &bearer(KEY)), "401", "{path}");
        // From a page of another site, even with the key.
        for origin in ["null", "https://example.com"] {
            let origin = format!("Origin: {origin}\n");
            assert_eq!(status(&good, &origin), "403", "{path}");
        }
        // Under another name of this computer.
        let head = format!("GET {path}{good} HTTP/1.1\nHost: example.com:{port}\n");
        assert!(ask(port, &head, "").contains("403"), "{path}");
    }
    assert!(!stream.watched());
    let key = format!("Authorization: Bearer {KEY}\n");
    assert!(ask(port, &post(&key), BOB).contains("401"));
    let head = format!("POST /intent?key={KEY} HTTP/1.1\nHost: 127.0.0.1:PORT\n");
    assert!(ask(port, &head, BOB).contains("401"));
    assert!(get(&stream, "/events", &key).contains("401"));
    assert!(get(&stream, &format!("/events?key={KEY}"), "").contains("401"));
    let head = format!("POST /overlay?key={KEY} HTTP/1.1\nHost: 127.0.0.1:PORT\n");
    assert!(ask(port, &head, BOB).contains("401"));
    assert_eq!(intents(&stream), []);
    overlay_feed(&stream);
}

#[test]
fn the_page_is_whole_and_runs_its_own_script_only() {
    let stream = start();
    let page = || {
        let answer = get(&stream, &format!("/overlay?key={KEY}"), "");
        let (head, page) = answer.split_once("\r\n\r\n").unwrap();
        (head.to_string(), page.to_string())
    };
    let (head, text) = page();
    for line in [
        "HTTP/1.1 200 OK",
        "Content-Type: text/html; charset=utf-8",
        "X-Content-Type-Options: nosniff",
        "Cache-Control: no-store",
        "Referrer-Policy: no-referrer",
        "default-src 'none'",
        "connect-src 'self'",
        "frame-ancestors 'none'",
    ] {
        assert!(head.contains(line), "{line}: {head}");
    }
    let nonce = |head: &str| {
        let (_, rest) = head.split_once("'nonce-").unwrap();
        rest.split('\'').next().unwrap().to_string()
    };
    assert!(text.contains(&format!("<script nonce=\"{}\">", nonce(&head))));
    assert_eq!(text.matches("<script").count(), 1);
    assert_ne!(nonce(&page().0), nonce(&head));
    // The player's style comes after the built-in one, and nothing comes from elsewhere.
    let link = format!("href=\"/overlay.css?key={KEY}\"");
    assert!(text.find(&link).unwrap() > text.find("</style>").unwrap());
    assert!(!text.contains("//127") && !text.contains("http:") && !text.contains("https:"));
}

#[test]
fn the_style_is_the_file_of_the_player_as_it_is_now() {
    let dir = TempDir::new("stream-overlay-style");
    let stream = start_in(&dir.0);
    dir.write(TOKEN_FILE, b"secret");
    let style = |query: &str| get(&stream, &format!("/overlay.css?key={KEY}{query}"), "");
    assert!(style("").contains(" 404 "));
    dir.write("overlay.css", b"body{color:red}");
    let answer = style("");
    assert!(answer.contains(" 200 ") && answer.contains("text/css"));
    assert!(answer.ends_with("\r\n\r\nbody{color:red}"), "{answer}");
    dir.write("overlay.css", b"\xff{}");
    let head = format!("/overlay.css?key={KEY}&file=stream-token.txt");
    let mut client = TcpStream::connect(("127.0.0.1", stream.port)).unwrap();
    let port = stream.port;
    write!(
        client,
        "GET {head} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
    )
    .unwrap();
    let mut bytes = Vec::new();
    client.read_to_end(&mut bytes).unwrap();
    assert!(bytes.ends_with(b"\r\n\r\n\xff{}"));
    for path in [
        "/overlay.css/../stream-token.txt",
        "/overlay/stream-token.txt",
        "/stream-token.txt",
        "/overlay/%2e%2e/stream-token.txt",
    ] {
        let answer = get(&stream, &format!("{path}?key={KEY}"), "");
        assert!(
            answer.contains(" 401 ") && !answer.contains("secret"),
            "{path}"
        );
    }
}

#[test]
fn the_overlays_take_no_feed_of_the_bots() {
    let stream = start();
    let path = format!("/overlay/events?key={KEY}");
    let overlay = || open_feed(&stream, &path, "");
    let shown: Vec<_> = (0..MAX_OVERLAYS).map(|_| overlay().unwrap()).collect();
    assert!(overlay().is_none());
    let bots: Vec<_> = (0..MAX_FEEDS).map(|_| feed(&stream)).collect();
    stream.tell("zoo ", "card ");
    stream.tell("zoo ", "card\n");
    stream.feed("line\n");
    for (mut feed, text) in (shown.into_iter().map(|f| (f, "zoo card card\n")))
        .chain(bots.into_iter().map(|f| (f, "line\n")))
    {
        let mut line = String::new();
        feed.read_line(&mut line).unwrap();
        assert_eq!(line, text);
    }
    // They are gone: there is room again, and a new page is told the zoo.
    let mut again = overlay().unwrap();
    stream.tell("zoo\n", "");
    let mut line = String::new();
    again.read_line(&mut line).unwrap();
    assert_eq!(line, "zoo\n");
    // The game closes: the page sees the end at once.
    drop(stream);
    assert_eq!(again.read_line(&mut line).unwrap(), 0);
}
