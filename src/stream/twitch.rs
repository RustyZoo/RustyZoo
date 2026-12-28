//! The chat of a Twitch channel, read without an account. Off unless `[RustyZoo] twitchChannel`
//! names the channel. Its commands become the same [`Intent`]s as those of the local API, so the
//! same rules hold for both; nothing is ever written to the chat.
//!
//! - `!zoo` and `!animal` ask for a guest and an animal, `!forgetme` forgets the sender.
//! - `!name NAME` proposes a name for the next newborn animal, while the viewers can.
//! - `1`, `2` or `3` as the first word is a vote, while one runs ([`super::votes`]).
//! - `!accept NAME` and `!refuse NAME` answer the request of that viewer (its number does too),
//!   from the broadcaster or a moderator only.
//! - `!vote` starts a vote, `!pause` and `!resume` pause the viewers and let them back, from the
//!   same people.
//! - A subscription notice (`sub`, `resub`, `subgift`) becomes a [`Sub`].
//!
//! The rest of the chat is dropped as it is read, and no text or name of it goes to the log. The
//! thread never waits for the game: what the game does not take in time is dropped too.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::mem::take;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::time::{Duration, Instant, SystemTime};

use super::votes::Ballot;
use super::{Intent, Proposal, Sub, ask, names, viewer_id};
use crate::app::Kind;

/// The setting that names the channel, under `[RustyZoo]`.
pub const KEY: &str = "twitchChannel";
const HOST: &str = "irc.chat.twitch.tv";
const PORT: u16 = 6697;
/// The longest line read, tags included; a longer one is dropped.
const LINE_LIMIT: usize = 16 * 1024;
/// The most intents that wait for the game, and the most wishes let through in a second.
const QUEUE: usize = 256;
const WISHES: u32 = 10;
/// How long a try to connect may take at each step, and how long a read waits before the thread
/// looks whether the game has closed.
const PATIENCE: Duration = Duration::from_secs(10);
pub(super) const TICK: Duration = Duration::from_millis(250);
/// After this time without a line the server is asked for one, and after twice as long the line
/// is lost. A line that held as long as this starts the waits between two tries again.
pub(super) const SILENCE: Duration = Duration::from_secs(60);
/// The longest wait between two tries is 2 to this power, in seconds.
const LONGEST: u32 = 7;

/// The name of the channel that a player `typed`: a name, `#name` or the address of the channel's
/// page; none when it is not one (0 is not: it turns a setting off).
pub fn channel_name(typed: &str) -> Option<String> {
    let typed = typed.trim().to_ascii_lowercase();
    let name = match typed.split_once("twitch.tv/") {
        Some((_, path)) => path.split(['/', '?', '#']).next()?,
        None => typed.strip_prefix('#').unwrap_or(&typed),
    };
    let letters = name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    (letters && (1..=25).contains(&name.len()) && name != "0").then(|| name.to_string())
}

/// The channel of the setting `value`: none when it is missing, empty or 0; a value that is not a
/// channel is a warning, without the value, which would go into the crash reports.
pub(super) fn channel_set(value: Option<&str>) -> Option<String> {
    let value = value.filter(|v| !matches!(v.trim(), "" | "0"))?;
    let name = channel_name(value);
    if name.is_none() {
        crate::logln!(
            "rustyzoo: warning: {KEY} is not a channel name, so the Twitch chat stays off"
        );
    }
    name
}

/// A line to the server, whose reads end after [`TICK`].
pub(super) trait Wire: Read + Write {}
impl<T: Read + Write> Wire for T {}

/// A chat being read by a thread of its own, which ends soon after this is dropped.
pub(super) struct Chat {
    /// What the viewers ask for; the requests have no number yet.
    pub intents: Receiver<Intent>,
    /// Never used: the thread sees it go.
    _open: Sender<()>,
}

