//! The launcher: a small RustyZoo window shown by a start without arguments, unless the "Show this
//! window at start" box was cleared (`showLauncher=0`) and nothing is missing: no game folder
//! found, or a start question (statistics, crash reports) without an answer. It shows the game
//! folder with a Browse button and the questions this build would ask (none without a server or
//! with reports turned off); Play keeps the folder and the answers in the user settings and starts
//! the game, Quit or closing the window ends the run. A "Game version" choice, Original or
//! Enhanced (the rules profile, `[RustyZoo] profile`), sits above the questions. It draws with the embedded fonts and loads
//! nothing from the game.
//!
//! `rustyzoo --setup`, or Shift held at the start, shows it again whatever the answers, with the
//! kept answers, the box and the folder in place; Play keeps the changes, closing it keeps nothing.
//!
//! An official build (see [`update`]) also shows a "Check for updates" box, and opens first on a
//! page that offers a newer version: Install, Later, or Skip this version.

use std::error::Error;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rustyzoo::profile::{self, Profile};
use rustyzoo::text::{Justify, to_cp1252};
use rustyzoo::{Framebuffer, crash, install, stats, strings, update, userdir};
use sdl3::dialog::{DialogError, show_open_folder_dialog};
use sdl3::event::{Event, WindowEvent};
use sdl3::mouse::MouseButton;
use sdl3::pixels::PixelFormat;
use sdl3::render::ScaleMode;
use sdl3::video::Window;

mod draw;
mod trial;
use draw::radio;
pub(crate) use draw::{Fonts, bevel, button, checkbox, disc, fit, icon, line, picture_size, write};

/// The size of the drawing, in a window twice as large; the height is for two questions.
pub(crate) const W: i32 = 480;
const H: i32 = 340;
pub(crate) const SCALE: u32 = 2;
/// The height of one question.
const ROW: i32 = 64;
/// The height of the "Game version" choice, which sits between the game folder and the questions.
const PROFILE_ROW: i32 = 48;

pub(crate) type Rgb = [u8; 3];
pub(crate) const WOOD: [Rgb; 3] = [[122, 84, 46], [168, 124, 74], [70, 46, 24]];
pub(crate) const SAND: [Rgb; 3] = [[226, 208, 160], [246, 234, 198], [170, 148, 98]];
pub(crate) const LEAF: [Rgb; 3] = [[70, 132, 52], [122, 182, 88], [36, 82, 28]];
pub(crate) const GREY: [Rgb; 3] = [[150, 150, 130], [180, 180, 160], [110, 110, 95]];
pub(crate) const GRAIN: Rgb = [112, 76, 41];
pub(crate) const FIELD: Rgb = [250, 244, 224];
pub(crate) const INK: Rgb = [52, 36, 20];
pub(crate) const NOTE: Rgb = [70, 50, 28];
pub(crate) const CREAM: Rgb = [255, 248, 220];
pub(crate) const LINK: Rgb = [20, 56, 140];
pub(crate) const RED: Rgb = [150, 30, 20];
pub(crate) const WHITE: Rgb = [255, 255, 255];

/// The settings keys of the two questions, in the order they are shown.
const KEYS: [&str; 2] = [stats::KEY, crash::KEY];
const QUESTIONS: [(&str, &str); 2] = [
    (
        "Send anonymous start statistics?",
        "Version, build, system and architecture only. No identifier.",
    ),
    (
        "Send a report when the game crashes?",
        "The error, the version, your system. Never your files or saved games.",
    ),
];

/// What a click lands on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Browse,
    /// The answer to the question in a slot (in `PLACES`), or to the question 0 or 1 (in a hit).
    Answer(usize, bool),
    Privacy,
    Quit,
    Play,
    /// The "Check for updates" box.
    Updates,
    /// The "Show this window at start" box.
    Show,
    /// The Original (faithful) or Enhanced radio button.
    Edition(Profile),
    Install,
    Later,
    Skip,
    /// The button of a free trial, in the order of the trials.
    Trial(usize),
    /// The buttons of the license page.
    Accept,
    Decline,
}

