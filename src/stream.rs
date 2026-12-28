//! The local stream API of the enhanced profile (not in the original): stream bots send intents
//! and read the game's events over HTTP on the loopback address. Off unless `[RustyZoo] streamApi`
//! names a port. Every request needs the token of `stream-token.txt` in the user folder
//! (`Authorization: Bearer TOKEN`), a `Host` of `127.0.0.1:PORT` and no `Origin`, so a web page
//! cannot drive it.
//!
//! - `POST /intent` asks for one thing ([`Intent`]): `{"intent":"name","id":ID,"text":TEXT}`,
//!   `{"intent":"join","viewer":ID,"text":NAME}`, `{"intent":"animal","viewer":ID,"text":NAME}`,
//!   `{"intent":"accept","request":N}`, `{"intent":"refuse","request":N}`,
//!   `{"intent":"vote","viewer":ID,"choice":N}`, `{"intent":"propose","viewer":ID,"text":NAME}`,
//!   `{"intent":"forget","viewer":ID}`, `{"intent":"restore"}`, `{"intent":"vote_start"}`, `{"intent":"pause"}` or
//!   `{"intent":"resume"}`. Every name passes one filter ([`names`]), the viewers have limits
//!   ([`viewers`]), and what is left is an `external` command that the game takes or refuses at
//!   its next pass, and logs. A `join`, an `animal` or a `propose` is answered with its number,
//!   `{"request":N}`.
//! - `GET /events`: the events as JSON lines `{"pass":N,"t":MS,"event":LINE}`, `LINE` a log line
//!   without its pass: `animal escape`, `animal birth`, `sim donation`, `sim scenario end` and
//!   `external`; and what became of the viewers' requests, `{"request":N,"intent":"join",
//!   "viewer":ID,"name":NAME,"state":STATE}`, and the votes ([`votes`]), which are in no log.
//! - `GET /overlay`: a page for the streaming program ([`overlay`]), with a key of its own.
//!
//! The chat of a Twitch channel ([`twitch`]) gives the same intents, with or without the server.
//!
//! The server thread never touches the game: the intents go to the main loop through a channel,
//! which writes the events to the open feeds without blocking.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::app::{App, Command, Kind};
use crate::cheat::Cheats;
use crate::mcp::json::{self, Json};
use crate::profile::{self, Profile};

pub mod names;
pub(crate) mod overlay;
mod proposals;
pub mod twitch;
pub mod viewers;
pub mod votes;

use overlay::Route;
pub use proposals::Proposal;
use viewers::Viewers;
use votes::{Ballot, Votes};

/// The setting that names the port, under `[RustyZoo]`.
pub const KEY: &str = "streamApi";
/// The file of the token, in the user folder.
pub const TOKEN_FILE: &str = "stream-token.txt";
/// The file of the overlay's address with its key, in the user folder.
pub const OVERLAY_FILE: &str = "overlay-url.txt";
/// The longest request head and body read.
const HEAD_LIMIT: u64 = 8192;
const BODY_LIMIT: usize = 4096;
/// The most requests read at a time (each on its own thread), and the most feeds open: those of
/// the bots, and apart from them those of the overlays.
const MAX_CLIENTS: usize = 16;
const MAX_FEEDS: usize = 8;
const MAX_OVERLAYS: usize = 4;
/// The log lines (without their pass) that are events.
const EVENTS: [&str; 5] = [
    "animal escape ",
    "animal birth ",
    "sim donation ",
    "sim scenario end ",
    "external ",
];

/// The longest id of a viewer.
const VIEWER_LIMIT: usize = 64;

/// What a bot or the chat asks for, its names filtered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    /// The guest or the animal with this id takes the name.
    Name(u32, String),
    /// A viewer wants a guest or an animal of their name.
    Ask(Request),
    /// The streamer accepts or refuses the request with this number.
    Accept(u32),
    Refuse(u32),
    /// The same from the chat, accepted if true: the number of a request or a viewer's name, as
    /// [`names::cut`] makes it.
    Answer(bool, String),
    /// The viewer's units get their own names back, and the lists forget the viewer.
    Forget(String),
    /// The same for every viewer.
    Restore,
    /// The viewer votes for a choice, from 1.
    Vote(String, usize),
    /// The viewer proposes a name for the next newborn animal.
    Propose(Proposal),
    /// The streamer or a moderator starts a vote.
    StartVote,
    /// They pause the viewers if true, else let them back.
    Pause(bool),
    /// Someone subscribed to the channel: for the feeds, the game does nothing.
    Subscribed(Sub),
}

