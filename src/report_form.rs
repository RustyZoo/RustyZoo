//! The bug report form (F8 in a game): a small window over the game, drawn like the launcher, with
//! what happened, an optional email and two boxes, the log and the save, unticked at first. It says
//! what will be sent, that the text may be published as a public GitHub issue (no personal data),
//! and where the privacy policy is; Send posts the report ([`bugreport`]). A report that went out
//! is thanked in a small dialog with the event id, and OK closes it and the form; one that failed
//! shows the error and stays open to try again. The words are the launcher's table, English or
//! French as the launcher picks. The form is a modal child of the game's window ([`modal`]); the
//! game waits while it is open, and is drawn again from time to time so that it does not look frozen.

#[cfg(not(target_os = "emscripten"))]
use std::path::{Path, PathBuf};
#[cfg(not(target_os = "emscripten"))]
use std::sync::{Arc, Mutex};

use rustyzoo::bugreport::{self, EMAIL_MAX, Report, SAVE_MAX, TEXT_MAX};
use rustyzoo::text::{Font, Justify, to_cp1252};
use rustyzoo::{Framebuffer, crash};
#[cfg(not(target_os = "emscripten"))]
use sdl3::EventPump;
use sdl3::VideoSubsystem;
use sdl3::event::{Event, WindowEvent};
use sdl3::keyboard::Scancode;
use sdl3::mouse::MouseButton;
use sdl3::pixels::PixelFormat;
use sdl3::render::{Canvas, ScaleMode, Texture, TextureCreator};
use sdl3::video::{Window, WindowContext};

use crate::launcher::text::{self, Tr};
use crate::launcher::{
    CREAM, FIELD, Face, Fonts, GRAIN, GREY, INK, LEAF, LINK, Look, NOTE, RED, Rgb, SAND, W, WOOD,
    bevel, button, checkbox, fit, icon, layout, line, write,
};

#[cfg(not(target_os = "emscripten"))]
mod modal;

const H: i32 = 414;

/// What the form says about what is sent, and the warning that a report can become public.
const NOTES: [&Tr; 4] = [
    &text::FORM_NOTE_1,
    &text::FORM_NOTE_2,
    &text::FORM_NOTE_3,
    &text::FORM_NOTE_4,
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
    /// The OK of the dialog that thanks the player, which is not one of [`PLACES`].
    Ok,
}

/// Where each clickable thing is: left, top, right, bottom, inclusive.
const PLACES: [(Hit, [i32; 4]); 7] = [
    (Hit::Text, [24, 84, W - 25, 176]),
    (Hit::Email, [24, 200, W - 25, 222]),
    (Hit::Log, [24, 232, W - 25, 248]),
    (Hit::Save, [24, 254, W - 25, 270]),
    (Hit::Privacy, [24, 322, 360, 338]),
    (Hit::Cancel, [24, 374, 124, 400]),
    (Hit::Send, [W - 145, 372, W - 25, 402]),
];

/// The height the trial's note takes from the top of the text field: two lines of the note font.
const TRIAL_ROOM: i32 = 24;

/// The dialog shown when the report went out, and its OK button.
const DIALOG: [i32; 4] = [50, 110, W - 51, 300];
const OK: [i32; 4] = [W / 2 - 50, 256, W / 2 + 50, 284];

fn place(hit: Hit) -> [i32; 4] {
    if hit == Hit::Ok {
        return OK;
    }
    PLACES.iter().find(|p| p.0 == hit).map_or([0; 4], |p| p.1)
}

fn hit(x: i32, y: i32) -> Option<Hit> {
    PLACES
        .iter()
        .find(|(_, [l, t, r, b])| (*l..=*r).contains(&x) && (*t..=*b).contains(&y))
        .map(|p| p.0)
}