impl Chat {
    /// Reads the chat of the channel `name` over the lines that `connect` opens, with the blocklist of the
    /// user folder `dir`, and counts the votes in `ballot`; `silence` is [`SILENCE`].
    pub fn start(
        name: String,
        (dir, ballot): (&Path, Arc<Ballot>),
        silence: Duration,
        connect: impl Fn() -> io::Result<Box<dyn Wire>> + Send + 'static,
    ) -> io::Result<Chat> {
        let (sender, intents) = sync_channel(QUEUE);
        let (_open, closed) = channel();
        let mut reader = Reader {
            channel: name,
            dir: dir.into(),
            silence,
            sender,
            ballot,
            joined: false,
            second: Instant::now(),
            wishes: 0,
        };
        std::thread::Builder::new()
            .name("twitch chat".into())
            .spawn(move || reader.run(connect, &closed))?;
        Ok(Chat { intents, _open })
    }
}

/// What the thread holds.
struct Reader {
    channel: String,
    dir: PathBuf,
    silence: Duration,
    sender: SyncSender<Intent>,
    ballot: Arc<Ballot>,
    /// Whether the server let us into the channel, on this line.
    joined: bool,
    /// The start of the second that `wishes` counts.
    second: Instant,
    wishes: u32,
}

impl Reader {
    /// Reads until the game closes, over a new line each time one is lost. One warning tells the
    /// loss, on the console only: the crash reports keep the last warnings.
    fn run(&mut self, connect: impl Fn() -> io::Result<Box<dyn Wire>>, closed: &Receiver<()>) {
        let (mut tries, mut told) = (0, false);
        loop {
            let began = Instant::now();
            let lost = match connect().and_then(|wire| self.read(wire, closed)) {
                Ok(()) => return,
                Err(e) => e,
            };
            if take(&mut self.joined) || !told {
                crate::sayln!("rustyzoo: warning: lost the Twitch chat ({lost}), trying again");
                told = true;
            }
            if began.elapsed() >= self.silence {
                tries = 0;
            }
            let wait = Duration::from_secs(1 << tries.min(LONGEST));
            tries += 1;
            // Up to half as long again, so that not every game comes back at once.
            let wait = wait + wait * (micros() % 512) / 1024;
            if closed.recv_timeout(wait) != Err(RecvTimeoutError::Timeout) {
                return;
            }
        }
    }