/// A subscription to the channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sub {
    /// `sub`, `resub` or `subgift`.
    pub kind: &'static str,
    /// The id of who subscribed or gave the subscription.
    pub viewer: String,
    /// Their name, unless the filter refused it.
    pub name: Option<String>,
}

/// What a viewer asks for: a guest who comes in, or the next newborn animal, with their name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// The number the server gave it.
    pub number: u32,
    pub kind: Kind,
    /// An id the bot always gives this viewer.
    pub viewer: String,
    pub name: String,
}

/// What a request must know: the token of the bots, and the key of the overlay, which reads only.
pub struct Secrets {
    pub token: String,
    pub overlay: String,
}

/// An open feed and, for an overlay, the last messages it was sent about the zoo, the vote and the
/// challenge.
struct Feed {
    client: TcpStream,
    shown: [String; 3],
}

type Feeds = Arc<Mutex<Vec<Feed>>>;

/// The running server, the chat being read, or both.
pub struct Stream {
    /// The port of the server, 0 without one.
    pub port: u16,
    /// The language of the overlay: French, else English.
    french: bool,
    intents: Receiver<Intent>,
    sender: Sender<Intent>,
    chat: Option<twitch::Chat>,
    viewers: Viewers,
    votes: Votes,
    /// The start of the clock of the votes.
    began: Instant,
    feeds: Feeds,
    overlays: Feeds,
    /// Set by `drop`, which then wakes the thread and waits for it, so the port is free again for
    /// the next game of the run.
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// The words to the player when the port cannot be opened, in the game.
const NO_PORT: (&str, &str) = (
    "OBS and bots: port {} cannot be opened. Close any other game or program using it.",
    "OBS et bots : impossible d'ouvrir le port {}. Fermez l'autre jeu ou programme qui l'utilise.",
);

/// Whether the port `port` of this machine cannot be opened now: another program holds it, or the
/// system refuses. It is opened and closed at once.
pub fn busy(port: u16) -> bool {
    TcpListener::bind(("127.0.0.1", port)).is_err()
}

/// The server and the chat of the settings in the user folder `dir`, in a profile with
/// `external_commands`; none when both are off, and a warning when one cannot start. The overlay is
/// in French or English. The chat is for a `player` only: a scripted run may be a replay. The text
/// is for a `player`, when the port cannot be opened.
pub fn open(
    profile: Profile,
    dir: Option<&Path>,
    french: bool,
    player: bool,
) -> (Option<Stream>, Option<String>) {
    let Some(dir) = dir else {
        return (None, None);
    };
    // Opened whatever the settings say: the old rows of the list go at every start.
    let viewers = Viewers::open(dir, now());
    if profile.on("external_commands") != Some(true) {
        return (None, None);
    }
    let mut notice = None;
    let setting = |key| crate::userdir::setting(dir, profile::SECTION, key);
    let mut stream = Stream::new(viewers, french);
    if let Some(port) = port(setting(KEY).as_deref()) {
        match secrets(dir, port).and_then(|s| stream.listen(port, s)) {
            Ok(()) => {
                let place = |file| place(dir, file, crate::streamer::on());
                let (token, overlay) = (place(TOKEN_FILE), place(OVERLAY_FILE));
                println!("stream API on http://127.0.0.1:{port}, token in {token}");
                println!("stream overlay: its address is in {overlay}");
            }
            Err(e) => {
                crate::logln!("rustyzoo: warning: no stream API on port {port}: {e}");
                let (en, fr) = NO_PORT;
                let text = if french { fr } else { en }.replace("{}", &port.to_string());
                notice = player.then_some(text);
            }
        }
    }
    let channel = setting(twitch::KEY).filter(|_| player);
    if let Some(channel) = twitch::channel_set(channel.as_deref()) {
        let ballot = stream.votes.ballot.clone();
        match twitch::Chat::start(channel, (dir, ballot), twitch::SILENCE, twitch::tls) {
            Ok(chat) => stream.chat = Some(chat),
            Err(e) => crate::logln!("rustyzoo: warning: could not start the Twitch chat: {e}"),
        }
    }
    let on = stream.thread.is_some() || stream.chat.is_some();
    (on.then_some(stream), notice)
}

/// Where `file` is, told without the user folder's path in streamer mode (`hidden`).
fn place(dir: &Path, file: &str, hidden: bool) -> String {
    match hidden {
        true => format!("{file} of the user folder"),
        false => dir.join(file).display().to_string(),
    }
}

/// The port of the setting `value`: none when it is missing or 0; a value that is not a port is a
/// warning.
pub fn port(value: Option<&str>) -> Option<u16> {
    let value = value?.trim();
    match value.parse::<u16>() {
        Ok(port) => (port > 0).then_some(port),
        Err(_) => {
            crate::logln!(
                "rustyzoo: warning: {KEY}={value:?} is not a port, the stream API is off"
            );
            None
        }
    }
}

/// The secrets kept in the folder `dir` for the server on `port`.
pub fn secrets(dir: &Path, port: u16) -> io::Result<Secrets> {
    let url = format!("http://127.0.0.1:{port}/overlay?key=");
    Ok(Secrets {
        token: secret(&dir.join(TOKEN_FILE), "")?,
        overlay: secret(&dir.join(OVERLAY_FILE), &url)?,
    })
}

/// The secret (32 hex digits) that ends the file `path`, or a new random one; the file then holds
/// `before` and the secret.
fn secret(path: &Path, before: &str) -> io::Result<String> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let kept = text.trim();
    let end = kept.rsplit('=').next().unwrap_or_default();
    let secret = match end.len() == 32 && end.bytes().all(|b| b.is_ascii_hexdigit()) {
        true => end.to_string(),
        false => random()?,
    };
    if kept.strip_prefix(before) != Some(&secret) {
        write_private(path, &format!("{before}{secret}\n"))?;
    }
    Ok(secret)
}

