//! The local stream API of the enhanced profile (not in the original): stream bots send intents
//! and read the game's events over HTTP on the loopback address. Off unless `[RustyZoo] streamApi`
//! names a port. Every request needs the token of `stream-token.txt` in the user folder
//! (`Authorization: Bearer TOKEN`), a `Host` of `127.0.0.1:PORT` and no `Origin`, so a web page
//! cannot drive it.
//!
//! - `POST /intent` asks for one thing ([`Intent`]): `{"intent":"name","id":ID,"text":TEXT}`,
//!   `{"intent":"join","viewer":ID,"text":NAME}`, `{"intent":"animal","viewer":ID,"text":NAME}`,
//!   `{"intent":"accept","request":N}`, `{"intent":"refuse","request":N}`,
//!   `{"intent":"forget","viewer":ID}` or `{"intent":"restore"}`. Every name passes one filter
//!   ([`names`]), the viewers have limits ([`viewers`]), and what is left is an `external` command
//!   that the game takes or refuses at its next pass, and logs. A `join` or an `animal` is
//!   answered with its number, `{"request":N}`.
//! - `GET /events`: the events as JSON lines `{"pass":N,"t":MS,"event":LINE}`, `LINE` a log line
//!   without its pass: `animal escape`, `animal birth`, `sim donation`, `sim scenario end` and
//!   `external`; and what became of the viewers' requests, `{"request":N,"intent":"join",
//!   "viewer":ID,"name":NAME,"state":STATE}`, which are in no log.
//!
//! The server thread never touches the game: the intents go to the main loop through a channel,
//! which writes the events to the open feeds without blocking.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::app::{App, Command, Kind};
use crate::cheat::Cheats;
use crate::mcp::json::{self, Json};
use crate::profile::{self, Profile};

pub mod names;
pub mod viewers;

use viewers::Viewers;

/// The setting that names the port, under `[RustyZoo]`.
pub const KEY: &str = "streamApi";
/// The file of the token, in the user folder.
pub const TOKEN_FILE: &str = "stream-token.txt";
/// The longest request head and body read.
const HEAD_LIMIT: u64 = 8192;
const BODY_LIMIT: usize = 4096;
/// The most requests read at a time (each on its own thread) and the most feeds open.
const MAX_CLIENTS: usize = 16;
const MAX_FEEDS: usize = 8;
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

/// What a bot asks for, its names filtered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    /// The guest or the animal with this id takes the name.
    Name(u32, String),
    /// A viewer wants a guest or an animal of their name.
    Ask(Request),
    /// The streamer accepts or refuses the request with this number.
    Accept(u32),
    Refuse(u32),
    /// The viewer's units get their own names back, and the lists forget the viewer.
    Forget(String),
    /// The same for every viewer.
    Restore,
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

/// A running server.
pub struct Stream {
    pub port: u16,
    intents: Receiver<Intent>,
    viewers: Viewers,
    feeds: Arc<Mutex<Vec<TcpStream>>>,
    /// Set by `drop`, which then wakes the thread and waits for it, so the port is free again for
    /// the next game of the run.
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// The server of the settings in the user folder `dir`, in a profile with `external_commands`;
/// none when it is off, and a warning when it cannot start.
pub fn open(profile: Profile, dir: Option<&Path>) -> Option<Stream> {
    let dir = dir?;
    // Opened whatever the settings say: the old rows of the list go at every start.
    let viewers = Viewers::open(dir, now());
    if profile.on("external_commands") != Some(true) {
        return None;
    }
    let port = port(crate::userdir::setting(dir, profile::SECTION, KEY).as_deref())?;
    let started = token(dir).and_then(|token| Stream::start(port, token, viewers));
    match started {
        Ok(stream) => {
            let place = token_place(dir, crate::streamer::on());
            println!("stream API on http://127.0.0.1:{port}, token in {place}");
            Some(stream)
        }
        Err(e) => {
            crate::logln!("rustyzoo: warning: no stream API on port {port}: {e}");
            None
        }
    }
}

/// Where the token is, told without the user folder's path in streamer mode (`hidden`).
fn token_place(dir: &Path, hidden: bool) -> String {
    match hidden {
        true => format!("{TOKEN_FILE} of the user folder"),
        false => dir.join(TOKEN_FILE).display().to_string(),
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

/// The token kept in the folder `dir`, or a new random one written there (32 hex digits).
pub fn token(dir: &Path) -> io::Result<String> {
    let path = dir.join(TOKEN_FILE);
    let kept = std::fs::read_to_string(&path).unwrap_or_default();
    let kept = kept.trim();
    if kept.len() == 32 && kept.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(kept.into());
    }
    let mut bytes = [0u8; 16];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut bytes)
        .map_err(|_| io::Error::other("no random numbers"))?;
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    write_private(&path, &format!("{token}\n"))?;
    Ok(token)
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
    /// Listens on `127.0.0.1:port` (0: any free port) for requests with `token`.
    pub fn start(port: u16, token: String, viewers: Viewers) -> io::Result<Stream> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        let port = listener.local_addr()?.port();
        let (sender, intents) = channel();
        let feeds = Arc::new(Mutex::new(Vec::new()));
        let server = Arc::new(Server {
            host: format!("127.0.0.1:{port}"),
            token,
            dir: viewers.dir().into(),
            sender,
            feeds: feeds.clone(),
            clients: AtomicUsize::new(0),
            // From the time of the start: an answer meant for an earlier run finds no request.
            next: AtomicU32::new(now() as u32),
        });
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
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
        Ok(Stream {
            port,
            intents,
            viewers,
            feeds,
            stop,
            thread: Some(thread),
        })
    }

