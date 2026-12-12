//! The bug report form (F8 in a game): a small window over the game, drawn like the launcher, with
//! what happened, an optional email and two boxes, the log and the save, unticked at first. It says
//! what will be sent, that the text may be published as a public GitHub issue (no personal data),
//! and where the privacy policy is; Send posts the report ([`bugreport`]) and shows the event id or
//! the error. The form is a modal child of the game's window ([`modal`]); the
//! game waits while it is open, and is drawn again from time to time so that it does not look frozen.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rustyzoo::bugreport::{self, EMAIL_MAX, Report, SAVE_MAX, TEXT_MAX};
use rustyzoo::text::{Font, Justify, to_cp1252};
use rustyzoo::{Framebuffer, crash};
use sdl3::event::{Event, WindowEvent};
use sdl3::keyboard::Scancode;
use sdl3::mouse::MouseButton;
use sdl3::pixels::PixelFormat;
use sdl3::render::ScaleMode;
use sdl3::video::Window;
use sdl3::{EventPump, VideoSubsystem};

use crate::launcher::{
    CREAM, FIELD, Fonts, GRAIN, GREY, INK, LEAF, LINK, Look, NOTE, RED, Rgb, SAND, W, WOOD, bevel,
    button, checkbox, fit, icon, line, picture_size, write,
};

mod modal;

const H: i32 = 414;

/// What the form says about what is sent, and the warning that a report can become public.
const NOTES: [&str; 4] = [
    "Sent to the RustyZoo team: your text, your email, the version of the game,",
    "your system and what you ticked. Folders of your computer are left out;",
    "no game file is sent, only your save when ticked.",
    "Your text may be a public GitHub issue: no personal data. Email is never published.",
];

/// What a click lands on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Text,
    Email,
    Log,
    Save,
    Privacy,
    Cancel,
    Send,
}

/// Where each clickable thing is: left, top, right, bottom, inclusive.
const PLACES: [(Hit, [i32; 4]); 7] = [
    (Hit::Text, [24, 84, W - 25, 176]),
    (Hit::Email, [24, 200, W - 25, 222]),
    (Hit::Log, [24, 232, W - 25, 248]),
    (Hit::Save, [24, 254, W - 25, 270]),
    (Hit::Privacy, [24, 322, 260, 338]),
    (Hit::Cancel, [24, 374, 124, 400]),
    (Hit::Send, [W - 145, 372, W - 25, 402]),
];

fn place(hit: Hit) -> [i32; 4] {
    PLACES.iter().find(|p| p.0 == hit).map_or([0; 4], |p| p.1)
}