/// 32 random hex digits.
fn random() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut bytes)
        .map_err(|_| io::Error::other("no random numbers"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Writes `text` to `path` through a new file, readable by its owner only on Unix, that takes its
/// place: a failure leaves the old file.
fn write_private(path: &Path, text: &str) -> io::Result<()> {
    let aside = path.with_extension("new");
    let _ = std::fs::remove_file(&aside);
    let mut file = std::fs::OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut file, 0o600);
    let mut file = file.write(true).create_new(true).open(&aside)?;
    let done = file.write_all(text.as_bytes());
    drop(file);
    let done = done.and_then(|()| std::fs::rename(&aside, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&aside);
    }
    done
}

/// The time now, in whole seconds since 1970.
fn now() -> u64 {
    crate::crash::now() as u64
}

impl Stream {
    /// Neither a server nor a chat yet.
    fn new(viewers: Viewers, french: bool) -> Stream {
        let (sender, intents) = channel();
        Stream {
            port: 0,
            french,
            intents,
            sender,
            chat: None,
            // Numbers from the time of the start: an answer meant for an earlier run finds no
            // request.
            votes: Votes::open(viewers.dir(), french, now() as u32),
            began: Instant::now(),
            viewers,
            feeds: Feeds::default(),
            overlays: Feeds::default(),
            stop: Arc::default(),
            thread: None,
        }
    }

    /// Listens on `127.0.0.1:port` (0: any free port) for requests with one of the `secrets`.
    fn listen(&mut self, port: u16, secrets: Secrets) -> io::Result<()> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        let port = listener.local_addr()?.port();
        let server = Arc::new(Server {
            host: format!("127.0.0.1:{port}"),
            secrets,
            dir: self.viewers.dir().into(),
            sender: self.sender.clone(),
            ballot: self.votes.ballot.clone(),
            feeds: self.feeds.clone(),
            overlays: self.overlays.clone(),
            clients: AtomicUsize::new(0),
        });
        let stopped = self.stop.clone();
        let thread = std::thread::Builder::new()
            .name("stream api".into())
            .spawn(move || {
                for client in listener.incoming().flatten() {
                    if stopped.load(Ordering::Relaxed) {
                        break;
                    }
                    server.spawn(client);
                }
            })?;
        (self.port, self.thread) = (port, Some(thread));
        Ok(())
    }

    /// The next intent received: those of the server first, then those of the chat, whose requests
    /// get their number here.
    fn intent(&self) -> Option<Intent> {
        if let Ok(intent) = self.intents.try_recv() {
            return Some(intent);
        }
        let mut intent = self.chat.as_ref()?.intents.try_recv().ok()?;
        if let Intent::Ask(request) = &mut intent {
            request.number = self.votes.ballot.number();
        }
        Some(intent)
    }

    /// The streamer pressed the key that starts a `vote`, or the one that suspends the viewers.
    pub fn press(&mut self, vote: bool, suspend: bool) {
        self.votes.press(vote, suspend);
    }

    /// The commands for the start of the pass that comes: those of the viewers' requests, the
    /// result of a vote, then the words to the streamer about the votes.
    pub fn commands(&mut self, app: &App) -> Vec<Command> {
        self.commands_at(app, self.began.elapsed())
    }

    /// The same at the time `at` of the votes.
    pub(crate) fn commands_at(&mut self, app: &App, at: Duration) -> Vec<Command> {
        let vote = self.votes.tick(app, at);
        let mut commands = self.requests(app);
        commands.extend(vote);
        commands.extend(self.votes.words());
        commands
    }

    /// What the viewers' requests ask of the zoo as it is now: the names of the animals the last
    /// pass brought, else the guest whose turn it is, else the commands of the next intent received
    /// that is not refused. The others wait for their pass. While the viewers are suspended nobody
    /// comes in and nothing is named, but the names can still be given back.
    fn requests(&mut self, app: &App) -> Vec<Command> {
        let now = now();
        let suspended = self.votes.suspended;
        self.viewers.hold(app.held() || suspended, now);
        self.viewers.expire(now);
        self.viewers.given.clear();
        self.viewers.subs.clear();
        if !suspended && !app.newborns().is_empty() {
            let drawn = || self.votes.ballot.proposals().give();
            let zoo = app.unit_names();
            let commands = (self.viewers).christen(app.newborns(), drawn, &zoo, now);
            if !commands.is_empty() {
                return commands;
            }
        }
        // Made once: a busy chat has many intents a pass.
        let mut zoo = None;
        if self.viewers.next(now).is_some() {
            let commands = self.viewers.turn(zoo.insert(app.unit_names()), now);
            if !commands.is_empty() {
                return commands;
            }
        }
        while let Some(intent) = self.intent() {
            if suspended && matches!(intent, Intent::Name(..)) {
                continue;
            }
            let Some(intent) = self.answered(intent) else {
                continue;
            };
            let zoo = zoo.get_or_insert_with(|| app.unit_names());
            let commands = self.viewers.decide(intent, zoo, now);
            if !commands.is_empty() {
                return commands;
            }
        }
        Vec::new()
    }

    /// Does what `intent` says about the proposed names, and gives it back if it can be about the
    /// other requests too, an answer to a viewer's name with the number of the oldest request.
    fn answered(&self, intent: Intent) -> Option<Intent> {
        let mut proposals = self.votes.ballot.proposals();
        let intent = match intent {
            Intent::Answer(yes, who) => {
                let of = [self.viewers.called(yes, &who), proposals.called(yes, &who)];
                let number = of.into_iter().flatten().min()?;
                (if yes { Intent::Accept } else { Intent::Refuse })(number)
            }
            other => other,
        };
        match intent {
            Intent::Accept(n) => proposals.accept(n),
            Intent::Refuse(n) => proposals.drop_all(|p| p.number == n, "streamer"),
            Intent::Restore => proposals.drop_all(|_| true, "forgotten"),
            _ => {}
        }
        Some(intent)
    }

    /// Notes what the pass made of them, and tells the open feeds what became of the requests and
    /// the votes.
    pub fn passed(&mut self, app: &mut App) {
        self.viewers.note(app.take_joined(), now());
        let told = self.viewers.take_told()
            + &std::mem::take(&mut self.votes.told)
            + &self.votes.ballot.proposals().take_told();
        self.feed(&told);
    }

    /// Whether a feed is open; the feeds whose client has gone are closed.
    pub fn watched(&self) -> bool {
        [&self.feeds, &self.overlays].iter().any(|feeds| {
            feeds.lock().is_ok_and(|mut feeds| {
                prune(&mut feeds);
                !feeds.is_empty()
            })
        })
    }

    /// Writes the events among the log `lines` to the open feeds.
    pub fn publish(&self, lines: &[String]) {
        self.feed(&lines.iter().filter_map(|l| event(l)).collect::<String>());
    }

    /// Writes `text` to the open feeds of the bots; one that cannot take it at once is closed.
    fn feed(&self, text: &str) {
        if let (false, Ok(mut feeds)) = (text.is_empty(), self.feeds.lock()) {
            feeds.retain_mut(|feed| feed.client.write_all(text.as_bytes()).is_ok());
        }
    }

    /// Shows the last pass of `app` and its log `lines` on the open overlays.
    pub fn show(&self, app: &App, lines: &[String]) {
        if self.overlays.lock().is_ok_and(|o| !o.is_empty()) {
            let cards = overlay::cards(app, lines, &self.viewers.given, self.french);
            let subs = overlay::subs(&self.viewers.subs, self.french);
            self.tell(&overlay::zoo(app, self.french), &(cards + &subs));
        }
    }

    /// Sends the message `zoo`, the vote and the challenge to the overlays that do not have them
    /// yet, and `cards` to all; one that cannot take them at once is closed, and its page comes back.
    fn tell(&self, zoo: &str, cards: &str) {
        let Ok(mut overlays) = self.overlays.lock() else {
            return;
        };
        overlays.retain_mut(|feed| {
            let mut text = String::new();
            let now = [zoo, &self.votes.board, &self.votes.panel];
            for (shown, now) in feed.shown.iter_mut().zip(now) {
                if shown != now {
                    text += now;
                    *shown = now.into();
                }
            }
            text += cards;
            text.is_empty() || feed.client.write_all(text.as_bytes()).is_ok()
        });
    }
}

