//! Opt-in crash reports: when a panic ends an interactive game, offer to send one Sentry envelope to
//! the project's server. Nothing is asked or sent without a server address in the build, with
//! `RUSTYZOO_NO_CRASH_REPORTS` set, in a headless run, a test or any other command, nor for a panic
//! that is caught.
//!
//! The address (DSN) is [`DSN`], set when the program is built. The answer is asked once, kept in
//! `[RustyZoo] crashReports` of the settings file (1 send, 0 do not, absent or unreadable: ask) and
//! changed by editing it. The report holds the panic message, the backtrace, the version, the
//! build, the system and the last [`LOG_LINES`] warnings, with every path left out: the known
//! folders of the player, then any other absolute path down to the name of its `.rs` file.
//!
//! The envelope goes out through the small HTTPS client of the program (`ureq` with `rustls`, the
//! `ring` crypto and the root certificates of `webpki-roots`), so no other program is needed. A failed
//! request is a warning. When the player says Yes to the report, a second question offers the zoo
//! file last loaded or saved (see [`save`]); it is read and sent only on Yes. The start statistics of [`crate::stats`] share the question, the answer in
//! the settings, the client and the variable that turns everything off.

use std::collections::VecDeque;
use std::fmt;
use std::hash::{BuildHasher, RandomState};
use std::io::Write;
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
#[cfg(not(target_os = "emscripten"))]
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::mcp::json::Json;
use crate::userdir;

mod save;

#[cfg(target_os = "emscripten")]
mod browser;

/// The server address of this build, from `RUSTYZOO_CRASH_DSN` when the program is built.
pub const DSN: Option<&str> = option_env!("RUSTYZOO_CRASH_DSN");

/// How many of the last warnings a report holds.
const LOG_LINES: usize = 20;

const SECTION: &str = "RustyZoo";
/// The settings key of the crash report question.
pub const KEY: &str = "crashReports";

static LOG: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());

/// The last warnings, oldest first.
pub fn recent_log() -> Vec<String> {
    LOG.lock()
        .map(|log| log.iter().cloned().collect())
        .unwrap_or_default()
}

/// Prints a warning on the standard error, like `eprintln!` (a closed one is no panic), and keeps it
/// for the crash report and the log file ([`crate::logfile`]).
#[macro_export]
macro_rules! logln {
    ($($t:tt)*) => { $crate::crash::log(format_args!($($t)*)) };
}

/// [`logln!`] for a line that must stay out of the crash reports: the standard error and the log
/// file only.
#[macro_export]
macro_rules! sayln {
    ($($t:tt)*) => { $crate::crash::say(format_args!($($t)*)) };
}

#[doc(hidden)]
pub fn log(line: fmt::Arguments) {
    let text = line.to_string();
    say_text(&text);
    if let Ok(mut log) = LOG.lock() {
        if log.len() == LOG_LINES {
            log.pop_front();
        }
        log.push_back(text);
    }
}

#[doc(hidden)]
pub fn say(line: fmt::Arguments) {
    say_text(&line.to_string());
}

fn say_text(text: &str) {
    if cfg!(test) {
        // The test harness captures only the print macros.
        eprintln!("{text}");
    } else {
        let _ = writeln!(std::io::stderr(), "{text}");
    }
    crate::logfile::write(text);
}

/// A parsed server address: the project key and the URL events go to.
#[derive(Debug, PartialEq)]
pub struct Dsn {
    key: String,
    url: String,
}

impl Dsn {
    /// `scheme://key@host[:port][/path]/project`, or `None` for anything else.
    pub fn parse(text: &str) -> Option<Dsn> {
        let (scheme, rest) = text.split_once("://")?;
        let (key, rest) = rest.split_once('@')?;
        let (host, path) = rest.split_once('/')?;
        let (base, project) = path
            .trim_end_matches('/')
            .rsplit_once('/')
            .unwrap_or(("", path));
        let key = key.split(':').next().unwrap_or_default();
        let bare = |s: &str| !s.is_empty() && !s.contains(char::is_whitespace);
        let ok = matches!(scheme, "http" | "https") && bare(key) && bare(host) && bare(project);
        let base = if base.is_empty() {
            String::new()
        } else {
            format!("/{base}")
        };
        ok.then(|| Dsn {
            key: key.into(),
            url: format!("{scheme}://{host}{base}/api/{project}/envelope/"),
        })
    }
}

/// `debug` or `release`: the build as the reports name it.
pub fn build() -> &'static str {
    if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    }
}