    /// Joins the channel over `wire` and reads until the game closes; an error when the line is
    /// lost.
    fn read(&mut self, wire: Box<dyn Wire>, closed: &Receiver<()>) -> io::Result<()> {
        let mut wire = BufReader::new(wire);
        let hello = format!(
            "CAP REQ :twitch.tv/tags twitch.tv/commands\r\nNICK justinfan{}\r\nJOIN #{}\r\n",
            10_000 + micros() % 80_000,
            self.channel
        );
        send(&mut wire, &hello)?;
        let (mut line, mut long) = (Vec::new(), false);
        let (mut heard, mut asked) = (Instant::now(), false);
        while closed.recv_timeout(Duration::ZERO) == Err(RecvTimeoutError::Timeout) {
            let room = LINE_LIMIT - line.len();
            match (&mut wire).take(room as u64).read_until(b'\n', &mut line) {
                Ok(0) => return Err(io::Error::other("the server closed the connection")),
                Ok(_) => (heard, asked) = (Instant::now(), false),
                // What came before the timeout stays in `line`.
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    if heard.elapsed() >= self.silence * 2 {
                        return Err(io::Error::other("no answer"));
                    }
                    if heard.elapsed() >= self.silence && !asked {
                        asked = true;
                        send(&mut wire, "PING :rustyzoo\r\n")?;
                        // The server says nothing of a channel it does not know.
                        if !self.joined {
                            crate::sayln!(
                                "rustyzoo: warning: no answer from Twitch about the channel set in {KEY}; check its name"
                            );
                        }
                    }
                    continue;
                }
                Err(e) => return Err(e),
            }
            if line.ends_with(b"\n") {
                if !take(&mut long)
                    && let Some(message) = Message::parse(&String::from_utf8_lossy(&line))
                {
                    self.hear(&message, &mut wire)?;
                }
                line.clear();
            } else if line.len() >= LINE_LIMIT {
                long = true;
                line.clear();
            }
        }
        Ok(())
    }

    /// Does what `message` asks for; an error when the line must be opened again.
    fn hear(&mut self, message: &Message, wire: &mut BufReader<Box<dyn Wire>>) -> io::Result<()> {
        match message.command {
            "PING" => send(wire, &format!("PONG :{}\r\n", message.text))?,
            "RECONNECT" => return Err(io::Error::other("the server is restarting")),
            "CAP" if message.params.contains("NAK") => {
                return Err(io::Error::other("the server sent no tags"));
            }
            "JOIN" if !self.joined => {
                self.joined = true;
                println!("Twitch chat: connected to the channel set in {KEY}");
            }
            _ => {
                // What is about the votes is done here: it takes no place of the other wishes.
                let intent = self.intent(message).and_then(|i| self.ballot.take(i));
                if let Some(intent) = intent {
                    // A full queue drops it.
                    let _ = self.sender.try_send(intent);
                }
            }
        }
        Ok(())
    }

    /// What `message` asks of the game, if it is a command its sender may use or a subscription.
    fn intent(&mut self, message: &Message) -> Option<Intent> {
        let viewer = message.tag("user-id")?;
        if message.command == "USERNOTICE" {
            let told = message.tag("msg-id")?;
            let kind = ["sub", "resub", "subgift"]
                .into_iter()
                .find(|k| *k == told)?;
            return Some(Intent::Subscribed(Sub {
                kind,
                viewer: viewer_id(&viewer)?,
                name: names::fit_viewer(&message.name()?, &self.dir, &Default::default()),
            }));
        }
        if message.command != "PRIVMSG" {
            return None;
        }
        let mut words = message.text.split_whitespace();
        let command = words.next()?.to_ascii_lowercase();
        // A lead moderator has that badge in place of the moderator's.
        let may = || {
            ["broadcaster", "moderator", "lead_moderator"]
                .iter()
                .any(|badge| message.badge(badge))
        };
        let mut answer = |yes| {
            let who = words.next().filter(|_| may())?;
            let who = who.strip_prefix('@').unwrap_or(who);
            names::writable(who).then(|| Intent::Answer(yes, names::cut(who)))
        };
        let kind = match &*command {
            "1" | "2" | "3" => return Some(Intent::Vote(viewer, command.parse().ok()?)),
            "!name" => {
                let (_, name) = message.text.trim_start().split_once(char::is_whitespace)?;
                let by = names::cut(&message.name()?);
                return Some(Intent::Propose(Proposal {
                    number: 0,
                    viewer: viewer_id(&viewer)?,
                    by: Some(by).filter(|by| !names::is_bot(by))?,
                    name: names::short(name)?,
                }));
            }
            "!zoo" => Kind::Guest,
            "!animal" => Kind::Animal,
            "!forgetme" => return Some(Intent::Forget(viewer_id(&viewer)?)),
            "!accept" => return answer(true),
            "!refuse" => return answer(false),
            "!vote" if may() => return Some(Intent::StartVote),
            "!pause" | "!resume" if may() => return Some(Intent::Pause(command == "!pause")),
            _ => return None,
        };
        if self.second.elapsed() >= Duration::from_secs(1) {
            (self.second, self.wishes) = (Instant::now(), 0);
        }
        self.wishes += 1;
        // Counted before the name is looked at, which reads the blocklist.
        (self.wishes <= WISHES).then_some(())?;
        ask(kind, &viewer, &message.name()?, &self.dir)
    }
}

