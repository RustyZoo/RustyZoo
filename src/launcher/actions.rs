//! What the launcher's buttons do outside its own window: the background install (or the page of
//! the new version), the bug report form, the policy page and the folder picker.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use rustyzoo::{crash, update};
use sdl3::EventPump;
use sdl3::event::Event;
use sdl3::video::Window;

#[cfg(not(target_os = "emscripten"))]
use super::layout;
use super::layout::Layout;
use super::pick::Slot;
#[cfg(not(target_os = "ios"))]
use super::pick::{Told, tell};
use super::{SCALE, State, W, text};

/// Set by a game that ended to show the settings: the launcher opens again (see [`start`]).
static REOPEN: AtomicBool = AtomicBool::new(false);

/// The game that just ended asks for the launcher, opened as the settings of RustyZoo.
pub fn reopen() {
    REOPEN.store(true, Ordering::Relaxed);
}

/// Whether the game that ended asked for the launcher, once.
pub fn take_reopen() -> bool {
    REOPEN.swap(false, Ordering::Relaxed)
}

/// The launcher's window for a drawing `h` launcher pixels high, on the display of the last run
/// kept in the folder `user`, else on the primary one.
pub(super) fn open_window(
    video: &sdl3::VideoSubsystem,
    user: Option<&Path>,
    h: i32,
) -> Result<Window, Box<dyn std::error::Error>> {
    let display = crate::window::pick_display(video, &crate::window::Saved::in_folder(user))
        .ok()
        .map(|(d, _)| d);
    let size =
        crate::window::dialog_size_on(display.as_ref(), (W as u32 * SCALE, h as u32 * SCALE));
    let mut builder = video.window("RustyZoo", size.0, size.1);
    crate::window::place(&mut builder, display.as_ref());
    let mut window = builder.high_pixel_density().build()?;
    crate::window::set_icon(&mut window);
    Ok(window)
}

/// Installs the offered version in a thread, which leaves its result in `slot`; an offer with a
/// page opens it in the browser instead (a failure is a warning).
pub(super) fn start_install(
    state: &mut State,
    slot: &Arc<Mutex<Option<Result<(), update::Failed>>>>,
) {
    let (Some(offer), slot) = (state.offer.clone(), Arc::clone(slot)) else {
        return;
    };
    if let Some(page) = &offer.page {
        if let Err(e) = sdl3::url::open_url(page) {
            rustyzoo::sayln!("rustyzoo: warning: the page of the new version does not open: {e}");
        }
        return;
    }
    state.busy = true;
    state.note = None;
    std::thread::spawn(move || {
        if let Ok(mut slot) = slot.lock() {
            *slot = Some(update::install(&offer));
        }
    });
}

/// Shows the bug report form over the launcher window, which is drawn again meanwhile (the
/// picture it showed last), with no save to attach. Gives whether a quit request came while it was
/// open.
#[cfg(not(target_os = "emscripten"))]
pub(super) fn report(
    (video, pump, folder): (&sdl3::VideoSubsystem, &mut sdl3::EventPump, Option<&Path>),
    (canvas, texture, layout): (
        &mut sdl3::render::Canvas<Window>,
        &sdl3::render::Texture,
        &Layout,
    ),
) -> bool {
    // SAFETY: the clone shares the window's context and is dropped before the canvas.
    let parent = unsafe { Window::from_ref(canvas.window().context()) };
    let mut redraw = || {
        // A failed draw is the next frame's to show.
        let _ = layout::present(canvas, texture, layout);
    };
    let quit = crate::report_form::show(
        video,
        pump,
        &parent,
        &mut redraw,
        None,
        folder.unwrap_or(Path::new("")),
    );
    drop(parent);
    quit
}

/// The web page has no launcher window: the form opens from the game only.
#[cfg(target_os = "emscripten")]
pub(super) fn report(
    _: (&sdl3::VideoSubsystem, &mut sdl3::EventPump, Option<&Path>),
    _: (
        &mut sdl3::render::Canvas<Window>,
        &sdl3::render::Texture,
        &Layout,
    ),
) -> bool {
    false
}