/// Closes the feeds whose client has gone (a read of the nonblocking socket finds its end).
fn prune(feeds: &mut Vec<Feed>) {
    feeds.retain(|feed| match feed.client.peek(&mut [0]) {
        Ok(n) => n > 0,
        Err(e) => e.kind() == io::ErrorKind::WouldBlock,
    });
}

/// Keeps `client` among the `feeds` and answers it with `head`; whether there was room, `max`
/// being the most.
fn admit(feeds: &Feeds, max: usize, mut client: &TcpStream, head: &str) -> io::Result<bool> {
    let feed = client.try_clone()?;
    feed.set_nonblocking(true)?;
    let mut feeds = feeds.lock().map_err(|_| io::Error::other("poisoned"))?;
    prune(&mut feeds);
    if feeds.len() >= max {
        return Ok(false);
    }
    // Answered before the lock is given back, so the head comes before the first event.
    client.write_all(format!("HTTP/1.1 200 OK\r\n{head}Connection: close\r\n\r\n").as_bytes())?;
    feeds.push(Feed {
        client: feed,
        shown: Default::default(),
    });
    Ok(true)
}

/// The server thread is woken and waited for (it reads no request itself), so the port is free
/// again for the next game of the run; the requests being read end on their own.
impl Drop for Stream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for feeds in [&self.feeds, &self.overlays] {
            if let Ok(mut feeds) = feeds.lock() {
                feeds.clear();
            }
        }
        if let Some(thread) = self.thread.take()
            && TcpStream::connect(("127.0.0.1", self.port)).is_ok()
        {
            let _ = thread.join();
        }
    }
}

