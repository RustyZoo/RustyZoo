//! The free trials in the launcher: two buttons while no game folder is usable, a download on a
//! background thread with a progress bar, the license of the installer in a scrollable page where
//! only Accept extracts, and the folder obtained handed back to the launcher. [`Flow`] holds the
//! state; the network and disk steps are in [`Steps`] so that tests run without either. Every
//! error becomes a note: nothing here ends the launcher.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rustyzoo::Framebuffer;
use rustyzoo::text::{Font, Justify, to_cp1252};
use rustyzoo::trials::fetch::{self, TRIALS};

use super::press::Pointer;
use super::{CREAM, FIELD, Look, text};
use super::{Fonts, GREY, Hit, INK, LEAF, NOTE, RED, SAND, W, bevel, button, fit, place, write};

/// What the buttons call the trials, in the order of [`TRIALS`].
pub(super) const NAMES: [&str; 2] = ["Zoo Tycoon", "Marine Mania"];
/// The extra height of the window while the trial buttons are offered.
pub(super) const ROW: i32 = 40;

/// Extracts what the player accepted.
pub(super) type Accept = Box<dyn FnOnce() -> Result<PathBuf, String> + Send>;

/// The license text of an installer and what extracts its trial.
type Read = Result<(String, Accept), String>;

/// The steps that touch the network and the disk, for trial number `.0` of [`TRIALS`].
#[derive(Clone, Copy)]
pub(super) struct Steps {
    /// Downloads the installer into the folder, counting bytes in the counter.
    pub fetch: fn(usize, &Path, &AtomicU64) -> Result<PathBuf, String>,
    /// Reads the license of the installer (in the folder, at the path) and gives, with its text,
    /// what extracts the trial.
    pub eula: fn(usize, &Path, &Path) -> Read,
}

pub(super) const REAL: Steps = Steps {
    fetch: |i, dir, progress| fetch::download(&TRIALS[i], dir, progress),
    eula: |i, dir, installer| {
        let (text, licensed) = fetch::eula(&TRIALS[i], installer)?;
        let dir = dir.to_path_buf();
        Ok((
            text,
            Box::new(move || fetch::extract(&TRIALS[i], &dir, licensed)),
        ))
    },
};

/// The license page: the text, wrapped to the page, and the line shown first.
pub(super) struct License {
    pub trial: usize,
    text: String,
    pub lines: Vec<Vec<u8>>,
    pub top: usize,
    accept: Accept,
}

/// What a background step ended with.
enum Done {
    License(usize, String, Accept),
    Folder(PathBuf),
    Failed(String),
}

/// What the buttons, the bar and the license page show, and what they started.
pub(super) struct Flow {
    steps: Steps,
    dir: Option<PathBuf>,
    /// Whether each trial is already extracted.
    have: [bool; 2],
    /// The trial being downloaded (`false`) or extracted (`true`).
    pub working: Option<(usize, bool)>,
    /// The bytes received so far.
    pub progress: Arc<AtomicU64>,
    /// Why the last step failed.
    pub note: Option<String>,
    /// Whether the words of the flow are French, set by the launcher.
    pub french: bool,
    pub license: Option<License>,
    slot: Arc<Mutex<Option<Done>>>,
    /// Set when the flow goes away: the running step stops and removes its `.part`.
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// How long dropping a flow waits for its step to stop.
const STOP_WAIT: Duration = Duration::from_millis(300);

impl Drop for Flow {
    /// Stops the running step (waiting a short while for it) and removes every `.part` left in
    /// the trials folder, so closing the launcher mid-download leaves nothing behind.
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        let start = Instant::now();
        while self.thread.as_ref().is_some_and(|t| !t.is_finished()) && start.elapsed() < STOP_WAIT
        {
            std::thread::sleep(Duration::from_millis(2));
        }
        if let Some(dir) = &self.dir {
            fetch::tidy(dir);
        }
    }
}

impl Flow {
    /// A flow that puts the trials in the folder `dir`.
    pub fn new(steps: Steps, dir: Option<PathBuf>) -> Flow {
        let have =
            std::array::from_fn(|i| dir.as_deref().is_some_and(|d| fetch::done(d, &TRIALS[i])));
        Flow {
            steps,
            dir,
            have,
            working: None,
            progress: Arc::default(),
            note: None,
            french: false,
            license: None,
            slot: Arc::default(),
            cancel: Arc::default(),
            thread: None,
        }
    }

    /// The text of the button of trial `i`: a trial already extracted is used, not downloaded.
    pub fn label(&self, i: usize) -> String {
        let label = if self.have[i] {
            text::USE_TRIAL
        } else {
            text::GET_TRIAL
        };
        label.fill(self.french, &[NAMES[i]])
    }

    /// Nothing else can start while a step runs or the license waits for an answer.
    fn idle(&self) -> bool {
        self.working.is_none() && self.license.is_none()
    }