/// Puts `text` on the clipboard.
pub(super) fn copy(video: &sdl3::VideoSubsystem, text: &str) -> Result<(), String> {
    let clipboard = video.clipboard();
    clipboard
        .set_clipboard_text(text)
        .map_err(|e| e.to_string())
}

/// Opens the privacy policy in the browser; a failure is a warning.
pub(super) fn open_policy() {
    if let Err(e) = sdl3::url::open_url(crash::POLICY) {
        rustyzoo::sayln!("rustyzoo: warning: the privacy policy does not open: {e}");
    }
}

/// Opens the folder picker over `window`, near `from`; its answer lands in `slot`.
#[cfg(not(target_os = "ios"))]
pub(super) fn browse(from: Option<&Path>, window: &Window, slot: Slot) {
    use sdl3::dialog::{DialogError, show_open_folder_dialog};
    show_open_folder_dialog(
        from,
        false,
        Some(window),
        Box::new(move |result, _| {
            super::refocus::closed();
            let folder = match result {
                Ok(dirs) => dirs.into_iter().next(),
                Err(DialogError::Canceled) => None,
                Err(e) => {
                    rustyzoo::sayln!("rustyzoo: warning: no folder picker: {e}");
                    None
                }
            };
            // A launcher closed meanwhile wants no folder.
            let _ = tell(&slot, Told::Answer(Ok(folder)));
        }),
    );
}

/// SDL has no dialog on iOS: the system's picker, which also copies the files the game reads into
/// the app's storage; how far the copy is, then its folder or why there is none, lands in `slot`.
#[cfg(target_os = "ios")]
pub(super) fn browse(_from: Option<&Path>, _window: &Window, slot: Slot) {
    crate::ios::pick_folder(slot);
}

/// Flips the update box, and keeps the choice at once unless it is a reopened launcher (`setup`)
/// outside the update page.
pub(super) fn toggle_updates(state: &mut State, user: Option<&Path>, setup: bool) {
    let on = !state.updates.unwrap_or(true);
    state.updates = Some(on);
    let now = !setup || state.offer.is_some();
    if let Some(Err(e)) = user.filter(|_| now).map(|dir| update::set_enabled(dir, on)) {
        rustyzoo::sayln!("rustyzoo: warning: the update choice is not kept: {e}");
    }
}

/// What the update page says of an install that failed.
pub(super) fn not_installed(failed: &update::Failed, french: bool) -> String {
    match failed {
        update::Failed::Untouched(e) => text::NOT_UPDATED.fill(french, &[&e.to_string()]),
        update::Failed::NotStarted(e) => text::NOT_STARTED.fill(french, &[&e.to_string()]),
    }
}

/// The gamepads, only to receive their events, plugged in at any time.
pub(super) fn watch_pads(sdl: &sdl3::Sdl) -> Option<crate::window::pad::Pad> {
    let settings = crate::window::pad::Settings {
        speed: 100,
        invert_y: false,
    };
    crate::window::pad::Pad::open(sdl, settings)
}

/// The events of one frame: the first within `wait` milliseconds (`None` on a timeout), then all
/// that are already queued. Handled one per frame, a stream of mouse moves would hold a click back.
pub(super) fn next_events(pump: &mut EventPump, wait: u32) -> Vec<Option<Event>> {
    let mut events = vec![pump.wait_event_timeout_ms(wait)];
    events.extend(pump.poll_iter().map(Some));
    events
}

/// Leaves the update page with Skip (the version is not offered again) or Later. Gives whether the
/// game starts at once: the launcher was not asked for.
pub(super) fn leave_offer(state: &mut State, skip: bool, user: Option<&Path>, setup: bool) -> bool {
    if let (true, Some(offer), Some(dir)) = (skip, &state.offer, user)
        && let Err(e) = update::skip(dir, &offer.version)
    {
        rustyzoo::sayln!("rustyzoo: warning: the skipped version is not kept: {e}");
    }
    state.offer = None;
    !super::wanted(setup, false, state.at_start, state.missing())
}
