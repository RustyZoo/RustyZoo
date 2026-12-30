//! Bug reports a player sends by hand from the game (F8): one Sentry envelope to the server of the
//! crash reports ([`crate::crash`]), an info event with the text of the player, a user report with
//! the text and the email, and, when the player ticked them, the last warnings of the game and the
//! save of the zoo as attachments. Every text has its paths left out; nothing else of the player's
//! files or of the game's goes out.
//!
//! Sending is an explicit act of the player, so there is no consent question beyond the form; a
//! build without a server address, or `RUSTYZOO_NO_CRASH_REPORTS`, turns it off.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::crash::{self, Dsn, strip_paths, strip_paths_in_text};
use crate::mcp::json::Json;
use crate::{changelog, install, strings};

/// The biggest save sent: a bigger one is left out, and the form says so.
pub const SAVE_MAX: usize = 5 << 20;

/// The longest text and email the form takes, in characters.
pub const TEXT_MAX: usize = 4000;
pub const EMAIL_MAX: usize = 120;

/// What the player filled in.
#[derive(Debug, Default)]
pub struct Report {
    pub text: String,
    pub email: String,
    /// The last warnings of the game, when the player ticked "Attach the log".
    pub log: Option<Vec<String>>,
    /// The save of the zoo as it is, when ticked and not over [`SAVE_MAX`]; built when Send is
    /// pressed.
    pub save: Option<Vec<u8>>,
}

/// The words of the buttons that open the form (English, French), in the game and in the launcher.
pub const BUTTON: (&str, &str) = ("Report a bug", "Signaler un bug");

/// The tooltip of the button in the game (English, French).
pub const BUTTON_TIP: (&str, &str) = (
    "Send a bug report to the RustyZoo team",
    "Envoyer un rapport de bug à l'équipe RustyZoo",
);

/// Whether the game's language, else the system's, is French, as the launcher says. The language
/// is read from the folder's libraries (plain files: no archive is opened, so it works with the
/// game open under a low limit of open files) and kept for the run. A game folder without
/// libraries has the shipped language; only a folder that is no game gives the system's.
pub fn french(install_dir: &Path) -> bool {
    french_with(install_dir, changelog::system_locale().as_deref())
}

fn french_with(install_dir: &Path, locale: Option<&str>) -> bool {
    static FOUND: Mutex<BTreeMap<PathBuf, u32>> = Mutex::new(BTreeMap::new());
    let mut found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    let language = match found.get(install_dir) {
        Some(&number) => Some(number),
        None => match strings::StringTables::open(install_dir) {
            Ok(tables) => {
                let number = tables.language().number;
                found.insert(install_dir.to_path_buf(), number);
                Some(number)
            }
            Err(_) => install::usable(install_dir).then_some(strings::SHIPPED_LANGUAGE),
        },
    };
    changelog::french(language, locale)
}

/// Whether the game data in `install_dir` is one of the free trials.
pub fn trial(install_dir: &Path) -> bool {
    install::Data::of(install_dir) != install::Data::Full
}

/// Why no report can be sent in this run, or `None` when one can.
pub fn unavailable() -> Option<&'static str> {
    if crash::disabled() {
        Some("Reports are turned off (RUSTYZOO_NO_CRASH_REPORTS is set).")
    } else if server().is_none() {
        Some("Reports are off in this build.")
    } else {
        None
    }
}

fn server() -> Option<Dsn> {
    crash::DSN.and_then(Dsn::parse)
}

/// Whether `email` is empty or has an `@` with something on both sides and no space.
pub fn email_ok(email: &str) -> bool {
    let email = email.trim();
    email.is_empty()
        || email
            .split_once('@')
            .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty() && !email.contains(' '))
}

/// An attachment item: its header line and the bytes.
fn attachment(out: &mut Vec<u8>, name: &str, kind: &str, bytes: &[u8]) {
    let head = Json::obj([
        ("type", Json::text("attachment")),
        ("length", Json::Num(bytes.len() as f64)),
        ("filename", Json::text(name)),
        ("content_type", Json::text(kind)),
        ("attachment_type", Json::text("event.attachment")),
    ]);
    out.extend_from_slice(format!("{head}\n").as_bytes());
    out.extend_from_slice(bytes);
    out.push(b'\n');
}