/// What a crash report says, before the paths are left out.
pub struct Report {
    pub message: String,
    pub backtrace: String,
    pub log: Vec<String>,
}

/// The answer kept in the settings: `Some` to send or not to send, `None` to ask.
pub fn consent(dir: &Path, key: &str) -> Option<bool> {
    let value = userdir::setting(dir, SECTION, key)?;
    crate::config::to_flag(value.as_bytes())
}

/// Keeps `answer` to the question of `key` in the settings of the folder `dir`.
pub fn keep(dir: &Path, key: &str, answer: bool) -> Result<(), String> {
    userdir::save(dir, SECTION, key, if answer { "1" } else { "0" })
}

/// The folders whose names a report must not carry, the longest first.
pub fn private_roots(install: &Path) -> Vec<String> {
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    let mut roots: Vec<PathBuf> = ["HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(var)
        .collect();
    roots.extend(userdir::dir());
    roots.extend(userdir::saved_games());
    roots.extend(std::env::current_dir().ok());
    roots.extend(
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf)),
    );
    roots.push(install.to_path_buf());
    let mut roots: Vec<String> = roots
        .iter()
        .map(|p| {
            p.to_string_lossy()
                .trim_end_matches(['/', '\\'])
                .to_string()
        })
        .filter(|p| p.len() > 1)
        .collect();
    roots.sort_by_key(|p| std::cmp::Reverse(p.len()));
    roots
}

/// Marks where a known folder stood, so that it is cut even in the middle of a word.
const ROOT: char = '\u{1}';

/// `text` without the `roots` and without any other absolute path: a path that ends in a `.rs`
/// file keeps that name (`<path>/app.rs:12:5`), any other becomes `<path>`. A path (a known folder,
/// `/x`, `\\x`, `C:\x`) may hold spaces, so it runs to `: `, a quote, a bracket, a comma or the end
/// of the line.
pub fn strip_paths(text: &str, roots: &[String]) -> String {
    strip(text, roots, false)
}

/// [`strip_paths`] for the free text of a player, where a path is followed by words: a path ends
/// after its file name (a word with an extension), or at the end of the word when it is a known
/// folder alone, and the words after it stay.
pub fn strip_paths_in_text(text: &str, roots: &[String]) -> String {
    strip(text, roots, true)
}

/// Whether `word` ends in a file extension (`a.zoo`, `a.zoo,`).
fn has_extension(word: &[char]) -> bool {
    let word: String = word.iter().collect();
    let word = word.trim_end_matches(['.', ',', ';', '!', '?']);
    word.rsplit_once('.').is_some_and(|(name, ext)| {
        !name.is_empty()
            && (1..=5).contains(&ext.len())
            && ext.starts_with(|c: char| c.is_ascii_alphabetic())
            && ext.chars().all(|c| c.is_ascii_alphanumeric())
    })
}

/// Where the path of `chars` that starts at `from` ends, in free text: the end of the first word
/// with an extension that follows a separator, or of the line.
fn text_path_end(chars: &[char], from: usize) -> usize {
    let line = (from..chars.len())
        .find(|&j| chars[j] == '\n')
        .unwrap_or(chars.len());
    let mut start = from;
    let mut seen_separator = false;
    for j in from..=line {
        if j == line || chars[j].is_whitespace() {
            seen_separator |= chars[start..j].iter().any(|c| matches!(c, '/' | '\\'));
            if seen_separator && has_extension(&chars[start..j]) {
                return j;
            }
            start = j + 1;
        }
    }
    line
}

