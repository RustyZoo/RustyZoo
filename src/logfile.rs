//! The log file of the windowed game and the launcher: `zoo.log` in the user folder, next to
//! `zoo.ini`. [`start`] rewrites it, keeping the one of the start before as `zoo.log.old`, and it
//! holds what the program says on the standard error ([`crate::logln`] and [`crate::sayln`]; only the first also goes to the crash reports) plus every panic with its
//! place and backtrace. Each line is written at once, the home folder is written `~`, and the file
//! stops at [`CAP`] bytes with one last line. A folder that cannot be written leaves the game
//! without a file. Headless runs, other commands and tests never call [`start`]; the web build has
//! no file. On iOS every line also goes to the system log.
//!
//! The simulation's own log (standard output) never comes here, and nothing here is sent anywhere.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::sync::{Mutex, TryLockError};
use std::time::{Duration, Instant};

#[cfg(not(target_os = "emscripten"))]
use std::sync::atomic::{AtomicBool, Ordering};

/// The file's name in the user folder; the one of the start before is `zoo.log.old`.
pub const NAME: &str = "zoo.log";
const OLD: &str = "zoo.log.old";

/// How much the file takes, so that a message that repeats cannot fill a disk.
const CAP: u64 = 1 << 20;
/// What panics may add once the file is full, so that the end of a game that logged too much is
/// still there.
const PANIC_ROOM: u64 = 64 << 10;
const FULL: &str = "rustyzoo: log full, no more lines";

#[cfg(target_os = "ios")]
unsafe extern "C" {
    /// `ios/picker.m`: writes a line to the system log.
    fn rustyzoo_ios_log(line: *const std::ffi::c_char);
}

struct Log {
    file: File,
    written: u64,
    full: bool,
    /// The home folder as the system gives it, lower case, with both kinds of separators.
    homes: Vec<String>,
}

static FILE: Mutex<Option<Log>> = Mutex::new(None);
/// The first [`EARLY_LINES`] lines said before the file is open, written to it at [`start`].
static EARLY: Mutex<Vec<String>> = Mutex::new(Vec::new());
const EARLY_LINES: usize = 100;
#[cfg(not(target_os = "emscripten"))]
static STARTED: AtomicBool = AtomicBool::new(false);

impl Log {
    /// Moves a log of `dir` to `.old` and opens a new one.
    fn open(dir: &Path, homes: Vec<String>) -> io::Result<Log> {
        fs::create_dir_all(dir)?;
        let (path, old) = (dir.join(NAME), dir.join(OLD));
        if path.exists() && fs::rename(&path, &old).is_err() {
            // A rename that cannot replace: the old one goes first. A log that cannot be moved is
            // rewritten in place.
            let _ = fs::remove_file(&old);
            let _ = fs::rename(&path, &old);
        }
        Ok(Log {
            file: File::create(path)?,
            written: 0,
            full: false,
            homes,
        })
    }

    /// Writes `text` as a line. A panic may go on for [`PANIC_ROOM`] bytes after the file is full.
    fn add(&mut self, text: &str, panic: bool) {
        let mut line = redact(text, &self.homes);
        line.push('\n');
        let room = if panic { CAP + PANIC_ROOM } else { CAP };
        if self.full && !panic || self.written + line.len() as u64 > room {
            if !self.full {
                self.full = true;
                let _ = writeln!(self.file, "{FULL}");
                self.written += FULL.len() as u64 + 1;
            }
            return;
        }
        // A file that cannot be written any more is a full one.
        self.full |= self.file.write_all(line.as_bytes()).is_err();
        self.written += line.len() as u64;
    }
}

/// The spellings of the home folder `home`, in lower case: the folder is cut whatever its case
/// and the separators of the text.
fn variants(home: &str) -> Vec<String> {
    let home = home.trim_end_matches(['/', '\\']).to_ascii_lowercase();
    if home.len() < 4 {
        return Vec::new();
    }
    let flipped = home.replace('/', "\\");
    let slashed = home.replace('\\', "/");
    vec![home, flipped, slashed]
}