/// The JSON line of the log line `line`, if it is an event.
fn event(line: &str) -> Option<String> {
    let mut words = line.splitn(4, ' ');
    let pass: u64 = words.nth(1)?.parse().ok()?;
    let t: u64 = words.next()?.strip_prefix("t=")?.parse().ok()?;
    let rest = words.next()?;
    // The feed tells the votes in lines of its own.
    let told = EVENTS.iter().any(|e| rest.starts_with(e)) && !rest.starts_with("external say ");
    told.then(|| {
        let event = Json::obj([
            ("pass", Json::Num(pass as f64)),
            ("t", Json::Num(t as f64)),
            ("event", Json::text(rest)),
        ]);
        format!("{event}\n")
    })
}

/// What the server thread holds.
struct Server {
    host: String,
    secrets: Secrets,
    /// The user folder.
    dir: PathBuf,
    sender: Sender<Intent>,
    ballot: Arc<Ballot>,
    feeds: Feeds,
    overlays: Feeds,
    /// The requests being read.
    clients: AtomicUsize,
}

impl Server {
    /// Answers `client` on a thread of its own, unless [`MAX_CLIENTS`] are being read: then it is
    /// closed.
    fn spawn(self: &Arc<Self>, client: TcpStream) {
        if self.clients.fetch_add(1, Ordering::Relaxed) >= MAX_CLIENTS {
            self.clients.fetch_sub(1, Ordering::Relaxed);
            return;
        }
        let server = self.clone();
        let spawned = std::thread::Builder::new().spawn(move || {
            let _ = server.answer(client);
            server.clients.fetch_sub(1, Ordering::Relaxed);
        });
        if spawned.is_err() {
            self.clients.fetch_sub(1, Ordering::Relaxed);
        }
    }