fn strip(text: &str, roots: &[String], free: bool) -> String {
    let mut text = text.replace(ROOT, "");
    for root in roots {
        text = text.replace(root.as_str(), &ROOT.to_string());
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut out, mut i) = (String::new(), 0);
    while i < chars.len() {
        let before = i.checked_sub(1).map(|j| chars[j]);
        let starts = before.is_none_or(|c| c.is_whitespace() || "\"'`(=[<,".contains(c));
        let separator = |j: usize| matches!(chars.get(j), Some('/' | '\\'));
        let drive =
            chars[i].is_ascii_alphabetic() && chars.get(i + 1) == Some(&':') && separator(i + 2);
        let rooted = separator(i) && chars.get(i + 1).is_some_and(|c| !c.is_whitespace());
        if chars[i] == ROOT || (starts && (rooted || drive)) {
            let mut end = (i + 1..chars.len())
                .find(|&j| {
                    let c = chars[j];
                    let colon = c == ':' && chars.get(j + 1).is_none_or(|n| n.is_whitespace());
                    colon || c == '\n' || "\"'`),;>]}".contains(c)
                })
                .unwrap_or(chars.len());
            if free {
                // A folder alone (a space after it) ends there, else the path ends after its file.
                let alone = chars[i] == ROOT && chars.get(i + 1).is_none_or(|c| c.is_whitespace());
                end = if alone {
                    i + 1
                } else {
                    end.min(text_path_end(&chars, i))
                };
            }
            let path: String = chars[i..end].iter().collect();
            let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
            match name.find(".rs") {
                Some(at) if at > 0 && !name.contains(' ') => {
                    out.push_str(&format!("<path>/{name}"))
                }
                _ => out.push_str("<path>"),
            }
            i = end;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// The envelope of `report`, with the paths of `roots` left out.
pub fn envelope(report: &Report, roots: &[String], event_id: &str, now: f64) -> String {
    let clean = |s: &str| Json::text(strip_paths(s, roots));
    let message = clean(&report.message);
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let build = build();
    let event = Json::obj([
        ("event_id", Json::text(event_id)),
        ("timestamp", Json::Num(now)),
        ("platform", Json::text("native")),
        ("level", Json::text("fatal")),
        (
            "release",
            Json::text(format!("rustyzoo@{}", env!("CARGO_PKG_VERSION"))),
        ),
        ("environment", Json::text(build)),
        ("message", message.clone()),
        (
            "exception",
            Json::obj([(
                "values",
                Json::Arr(vec![Json::obj([
                    ("type", Json::text("panic")),
                    ("value", message),
                    (
                        "mechanism",
                        Json::obj([
                            ("type", Json::text("panic")),
                            ("handled", Json::Bool(false)),
                        ]),
                    ),
                ])]),
            )]),
        ),
        (
            "tags",
            Json::obj([
                ("os", Json::text(os)),
                ("arch", Json::text(arch)),
                ("build", Json::text(build)),
            ]),
        ),
        (
            "extra",
            Json::obj([
                ("backtrace", clean(&report.backtrace)),
                (
                    "log",
                    Json::Arr(report.log.iter().map(|l| clean(l)).collect()),
                ),
            ]),
        ),
    ]);
    let header = Json::obj([("event_id", Json::text(event_id))]);
    format!(
        "{header}\n{}\n{event}\n",
        Json::obj([("type", Json::text("event"))])
    )
}

/// A new random event id: 32 hexadecimal digits.
pub fn event_id() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let half = |salt: u128| RandomState::new().hash_one(now ^ salt);
    format!("{:016x}{:016x}", half(0), half(1))
}

/// Posts `body` to `url` over http or https, with these `Name: value` header lines, waiting at most
/// `seconds` in all (0: no limit). Any status but 2xx is an error; a redirect is not followed.
#[cfg(not(target_os = "emscripten"))]
pub fn post(
    url: &str,
    headers: &[String],
    seconds: u32,
    body: impl AsRef<[u8]>,
) -> Result<(), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global((seconds > 0).then(|| Duration::from_secs(seconds.into())))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    let mut request = agent.post(url);
    for line in headers {
        let (name, value) = line.split_once(':').ok_or("bad header line")?;
        request = request.header(name.trim(), value.trim());
    }
    let response = request.send(body.as_ref()).map_err(|e| e.to_string())?;
    match response.status() {
        status if status.is_success() => Ok(()),
        status => Err(format!("server answered {status}")),
    }
}

/// The web build has no network.
#[cfg(target_os = "emscripten")]
pub fn post(_: &str, _: &[String], _: u32, _: impl AsRef<[u8]>) -> Result<(), String> {
    Err(NO_NETWORK.into())
}

/// Why the web build sends and fetches nothing.
#[cfg(target_os = "emscripten")]
pub const NO_NETWORK: &str = "no network in the web build";

/// Seconds to wait for the server: 10, and one more per 256 KB of the body.
fn timeout(len: usize) -> u32 {
    10 + u32::try_from(len >> 18).unwrap_or(u32::MAX - 10)
}

/// The header lines and the time limit of an envelope of `len` bytes for `dsn`.
fn envelope_request(dsn: &Dsn, len: usize) -> ([String; 2], u32) {
    let headers = [
        "Content-Type: application/x-sentry-envelope".to_string(),
        format!(
            "X-Sentry-Auth: Sentry sentry_version=7, sentry_key={}, sentry_client=rustyzoo/{}",
            dsn.key,
            env!("CARGO_PKG_VERSION")
        ),
    ];
    (headers, timeout(len))
}

/// Posts an envelope to the server of `dsn`.
pub fn post_envelope(dsn: &Dsn, body: impl AsRef<[u8]>) -> Result<(), String> {
    let (headers, seconds) = envelope_request(dsn, body.as_ref().len());
    post(&dsn.url, &headers, seconds, body)
}

/// Posts the envelope of a report that the player asked to send.
#[cfg(not(target_os = "emscripten"))]
pub fn post_asked(dsn: &Dsn, body: impl AsRef<[u8]>) -> Result<(), String> {
    post_envelope(dsn, body)
}

/// Starts to post the envelope of a report that the player asked to send. The web build has no
/// sockets and posts nothing else: this one goes out through the browser, and is not waited for.
#[cfg(target_os = "emscripten")]
pub fn post_start(dsn: &Dsn, body: impl AsRef<[u8]>) -> Posting {
    let (headers, seconds) = envelope_request(dsn, body.as_ref().len());
    browser::start(&dsn.url, &headers, seconds, body.as_ref())
}

#[cfg(target_os = "emscripten")]
pub use browser::Posting;

/// What to do with a report: nothing without a server address, send when the setting `key` says so,
/// else ask, keep an explicit answer and send on Yes. `ask` gives `None` when it could not ask;
/// `what` names the report in the warning of a failed send.
pub fn offer<T>(
    server: Option<&T>,
    dir: Option<&Path>,
    (key, what): (&str, &str),
    ask: impl FnOnce() -> Option<bool>,
    send: impl FnOnce(&T) -> Result<(), String>,
) {
    let Some(server) = server else { return };
    let answer = match dir.and_then(|dir| consent(dir, key)) {
        Some(answer) => answer,
        None => match ask() {
            Some(answer) => {
                if let Some(dir) = dir
                    && let Err(e) = keep(dir, key, answer)
                {
                    log(format_args!("rustyzoo: warning: {e}"));
                }
                answer
            }
            None => false,
        },
    };
    if answer && let Err(e) = send(server) {
        log(format_args!("rustyzoo: warning: {what} not sent: {e}"));
    }
}

/// What `install` armed: the server, the settings folder, the folders to leave out and the question.
struct Armed {
    dsn: Dsn,
    dir: Option<PathBuf>,
    install: PathBuf,
    roots: Vec<String>,
    /// Whether the game is French (decided at `install`, never in the panic): the questions and
    /// their buttons are in that language.
    french: bool,
    ask: fn(&str, bool) -> Option<bool>,
}

static ARMED: Mutex<Option<Armed>> = Mutex::new(None);
/// The report of the last panic: sent only when that panic ends the game (see [`guard`]).
static PENDING: Mutex<Option<Report>> = Mutex::new(None);

/// The environment variable that turns every report and statistic off, whatever it holds but nothing.
const OFF: &str = "RUSTYZOO_NO_CRASH_REPORTS";

fn is_off(value: Option<std::ffi::OsString>) -> bool {
    value.is_some_and(|v| !v.is_empty())
}

/// Whether the environment turns every report and statistic off.
pub fn disabled() -> bool {
    is_off(std::env::var_os(OFF))
}

/// Whether the game of this build asks the crash report question: it has a server address and
/// the environment does not turn reports off.
pub fn asks() -> bool {
    !disabled() && DSN.and_then(Dsn::parse).is_some()
}

/// Where the privacy policy, which the questions point to, is.
pub const POLICY: &str = "https://rustyzoo.com/privacy/";

/// The French page of the privacy policy, which the French form points to.
pub const POLICY_FR: &str = "https://rustyzoo.com/fr/confidentialite/";

/// The last line of every question: the privacy policy, in the language of the question.
pub fn policy_line(french: bool) -> String {
    if french {
        format!("Politique de confidentialité : {POLICY_FR}")
    } else {
        format!("Privacy policy: {POLICY}")
    }
}

/// The end of the statistics and crash report questions: where to change the answer, then the
/// policy. The web page has no RustyZoo Settings entry, so it leaves the first line out.
pub fn footer(french: bool) -> String {
    let change = match (cfg!(target_os = "emscripten"), french) {
        (true, _) => "",
        (false, true) => "Vous pourrez changer de réponse dans Réglages RustyZoo.\n",
        (false, false) => "You can change your answer later in RustyZoo Settings.\n",
    };
    format!("{change}{}", policy_line(french))
}

/// Arms the panic hook of an interactive game: the hook only records the report; [`guard`] asks
/// and sends once the panic ends the game. `ask` shows the question and gives the answer (`None` if
/// it could not be asked). Without a server address in the build, or with `RUSTYZOO_NO_CRASH_REPORTS`
/// set, it does nothing and gives false.
pub fn install(
    dsn: Option<&str>,
    dir: Option<PathBuf>,
    install: &Path,
    ask: fn(&str, bool) -> Option<bool>,
) -> bool {
    let Some(dsn) = dsn.and_then(Dsn::parse).filter(|_| !disabled()) else {
        return false;
    };
    let roots = private_roots(install);
    if let Ok(mut armed) = ARMED.lock() {
        *armed = Some(Armed {
            dsn,
            dir,
            install: install.to_path_buf(),
            roots,
            french: crate::bugreport::french(install),
            ask,
        });
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info: &PanicHookInfo| {
        previous(info);
        // A panic that is caught, or that ends another thread, only leaves its report behind.
        let report = Report {
            message: info.to_string(),
            backtrace: std::backtrace::Backtrace::force_capture().to_string(),
            log: LOG
                .try_lock()
                .map(|log| log.iter().cloned().collect())
                .unwrap_or_default(),
        };
        if let Ok(mut pending) = PENDING.try_lock() {
            *pending = Some(report);
        }
    }));
    true
}