/// Where each clickable thing is: left, top, right, bottom, inclusive.
const PLACES: [(Hit, [i32; 4]); 14] = [
    (Hit::Trial(0), [24, 130, 236, 152]),
    (Hit::Trial(1), [244, 130, 456, 152]),
    (Hit::Browse, [380, 86, 456, 108]),
    (Hit::Edition(Profile::Faithful), [140, 148, 230, 160]),
    (Hit::Edition(Profile::Enhanced), [250, 148, 340, 160]),
    (Hit::Answer(0, true), [24, 182, 74, 194]),
    (Hit::Answer(0, false), [84, 182, 134, 194]),
    (Hit::Answer(1, true), [24, 246, 74, 258]),
    (Hit::Answer(1, false), [84, 246, 134, 258]),
    (Hit::Privacy, [W - 100, 268, W - 25, 285]),
    (Hit::Quit, [24, 302, 124, 328]),
    (Hit::Show, [150, 299, 330, 311]),
    (Hit::Updates, [150, 317, 300, 329]),
    (Hit::Play, [W - 145, 300, W - 25, 330]),
];

/// The WCAG contrast ratio of two colours.
#[cfg(test)]
pub(crate) fn contrast(a: Rgb, b: Rgb) -> f64 {
    let light = |c: Rgb| {
        let [r, g, b] = c.map(|v| match f64::from(v) / 255.0 {
            v if v <= 0.03928 => v / 12.92,
            v => ((v + 0.055) / 1.055).powf(2.4),
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// How many colours a picture holds in the rectangle `[l, t, r, b]` of launcher pixels: two for
/// text drawn without smoothing on a flat ground, many when it is smoothed.
#[cfg(test)]
pub(crate) fn colours(fb: &Framebuffer, [l, t, r, b]: [i32; 4]) -> usize {
    let mut seen = std::collections::HashSet::new();
    for y in draw::px(fb, t)..draw::px(fb, b) {
        for x in draw::px(fb, l)..draw::px(fb, r) {
            let at = (y as usize * fb.width as usize + x as usize) * 4;
            seen.insert(fb.pixels[at..at + 3].to_vec());
        }
    }
    seen.len()
}

/// The height of the drawing with `n` questions and `extra` pixels for the trial buttons.
fn height(n: usize, extra: i32) -> i32 {
    H - ROW * (2 - n.min(2) as i32) + extra + PROFILE_ROW
}

/// Where `hit` is with `n` questions: the things under them move up when fewer are asked, and
/// down by `extra` pixels when the trial buttons take a row.
fn place(hit: Hit, n: usize, extra: i32) -> [i32; 4] {
    let [l, t, r, b] = PLACES
        .iter()
        .find(|(h, _)| *h == hit)
        .map_or([0; 4], |p| p.1);
    let up = if matches!(
        hit,
        Hit::Privacy | Hit::Quit | Hit::Play | Hit::Updates | Hit::Show
    ) {
        H - height(n, extra)
    } else {
        match hit {
            Hit::Answer(..) => -extra - PROFILE_ROW,
            Hit::Edition(_) => -extra,
            _ => 0,
        }
    };
    [l, t - up, r, b - up]
}

/// What a click at (`x`, `y`) lands on when the questions `asked` (their numbers, in order) are
/// shown, with `extra` pixels for the trial buttons (none: they are not there).
fn hit(x: i32, y: i32, asked: &[usize], extra: i32) -> Option<Hit> {
    PLACES.iter().find_map(|&(h, _)| {
        let [l, t, r, b] = place(h, asked.len(), extra);
        let inside = (l..=r).contains(&x) && (t..=b).contains(&y);
        match h {
            Hit::Answer(slot, yes) => asked
                .get(slot)
                .filter(|_| inside)
                .map(|&q| Hit::Answer(q, yes)),
            Hit::Privacy if asked.is_empty() => None,
            Hit::Trial(_) if extra == 0 => None,
            _ => inside.then_some(h),
        }
    })
}

/// Where the three choices of the update page are, and the box on it, with `n` questions and
/// `extra` pixels of trial row.
fn update_places(n: usize, extra: i32) -> [(Hit, [i32; 4]); 4] {
    let [_, top, _, bottom] = place(Hit::Quit, n, extra);
    [
        (Hit::Skip, [24, top, 164, bottom]),
        (Hit::Later, [W - 270, top, W - 155, bottom]),
        (Hit::Install, place(Hit::Play, n, extra)),
        (Hit::Updates, [24, 138, 214, 158]),
    ]
}

/// What a click at (`x`, `y`) lands on in the update page.
fn update_hit(x: i32, y: i32, n: usize, extra: i32) -> Option<Hit> {
    update_places(n, extra)
        .into_iter()
        .find_map(|(h, [l, t, r, b])| ((l..=r).contains(&x) && (t..=b).contains(&y)).then_some(h))
}

/// What the launcher shows and the player chose.
struct State {
    folder: Option<PathBuf>,
    /// The language number of the install in `folder`, when the engine can open it.
    language: Option<u32>,
    answers: [Option<bool>; 2],
    /// The rules profile chosen, Original (faithful) or Enhanced.
    profile: Profile,
    /// The questions this build asks.
    asks: [bool; 2],
    /// The "Check for updates" box: `None` when this build does not update.
    updates: Option<bool>,
    /// The "Show this window at start" box.
    at_start: bool,
    /// The newer version offered, while its page is shown.
    offer: Option<update::Offer>,
    /// A line on the update page: why the last install failed.
    note: Option<String>,
    /// An install is running: the window cannot be closed.
    busy: bool,
    /// The free trials, offered in a row of their own while no usable folder was found.
    trials: trial::Flow,
    row: bool,
}

impl State {
    fn new(folder: Option<PathBuf>, answers: [Option<bool>; 2], asks: [bool; 2]) -> State {
        let mut state = State {
            folder: None,
            language: None,
            answers,
            profile: Profile::default(),
            asks,
            updates: None,
            at_start: true,
            offer: None,
            note: None,
            busy: false,
            trials: trial::Flow::new(trial::REAL, None),
            row: false,
        };
        state.set_folder(folder);
        state.row = state.language.is_none();
        state
    }

    fn set_folder(&mut self, folder: Option<PathBuf>) {
        self.language = folder
            .as_deref()
            .filter(|dir| install::usable(dir))
            .map(|dir| strings::Language::of(dir).number);
        self.folder = folder;
    }

    /// The extra height of the window: the row of trial buttons, reserved for the whole run.
    fn extra(&self) -> i32 {
        if self.row { trial::ROW } else { 0 }
    }

    /// The numbers of the questions shown, in order.
    fn asked(&self) -> Vec<usize> {
        (0..2).filter(|&q| self.asks[q]).collect()
    }

    /// Whether the launcher is needed whatever the box says, see [`needed`].
    fn missing(&self) -> bool {
        needed(self.folder.as_deref(), self.answers, self.asks)
    }

    /// Play needs a folder the engine opens and an answer to each question asked.
    fn playable(&self) -> bool {
        self.language.is_some() && !unanswered(self.answers, self.asks)
    }

    /// Keeps the folder and the answers in the settings folder `user`.
    fn save(&self, user: &Path) -> Result<(), String> {
        if let Some(dir) = &self.folder {
            install::keep(user, dir)?;
        }
        for ((key, answer), asked) in KEYS.iter().zip(self.answers).zip(self.asks) {
            if let (true, Some(answer)) = (asked, answer) {
                crash::keep(user, key, answer)?;
            }
        }
        userdir::save(
            user,
            profile::SECTION,
            profile::KEY,
            &self.profile.to_string(),
        )?;
        // Only a change: a start that never touched the box leaves the default unwritten.
        if let Some(on) = self.updates.filter(|&on| on != update::enabled(Some(user))) {
            update::set_enabled(user, on)?;
        }
        if self.at_start != shown_at_start(Some(user)) {
            crash::keep(user, SHOW, self.at_start)?;
        }
        Ok(())
    }
}

/// The profile kept in the settings folder `user`: Original when missing or not a profile.
fn kept_profile(user: Option<&Path>) -> Profile {
    let setting = user.and_then(|dir| userdir::setting(dir, profile::SECTION, profile::KEY));
    profile::resolve(None, setting.as_deref())
}

/// Whether a question asked has no answer.
fn unanswered(answers: [Option<bool>; 2], asks: [bool; 2]) -> bool {
    answers
        .iter()
        .zip(asks)
        .any(|(a, asked)| asked && a.is_none())
}

/// Whether the player keeps the launcher shown at a start (the default) in the settings folder.
fn shown_at_start(user: Option<&Path>) -> bool {
    user.and_then(|dir| crash::consent(dir, SHOW))
        .unwrap_or(true)
}

/// Whether the launcher's main window shows: `--setup` or Shift always; otherwise not with
/// `ZT_DATA_DIR` (`env`), and else when the box is ticked (`show`) or something is `needed`.
fn wanted(setup: bool, env: bool, show: bool, needed: bool) -> bool {
    setup || (!env && (show || needed))
}

/// Whether a start needs the launcher: no folder found or a question asked without an answer.
fn needed(folder: Option<&Path>, answers: [Option<bool>; 2], asks: [bool; 2]) -> bool {
    folder.is_none() || unanswered(answers, asks)
}

/// The answers kept in the settings folder `user`.
fn answers(user: Option<&Path>) -> [Option<bool>; 2] {
    KEYS.map(|key| user.and_then(|dir| crash::consent(dir, key)))
}

/// Whether Shift is held at this moment, asked of the system before any window exists: Windows
/// and macOS tell it; Linux has no way that works on both X11 and Wayland, so `--setup` is the
/// way there.
pub fn shift_held() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetAsyncKeyState(key: i32) -> i16;
        }
        // The high bit: down now (VK_SHIFT is 0x10).
        unsafe { GetAsyncKeyState(0x10) < 0 }
    }
    #[cfg(target_os = "macos")]
    {
        #[link(name = "CoreGraphics", kind = "framework")]
        unsafe extern "C" {
            fn CGEventSourceFlagsState(state: i32) -> u64;
        }
        // The combined session state, and the Shift flag of a key event.
        unsafe { CGEventSourceFlagsState(0) & 0x2_0000 != 0 }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    false
}

/// The arguments a start without arguments goes on with: none when the launcher is switched off
/// and not needed, or cannot be shown (a warning), `--data <folder>` after Play; `None` after Quit or an update.
/// With `setup` (`--setup`, or Shift at the start) the launcher always shows, with the answers
/// and the folder already kept, even with `ZT_DATA_DIR` set.
pub fn start(setup: bool) -> Option<Vec<OsString>> {
    let env = std::env::var_os("ZT_DATA_DIR").is_some_and(|dir| !dir.is_empty());
    if !setup && env {
        return Some(Vec::new());
    }
    update::tidy();
    let user = userdir::dir();
    let asks = [stats::asks(), crash::asks()];
    let mut state = State::new(install::find(), answers(user.as_deref()), asks);
    state.trials = trial::Flow::new(trial::REAL, rustyzoo::trials::fetch::folder());
    state.updates = update::asked().then(|| update::enabled(user.as_deref()));
    state.at_start = shown_at_start(user.as_deref());
    state.profile = kept_profile(user.as_deref());
    state.offer = update::pending(user.as_deref());
    let main = wanted(setup, env, state.at_start, state.missing());
    if !main && state.offer.is_none() {
        return Some(Vec::new());
    }
    let shown = show(&mut state, user.as_deref(), setup);
    finish(shown, main, state, user.as_deref())
}

/// What `start` returns once the window is gone: `None` on Quit or an update, nothing saved; after
/// Play the choices are kept in `user`.
fn finish(
    shown: Result<bool, Box<dyn Error>>,
    main: bool,
    state: State,
    user: Option<&Path>,
) -> Option<Vec<OsString>> {
    match shown {
        Ok(true) if !main => return Some(Vec::new()),
        Ok(true) => {}
        Ok(false) => return None,
        Err(e) => {
            eprintln!("rustyzoo: warning: no launcher: {e}");
            return Some(Vec::new());
        }
    }
    let saved = user.ok_or_else(|| "the system gives no user folder".to_string());
    if let Err(e) = saved.and_then(|user| state.save(user)) {
        eprintln!("rustyzoo: warning: the launcher choices are not kept: {e}");
    }
    let folder = state
        .folder
        .map(PathBuf::into_os_string)
        .unwrap_or_default();
    Some(vec!["--data".into(), folder])
}

/// Shows the window until Play (`true`) or Quit (`false`). The update page comes first when there
/// is an offer: Later and Skip go on to the launcher, or to Play when it is not needed;
/// Install ends with Quit once the new version has started. The update choices are kept in the
/// settings folder `user` at once, except the box of a reopened launcher (`setup`) outside the
/// update page: Play keeps it, Quit leaves it as it was.
fn show(state: &mut State, user: Option<&Path>, setup: bool) -> Result<bool, Box<dyn Error>> {
    let asked = state.asked();
    let (n, extra) = (asked.len(), state.extra());
    let (h, sdl) = (height(n, extra), sdl3::init()?);
    let video = sdl.video()?;
    let size = crate::window::dialog_size_on(&video, (W as u32 * SCALE, h as u32 * SCALE));
    let mut window = video
        .window("RustyZoo", size.0, size.1)
        .high_pixel_density()
        .build()?;
    crate::window::set_icon(&mut window);
    let mut canvas = sdl3::render::create_renderer(window, None)?;
    let textures = canvas.texture_creator();
    let mut texture = textures.create_texture_streaming(PixelFormat::RGBA32, 1, 1)?;
    let mut pump = sdl.event_pump()?;
    let (mut fonts, mut picture) = (Fonts::new(), Framebuffer::new(1, 1));
    let picked: Arc<Mutex<Option<Option<PathBuf>>>> = Arc::new(Mutex::new(None));
    let mut browsing = false;
    let installed: Arc<Mutex<Option<Result<(), update::Failed>>>> = Arc::new(Mutex::new(None));
    loop {
        if let Some(done) = installed.lock().ok().and_then(|mut slot| slot.take()) {
            state.busy = false;
            match done {
                Ok(()) => return Ok(false),
                Err(update::Failed::Untouched(e)) => {
                    state.note = Some(format!("Not updated: {e}. Nothing was changed."));
                }
                Err(update::Failed::NotStarted(e)) => {
                    state.note = Some(format!(
                        "Updated, but it did not start: {e}. Start it again."
                    ));
                }
            }
        }
        if let Some(dir) = state.trials.poll() {
            state.set_folder(Some(dir));
        }
        let body = &fonts.body;
        state.trials.wrap(
            trial::area(n, extra)[2] - trial::area(n, extra)[0] - 14,
            |t| body.width(t),
        );
        if let Some(folder) = picked.lock().ok().and_then(|mut slot| slot.take()) {
            browsing = false;
            if folder.is_some() {
                state.set_folder(folder);
            }
        }
        // Drawn at the window's size in pixels, again after a move to a screen of another density.
        let (pw, ph) = picture_size(canvas.output_size()?.0, h);
        if (picture.width, picture.height) != (pw, ph) {
            picture = Framebuffer::new(pw, ph);
            texture = textures.create_texture_streaming(PixelFormat::RGBA32, pw, ph)?;
            texture.set_scale_mode(ScaleMode::Nearest);
        }
        paint(&mut picture, &mut fonts, state);
        texture.update(None, &picture.pixels, pw as usize * 4)?;
        canvas.copy(&texture, None, None)?;
        canvas.present();
        let Some(event) = pump.wait_event_timeout_ms(100) else {
            continue;
        };
        let (x, y) = match event {
            Event::Quit { .. }
            | Event::Window {
                win_event: WindowEvent::CloseRequested,
                ..
            } if state.busy => continue,
            Event::Quit { .. }
            | Event::Window {
                win_event: WindowEvent::CloseRequested,
                ..
            } => return Ok(false),
            Event::MouseButtonDown {
                mouse_btn: MouseButton::Left,
                x,
                y,
                ..
            } => (x, y),
            Event::MouseWheel { integer_y, .. } => {
                let rows = trial::visible(&fonts.body, n, extra);
                state.trials.scroll(integer_y.saturating_mul(-3), rows);
                continue;
            }
            _ => continue,
        };
        let (w, wh) = canvas.window().size();
        let at = |v: f32, size: u32, logical: i32| (v * logical as f32 / size.max(1) as f32) as i32;
        let (x, y) = (at(x, w, W), at(y, wh, h));
        let clicked = match (&state.offer, &state.trials.license) {
            (Some(_), _) => update_hit(x, y, n, extra),
            (None, Some(_)) => trial::hit(x, y, n, extra),
            (None, None) => hit(x, y, &asked, extra),
        };
        match clicked {
            Some(Hit::Trial(i)) if state.language.is_none() => {
                if let Some(dir) = state.trials.click(i) {
                    state.set_folder(Some(dir));
                }
            }
            Some(Hit::Accept) => state.trials.accept(),
            Some(Hit::Decline) => state.trials.decline(),
            Some(Hit::Updates) if state.updates.is_some() => {
                let on = !state.updates.unwrap_or(true);
                state.updates = Some(on);
                let now = !setup || state.offer.is_some();
                if let Some(Err(e)) = user.filter(|_| now).map(|dir| update::set_enabled(dir, on)) {
                    eprintln!("rustyzoo: warning: the update choice is not kept: {e}");
                }
            }
            Some(Hit::Show) => state.at_start = !state.at_start,
            Some(Hit::Edition(profile)) => state.profile = profile,
            Some(Hit::Install) if !state.busy => {
                let (offer, slot) = (state.offer.clone(), Arc::clone(&installed));
                let Some(offer) = offer else { continue };
                state.busy = true;
                state.note = None;
                std::thread::spawn(move || {
                    if let Ok(mut slot) = slot.lock() {
                        *slot = Some(update::install(&offer));
                    }
                });
            }
            Some(Hit::Skip | Hit::Later) if !state.busy => {
                if let (Some(Hit::Skip), Some(offer), Some(dir)) = (clicked, &state.offer, user)
                    && let Err(e) = update::skip(dir, &offer.version)
                {
                    eprintln!("rustyzoo: warning: the skipped version is not kept: {e}");
                }
                state.offer = None;
                if !wanted(setup, false, state.at_start, state.missing()) {
                    return Ok(true);
                }
            }
            Some(Hit::Browse) if !browsing => {
                browsing = true;
                browse(
                    state.folder.as_deref(),
                    canvas.window(),
                    Arc::clone(&picked),
                );
            }
            Some(Hit::Answer(question, yes)) => state.answers[question] = Some(yes),
            Some(Hit::Privacy) => {
                if let Err(e) = sdl3::url::open_url(crash::POLICY) {
                    eprintln!("rustyzoo: warning: the privacy policy does not open: {e}");
                }
            }
            Some(Hit::Quit) => return Ok(false),
            Some(Hit::Play) if state.playable() => return Ok(true),
            _ => {}
        }
    }
}

/// Opens the folder picker over `window`, near `from`; the folder picked (none when the picker was
/// closed) lands in `slot`.
fn browse(from: Option<&Path>, window: &Window, slot: Arc<Mutex<Option<Option<PathBuf>>>>) {
    show_open_folder_dialog(
        from,
        false,
        Some(window),
        Box::new(move |result, _| {
            let folder = match result {
                Ok(dirs) => dirs.into_iter().next(),
                Err(DialogError::Canceled) => None,
                Err(e) => {
                    eprintln!("rustyzoo: warning: no folder picker: {e}");
                    None
                }
            };
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(folder);
            }
        }),
    );
}

/// The name of the language number `lcid`, by its primary language.
fn language_name(lcid: u32) -> String {
    let name = match lcid & 0x3ff {
        0x04 => "Chinese",
        0x06 => "Danish",
        0x07 => "German",
        0x09 => "English",
        0x0a => "Spanish",
        0x0c => "French",
        0x10 => "Italian",
        0x11 => "Japanese",
        0x12 => "Korean",
        0x13 => "Dutch",
        0x14 => "Norwegian",
        0x15 => "Polish",
        0x16 => "Portuguese",
        0x1d => "Swedish",
        _ => return format!("language {lcid}"),
    };
    name.into()
}

/// The line under the folder: whether it holds the game.
fn status(state: &State) -> String {
    match (state.language, &state.folder) {
        (Some(lcid), _) => format!("Zoo Tycoon found ({})", language_name(lcid)),
        (None, Some(_)) => "This folder holds no Zoo Tycoon install".into(),
        (None, None) => "Zoo Tycoon not found: choose its folder".into(),
    }
}

fn paint(fb: &mut Framebuffer, fonts: &mut Fonts, state: &State) {
    let asked = state.asked();
    let (n, extra) = (asked.len(), state.extra());
    let h = height(n, extra);
    bevel(fb, [0, 0, W - 1, h - 1], WOOD, 3);
    for y in (6..h - 6).step_by(7) {
        line(fb, (4, y), (W - 5, y + 2), GRAIN);
    }
    bevel(fb, [10, 8, W - 11, 50], LEAF, 2);
    icon(fb, 18, 13);
    let title = (&mut fonts.title, 58, W, 29);
    write(fb, title, b"RustyZoo", CREAM, Justify::Left);

    bevel(fb, [10, 58, W - 11, h - 50], SAND, 2);
    if let Some(offer) = &state.offer {
        paint_update(fb, fonts, state, offer);
        return;
    }
    if let Some(license) = &state.trials.license {
        trial::paint_license(fb, fonts, license, (n, extra));
        return;
    }
    write(
        fb,
        (&mut fonts.bold, 24, W, 74),
        b"Game folder",
        INK,
        Justify::Left,
    );
    bevel(fb, [24, 86, 370, 108], [FIELD, SAND[2], SAND[1]], 2);
    let folder = state.folder.as_ref().map(|d| d.display().to_string());
    let shown = fit(&fonts.body, folder.as_deref().unwrap_or(""), 330);
    write(
        fb,
        (&mut fonts.body, 32, 370, 97),
        &shown,
        INK,
        Justify::Left,
    );
    button(
        fb,
        &mut fonts.bold,
        place(Hit::Browse, n, extra),
        b"Browse...",
        SAND,
        INK,
    );
    let colour = if state.language.is_some() {
        LEAF[0]
    } else {
        RED
    };
    disc(fb, 24, 114, 13, colour, colour);
    if state.language.is_some() {
        line(fb, (27, 120), (29, 123), WHITE);
        line(fb, (29, 123), (33, 116), WHITE);
        line(fb, (28, 120), (30, 123), WHITE);
        line(fb, (30, 123), (34, 116), WHITE);
    } else {
        line(fb, (27, 117), (33, 123), WHITE);
        line(fb, (33, 117), (27, 123), WHITE);
    }
    let ink = if state.language.is_some() {
        LEAF[2]
    } else {
        RED
    };
    let line_text = to_cp1252(&status(state));
    write(
        fb,
        (&mut fonts.body, 42, W, 120),
        &line_text,
        ink,
        Justify::Left,
    );
    if state.language.is_none() && state.row {
        trial::paint_row(fb, fonts, &state.trials, n);
    }
    paint_edition(fb, fonts, state);
    if n > 0 {
        let y = 138 + extra + PROFILE_ROW;
        line(fb, (24, y), (W - 25, y), SAND[2]);
        line(fb, (24, y + 1), (W - 25, y + 1), SAND[1]);
    }

    paint_questions(fb, fonts, state);

    button(
        fb,
        &mut fonts.bold,
        place(Hit::Quit, n, extra),
        b"Quit",
        SAND,
        INK,
    );
    if let Some(on) = state.updates {
        checkbox(
            fb,
            fonts,
            place(Hit::Updates, n, extra),
            (UPDATES, on, CREAM),
        );
    }
    checkbox(
        fb,
        fonts,
        place(Hit::Show, n, extra),
        (SHOW_LABEL, state.at_start, CREAM),
    );
    let (colours, ink) = if state.playable() {
        (LEAF, CREAM)
    } else {
        (GREY, [210, 210, 195])
    };
    button(
        fb,
        &mut fonts.play,
        place(Hit::Play, n, extra),
        b"Play",
        colours,
        ink,
    );
}

/// The "Game version" choice under the game folder: Original or Enhanced, and what Enhanced does.
fn paint_edition(fb: &mut Framebuffer, fonts: &mut Fonts, state: &State) {
    let (n, extra) = (state.asked().len(), state.extra());
    let y = 138 + extra;
    line(fb, (24, y), (W - 25, y), SAND[2]);
    line(fb, (24, y + 1), (W - 25, y + 1), SAND[1]);
    write(
        fb,
        (&mut fonts.bold, 24, W, y + 16),
        b"Game version",
        INK,
        Justify::Left,
    );
    for (edition, label) in [
        (Profile::Faithful, "Original"),
        (Profile::Enhanced, "Enhanced"),
    ] {
        let [x, top, ..] = place(Hit::Edition(edition), n, extra);
        radio(fb, x, top, state.profile == edition);
        let at = (&mut fonts.body, x + 18, W, top + 6);
        write(fb, at, label.as_bytes(), INK, Justify::Left);
    }
    let at = (&mut fonts.note, 24, W, y + 33);
    write(fb, at, ENHANCED_NOTE.as_bytes(), NOTE, Justify::Left);
}

/// The questions asked, each with its two radio buttons, and the privacy link.
fn paint_questions(fb: &mut Framebuffer, fonts: &mut Fonts, state: &State) {
    let asked = state.asked();
    let (n, extra) = (asked.len(), state.extra());
    for (slot, &q) in asked.iter().enumerate() {
        let (question, note) = QUESTIONS[q];
        let y = 154 + extra + PROFILE_ROW + ROW * slot as i32;
        write(
            fb,
            (&mut fonts.bold, 24, W, y),
            question.as_bytes(),
            INK,
            Justify::Left,
        );
        write(
            fb,
            (&mut fonts.note, 24, W, y + 17),
            note.as_bytes(),
            NOTE,
            Justify::Left,
        );
        for yes in [true, false] {
            let [x, top, ..] = place(Hit::Answer(slot, yes), n, extra);
            radio(fb, x, top, state.answers[q] == Some(yes));
            let label: &[u8] = if yes { b"Yes" } else { b"No" };
            write(
                fb,
                (&mut fonts.body, x + 18, W, top + 6),
                label,
                INK,
                Justify::Left,
            );
        }
    }
    if n > 0 {
        let privacy = b"Privacy policy";
        let top = place(Hit::Privacy, n, extra)[1];
        write(
            fb,
            (&mut fonts.note, 0, W - 25, top + 8),
            privacy,
            LINK,
            Justify::Right,
        );
        let left = W - 25 - fonts.note.width(privacy);
        line(fb, (left, top + 15), (W - 25, top + 15), LINK);
    }
}

/// The page that offers a newer version, over the panel already drawn.
fn paint_update(fb: &mut Framebuffer, fonts: &mut Fonts, state: &State, offer: &update::Offer) {
    let (n, extra) = (state.asked().len(), state.extra());
    let lines = [
        (
            &mut fonts.bold,
            format!("RustyZoo {} is available", offer.version),
            INK,
            74,
        ),
        (
            &mut fonts.body,
            format!("You have {}.", env!("CARGO_PKG_VERSION")),
            INK,
            93,
        ),
        (
            &mut fonts.note,
            "Nothing is downloaded until you choose Install.".into(),
            NOTE,
            110,
        ),
    ];
    for (font, text, colour, y) in lines {
        write(
            fb,
            (font, 24, W, y),
            &to_cp1252(&text),
            colour,
            Justify::Left,
        );
    }
    let (text, colour) = match (&state.note, state.busy) {
        (_, true) => ("Downloading and installing, please wait...", LEAF[2]),
        (Some(note), _) => (note.as_str(), RED),
        _ => ("", INK),
    };
    let shown = fit(&fonts.note, text, W - 48);
    write(
        fb,
        (&mut fonts.note, 24, W, 126),
        &shown,
        colour,
        Justify::Left,
    );
    if let Some(on) = state.updates {
        checkbox(fb, fonts, update_places(n, extra)[3].1, (UPDATES, on, INK));
    }
    let (plain, main) = if state.busy {
        ((GREY, [210, 210, 195]), (GREY, [210, 210, 195]))
    } else {
        ((SAND, INK), (LEAF, CREAM))
    };
    let buttons: [(Hit, &[u8], _); 3] = [
        (Hit::Skip, b"Skip this version", plain),
        (Hit::Later, b"Later", plain),
        (Hit::Install, b"Install", main),
    ];
    for (hit, text, (colours, ink)) in buttons {
        let at = update_places(n, extra)
            .into_iter()
            .find(|p| p.0 == hit)
            .map_or([0; 4], |p| p.1);
        let font = if hit == Hit::Install {
            &mut fonts.play
        } else {
            &mut fonts.bold
        };
        button(fb, font, at, text, colours, ink);
    }
}

/// What Enhanced changes, under the choice.
const ENHANCED_NOTE: &str = "Enhanced fills wide screens and adds optional improvements.";
const UPDATES: &[u8] = b"Check for updates";
const SHOW_LABEL: &[u8] = b"Show this window at start";
/// The settings key of that box, `[RustyZoo] showLauncher`.
const SHOW: &str = "showLauncher";

#[cfg(test)]
mod tests;