/// The privacy policy page in the language of the form.
fn policy_url(french: bool) -> &'static str {
    if french {
        crash::POLICY_FR
    } else {
        crash::POLICY
    }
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
    /// The report went out, with this id: the dialog that thanks the player is shown.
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
    /// The log box is offered: the game printed warnings.
    has_log: bool,
    /// The save box is offered: a game is running, so a save can be built.
    has_save: bool,
    /// The game data is a free trial: a note above the text field says what it leaves out.
    trial: bool,
    /// The save was over [`SAVE_MAX`] at the last Send and is left out.
    save_left_out: bool,
    status: Status,
    /// The words are French.
    french: bool,
    /// Where the pointer is, in the form's own pixels.
    mouse: Option<(i32, i32)>,
    /// The button held down.
    down: Option<Hit>,
}

impl Form {
    fn new(french: bool) -> Form {
        Form {
            french,
            mouse: None,
            down: None,
            text: String::new(),
            email: String::new(),
            focus: Field::Text,
            log: false,
            save: false,
            has_log: true,
            has_save: true,
            trial: false,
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
        let hit = self.target(x, y);
        match hit {
            Some(Hit::Text) => self.focus = Field::Text,
            Some(Hit::Email) => self.focus = Field::Email,
            Some(Hit::Log) if !self.busy() => self.log = !self.log,
            Some(Hit::Save) if !self.busy() => self.save = !self.save,
            _ => {}
        }
        hit
    }

    /// Where the text field is: lower in a trial's form, under its note.
    fn text_area(&self) -> [i32; 4] {
        let [l, t, r, b] = place(Hit::Text);
        [l, if self.trial { t + TRIAL_ROOM } else { t }, r, b]
    }

    /// What a click at `(x, y)` lands on: only the OK while the dialog is shown.
    fn target(&self, x: i32, y: i32) -> Option<Hit> {
        if !self.done() {
            return hit(x, y).filter(|h| match h {
                Hit::Log => self.has_log,
                Hit::Save => self.has_save,
                Hit::Text => y >= self.text_area()[1],
                _ => true,
            });
        }
        let [l, t, r, b] = OK;
        ((l..=r).contains(&x) && (t..=b).contains(&y)).then_some(Hit::Ok)
    }

    /// How `hit` is drawn: lit under the pointer, pressed while held there; at rest when it cannot
    /// be used now or another button is held.
    fn look(&self, hit: Hit) -> Look {
        let over = self
            .mouse
            .is_some_and(|(x, y)| self.target(x, y) == Some(hit));
        match (over, self.down) {
            (false, _) => Look::Rest,
            (true, Some(d)) if d == hit => Look::Pressed,
            (true, None) => Look::Hover,
            _ => Look::Rest,
        }
    }

    /// The pointer moved to `at`, or left the window.
    fn moved(&mut self, at: Option<(i32, i32)>) {
        self.mouse = at;
    }

    /// The mouse button went down at `(x, y)`: gives what the click lands on, and a button of the
    /// form, or the dialog, is held until [`Form::release`].
    fn press(&mut self, x: i32, y: i32) -> Option<Hit> {
        self.mouse = Some((x, y));
        let hit = self.click(x, y);
        self.down = hit.filter(|h| matches!(h, Hit::Cancel | Hit::Send | Hit::Ok));
        hit
    }

    /// The mouse button went up at `(x, y)`: the button that was held, when the pointer is still
    /// on it.
    fn release(&mut self, x: i32, y: i32) -> Option<Hit> {
        self.mouse = Some((x, y));
        let held = self.down.take()?;
        (self.target(x, y) == Some(held)).then_some(held)
    }

    /// Send was pressed: the report to send, with the form shown as sending. Nothing while a
    /// report is on its way or went out; a form to fix says what to fix and sends nothing.
    fn send(&mut self, save: impl FnOnce() -> Option<Vec<u8>>) -> Option<Report> {
        if self.busy() || self.done() {
            return None;
        }
        match self.report(save) {
            Err(why) => self.status = Status::Fix(why),
            Ok(report) => {
                self.status = Status::Sending;
                return Some(report);
            }
        }
        None
    }

    /// The report was sent, or failed, with `result`.
    fn arrived(&mut self, result: Result<String, String>) {
        self.status = match result {
            Ok(id) => Status::Sent(id),
            Err(why) => Status::Failed(why),
        };
    }

    /// The report to send, or what to fix first. `save` builds the save of the zoo and is called
    /// only when the box is ticked; a save over [`SAVE_MAX`] is left out.
    fn report(&mut self, save: impl FnOnce() -> Option<Vec<u8>>) -> Result<Report, &'static str> {
        if self.text.trim().is_empty() {
            return Err(text::FORM_SAY.get(self.french));
        }
        if !bugreport::email_ok(&self.email) {
            return Err(text::FORM_BAD_EMAIL.get(self.french));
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
        &to_cp1252(text::FORM_TITLE.get(form.french)),
        CREAM,
        Justify::Left,
    );
    bevel(fb, [10, 58, W - 11, H - 50], SAND, 2);
    let label = |fb: &mut Framebuffer, fonts: &mut Fonts, y, tr: &Tr| {
        let bytes = to_cp1252(tr.get(form.french));
        write(fb, (&mut fonts.bold, 24, W, y), &bytes, INK, Justify::Left)
    };
    label(fb, fonts, 74, &text::FORM_WHAT);
    if form.trial {
        paint_trial(fb, fonts, form.french);
    }
    let area = form.text_area();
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
    label(fb, fonts, 190, &text::FORM_EMAIL);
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
    if form.has_log {
        checkbox(
            fb,
            fonts,
            place(Hit::Log),
            (&to_cp1252(text::FORM_LOG.get(form.french)), form.log, INK),
        );
    }
    if form.has_save {
        let save = text::FORM_SAVE.fill(form.french, &[&(SAVE_MAX >> 20).to_string()]);
        checkbox(
            fb,
            fonts,
            place(Hit::Save),
            (&to_cp1252(&save), form.save, INK),
        );
    }
    for (i, note) in NOTES.iter().enumerate() {
        let mid = 282 + 11 * i as i32;
        write(
            fb,
            (&mut fonts.note, 24, W, mid),
            &to_cp1252(note.get(form.french)),
            NOTE,
            Justify::Left,
        );
    }
    let link = place(Hit::Privacy);
    let policy = text::FORM_PRIVACY.fill(form.french, &[policy_url(form.french)]);
    write(
        fb,
        (&mut fonts.note, link[0], W, (link[1] + link[3]) / 2),
        &to_cp1252(&policy),
        LINK,
        Justify::Left,
    );
    let (shown, colour): (String, Rgb) = match &form.status {
        Status::Editing | Status::Sent(_) => (String::new(), INK),
        Status::Fix(why) => (why.to_string(), RED),
        Status::Sending => (text::FORM_SENDING.get(form.french).into(), LEAF[2]),
        Status::Failed(why) => (text::FORM_NOT_SENT.fill(form.french, &[why]), RED),
    };
    let shown = fit(&fonts.body, &shown, W - 48);
    write(
        fb,
        (&mut fonts.body, 24, W, 350),
        &shown,
        colour,
        Justify::Left,
    );
    let plain = if form.busy() {
        (GREY, [210, 210, 195], Look::Rest)
    } else {
        (SAND, INK, form.look(Hit::Cancel))
    };
    button(
        fb,
        &mut fonts.bold,
        place(Hit::Cancel),
        &to_cp1252(text::FORM_CANCEL.get(form.french)),
        plain.0,
        plain.1,
        plain.2,
    );
    let (colours, ink, look) = if form.busy() || form.done() {
        (GREY, [210, 210, 195], Look::Rest)
    } else {
        (LEAF, CREAM, form.look(Hit::Send))
    };
    let send = if form.busy() {
        &text::FORM_SENDING
    } else {
        &text::FORM_SEND
    };
    button(
        fb,
        &mut fonts.play,
        place(Hit::Send),
        &to_cp1252(send.get(form.french)),
        colours,
        ink,
        look,
    );
    if let Status::Sent(id) = &form.status {
        paint_sent(fb, fonts, form, id);
    }
}

/// The note of a trial's form, in the room above the text field.
fn paint_trial(fb: &mut Framebuffer, fonts: &mut Fonts, french: bool) {
    let words = text::FORM_TRIAL.get(french);
    for (i, line) in wrap(&fonts.note, words, W - 48).iter().take(2).enumerate() {
        let mid = 90 + 11 * i as i32;
        let bytes = to_cp1252(line);
        let at = (&mut fonts.note, 24, W, mid);
        write(fb, at, &bytes, INK, Justify::Left);
    }
}

/// The dialog that thanks the player over the form, dimmed: the report id, and that the save was
/// left out when it was too big.
fn paint_sent(fb: &mut Framebuffer, fonts: &mut Fonts, form: &Form, id: &str) {
    for px in fb.pixels.as_chunks_mut::<4>().0 {
        for c in &mut px[..3] {
            *c = (u16::from(*c) * 2 / 3) as u8;
        }
    }
    let fr = form.french;
    let [l, t, r, b] = DIALOG;
    bevel(fb, DIALOG, WOOD, 3);
    bevel(fb, [l + 8, t + 8, r - 8, b - 8], SAND, 2);
    let write_line = |fb: &mut Framebuffer, face: &mut Face, y: i32, bytes: &[u8], ink: Rgb| {
        write(fb, (face, l + 16, r - 16, y), bytes, ink, Justify::Center)
    };
    write_line(
        fb,
        &mut fonts.title,
        t + 36,
        &to_cp1252(text::SENT_TITLE.get(fr)),
        LEAF[2],
    );
    let mut y = t + 68;
    for line in wrap(&fonts.body, text::SENT_BODY.get(fr), r - l - 40) {
        write_line(fb, &mut fonts.body, y, &to_cp1252(&line), INK);
        y += 16;
    }
    let megabytes = (SAVE_MAX >> 20).to_string();
    let note = form
        .save_left_out
        .then(|| text::SENT_NO_SAVE.fill(fr, &[&megabytes]));
    let lines: Vec<String> = note
        .iter()
        .flat_map(|n| wrap(&fonts.body, n, r - l - 40))
        .collect();
    for line in lines {
        write_line(fb, &mut fonts.body, y, &to_cp1252(&line), INK);
        y += 16;
    }
    let sent_id = text::SENT_ID.fill(fr, &[id]);
    let sent_id = fit(&fonts.bold, &sent_id, r - l - 40);
    write_line(fb, &mut fonts.bold, y + 6, &sent_id, INK);
    button(
        fb,
        &mut fonts.bold,
        OK,
        &to_cp1252(text::OK_BUTTON.get(fr)),
        LEAF,
        CREAM,
        form.look(Hit::Ok),
    );
}

/// Shows the form until it is closed. `save` builds the zoo as it is saved, when Send is pressed
/// with the box ticked; none when no game runs (the launcher), and the save box is then not
/// offered, nor the log box when the game printed no warning yet; `install` is the game folder, a folder to leave out of the texts. A form
/// that cannot open is a warning, and the game goes on. The form is a modal child of `parent`, the
/// game's window, and `redraw` draws the game again about ten times a second and when its window is
/// exposed. Gives whether the game must quit: a quit request came while the form was open.
#[cfg(not(target_os = "emscripten"))]
pub fn show(
    video: &VideoSubsystem,
    pump: &mut EventPump,
    parent: &Window,
    redraw: &mut dyn FnMut(),
    save: Option<&mut dyn FnMut() -> Option<Vec<u8>>>,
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

#[cfg(not(target_os = "emscripten"))]
fn run(
    video: &VideoSubsystem,
    pump: &mut EventPump,
    (parent, redraw): (&Window, &mut dyn FnMut()),
    save: Option<&mut dyn FnMut() -> Option<Vec<u8>>>,
    install: &Path,
) -> Result<bool, Box<dyn std::error::Error>> {
    // Sized for the display of the game window.
    let display = (parent.get_display().ok()).or_else(|| video.get_primary_display().ok());
    let tall = (display.and_then(|d| d.get_mode().ok())).is_some_and(|m| m.h >= 900);
    let scale = if tall { 2 } else { 1 };
    let size =
        crate::window::dialog_size_on(display.as_ref(), (W as u32 * scale, H as u32 * scale));
    let french = bugreport::french(install);
    let title = text::FORM_TITLE.get(french);
    crate::window::landscape_only();
    let mut window = match modal::child(video, parent, title, size) {
        Ok(window) => window,
        Err(e) => {
            crash::log(format_args!(
                "rustyzoo: warning: the bug report form is not modal: {e}"
            ));
            (video.window(title, size.0, size.1))
                .high_pixel_density()
                .build()?
        }
    };
    crate::window::set_icon(&mut window);
    crate::window::start_text_input(&window);
    let mut canvas = sdl3::render::create_renderer(window, None)?;
    looped(video, pump, &mut canvas, redraw, save, (install, french))
}

/// Draws the form in `canvas`: the picture is made at the scale of the safe area of the window, in
/// `texture`, and centred in it (see [`layout`]). Gives where the picture went.
fn draw<'t>(
    canvas: &mut Canvas<Window>,
    textures: &'t TextureCreator<WindowContext>,
    (texture, picture): (&mut Texture<'t>, &mut Framebuffer),
    (fonts, form): (&mut Fonts, &Form),
) -> Result<layout::Layout, Box<dyn std::error::Error>> {
    let out = canvas.output_size()?;
    let area = crate::window::area_of(canvas.window(), out);
    let placed = layout::layout((area.0, area.1, area.2, area.3), H);
    let (pw, ph) = placed.picture;
    if (picture.width, picture.height) != (pw, ph) {
        *picture = Framebuffer::new(pw, ph);
        *texture = textures.create_texture_streaming(PixelFormat::RGBA32, pw, ph)?;
        texture.set_scale_mode(ScaleMode::Nearest);
    }
    paint(picture, fonts, form);
    texture.update(None, &picture.pixels, pw as usize * 4)?;
    layout::present(canvas, texture, &placed)?;
    Ok(placed)
}

/// Where the form's pixel under a point of the window is: the answer for `(x, y)` in points.
type Locate<'a> = &'a dyn Fn(f32, f32) -> (i32, i32);

/// The point `(x, y)` of the form's window (in points) in the form's own pixels, as it is drawn.
fn locate(
    canvas: &Canvas<Window>,
    placed: &layout::Layout,
) -> impl Fn(f32, f32) -> (i32, i32) + use<> {
    let sizes = (
        canvas.window().size(),
        canvas.output_size().unwrap_or((1, 1)),
    );
    let placed = *placed;
    move |x, y| placed.point((x, y), sizes, H)
}

/// The form's loop on `canvas`, over the window that the canvas draws in.
#[cfg(not(target_os = "emscripten"))]
fn looped(
    video: &VideoSubsystem,
    pump: &mut EventPump,
    canvas: &mut Canvas<Window>,
    redraw: &mut dyn FnMut(),
    mut save: Option<&mut dyn FnMut() -> Option<Vec<u8>>>,
    (install, french): (&Path, bool),
) -> Result<bool, Box<dyn std::error::Error>> {
    let id = canvas.window().id();
    let textures = canvas.texture_creator();
    let mut texture = textures.create_texture_streaming(PixelFormat::RGBA32, 1, 1)?;
    let mut fonts = Fonts::new();
    let mut picture = Framebuffer::new(1, 1);
    let mut form = Form::new(french);
    form.has_save = save.is_some();
    form.has_log = !crash::recent_log().is_empty();
    form.trial = bugreport::trial(install);
    let sent: Arc<Mutex<Option<Result<String, String>>>> = Arc::new(Mutex::new(None));
    let install: PathBuf = install.to_path_buf();
    loop {
        if let Some(done) = sent.lock().ok().and_then(|mut slot| slot.take()) {
            if let Err(why) = &done {
                crash::log(format_args!(
                    "rustyzoo: warning: bug report not sent: {why}"
                ));
            }
            form.arrived(done);
        }
        let placed = draw(
            canvas,
            &textures,
            (&mut texture, &mut picture),
            (&mut fonts, &form),
        )?;
        let Some(event) = pump.wait_event_timeout_ms(100) else {
            redraw();
            continue;
        };
        if matches!(&event, Event::Window { window_id, win_event: WindowEvent::Exposed, .. } if *window_id != id)
        {
            redraw();
        }
        match react(
            event,
            &mut form,
            (&paste(video), id, &locate(canvas, &placed)),
            &mut save,
        ) {
            Reaction::Go => {}
            Reaction::End(quit) => return Ok(quit),
            Reaction::Send(report) => {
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
}

/// The text of the clipboard, as `react` asks for it.
fn paste(video: &VideoSubsystem) -> impl Fn() -> Option<String> + '_ {
    || video.clipboard().clipboard_text().ok()
}

/// What an event did to the form.
enum Reaction {
    Go,
    /// The form is closed; whether the game must quit.
    End(bool),
    /// Send was pressed: the report to send.
    Send(Report),
}

/// The form's answer to `event`, in the form's window `id`; `at` tells the form's pixel under a point of the window.
fn react(
    event: Event,
    form: &mut Form,
    (paste, id, at): (&dyn Fn() -> Option<String>, u32, Locate),
    save: &mut Option<&mut dyn FnMut() -> Option<Vec<u8>>>,
) -> Reaction {
    if let Some(quit) = ends(&event, id, form.busy()) {
        return Reaction::End(quit);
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
            Scancode::Escape if !form.busy() => return Reaction::End(false),
            Scancode::Return | Scancode::KpEnter if form.done() => return Reaction::End(false),
            Scancode::Backspace => form.backspace(),
            Scancode::Return | Scancode::KpEnter => form.enter(),
            Scancode::Tab => form.tab(),
            Scancode::V
                if keymod
                    .intersects(sdl3::keyboard::Mod::LCTRLMOD | sdl3::keyboard::Mod::RCTRLMOD) =>
            {
                if let Some(pasted) = paste() {
                    form.type_text(&pasted);
                }
            }
            _ => {}
        },
        Event::MouseMotion {
            window_id, x, y, ..
        } if window_id == id => form.moved(Some(at(x, y))),
        Event::Window {
            window_id,
            win_event: WindowEvent::MouseLeave,
            ..
        } if window_id == id => form.moved(None),
        Event::MouseButtonDown {
            window_id,
            mouse_btn: MouseButton::Left,
            x,
            y,
            ..
        } if window_id == id => {
            let (x, y) = at(x, y);
            if form.press(x, y) == Some(Hit::Privacy)
                && let Err(e) = sdl3::url::open_url(policy_url(form.french))
            {
                crash::log(format_args!(
                    "rustyzoo: warning: the privacy policy does not open: {e}"
                ));
            }
        }
        Event::MouseButtonUp {
            window_id,
            mouse_btn: MouseButton::Left,
            x,
            y,
            ..
        } if window_id == id => {
            let (x, y) = at(x, y);
            match form.release(x, y) {
                Some(Hit::Cancel | Hit::Ok) if !form.busy() => return Reaction::End(false),
                Some(Hit::Send) => {
                    if let Some(report) = form.send(|| save.as_mut().and_then(|s| s())) {
                        return Reaction::Send(report);
                    }
                }
                _ => {}
            }
        }
        _ => {}
    }
    Reaction::Go
}

#[cfg(target_os = "emscripten")]
mod web;
#[cfg(target_os = "emscripten")]
pub use web::Open;

#[cfg(test)]
mod tests;