    fn spawn(&mut self, step: impl FnOnce() -> Done + Send + 'static) {
        let (slot, cancel, french) = (
            Arc::clone(&self.slot),
            Arc::clone(&self.cancel),
            self.french,
        );
        self.thread = Some(std::thread::spawn(move || {
            fetch::watch(cancel);
            let done = catch_unwind(AssertUnwindSafe(step))
                .unwrap_or_else(|_| Done::Failed(text::TRIAL_STOPPED.get(french).into()));
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(done);
            }
        }));
    }

    /// A click on the button of trial `i`: the folder of a trial already extracted, else the
    /// download starts and the license shows once the installer is verified.
    pub fn click(&mut self, i: usize) -> Option<PathBuf> {
        if i >= TRIALS.len() || !self.idle() {
            return None;
        }
        self.note = None;
        let Some(dir) = self.dir.clone() else {
            self.note = Some(text::NO_USER_FOLDER.get(self.french).into());
            return None;
        };
        if self.have[i] {
            return Some(dir.join(TRIALS[i].name));
        }
        self.working = Some((i, false));
        self.progress.store(0, Ordering::Relaxed);
        let (steps, progress) = (self.steps, Arc::clone(&self.progress));
        self.spawn(move || {
            let read = (steps.fetch)(i, &dir, &progress)
                .and_then(|installer| (steps.eula)(i, &dir, &installer));
            match read {
                Ok((text, accept)) => Done::License(i, text, accept),
                Err(e) => Done::Failed(e),
            }
        });
        None
    }

    /// Takes what a step ended with: the folder when the trial was extracted.
    pub fn poll(&mut self) -> Option<PathBuf> {
        let done = self.slot.lock().ok().and_then(|mut slot| slot.take())?;
        self.working = None;
        match done {
            Done::License(trial, text, accept) => {
                self.license = Some(License {
                    trial,
                    text,
                    lines: Vec::new(),
                    top: 0,
                    accept,
                });
            }
            Done::Folder(dir) => {
                self.have = std::array::from_fn(|i| {
                    self.dir
                        .as_deref()
                        .is_some_and(|d| fetch::done(d, &TRIALS[i]))
                });
                return Some(dir);
            }
            Done::Failed(e) => self.note = Some(e),
        }
        None
    }

    /// Accept: extracts the trial of the license page.
    pub fn accept(&mut self) {
        let Some(license) = self.license.take() else {
            return;
        };
        self.working = Some((license.trial, true));
        self.spawn(move || match (license.accept)() {
            Ok(dir) => Done::Folder(dir),
            Err(e) => Done::Failed(e),
        });
    }

    /// Decline: the license page closes and nothing is extracted.
    pub fn decline(&mut self) {
        self.license = None;
    }

    /// Wraps the license to `width` pixels with `width_of` once, when it has just arrived.
    pub fn wrap(&mut self, width: i32, width_of: impl Fn(&[u8]) -> i32) {
        if let Some(l) = self.license.as_mut().filter(|l| l.lines.is_empty()) {
            l.lines = wrap(&l.text, width, width_of);
        }
    }

    /// Scrolls the license by `by` lines (negative goes up), keeping `visible` lines in view.
    pub fn scroll(&mut self, by: i32, visible: usize) {
        if let Some(l) = &mut self.license {
            let last = l.lines.len().saturating_sub(visible) as i32;
            l.top = (l.top as i32).saturating_add(by).clamp(0, last) as usize;
        }
    }
}

/// `text` cut into lines of at most `width` pixels, at spaces (a word wider than a line is cut).
pub(super) fn wrap(text: &str, width: i32, width_of: impl Fn(&[u8]) -> i32) -> Vec<Vec<u8>> {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line: Vec<u8> = Vec::new();
        // A tab is a space and any other control character is dropped: the font has no glyph
        // for them and would draw a box.
        let shown: String = (paragraph.trim_end().chars())
            .filter_map(|c| match c {
                '\t' => Some(' '),
                c if c.is_control() => None,
                c => Some(c),
            })
            .collect();
        for word in to_cp1252(&shown).split(|&b| b == b' ') {
            let joined = [line.as_slice(), b" ", word].concat();
            if line.is_empty() || width_of(&joined) <= width {
                line = if line.is_empty() {
                    word.to_vec()
                } else {
                    joined
                };
                // A word wider than a line: cut it.
                while width_of(&line) > width && line.len() > 1 {
                    let cut = (1..line.len())
                        .rev()
                        .find(|&c| width_of(&line[..c]) <= width);
                    let cut = cut.unwrap_or(1);
                    lines.push(line[..cut].to_vec());
                    line = line[cut..].to_vec();
                }
            } else {
                lines.push(std::mem::replace(&mut line, word.to_vec()));
            }
        }
        lines.push(line);
    }
    lines
}

/// The rectangle of the license text with `n` questions and `extra` pixels of trial row.
pub(super) fn area(n: usize, extra: i32) -> [i32; 4] {
    [24, 84, W - 38, place(Hit::Quit, n, extra)[1] - 22]
}

/// The lines of the license that fit in its rectangle.
pub(super) fn visible(font: &Font, n: usize, extra: i32) -> usize {
    let [_, t, _, b] = area(n, extra);
    ((b - t) / font.line_height().max(1)).max(1) as usize
}