fn homes() -> Vec<String> {
    let mut homes: Vec<String> = ["HOME", "USERPROFILE"]
        .into_iter()
        .filter_map(std::env::var_os)
        .flat_map(|home| variants(&home.to_string_lossy()))
        .collect();
    homes.sort_by_key(|h| std::cmp::Reverse(h.len()));
    homes.dedup();
    homes
}

/// `text` with each of `homes` (lower case) written `~`, where it ends a name.
fn redact(text: &str, homes: &[String]) -> String {
    let low = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let cut = homes.iter().find(|h| {
            low[at..].starts_with(h.as_str())
                && !text[at + h.len()..].starts_with(char::is_alphanumeric)
        });
        match cut {
            Some(home) => {
                out.push('~');
                at += home.len();
            }
            None => {
                out.push(c);
                at += c.len_utf8();
            }
        }
    }
    out
}

/// Writes one line of the standard error to the file and, on iOS, the system log. Before the file
/// is open the line waits (a few of them) for [`start`].
pub fn write(text: &str) {
    #[cfg(target_os = "ios")]
    if let Ok(line) = std::ffi::CString::new(redact(text, &homes())) {
        // SAFETY: the string is NUL-terminated and lives for the call.
        unsafe { rustyzoo_ios_log(line.as_ptr()) }
    }
    let Ok(mut file) = FILE.lock() else { return };
    match file.as_mut() {
        Some(log) => log.add(text, false),
        None => {
            if let Ok(mut early) = EARLY.lock()
                && early.len() < EARLY_LINES
            {
                early.push(text.to_string());
            }
        }
    }
}

/// How long a panic waits for a line that another thread is writing.
const PANIC_WAIT: Duration = Duration::from_millis(50);

/// The panic hook's part: the panic with its place and backtrace.
fn panicked(info: &std::panic::PanicHookInfo) {
    let text = format!(
        "rustyzoo: panic: {info}\nbacktrace:\n{}",
        std::backtrace::Backtrace::force_capture()
    );
    add_panic(&FILE, text.trim_end(), PANIC_WAIT);
}

/// Adds the panic `text` to `file`, waiting at most `wait` for a thread that writes a line. A
/// panic inside [`write`] holds the lock on its own thread: it is given up after `wait`, never
/// waited for.
fn add_panic(file: &Mutex<Option<Log>>, text: &str, wait: Duration) {
    let end = Instant::now() + wait;
    loop {
        match file.try_lock() {
            Ok(mut file) => {
                if let Some(log) = file.as_mut() {
                    log.add(text, true);
                }
                return;
            }
            Err(TryLockError::WouldBlock) if Instant::now() < end => {
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(_) => return,
        }
    }
}

/// Chains [`panicked`] before the hook that stands now (the crash report's hook, set later, then
/// chains this one in turn).
fn hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        panicked(info);
    }));
}

/// Starts the log of this run, once: moves the last one to `.old`, writes the warnings already
/// said, and keeps every later line and panic. A folder that cannot be written is a warning and the
/// run goes on without a file.
pub fn start() {
    #[cfg(not(target_os = "emscripten"))]
    if let Some(dir) = crate::userdir::dir()
        && !STARTED.swap(true, Ordering::SeqCst)
    {
        install(&dir);
    }
}

#[cfg(not(target_os = "emscripten"))]
fn install(dir: &Path) {
    match Log::open(dir, homes()) {
        Ok(log) => keep(log),
        Err(e) => crate::logln!("rustyzoo: warning: no log file: {e}"),
    }
}

/// Makes `log` the file of this run, after the lines already said.
#[cfg(not(target_os = "emscripten"))]
fn keep(mut log: Log) {
    if let Ok(mut file) = FILE.lock() {
        for line in std::mem::take(&mut *EARLY.lock().unwrap_or_else(|e| e.into_inner())) {
            log.add(&line, false);
        }
        *file = Some(log);
    }
    hook();
}

#[cfg(test)]
mod tests;