    /// The commands for the start of the pass that comes, decided on the zoo as it is now: the
    /// names of the animals the last pass brought, else those of the next intent received that is
    /// not refused. The others wait for their pass.
    pub fn commands(&mut self, app: &App) -> Vec<Command> {
        self.viewers.expire(now());
        if !app.newborns().is_empty() {
            let commands = (self.viewers).christen(app.newborns(), &app.unit_names(), now());
            if !commands.is_empty() {
                return commands;
            }
        }
        while let Ok(intent) = self.intents.try_recv() {
            let commands = self.viewers.decide(intent, &app.unit_names(), now());
            if !commands.is_empty() {
                return commands;
            }
        }
        Vec::new()
    }

    /// Notes what the pass made of them, and tells the open feeds what became of the requests.
    pub fn passed(&mut self, app: &mut App) {
        self.viewers.note(app.take_joined(), now());
        let told = self.viewers.take_told();
        self.feed(&told);
    }

    /// Whether a feed is open; the feeds whose client has gone are closed.
    pub fn watched(&self) -> bool {
        self.feeds.lock().is_ok_and(|mut feeds| {
            prune(&mut feeds);
            !feeds.is_empty()
        })
    }

    /// Writes the events among the log `lines` to the open feeds.
    pub fn publish(&self, lines: &[String]) {
        self.feed(&lines.iter().filter_map(|l| event(l)).collect::<String>());
    }

    /// Writes `text` to the open feeds; one that cannot take it at once is closed.
    fn feed(&self, text: &str) {
        if let (false, Ok(mut feeds)) = (text.is_empty(), self.feeds.lock()) {
            feeds.retain_mut(|feed| feed.write_all(text.as_bytes()).is_ok());
        }
    }
}

/// Closes the feeds whose client has gone (a read of the nonblocking socket finds its end).
fn prune(feeds: &mut Vec<TcpStream>) {
    feeds.retain(|feed| match feed.peek(&mut [0]) {
        Ok(n) => n > 0,
        Err(e) => e.kind() == io::ErrorKind::WouldBlock,
    });
}

/// The server thread is woken and waited for (it reads no request itself), so the port is free
/// again for the next game of the run; the requests being read end on their own.
impl Drop for Stream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(mut feeds) = self.feeds.lock() {
            feeds.clear();
        }
        if TcpStream::connect(("127.0.0.1", self.port)).is_ok()
            && let Some(thread) = self.thread.take()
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
    EVENTS.iter().any(|e| rest.starts_with(e)).then(|| {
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
    token: String,
    /// The user folder.
    dir: PathBuf,
    sender: Sender<Intent>,
    feeds: Arc<Mutex<Vec<TcpStream>>>,
    /// The requests being read.
    clients: AtomicUsize,
    /// The number of the next [`Request`].
    next: AtomicU32,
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
        let mut answer = String::new();
        let status = if origin || host.as_deref() != Some(&self.host) {
            "403 Forbidden"
        } else if !auth.is_some_and(|a| same(a.as_bytes(), self.token.as_bytes())) {
            "401 Unauthorized"
        } else if request == "GET /events" {
            let feed = client.try_clone()?;
            feed.set_nonblocking(true)?;
            let mut feeds = self
                .feeds
                .lock()
                .map_err(|_| io::Error::other("poisoned"))?;
            prune(&mut feeds);
            if feeds.len() < MAX_FEEDS {
                // Kept before the answer, so a client that reads it is fed.
                feeds.push(feed);
                drop(feeds);
                let mut client = client;
                return client.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nConnection: close\r\n\r\n");
            }
            "503 Service Unavailable"
        } else if request == "POST /intent" {
            match (length <= BODY_LIMIT)
                .then(|| intent(&body, &self.dir))
                .flatten()
            {
                Some(mut intent) => {
                    if let Intent::Ask(request) = &mut intent {
                        request.number = self.next.fetch_add(1, Ordering::Relaxed);
                        answer = format!("{{\"request\":{}}}", request.number);
                    }
                    let _ = self.sender.send(intent);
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
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
            answer.len()
        )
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

/// The intent of the request `body`, if it is one and its name passes the filter with the
/// blocklist of the user folder `dir`. A request has the number 0.
fn intent(body: &[u8], dir: &Path) -> Option<Intent> {
    let value = json::parse(std::str::from_utf8(body).ok()?).ok()?;
    let text = || value.get("text")?.as_str();
    let viewer = || {
        let id = value.get("viewer")?.as_str()?.trim();
        let fits = !id.is_empty() && id.chars().count() <= VIEWER_LIMIT;
        (fits && !id.contains(char::is_control)).then(|| id.to_string())
    };
    let ask = |kind| {
        Some(Intent::Ask(Request {
            number: 0,
            kind,
            viewer: viewer().filter(|v| !names::is_bot(v))?,
            name: names::fit_viewer(text()?, dir, &Cheats::default())?,
        }))
    };
    match value.get("intent")?.as_str()? {
        "name" => {
            let name = names::fit(text()?, dir, &Cheats::default())?;
            Some(Intent::Name(whole(value.get("id")?)?, name))
        }
        "join" => ask(Kind::Guest),
        "animal" => ask(Kind::Animal),
        "accept" => Some(Intent::Accept(whole(value.get("request")?)?)),
        "refuse" => Some(Intent::Refuse(whole(value.get("request")?)?)),
        "forget" => Some(Intent::Forget(viewer()?)),
        "restore" => Some(Intent::Restore),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) mod tests;