/// Runs `play`; when a panic ends it, asks about the report of that panic (the window of `play` is
/// dropped by then), sends it on Yes, and goes on with the panic.
pub fn guard<T>(play: impl FnOnce() -> T) -> T {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(play)) {
        Ok(value) => value,
        Err(panic) => {
            report_pending();
            std::panic::resume_unwind(panic)
        }
    }
}

/// The question shown once, at the first crash. A save that cannot be sent is said here: the
/// second question is only for one that can.
fn question(save: &save::Candidate, french: bool) -> String {
    let why = save.as_ref().err();
    let footer = footer(french);
    if french {
        let no_save = why
            .map(|why| format!(" Votre sauvegarde ne peut pas être envoyée : {why}."))
            .unwrap_or_default();
        format!(
            "RustyZoo s'est arrêté à cause d'une erreur. Envoyer un rapport ?\n\n\
            Il contient l'erreur, la version du jeu, votre système et les derniers avertissements, \
            jamais vos fichiers ni les noms de vos dossiers. Votre sauvegarde ne part que si vous \
            répondez oui à une deuxième question.{no_save}\n\n{footer}"
        )
    } else {
        let no_save = why
            .map(|why| format!(" Your save file cannot be sent: {why}."))
            .unwrap_or_default();
        format!(
            "RustyZoo stopped because of an error. Send a report?\n\n\
            It contains the error, the game's version, your system and the last warnings, never \
            your files or folder names. Your save is only sent if you say yes to a second \
            question.{no_save}\n\n{footer}"
        )
    }
}

