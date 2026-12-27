//! The form on the web page's one canvas, a turn at a time: the page cannot be blocked, so the
//! game calls [`Open::turn`] from its own turns while the form is open. The game is not drawn
//! under it; it draws itself once the form is closed. The report goes out through the browser's
//! `fetch`, and the form looks for the answer at each turn.

use std::path::{Path, PathBuf};

use rustyzoo::bugreport::{self, Report};
use rustyzoo::crash;
use rustyzoo::crash::Posting;
use sdl3::pixels::PixelFormat;
use sdl3::render::{Canvas, Texture, TextureCreator};
use sdl3::video::{Window, WindowContext};
use sdl3::{EventPump, VideoSubsystem};

use super::{Form, Reaction, draw, locate, paste, react};
use crate::launcher::Fonts;
use rustyzoo::Framebuffer;

/// The form that is open.
pub struct Open {
    id: u32,
    // The texture is of the creator, which is kept for the life of the page (an F8 each).
    texture: Texture<'static>,
    textures: &'static TextureCreator<WindowContext>,
    picture: Framebuffer,
    fonts: Fonts,
    form: Form,
    install: PathBuf,
    /// The report that goes out: the event id, and the answer to wait for.
    posting: Option<(String, Posting)>,
}

impl Open {
    pub fn new(
        _: &VideoSubsystem,
        canvas: &mut Canvas<Window>,
        install: &Path,
    ) -> Result<Open, Box<dyn std::error::Error>> {
        crate::window::start_text_input(canvas.window());
        let textures: &'static _ = Box::leak(Box::new(canvas.texture_creator()));
        let mut form = Form::new(bugreport::french(install));
        form.has_save = true;
        form.trial = bugreport::trial(install);
        form.has_log = !crash::recent_log().is_empty();
        Ok(Open {
            id: canvas.window().id(),
            texture: textures.create_texture_streaming(PixelFormat::RGBA32, 1, 1)?,
            textures,
            picture: Framebuffer::new(1, 1),
            fonts: Fonts::new(),
            form,
            install: install.to_path_buf(),
            posting: None,
        })
    }

    /// One turn: the answer of the server if it came, the form drawn, the events taken. Gives
    /// whether the game must quit once the form is closed, and none while it is open.
    pub fn turn(
        &mut self,
        video: &VideoSubsystem,
        pump: &mut EventPump,
        canvas: &mut Canvas<Window>,
        save: &mut dyn FnMut() -> Option<Vec<u8>>,
    ) -> Option<bool> {
        if let Some((id, posting)) = &mut self.posting
            && let Some(done) = posting.poll()
        {
            let done = done.map(|()| std::mem::take(id));
            if let Err(why) = &done {
                crash::log(format_args!(
                    "rustyzoo: warning: bug report not sent: {why}"
                ));
            }
            self.posting = None;
            self.form.arrived(done);
        }
        let placed = draw(
            canvas,
            self.textures,
            (&mut self.texture, &mut self.picture),
            (&mut self.fonts, &self.form),
        );
        let placed = match placed {
            Ok(placed) => placed,
            Err(e) => {
                crash::log(format_args!("rustyzoo: warning: no bug report form: {e}"));
                return Some(self.close(canvas, false));
            }
        };
        let mut save = Some(save);
        while let Some(event) = pump.poll_event() {
            let at = locate(canvas, &placed);
            match react(
                event,
                &mut self.form,
                (&paste(video), self.id, &at),
                &mut save,
            ) {
                Reaction::Go => {}
                Reaction::End(quit) => return Some(self.close(canvas, quit)),
                Reaction::Send(report) => self.send(&report),
            }
        }
        None
    }

    fn send(&mut self, report: &Report) {
        match bugreport::start(report, &self.install) {
            Ok(posting) => self.posting = Some(posting),
            Err(why) => {
                crash::log(format_args!(
                    "rustyzoo: warning: bug report not sent: {why}"
                ));
                self.form.arrived(Err(why));
            }
        }
    }

    fn close(&mut self, canvas: &Canvas<Window>, quit: bool) -> bool {
        // SAFETY: the window is open and outlives the call.
        unsafe { sdl3::sys::keyboard::SDL_StopTextInput(canvas.window().raw()) };
        quit
    }
}