/// A line of the chat server: `@TAGS :SENDER COMMAND PARAMS :TEXT`.
#[derive(Debug, PartialEq)]
struct Message<'a> {
    /// `KEY=VALUE;...`, the values escaped.
    tags: &'a str,
    /// The login of who sent it.
    sender: &'a str,
    command: &'a str,
    params: &'a str,
    text: &'a str,
}

impl<'a> Message<'a> {
    /// The message of `line`; none when it has no command.
    fn parse(line: &'a str) -> Option<Message<'a>> {
        let mut rest = line.trim_end_matches(['\r', '\n']);
        let mut lead = |sign| match rest.strip_prefix(sign) {
            Some(led) => {
                let (word, after) = led.split_once(' ')?;
                rest = after.trim_start_matches(' ');
                Some(word)
            }
            None => Some(""),
        };
        let (tags, sender) = (lead('@')?, lead(':')?);
        let (head, text) = rest.split_once(" :").unwrap_or((rest, ""));
        let (command, params) = head.split_once(' ').unwrap_or((head, ""));
        (!command.is_empty()).then_some(Message {
            tags,
            sender: sender.split('!').next()?,
            command,
            params,
            text,
        })
    }

    /// The value of the tag `key`, if it is there and not empty.
    fn tag(&self, key: &str) -> Option<String> {
        let mut tags = self.tags.split(';').filter_map(|t| t.split_once('='));
        let mut raw = tags.find(|t| t.0 == key)?.1.chars();
        let mut value = String::new();
        while let Some(c) = raw.next() {
            value.extend(match c {
                '\\' => raw.next().map(|c| match c {
                    ':' => ';',
                    's' => ' ',
                    'r' => '\r',
                    'n' => '\n',
                    c => c,
                }),
                c => Some(c),
            });
        }
        (!value.is_empty()).then_some(value)
    }

    /// Whether the sender has the badge `name` in this channel: `broadcaster`, `moderator`, `vip`,
    /// `subscriber` and others.
    fn badge(&self, name: &str) -> bool {
        let badges = self.tag("badges").unwrap_or_default();
        badges.split(',').any(|b| b.split('/').next() == Some(name))
    }

    /// The name the sender shows, or their login when the game cannot write all of it.
    fn name(&self) -> Option<String> {
        let login = || self.tag("login").or(Some(self.sender.to_string()));
        self.tag("display-name")
            .filter(|n| names::writable(n))
            .or_else(login)
    }
}

fn send(wire: &mut BufReader<Box<dyn Wire>>, text: &str) -> io::Result<()> {
    wire.get_mut().write_all(text.as_bytes())?;
    wire.get_mut().flush()
}

/// A number that differs from one run to the next.
fn micros() -> u32 {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    now.map_or(0, |n| n.subsec_micros())
}

/// Opens a line to Twitch over TLS.
pub(super) fn tls() -> io::Result<Box<dyn Wire>> {
    let mut tcp = Err(io::Error::other("server address not found"));
    for at in (HOST, PORT).to_socket_addrs()? {
        tcp = TcpStream::connect_timeout(&at, PATIENCE);
        if tcp.is_ok() {
            break;
        }
    }
    let tcp = tcp?;
    tcp.set_read_timeout(Some(PATIENCE))?;
    tcp.set_write_timeout(Some(PATIENCE))?;
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let ring = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(ring)
        .with_safe_default_protocol_versions()
        .map_err(io::Error::other)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let host = HOST.try_into().map_err(io::Error::other)?;
    let client = rustls::ClientConnection::new(Arc::new(config), host).map_err(io::Error::other)?;
    let mut tls = rustls::StreamOwned::new(client, tcp);
    // The whole handshake, before the reads get short.
    tls.conn.complete_io(&mut tls.sock)?;
    tls.sock.set_read_timeout(Some(TICK))?;
    Ok(Box::new(tls))
}

#[cfg(test)]
pub(crate) mod tests;