fn hit(x: i32, y: i32) -> Option<Hit> {
    PLACES
        .iter()
        .find(|(_, [l, t, r, b])| (*l..=*r).contains(&x) && (*t..=*b).contains(&y))
        .map(|p| p.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Field {
    Text,
    Email,
}

/// What the form says on its status line.
#[derive(Clone, Debug, PartialEq)]
enum Status {
    Editing,
    /// Something to fix before sending.
    Fix(&'static str),
    Sending,
    Sent(String),
    Failed(String),
}

/// What the player filled in so far.
struct Form {
    text: String,
    email: String,
    focus: Field,
    log: bool,
    save: bool,
    /// The save was over [`SAVE_MAX`] at the last Send and is left out.
    save_left_out: bool,
    status: Status,
}

impl Form {
    fn new() -> Form {
        Form {
            text: String::new(),
            email: String::new(),
            focus: Field::Text,
            log: false,
            save: false,
            save_left_out: false,
            status: Status::Editing,
        }
    }

    fn busy(&self) -> bool {
        self.status == Status::Sending
    }

    /// Whether the report went out, so there is nothing more to send.
    fn done(&self) -> bool {
        matches!(self.status, Status::Sent(_))
    }

    /// Typed or pasted `typed` goes to the field that has the focus; the text keeps its line breaks.
    fn type_text(&mut self, typed: &str) {
        if self.busy() || self.done() {
            return;
        }
        let (field, max) = match self.focus {
            Field::Text => (&mut self.text, TEXT_MAX),
            Field::Email => (&mut self.email, EMAIL_MAX),
        };
        for c in typed.chars().filter(|c| !c.is_control() || *c == '\n') {
            let c = if c == '\n' && self.focus == Field::Email {
                continue;
            } else {
                c
            };
            if field.chars().count() < max {
                field.push(c);
            }
        }
        self.status = Status::Editing;
    }

    fn backspace(&mut self) {
        if !self.busy() && !self.done() {
            match self.focus {
                Field::Text => self.text.pop(),
                Field::Email => self.email.pop(),
            };
        }
    }

    fn enter(&mut self) {
        if self.focus == Field::Text {
            self.type_text("\n");
        }
    }

    fn tab(&mut self) {
        self.focus = match self.focus {
            Field::Text => Field::Email,
            Field::Email => Field::Text,
        };
    }

    /// A click: moves the focus, ticks a box. Gives the hit for the shell to act on (the link and
    /// the buttons).
    fn click(&mut self, x: i32, y: i32) -> Option<Hit> {
        let hit = hit(x, y);
        match hit {
            Some(Hit::Text) => self.focus = Field::Text,
            Some(Hit::Email) => self.focus = Field::Email,
            Some(Hit::Log) if !self.busy() => self.log = !self.log,
            Some(Hit::Save) if !self.busy() => self.save = !self.save,
            _ => {}
        }
        hit
    }

    /// The report to send, or what to fix first. `save` builds the save of the zoo and is called
    /// only when the box is ticked; a save over [`SAVE_MAX`] is left out.
    fn report(&mut self, save: impl FnOnce() -> Option<Vec<u8>>) -> Result<Report, &'static str> {
        if self.text.trim().is_empty() {
            return Err("Say what happened first.");
        }
        if !bugreport::email_ok(&self.email) {
            return Err("The email address does not look right.");
        }
        let save = if self.save { save() } else { None };
        self.save_left_out = save.as_ref().is_some_and(|s| s.len() > SAVE_MAX);
        Ok(Report {
            text: self.text.clone(),
            email: self.email.clone(),
            log: self.log.then(crash::recent_log),
            save: save.filter(|s| s.len() <= SAVE_MAX),
        })
    }
}

/// `text` cut into lines of at most `width` pixels of `font`: at its line breaks, then at spaces,
/// then anywhere.
fn wrap(font: &Font, text: &str, width: i32) -> Vec<String> {
    let fits = |s: &str| font.width(&to_cp1252(s)) <= width;
    let mut out = vec![];
    for paragraph in text.split('\n') {
        let mut current = String::new();
        for word in paragraph.split_inclusive(' ') {
            if fits(&format!("{current}{word}")) {
                current.push_str(word);
                continue;
            }
            out.push(std::mem::take(&mut current));
            for c in word.chars() {
                let mut longer = current.clone();
                longer.push(c);
                if !fits(&longer) && !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
                current.push(c);
            }
        }
        out.push(current);
    }
    out
}

fn paint(fb: &mut Framebuffer, fonts: &mut Fonts, form: &Form) {
    bevel(fb, [0, 0, W - 1, H - 1], WOOD, 3);
    for y in (6..H - 6).step_by(7) {
        line(fb, (4, y), (W - 5, y + 2), GRAIN);
    }
    bevel(fb, [10, 8, W - 11, 50], LEAF, 2);
    icon(fb, 18, 13);
    write(
        fb,
        (&mut fonts.title, 58, W, 29),
        b"Report a bug",
        CREAM,
        Justify::Left,
    );
    bevel(fb, [10, 58, W - 11, H - 50], SAND, 2);
    let label = |fb: &mut Framebuffer, fonts: &mut Fonts, y, text: &[u8]| {
        write(fb, (&mut fonts.bold, 24, W, y), text, INK, Justify::Left)
    };
    label(fb, fonts, 74, b"What happened? (required)");
    let area = place(Hit::Text);
    bevel(fb, area, [FIELD, SAND[2], SAND[1]], 2);
    let focus = |f| form.focus == f;
    let caret = |on: bool| if on { "|" } else { "" };
    let shown = format!("{}{}", form.text, caret(focus(Field::Text)));
    let rows = ((area[3] - area[1] - 6) / fonts.body.line_height()).max(1) as usize;
    let lines = wrap(&fonts.body, &shown, area[2] - area[0] - 12);
    for (i, text) in lines[lines.len().saturating_sub(rows)..].iter().enumerate() {
        let mid = area[1] + 4 + fonts.body.line_height() * (2 * i as i32 + 1) / 2;
        let bytes = to_cp1252(text);
        write(
            fb,
            (&mut fonts.body, area[0] + 6, area[2], mid),
            &bytes,
            INK,
            Justify::Left,
        );
    }
    label(fb, fonts, 190, b"Email (optional, only to answer you)");
    let field = place(Hit::Email);
    bevel(fb, field, [FIELD, SAND[2], SAND[1]], 2);
    let email = fit(
        &fonts.body,
        &format!("{}{}", form.email, caret(focus(Field::Email))),
        field[2] - field[0] - 12,
    );
    let mid = (field[1] + field[3]) / 2;
    write(
        fb,
        (&mut fonts.body, field[0] + 6, field[2], mid),
        &email,
        INK,
        Justify::Left,
    );
    checkbox(
        fb,
        fonts,
        place(Hit::Log),
        (
            b"Attach the log (the last warnings the game printed)",
            form.log,
            INK,
        ),
    );
    let save = format!("Attach my current save (up to {} MB)", SAVE_MAX >> 20);
    checkbox(
        fb,
        fonts,
        place(Hit::Save),
        (save.as_bytes(), form.save, INK),
    );
    for (i, text) in NOTES.iter().enumerate() {
        let mid = 282 + 11 * i as i32;
        write(
            fb,
            (&mut fonts.note, 24, W, mid),
            text.as_bytes(),
            NOTE,
            Justify::Left,
        );
    }
    let link = place(Hit::Privacy);
    let policy = format!("Privacy policy: {}", crash::POLICY);
    write(
        fb,
        (&mut fonts.note, link[0], W, (link[1] + link[3]) / 2),
        policy.as_bytes(),
        LINK,
        Justify::Left,
    );
    let (text, colour): (String, Rgb) = match &form.status {
        Status::Editing => (String::new(), INK),
        Status::Fix(why) => (why.to_string(), RED),
        Status::Sending => ("Sending...".into(), LEAF[2]),
        Status::Sent(id) if form.save_left_out => (
            format!(
                "Sent without the save, over {} MB. Report id: {id}",
                SAVE_MAX >> 20
            ),
            LEAF[2],
        ),
        Status::Sent(id) => (format!("Sent. Report id: {id}"), LEAF[2]),
        Status::Failed(why) => (format!("Not sent: {why} Nothing was sent."), RED),
    };
    let text = fit(&fonts.body, &text, W - 48);
    write(
        fb,
        (&mut fonts.body, 24, W, 350),
        &text,
        colour,
        Justify::Left,
    );
    let close: &[u8] = if form.done() { b"Close" } else { b"Cancel" };
    let plain = if form.busy() {
        (GREY, [210, 210, 195])
    } else {
        (SAND, INK)
    };
    button(
        fb,
        &mut fonts.bold,
        place(Hit::Cancel),
        close,
        plain.0,
        plain.1,
        Look::Rest,
    );
    let ready = !form.busy() && !form.done();
    let (colours, ink) = if ready {
        (LEAF, CREAM)
    } else {
        (GREY, [210, 210, 195])
    };
    button(
        fb,
        &mut fonts.play,
        place(Hit::Send),
        b"Send",
        colours,
        ink,
        Look::Rest,
    );
}

/// Shows the form until it is closed. `save` builds the zoo as it is saved, when Send is pressed
/// with the box ticked; `install` is the game folder, a folder to leave out of the texts. A form
/// that cannot open is a warning, and the game goes on. The form is a modal child of `parent`, the
/// game's window, and `redraw` draws the game again about ten times a second and when its window is
/// exposed. Gives whether the game must quit: a quit request came while the form was open.
pub fn show(
    video: &VideoSubsystem,
    pump: &mut EventPump,
    parent: &Window,
    redraw: &mut dyn FnMut(),
    save: &mut dyn FnMut() -> Option<Vec<u8>>,
    install: &Path,
) -> bool {
    run(video, pump, (parent, redraw), save, install).unwrap_or_else(|e| {
        crash::log(format_args!("rustyzoo: warning: no bug report form: {e}"));
        false
    })
}

/// Whether `event` ends the form, and then whether it asks the game to quit: a quit request, or the
/// close of the game's window (not of the form's, which `id` names, and which waits when `busy`).
fn ends(event: &Event, id: u32, busy: bool) -> Option<bool> {
    match event {
        Event::Quit { .. } => Some(true),
        Event::Window {
            window_id,
            win_event: WindowEvent::CloseRequested,
            ..
        } if *window_id != id => Some(true),
        Event::Window {
            win_event: WindowEvent::CloseRequested,
            ..
        } if !busy => Some(false),
        _ => None,
    }
}

fn run(
    video: &VideoSubsystem,
    pump: &mut EventPump,
    (parent, redraw): (&Window, &mut dyn FnMut()),
    save: &mut dyn FnMut() -> Option<Vec<u8>>,
    install: &Path,
) -> Result<bool, Box<dyn std::error::Error>> {
    // Sized for the display of the game window.
    let display = (parent.get_display().ok()).or_else(|| video.get_primary_display().ok());
    let tall = (display.and_then(|d| d.get_mode().ok())).is_some_and(|m| m.h >= 900);
    let scale = if tall { 2 } else { 1 };
    let size =
        crate::window::dialog_size_on(display.as_ref(), (W as u32 * scale, H as u32 * scale));
    let mut window = match modal::child(video, parent, "Report a bug", size) {
        Ok(window) => window,
        Err(e) => {
            crash::log(format_args!(
                "rustyzoo: warning: the bug report form is not modal: {e}"
            ));
            (video.window("Report a bug", size.0, size.1))
                .high_pixel_density()
                .build()?
        }
    };
    crate::window::set_icon(&mut window);
    let id = window.id();
    // SAFETY: the window is open and owned by the canvas below until the end of this function.
    unsafe { sdl3::sys::keyboard::SDL_StartTextInput(window.raw()) };
    let mut canvas = sdl3::render::create_renderer(window, None)?;
    let textures = canvas.texture_creator();
    let mut texture = textures.create_texture_streaming(PixelFormat::RGBA32, 1, 1)?;
    let mut fonts = Fonts::new();
    let mut picture = Framebuffer::new(1, 1);
    let mut form = Form::new();
    let sent: Arc<Mutex<Option<Result<String, String>>>> = Arc::new(Mutex::new(None));
    let install: PathBuf = install.to_path_buf();
    loop {
        if let Some(done) = sent.lock().ok().and_then(|mut slot| slot.take()) {
            form.status = match done {
                Ok(id) => Status::Sent(id),
                Err(why) => {
                    crash::log(format_args!(
                        "rustyzoo: warning: bug report not sent: {why}"
                    ));
                    Status::Failed(why)
                }
            };
        }
        let (pw, ph) = picture_size(canvas.output_size()?.0, H);
        if (picture.width, picture.height) != (pw, ph) {
            picture = Framebuffer::new(pw, ph);
            texture = textures.create_texture_streaming(PixelFormat::RGBA32, pw, ph)?;
            texture.set_scale_mode(ScaleMode::Nearest);
        }
        paint(&mut picture, &mut fonts, &form);
        texture.update(None, &picture.pixels, pw as usize * 4)?;
        canvas.copy(&texture, None, None)?;
        canvas.present();
        let Some(event) = pump.wait_event_timeout_ms(100) else {
            redraw();
            continue;
        };
        if matches!(&event, Event::Window { window_id, win_event: WindowEvent::Exposed, .. } if *window_id != id)
        {
            redraw();
        }
        if let Some(quit) = ends(&event, id, form.busy()) {
            return Ok(quit);
        }
        match event {
            Event::TextInput {
                window_id, text, ..
            } if window_id == id => form.type_text(&text),
            Event::KeyDown {
                window_id,
                scancode: Some(key),
                keymod,
                ..
            } if window_id == id => match key {
                Scancode::Escape if !form.busy() => return Ok(false),
                Scancode::Backspace => form.backspace(),
                Scancode::Return | Scancode::KpEnter => form.enter(),
                Scancode::Tab => form.tab(),
                Scancode::V
                    if keymod.intersects(
                        sdl3::keyboard::Mod::LCTRLMOD | sdl3::keyboard::Mod::RCTRLMOD,
                    ) =>
                {
                    if let Ok(pasted) = video.clipboard().clipboard_text() {
                        form.type_text(&pasted);
                    }
                }
                _ => {}
            },
            Event::MouseButtonDown {
                window_id,
                mouse_btn: MouseButton::Left,
                x,
                y,
                ..
            } if window_id == id => {
                let (w, h) = canvas.window().size();
                let at = |v: f32, size: u32, logical: i32| {
                    (v * logical as f32 / size.max(1) as f32) as i32
                };
                match form.click(at(x, w, W), at(y, h, H)) {
                    Some(Hit::Privacy) => {
                        if let Err(e) = sdl3::url::open_url(crash::POLICY) {
                            crash::log(format_args!(
                                "rustyzoo: warning: the privacy policy does not open: {e}"
                            ));
                        }
                    }
                    Some(Hit::Cancel) if !form.busy() => return Ok(false),
                    Some(Hit::Send) if !form.busy() && !form.done() => {
                        match form.report(&mut *save) {
                            Err(why) => form.status = Status::Fix(why),
                            Ok(report) => {
                                form.status = Status::Sending;
                                let (slot, install) = (Arc::clone(&sent), install.clone());
                                std::thread::spawn(move || {
                                    let result = bugreport::send(&report, &install);
                                    if let Ok(mut slot) = slot.lock() {
                                        *slot = Some(result);
                                    }
                                });
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