    /// Reads one request of `client` and answers it.
    fn answer(&self, client: TcpStream) -> io::Result<()> {
        client.set_read_timeout(Some(Duration::from_secs(2)))?;
        client.set_write_timeout(Some(Duration::from_secs(2)))?;
        let mut reader = BufReader::new((&client).take(HEAD_LIMIT));
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let request = line.split(' ').take(2).collect::<Vec<_>>().join(" ");
        let (mut host, mut origin, mut auth, mut length) = (None, false, None, 0);
        loop {
            line.clear();
            if reader.read_line(&mut line)? == 0 || line.trim().is_empty() {
                break;
            }
            let Some((name, value)) = line.split_once(':') else {
                continue;
            };
            let value = value.trim().to_string();
            match name.trim().to_ascii_lowercase().as_str() {
                "host" => host = Some(value),
                "origin" => origin = true,
                "authorization" => auth = value.strip_prefix("Bearer ").map(str::to_string),
                "content-length" => length = value.parse().unwrap_or(usize::MAX),
                _ => {}
            }
        }
        // The body is read whatever the answer, so that the client is not cut off.
        let mut body = vec![0; length.min(BODY_LIMIT + 1)];
        reader.read_exact(&mut body)?;
        let (mut answer, mut head) = (Vec::new(), String::new());
        let route = overlay::route(&request);
        // The token is good for no address of the overlay, and its key for nothing else.
        let (given, wanted) = match route {
            Some((_, key)) => (key, &self.secrets.overlay),
            None => (auth.as_deref(), &self.secrets.token),
        };
        let status = if origin || host.as_deref() != Some(&self.host) {
            "403 Forbidden"
        } else if !given.is_some_and(|g| same(g.as_bytes(), wanted.as_bytes())) {
            "401 Unauthorized"
        } else if let Some((route, _)) = route {
            match route {
                Route::Feed => {
                    if admit(&self.overlays, MAX_OVERLAYS, &client, overlay::FEED)? {
                        return Ok(());
                    }
                    "503 Service Unavailable"
                }
                Route::Page => {
                    (head, answer) = overlay::page(&self.secrets.overlay, &random()?);
                    "200 OK"
                }
                Route::Style => match std::fs::read(self.dir.join(overlay::STYLE_FILE)) {
                    Ok(style) => {
                        (head, answer) = (overlay::STYLE.into(), style);
                        "200 OK"
                    }
                    Err(_) => "404 Not Found",
                },
            }
        } else if request == "GET /events" {
            let head = "Content-Type: application/x-ndjson\r\n";
            if admit(&self.feeds, MAX_FEEDS, &client, head)? {
                return Ok(());
            }
            "503 Service Unavailable"
        } else if request == "POST /intent" {
            match (length <= BODY_LIMIT)
                .then(|| intent(&body, &self.dir))
                .flatten()
            {
                Some(mut intent) => {
                    if let Intent::Ask(Request { number, .. })
                    | Intent::Propose(Proposal { number, .. }) = &mut intent
                    {
                        *number = self.ballot.number();
                        answer = format!("{{\"request\":{number}}}").into();
                    }
                    if let Some(intent) = self.ballot.take(intent) {
                        let _ = self.sender.send(intent);
                    }
                    "202 Accepted"
                }
                None => "400 Bad Request",
            }
        } else {
            "404 Not Found"
        };
        let mut client = client;
        write!(
            client,
            "HTTP/1.1 {status}\r\n{head}Content-Length: {}\r\nConnection: close\r\n\r\n",
            answer.len()
        )?;
        client.write_all(&answer)
    }
}

