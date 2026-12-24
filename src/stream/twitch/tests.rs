use std::net::TcpListener;

use super::*;
use crate::fixtures::TempDir;
use crate::stream::Request;

const LONG: Duration = Duration::from_secs(10);

/// A chat server on this computer, without TLS.
pub(crate) struct Server(TcpListener);

/// The game's line to it.
pub(crate) struct Client(BufReader<TcpStream>);

impl Server {
    pub(crate) fn new() -> Server {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        server.set_nonblocking(true).unwrap();
        Server(server)
    }

    /// A chat that is read from here.
    pub(in crate::stream) fn chat(
        &self,
        dir: &Path,
        ballot: Arc<Ballot>,
        silence: Duration,
    ) -> Chat {
        let at = self.0.local_addr().unwrap();
        let connect = move || {
            let tcp = TcpStream::connect(at)?;
            tcp.set_read_timeout(Some(TICK))?;
            Ok(Box::new(tcp) as Box<dyn Wire>)
        };
        Chat::start("a_zoo".into(), (dir, ballot), silence, connect).unwrap()
    }

    /// The next line that is opened, once the game has joined the channel over it.
    pub(crate) fn client(&self) -> Client {
        let from = Instant::now();
        let tcp = loop {
            match self.0.accept() {
                Ok((tcp, _)) => break tcp,
                Err(_) => assert!(from.elapsed() < LONG, "nobody comes"),
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        tcp.set_nonblocking(false).unwrap();
        tcp.set_read_timeout(Some(LONG)).unwrap();
        let mut client = Client(BufReader::new(tcp));
        let caps = "CAP REQ :twitch.tv/tags twitch.tv/commands\r\n";
        assert_eq!(client.line(), caps);
        let nick = client.line();
        let number = nick.strip_prefix("NICK justinfan").unwrap().trim_end();
        assert!(number.parse::<u32>().is_ok(), "{nick}");
        assert_eq!(client.line(), "JOIN #a_zoo\r\n");
        client.write(":x CAP * ACK :twitch.tv/tags twitch.tv/commands\r\n");
        client.write(":justinfan1!justinfan1@x JOIN #a_zoo\r\n");
        client
    }
}

impl Client {
    /// The next line from the game, empty at the end.
    fn line(&mut self) -> String {
        let mut line = String::new();
        self.0.read_line(&mut line).unwrap();
        line
    }

    fn write(&mut self, text: &str) {
        self.0.get_mut().write_all(text.as_bytes()).unwrap();
    }

    /// Sends `text`, and returns once the game has read all of it.
    pub(crate) fn say(&mut self, text: &str) {
        self.write(&format!("{text}PING :a server\r\n"));
        assert_eq!(self.line(), "PONG :a server\r\n");
    }
}

/// The line of a chat message `text` from the viewer `id`.
pub(crate) fn said(id: &str, name: &str, badges: &str, text: &str) -> String {
    let sender = name.to_ascii_lowercase();
    format!(
        "@badge-info=;badges={badges};display-name={name};mod=0;user-id={id};user-type= \
         :{sender}!{sender}@{sender}.tmi.twitch.tv PRIVMSG #a_zoo :{text}\r\n"
    )
}

fn reader(dir: &Path) -> (Reader, Receiver<Intent>) {
    let (sender, intents) = sync_channel(1);
    let reader = Reader {
        channel: "a_zoo".into(),
        dir: dir.into(),
        silence: LONG,
        sender,
        ballot: Arc::default(),
        joined: false,
        second: Instant::now(),
        wishes: 0,
    };
    (reader, intents)
}

/// What the game is asked for by `line` alone.
fn asked(line: &str) -> Option<Intent> {
    let dir = TempDir::absent("twitch");
    reader(&dir.0).0.intent(&Message::parse(line)?)
}

fn wish(kind: Kind, viewer: &str, name: &str) -> Option<Intent> {
    Some(Intent::Ask(Request {
        number: 0,
        kind,
        viewer: viewer.into(),
        name: name.into(),
    }))
}

#[test]
fn a_line_is_read_with_its_tags_or_without() {
    let line = "@badges=moderator/1,vip/1;display-name=A\\sB\\:\\\\\\n\\x\\;empty=;user-id=12 \
                :ab!ab@ab.tmi.twitch.tv PRIVMSG #a_zoo :hi : there\r\n";
    let message = Message::parse(line).unwrap();
    let shown = (
        message.sender,
        message.command,
        message.params,
        message.text,
    );
    assert_eq!(shown, ("ab", "PRIVMSG", "#a_zoo", "hi : there"));
    assert_eq!(message.tag("display-name").unwrap(), "A B;\\\nx");
    assert_eq!(message.tag("user-id").unwrap(), "12");
    assert_eq!((message.tag("empty"), message.tag("none")), (None, None));
    assert!(message.badge("moderator") && message.badge("vip"));
    assert!(!message.badge("mod") && !message.badge("subscriber"));

    let bare = Message::parse("PING :tmi.twitch.tv").unwrap();
    let shown = (bare.tags, bare.sender, bare.command, bare.text);
    assert_eq!(shown, ("", "", "PING", "tmi.twitch.tv"));
    assert_eq!(Message::parse(":x RECONNECT\r\n").unwrap().text, "");
}

#[test]
fn a_broken_line_is_nothing() {
    for line in [
        "", "\r\n", "@", "@a=b", "@a=b ", ":", ":x", ":x ", "@a=b :x", " ",
    ] {
        assert_eq!(Message::parse(line), None, "{line:?}");
    }
    for line in [
        "PRIVMSG",
        "PRIVMSG #a_zoo :!zoo",
        ":ann!ann@x PRIVMSG #a_zoo :!zoo",
        "@user-id= :ann!ann@x PRIVMSG #a_zoo :!zoo",
        "@user-id=12 PRIVMSG #a_zoo :!zoo",
        "@user-id=12;display-name=Ann PRIVMSG #a_zoo",
        "@user-id=12;display-name=Ann PRIVMSG #a_zoo :",
        "@user-id=12;display-name=Ann WHISPER #a_zoo :!zoo",
        "@user-id;=;;display-name PRIVMSG #a_zoo :!zoo",
    ] {
        assert_eq!(asked(line), None, "{line:?}");
    }
}

#[test]
fn a_command_is_the_whole_first_word() {
    let ann = |text| asked(&said("12", "Ann", "", text));
    let guest = wish(Kind::Guest, "12", "Ann");
    assert_eq!(ann("!zoo"), guest);
    assert_eq!(ann("!ZOO please"), guest);
    assert_eq!(ann("!animal"), wish(Kind::Animal, "12", "Ann"));
    assert_eq!(ann("!forgetme"), Some(Intent::Forget("12".into())));
    for text in [
        "!zoos",
        "zoo",
        "hi !zoo",
        "!",
        "",
        "!zoo!",
        "\u{1}ACTION !zoo\u{1}",
    ] {
        assert_eq!(ann(text), None, "{text:?}");
    }
    assert_eq!(asked(&said("12", "Nightbot", "", "!zoo")), None);
}

#[test]
fn a_proposed_name_is_what_follows_the_command() {
    let ann = |text| asked(&said("12", "Ann_with_a_long_name", "", text));
    let name = |name: &str| {
        Some(Intent::Propose(super::Proposal {
            number: 0,
            viewer: "12".into(),
            by: "Ann_with_a_long_n".into(),
            name: name.into(),
        }))
    };
    assert_eq!(ann("!name Leo"), name("Leo"));
    assert_eq!(ann("!NAME  Leo the 1st "), name("Leo the 1st"));
    assert_eq!(ann("!name Zoé \u{1f981}"), name("Zoé"));
    assert_eq!(ann("!name Leo Seventeen 17c"), name("Leo Seventeen 17c"));
    for text in [
        "!name",
        "!name ",
        "!name 動物園",
        "!names Leo",
        "name Leo",
        "!name Leo Eighteen chars",
    ] {
        assert_eq!(ann(text), None, "{text:?}");
    }
    assert_eq!(asked(&said("12", "Nightbot", "", "!name Leo")), None);
}

#[test]
fn only_the_broadcaster_and_the_moderators_answer_a_request() {
    let by = |badges: &str, text: &str| asked(&said("12", "Ann", badges, text));
    let answer = |yes, who: &str| Some(Intent::Answer(yes, who.into()));
    let accept = answer(true, "7");
    assert_eq!(by("broadcaster/1,subscriber/0", "!accept 7"), accept);
    assert_eq!(by("vip/1,moderator/1", "!Accept 7 thanks"), accept);
    assert_eq!(by("lead_moderator/1", "!accept 7"), accept);
    assert_eq!(by("moderator/1", "!refuse 0"), answer(false, "0"));
    assert_eq!(by("moderator/1", "!accept @Zoé now"), answer(true, "Zoé"));
    let long = by("moderator/1", "!refuse a_name_of_25_characters_x");
    assert_eq!(long, answer(false, "a_name_of_25_char"));
    for badges in ["", "vip/1,subscriber/3012", "moderator-x/1", "x/moderator"] {
        assert_eq!(by(badges, "!accept 7"), None, "{badges}");
        assert_eq!(by(badges, "!refuse @Bob"), None, "{badges}");
    }
    for who in ["", "@", "動物園", "動物園1"] {
        let text = format!("!accept {who}");
        assert_eq!(by("moderator/1", &text), None, "{text}");
    }
}

#[test]
fn only_the_broadcaster_and_the_moderators_start_a_vote_and_pause_the_viewers() {
    let by = |badges: &str, text: &str| asked(&said("12", "Ann", badges, text));
    for (text, intent) in [
        ("!vote", Intent::StartVote),
        ("!VOTE now", Intent::StartVote),
        ("!pause", Intent::Pause(true)),
        ("!Resume", Intent::Pause(false)),
    ] {
        for badges in ["broadcaster/1", "vip/1,moderator/1", "lead_moderator/1"] {
            assert_eq!(by(badges, text), Some(intent.clone()), "{badges} {text}");
        }
        for badges in ["", "vip/1,subscriber/3012", "moderator-x/1", "x/moderator"] {
            assert_eq!(by(badges, text), None, "{badges} {text}");
        }
    }
    for text in ["!votes", "vote", "hi !pause", "!resume!"] {
        assert_eq!(by("moderator/1", text), None, "{text}");
    }
}

#[test]
fn a_name_the_game_cannot_write_is_the_login() {
    let line =
        |shown: &str| format!("@display-name={shown};user-id=12 :ann!ann@x PRIVMSG #a_zoo :!zoo");
    let name = |shown: &str| asked(&line(shown));
    let login = wish(Kind::Guest, "12", "ann");
    assert_eq!(name("Zoé"), wish(Kind::Guest, "12", "Zoé"));
    assert_eq!(name(""), login);
    assert_eq!(name("動物園"), login);
    assert_eq!(name("動物園1"), login);
    // A word that is refused stays refused, whatever the login.
    let dir = TempDir::new("twitch-words");
    dir.write("viewer-blocklist.txt", b"blue\n");
    let line = line("Blue");
    let message = Message::parse(&line).unwrap();
    assert_eq!(reader(&dir.0).0.intent(&message), None);
}

#[test]
fn a_subscription_is_told_with_a_name_that_may_be_shown() {
    let notice = |kind: &str, name: &str| {
        asked(&format!(
            "@display-name={name};login=ann;msg-id={kind};system-msg=Ann\\ssubscribed;user-id=12 \
             :tmi.twitch.tv USERNOTICE #a_zoo :!zoo"
        ))
    };
    let sub = |kind, name: Option<&str>| {
        Some(Intent::Subscribed(Sub {
            kind,
            viewer: "12".into(),
            name: name.map(str::to_string),
        }))
    };
    assert_eq!(notice("sub", "Ann"), sub("sub", Some("Ann")));
    assert_eq!(notice("resub", "動物園"), sub("resub", Some("ann")));
    assert_eq!(notice("subgift", "Nightbot"), sub("subgift", None));
    assert_eq!(notice("raid", "Ann"), None);
    assert_eq!(notice("sharedchatnotice", "Ann"), None);
}

#[test]
fn a_rush_of_wishes_is_cut() {
    let dir = TempDir::absent("twitch-rush");
    let (mut reader, _intents) = reader(&dir.0);
    let line = said("12", "Ann", "moderator/1", "!zoo");
    let zoo = Message::parse(&line).unwrap();
    let taken = |reader: &mut Reader| {
        // A test that is stopped for a while sees no second go by.
        reader.second = Instant::now() + LONG;
        (0..50).filter_map(|_| reader.intent(&zoo)).count()
    };
    assert_eq!(taken(&mut reader), WISHES as usize);
    let line = said("12", "Ann", "moderator/1", "!accept 1");
    let accept = Message::parse(&line).unwrap();
    assert_eq!(
        reader.intent(&accept),
        Some(Intent::Answer(true, "1".into()))
    );
    reader.second = Instant::now() - Duration::from_secs(1);
    assert!(reader.intent(&zoo).is_some());
}

#[test]
fn a_channel_is_a_name_or_an_address() {
    let good = [
        "A_Zoo1",
        " #a_zoo1 ",
        "https://www.twitch.tv/a_zoo1",
        "twitch.tv/A_zoo1/videos?x=y",
        "HTTPS://m.Twitch.tv/a_zoo1#top",
    ];
    for typed in good {
        assert_eq!(channel_name(typed).as_deref(), Some("a_zoo1"), "{typed}");
        assert_eq!(channel_set(Some(typed)).as_deref(), Some("a_zoo1"));
    }
    let long = "a".repeat(26);
    let bad = [
        "",
        "0",
        "#",
        "-1",
        "a zoo",
        "a,b",
        "a\r\nPART #a",
        "zoé",
        "##a",
        &long,
        "twitch.tv/",
        "https://example.com/a",
    ];
    for typed in bad {
        assert_eq!(channel_name(typed), None, "{typed:?}");
        assert_eq!(channel_set(Some(typed)), None, "{typed:?}");
    }
    assert_eq!(channel_set(None), None);
}

#[test]
fn the_chat_is_read_again_after_a_loss_and_ends_with_the_game() {
    let (server, dir) = (Server::new(), TempDir::absent("twitch-line"));
    let chat = server.chat(&dir.0, Arc::default(), LONG);
    let mut client = server.client();
    // An over-long line is dropped whole, the next one is read; a line may come in two parts.
    let zoo = said("12", "Ann", "", "!zoo");
    client.write(&zoo[..30]);
    std::thread::sleep(TICK * 2);
    client.write(&zoo[30..]);
    let long = format!("{}{zoo}", "x".repeat(3 * LINE_LIMIT));
    client.say(&format!("{long}{}", said("13", "Bob", "", "!animal")));
    let told: Vec<_> = chat.intents.try_iter().collect();
    let bob = wish(Kind::Animal, "13", "Bob");
    assert_eq!(
        told,
        [wish(Kind::Guest, "12", "Ann"), bob].map(Option::unwrap)
    );

    client.write(":tmi.twitch.tv RECONNECT\r\n");
    assert_eq!(client.line(), "");
    let mut client = server.client();
    client.say(&zoo);
    assert_eq!(chat.intents.try_iter().count(), 1);
    // Lost without a word.
    drop(client);
    let mut client = server.client();
    client.say("");

    let closed = Instant::now();
    drop(chat);
    assert_eq!(client.line(), "");
    assert!(closed.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_flood_is_dropped_and_the_line_still_answers() {
    let (server, dir) = (Server::new(), TempDir::absent("twitch-flood"));
    let chat = server.chat(&dir.0, Arc::default(), LONG);
    let mut client = server.client();
    client.say(&said("12", "Ann", "", "!forgetme").repeat(4 * QUEUE));
    assert_eq!(chat.intents.try_iter().count(), QUEUE);
}

#[test]
fn a_silent_server_is_asked_and_then_left() {
    let (server, dir) = (Server::new(), TempDir::absent("twitch-silence"));
    let _chat = server.chat(&dir.0, Arc::default(), Duration::from_millis(500));
    let mut client = server.client();
    assert_eq!(client.line(), "PING :rustyzoo\r\n");
    assert_eq!(client.line(), "");
    server.client();
}