/// What a click at (`x`, `y`) lands on in the license page.
pub(super) fn hit(x: i32, y: i32, n: usize, extra: i32) -> Option<Hit> {
    [(Hit::Decline, Hit::Quit), (Hit::Accept, Hit::Play)]
        .into_iter()
        .find_map(|(h, at)| {
            let [l, t, r, b] = place(at, n, extra);
            ((l..=r).contains(&x) && (t..=b).contains(&y)).then_some(h)
        })
}

/// The two buttons, the bar and the note of the trial row (the row starts at `y` 130). `failed` is
/// the line of the last failure, as it is to be shown.
pub(super) fn paint_row(
    fb: &mut Framebuffer,
    fonts: &mut Fonts,
    (flow, pointer): (&Flow, &Pointer),
    (n, failed): (usize, Option<&str>),
) {
    let busy = flow.working.is_some();
    let fr = flow.french;
    for i in 0..TRIALS.len() {
        let (colours, look) = if busy {
            ((GREY, [210, 210, 195]), Look::Rest)
        } else {
            ((SAND, INK), pointer.look(Hit::Trial(i)))
        };
        let label = flow.label(i);
        let at = place(Hit::Trial(i), n, ROW);
        button(
            fb,
            &mut fonts.bold,
            at,
            &to_cp1252(&label),
            colours.0,
            colours.1,
            look,
        );
    }
    let note = |fb: &mut Framebuffer, fonts: &mut Fonts, text: &str, colour| {
        let shown = fit(&fonts.note, text, W - 48);
        write(
            fb,
            (&mut fonts.note, 24, W, 164),
            &shown,
            colour,
            Justify::Left,
        );
    };
    match (flow.working, failed) {
        (Some((i, false)), _) => {
            let size = TRIALS[i].size.max(1);
            let got = flow.progress.load(Ordering::Relaxed).min(size);
            bevel(fb, [24, 158, 330, 168], [FIELD, SAND[2], SAND[1]], 1);
            let full = 24 + (got * 306 / size) as i32;
            bevel(fb, [25, 159, full.max(25), 167], LEAF, 1);
            let mb = |bytes: u64| bytes.div_ceil(1 << 20);
            let text = if got == size {
                text::CHECKING.get(fr).to_string()
            } else {
                text::MEGABYTES.fill(fr, &[&(got >> 20).to_string(), &mb(size).to_string()])
            };
            write(
                fb,
                (&mut fonts.note, 338, W, 164),
                &to_cp1252(&text),
                NOTE,
                Justify::Left,
            );
        }
        (Some(_), _) => note(fb, fonts, text::UNPACKING.get(fr), LEAF[2]),
        (None, Some(text)) => note(fb, fonts, text, RED),
        (None, None) => note(fb, fonts, text::TRIAL_NOTE.get(fr), NOTE),
    }
}

/// The license page, over the panel already drawn.
pub(super) fn paint_license(
    fb: &mut Framebuffer,
    fonts: &mut Fonts,
    (license, pointer, fr): (&License, &Pointer, bool),
    (n, extra): (usize, i32),
) {
    let title = text::LICENSE_TITLE.fill(fr, &[NAMES[license.trial]]);
    write(
        fb,
        (&mut fonts.bold, 24, W, 74),
        &to_cp1252(&title),
        INK,
        Justify::Left,
    );
    write(
        fb,
        (&mut fonts.note, 0, W - 25, 74),
        &to_cp1252(text::SCROLL.get(fr)),
        NOTE,
        Justify::Right,
    );
    let [l, t, r, b] = area(n, extra);
    bevel(fb, [l, t, r, b], [FIELD, SAND[2], SAND[1]], 1);
    let height = fonts.body.line_height().max(1);
    let shown = visible(&fonts.body, n, extra);
    for (row, text) in license
        .lines
        .iter()
        .skip(license.top)
        .take(shown)
        .enumerate()
    {
        let mid = t + 3 + height * row as i32 + height / 2;
        write(
            fb,
            (&mut fonts.body, l + 4, r - 10, mid),
            text,
            INK,
            Justify::Left,
        );
    }
    // The bar on the right edge: its thumb shows where the page is.
    let total = license.lines.len().max(shown);
    let track = b - t - 2;
    let thumb = track * shown as i32 / total as i32;
    let at = t + 1 + (track - thumb) * license.top as i32 / (total - shown).max(1) as i32;
    if total > shown {
        bevel(fb, [r - 8, at, r - 2, at + thumb], GREY, 1);
    }
    let at = |hit: Hit| place(hit, n, extra);
    let (decline, accept) = (text::DECLINE.get(fr), text::ACCEPT.get(fr));
    let (bold, play) = (&mut fonts.bold, &mut fonts.play);
    let look = |hit| pointer.look(hit);
    let (decline, accept) = (to_cp1252(decline), to_cp1252(accept));
    button(
        fb,
        bold,
        at(Hit::Quit),
        &decline,
        SAND,
        INK,
        look(Hit::Decline),
    );
    button(
        fb,
        play,
        at(Hit::Play),
        &accept,
        LEAF,
        CREAM,
        look(Hit::Accept),
    );
}

#[cfg(test)]
mod tests;