/// The save of the zoo as the attachment `zoo.zoo`, which the server keeps for a crash to replay.
pub(crate) fn attach_save(out: &mut Vec<u8>, save: &[u8]) {
    attachment(out, "zoo.zoo", "application/octet-stream", save);
}

/// The envelope of `report`, with the paths of `roots` left out of every text, and the kind of
/// game data in use as a tag.
pub fn envelope(
    report: &Report,
    (roots, data): (&[String], install::Data),
    event_id: &str,
    now: f64,
) -> Vec<u8> {
    let clean = |s: &str| strip_paths(s, roots);
    let (text, email) = (
        strip_paths_in_text(report.text.trim(), roots),
        report.email.trim(),
    );
    let version = env!("CARGO_PKG_VERSION");
    let build = crash::build();
    let system = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    let user = Json::Obj(match email {
        "" => vec![],
        email => vec![("email".into(), Json::text(email))],
    });
    let event = Json::obj([
        ("event_id", Json::text(event_id)),
        ("timestamp", Json::Num(now)),
        ("platform", Json::text("native")),
        ("level", Json::text("info")),
        ("release", Json::text(format!("rustyzoo@{version}"))),
        ("environment", Json::text(build)),
        ("message", Json::text("Player bug report")),
        // Each report is its own issue on the server, not one pile of the same message.
        (
            "fingerprint",
            Json::Arr(vec![Json::text("player-bug-report"), Json::text(event_id)]),
        ),
        (
            "tags",
            Json::obj([
                ("version", Json::text(version)),
                ("system", Json::text(system)),
                ("build", Json::text(build)),
                ("data", Json::text(data.tag())),
            ]),
        ),
        ("user", user),
        ("extra", Json::obj([("report", Json::text(text.as_str()))])),
    ]);
    let feedback = Json::obj([
        ("event_id", Json::text(event_id)),
        ("name", Json::text("")),
        ("email", Json::text(email)),
        ("comments", Json::text(text)),
    ]);
    let item = |kind: &str| format!("{}\n", Json::obj([("type", Json::text(kind))]));
    let header = Json::obj([("event_id", Json::text(event_id))]);
    let mut out = format!(
        "{header}\n{}{event}\n{}{feedback}\n",
        item("event"),
        item("user_report")
    )
    .into_bytes();
    if let Some(log) = &report.log {
        let lines: Vec<String> = log.iter().map(|l| clean(l)).collect();
        let lines = if lines.is_empty() {
            "(no warnings)".to_string()
        } else {
            lines.join("\n")
        };
        attachment(&mut out, "warnings.txt", "text/plain", lines.as_bytes());
    }
    if let Some(save) = report.save.as_deref().filter(|s| s.len() <= SAVE_MAX) {
        attach_save(&mut out, save);
    }
    out
}

/// The server of this build, the event id and the envelope of `report`; nothing when
/// [`unavailable`] says so.
fn prepare(report: &Report, install: &Path) -> Result<(crash::Dsn, String, Vec<u8>), String> {
    if let Some(why) = unavailable() {
        return Err(why.into());
    }
    let dsn = server().ok_or("Reports are off in this build.")?;
    let id = crash::event_id();
    let roots = crash::private_roots(install);
    let body = envelope(
        report,
        (&roots, install::Data::of(install)),
        &id,
        crash::now(),
    );
    Ok((dsn, id, body))
}

/// Sends `report` to the server of this build and gives the event id. `install` is the game folder,
/// one of the folders left out of the texts. Nothing is sent when [`unavailable`] says so.
#[cfg(not(target_os = "emscripten"))]
pub fn send(report: &Report, install: &Path) -> Result<String, String> {
    let (dsn, id, body) = prepare(report, install)?;
    crash::post_asked(&dsn, body)?;
    Ok(id)
}

/// Starts to send `report` through the browser: the event id, and what to ask for the answer.
#[cfg(target_os = "emscripten")]
pub fn start(report: &Report, install: &Path) -> Result<(String, crash::Posting), String> {
    let (dsn, id, body) = prepare(report, install)?;
    Ok((id, crash::post_start(&dsn, body)))
}

#[cfg(test)]
mod tests;