/// Whether `a` and `b` are the same, in a time that does not tell where they differ.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// The number `value` as an id, if it is one.
fn whole(value: &Json) -> Option<u32> {
    let id = value.as_f64()?;
    (id.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&id)).then_some(id as u32)
}

/// `id` as the id of a viewer, if it can be one.
fn viewer_id(id: &str) -> Option<String> {
    let id = id.trim();
    let fits = !id.is_empty() && id.chars().count() <= VIEWER_LIMIT;
    (fits && !id.contains(char::is_control)).then(|| id.to_string())
}

/// The request of `viewer` for a unit of this kind called `name`, with the number 0; none for a bot
/// or a name that the filter refuses with the blocklist of the user folder `dir`.
fn ask(kind: Kind, viewer: &str, name: &str, dir: &Path) -> Option<Intent> {
    Some(Intent::Ask(Request {
        number: 0,
        kind,
        viewer: viewer_id(viewer).filter(|v| !names::is_bot(v))?,
        name: names::fit_viewer(name, dir, &Cheats::default())?,
    }))
}

/// The intent of the request `body`, if it is one and its name passes the filter with the
/// blocklist of the user folder `dir`. A request has the number 0.
fn intent(body: &[u8], dir: &Path) -> Option<Intent> {
    let value = json::parse(std::str::from_utf8(body).ok()?).ok()?;
    let text = || value.get("text")?.as_str();
    let viewer = || value.get("viewer")?.as_str();
    let wish = |kind| ask(kind, viewer()?, text()?, dir);
    match value.get("intent")?.as_str()? {
        "name" => {
            let name = names::fit(text()?, dir, &Cheats::default())?;
            Some(Intent::Name(whole(value.get("id")?)?, name))
        }
        "join" => wish(Kind::Guest),
        "animal" => wish(Kind::Animal),
        "accept" => Some(Intent::Accept(whole(value.get("request")?)?)),
        "refuse" => Some(Intent::Refuse(whole(value.get("request")?)?)),
        "propose" => Some(Intent::Propose(Proposal {
            number: 0,
            viewer: viewer_id(viewer()?).filter(|v| !names::is_bot(v))?,
            by: String::new(),
            name: names::short(text()?)?,
        })),
        "forget" => Some(Intent::Forget(viewer_id(viewer()?)?)),
        "restore" => Some(Intent::Restore),
        "vote_start" => Some(Intent::StartVote),
        "pause" => Some(Intent::Pause(true)),
        "resume" => Some(Intent::Pause(false)),
        "vote" => {
            let choice = whole(value.get("choice")?)? as usize;
            let viewer = viewer_id(viewer()?)?;
            (1..=votes::MOST)
                .contains(&choice)
                .then_some(Intent::Vote(viewer, choice))
        }
        _ => None,
    }
}

#[cfg(test)]
pub(crate) mod tests;