fn report_pending() {
    let (Ok(armed), Ok(mut pending)) = (ARMED.lock(), PENDING.lock()) else {
        return;
    };
    let (Some(armed), Some(report)) = (armed.as_ref(), pending.take()) else {
        return;
    };
    deliver(armed, &report, post_envelope);
}

/// Offers `report` as [`offer`] does and hands the body to `post` on Yes. The question about the
/// save comes on every report that is about to be sent, a kept answer included.
fn deliver(armed: &Armed, report: &Report, post: impl FnOnce(&Dsn, Vec<u8>) -> Result<(), String>) {
    let french = armed.french;
    let save = || save::candidate(armed.dir.as_deref(), &armed.install, french);
    let say = |text: &str| (armed.ask)(text, french);
    let ask = || say(&question(&save(), french));
    let send = |dsn: &Dsn| {
        let mut body = envelope(report, &armed.roots, &event_id(), now()).into_bytes();
        if let Some(path) = save::choose(&save(), french, say) {
            save::attach(&mut body, &path);
        }
        post(dsn, body)
    };
    offer(
        Some(&armed.dsn),
        armed.dir.as_deref(),
        (KEY, "crash report"),
        ask,
        send,
    );
}

/// The time now, in seconds since 1970.
pub fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

#[cfg(test)]
mod tests;
