//! The window and its renderer: the game size, the factor of the display scale, the lines that
//! tell how they came out.

use rustyzoo::app::Command;
use rustyzoo::config::Config;
use sdl3::pixels::{Color, PixelFormat};
use sdl3::render::{Canvas, FRect, ScaleMode, Texture};
use sdl3::surface::Surface;
use sdl3::video::{Window, WindowPos};

use super::fullscreen;
use super::size::{UiScale, clamp, game_size, ini_size, plan};
use crate::CliError;

/// An open window.
pub struct Screen {
    /// The enlarged picture that is smoothed to the window, kept while its size stays. It is
    /// declared before the canvas so that it is dropped first.
    big: Option<Texture<'static>>,
    pub canvas: Canvas<Window>,
    /// The game size, not the window's.
    pub size: (u32, u32),
    /// The interface scale, when the game follows the output (the enhanced profile): the picture
    /// is the game times the factor of this scale, not the largest that fits.
    pub ui: Option<UiScale>,
    /// The game is full screen (the camera's rules apply). It follows the last switch that the
    /// window accepted, and what the window reports on its own.
    pub fullscreen: bool,
    /// The window waits for a fit to the game size.
    fit: Fit,
    /// The full screen game uses the whole display, the notch strip included (`notchArea`, the
    /// enhanced profile): the interface keeps clear of the notch.
    pub notch: bool,
    /// Points kept black at the top of a full screen window that covers the notch when `notch` is
    /// off: the picture goes below it, as in a window the system keeps there.
    below: f32,
    /// The notch last sent to the game, in game pixels (the height 0 is none).
    sent: (i32, i32, i32),
    /// The picture cannot be smoothed: it was warned once, and the nearest copy is used from then on.
    no_smooth: bool,
}

/// When the window is fitted to the game size: at once in a window, and when a full screen is
/// left if the game was resized in it.
#[derive(Default)]
struct Fit {
    waiting: bool,
}

impl Fit {
    /// The game was resized: whether to fit the window now.
    fn resized(&mut self, fullscreen: bool) -> bool {
        self.waiting |= fullscreen;
        !fullscreen
    }

    /// Whether the window is due a fit: it was waiting and is not in full screen any more.
    fn due(&mut self, fullscreen: bool) -> bool {
        !fullscreen && std::mem::take(&mut self.waiting)
    }
}

impl Screen {
    /// Copies the game picture to the window, centred on black, as large as it can be at its
    /// aspect ratio (see [`fullscreen::fit`]). It is enlarged by the whole factor with the nearest
    /// pixel, then smoothed to the rectangle if that is not a whole factor ("sharp bilinear");
    /// at the size the window opens with, it fills the window.
    pub fn copy(&mut self, texture: &Texture) -> Result<(), CliError> {
        let out = self.canvas.output_size()?;
        let (x, y, w, h) = self.rect(out);
        let area = self.area(out).0;
        // At the interface scale a fractional factor is enlarged to the next whole one first.
        let k = match self.scale(out) {
            Some(s) => (s.ceil() as u32).max(1),
            None => fullscreen::whole(area, self.size),
        };
        self.canvas.set_draw_color(Color::RGB(0, 0, 0));
        self.canvas.clear();
        let to = FRect::new(x, y, w, h);
        let exact = (w, h) == ((self.size.0 * k) as f32, (self.size.1 * k) as f32);
        if k > 0 && !exact && !self.no_smooth {
            match self.smooth(texture, k, to) {
                Ok(()) => return Ok(()),
                Err(e) => {
                    self.no_smooth = true;
                    self.big = None;
                    rustyzoo::logln!("rustyzoo: cannot smooth the picture: {e}");
                }
            }
        }
        Ok(self.canvas.copy(texture, None, to)?)
    }

    /// The interface scale on an output of `out` pixels, when the picture is placed by it.
    fn scale(&self, out: (u32, u32)) -> Option<f32> {
        let area = self.area(out).0;
        let s = self.ui?.factor(area);
        fullscreen::scaled(area, self.size, s).map(|_| s)
    }

    /// The part of an output of `out` pixels the picture may use: below the `below` strip at the
    /// top, and the height of that strip in pixels.
    fn area(&self, out: (u32, u32)) -> ((u32, u32), f32) {
        let top = fullscreen::strip_pixels(self.below, self.canvas.window().size().1, out.1);
        ((out.0, out.1 - top), top as f32)
    }

    /// The size of a pixel of the game on the screen, in points of the window (to a hundredth):
    /// the interface scale or the whole factor, or what the fit gives in a full screen, over the
    /// pixel density. The cursor of the system is sized in points. 1 if the output is unknown.
    pub fn draw_scale(&self) -> f32 {
        let Ok(out) = self.canvas.output_size() else {
            return 1.0;
        };
        let w = self.rect(out).2 / self.size.0.max(1) as f32;
        (in_points(w, self.canvas.window().pixel_density()) * 100.0).round() / 100.0
    }

    /// Where the picture goes on an output of `out` pixels.
    fn rect(&self, out: (u32, u32)) -> (f32, f32, f32, f32) {
        let (area, top) = self.area(out);
        let (x, y, w, h) = match self.scale(out) {
            Some(s) => fullscreen::scaled(area, self.size, s),
            None => None,
        }
        .unwrap_or_else(|| fullscreen::fit(area, self.size));
        (x, y + top, w, h)
    }

    /// Enlarges the game picture `k` times with the nearest pixel into the kept texture (made
    /// again when its size changes), and copies that to `to` with a linear filter.
    fn smooth(&mut self, texture: &Texture, k: u32, to: FRect) -> Result<(), String> {
        let want = (self.size.0 * k, self.size.1 * k);
        if self.big.as_ref().map(|b| (b.width(), b.height())) != Some(want) {
            self.big = None;
            let creator = self.canvas.texture_creator();
            let mut big = creator
                .create_texture_target(PixelFormat::RGBA32, want.0, want.1)
                .map_err(|e| e.to_string())?;
            big.set_scale_mode(ScaleMode::Linear);
            // SAFETY: the lifetime only ties a texture to its creator, which is a handle to this
            // canvas's renderer; the texture is a field of `Screen` declared before the canvas, so
            // it is destroyed while the renderer lives, and it is never handed out.
            self.big = Some(unsafe { std::mem::transmute::<Texture<'_>, Texture<'static>>(big) });
        }
        let big = self.big.as_mut().ok_or("no texture")?;
        let mut copied = Ok(());
        self.canvas
            .with_texture_canvas(big, |c| copied = c.copy(texture, None, None))
            .map_err(|e| e.to_string())?;
        copied.map_err(|e| e.to_string())?;
        self.canvas.copy(big, None, to).map_err(|e| e.to_string())
    }

    /// Asks the window to go to full screen or back; whether it was done. If it cannot, it
    /// stays as it is.
    pub fn request(&mut self, on: bool) -> bool {
        let done = self.canvas.window_mut().set_fullscreen(on);
        if let Err(e) = &done {
            rustyzoo::logln!(
                "rustyzoo: cannot switch to {}: {e}",
                if on { "full screen" } else { "a window" }
            );
        }
        if done.is_ok() {
            self.grab(on);
        }
        done.is_ok()
    }

    /// Keeps the pointer in the window in full screen, so that it stops at the edge of the display
    /// (edge scrolling) instead of going on to a second display; it is let go out of full screen.
    /// A refusal only warns.
    pub fn grab(&mut self, on: bool) {
        if !self.canvas.window_mut().set_mouse_grab(on) && on {
            rustyzoo::logln!("rustyzoo: warning: the pointer cannot be kept in the window");
        }
    }

    /// Gives the game another size (16.9 point 2): the window takes the new size times the factor
    /// of the display and is centred on the primary screen. In full screen the picture is scaled
    /// to the display, so only the size changes, and the window is fitted when it is left
    /// ([`Screen::refit`]). Whether it was done; a failure warns and changes nothing.
    pub fn resize(&mut self, video: &sdl3::VideoSubsystem, size: (u32, u32)) -> bool {
        if size == self.size {
            return false;
        }
        if self.fit.resized(self.fullscreen)
            && let Err(e) = self.fit_window(video, size)
        {
            rustyzoo::logln!("rustyzoo: cannot resize to {}x{}: {e}", size.0, size.1);
            return false;
        }
        self.size = size;
        true
    }

    /// Fits the window to the game size once the window is back from a full screen in which the
    /// game was resized. A failure warns.
    pub fn refit(&mut self, video: &sdl3::VideoSubsystem) {
        if self.fit.due(self.fullscreen)
            && let Err(e) = self.fit_window(video, self.size)
        {
            rustyzoo::logln!("rustyzoo: cannot fit the window: {e}");
        }
    }

    fn fit_window(
        &mut self,
        video: &sdl3::VideoSubsystem,
        size: (u32, u32),
    ) -> Result<(), Box<dyn std::error::Error>> {
        let usable = video.get_primary_display()?.get_usable_bounds()?;
        let window = self.canvas.window_mut();
        let (_, want) = plan(
            size,
            window.display_scale(),
            window.pixel_density(),
            (usable.width(), usable.height()),
        );
        window.set_size(want.0, want.1)?;
        window.set_position(WindowPos::Centered, WindowPos::Centered);
        window.sync();
        Ok(())
    }

    /// The notch of the display when the full screen window covers it.
    fn notch_strip(&self) -> Option<(f32, f32, f32)> {
        let window = self.canvas.window();
        self.fullscreen
            .then(|| super::notch::strip(window.position().0, window.size().1))?
    }

    /// Keeps the picture below the band that the full screen window of a bundle covers (it is
    /// told there is no notch): when `notch` is off, or when the notch cannot be told. The other
    /// windows are kept below it by the system.
    pub fn below_notch(&mut self) {
        let window = self.canvas.window();
        let band = self
            .fullscreen
            .then(|| super::notch::band(window.position().0, window.size().1))
            .flatten();
        if self.fullscreen { eprintln!("DBG band {:?} pos {:?} size {:?} bundled {}", band, window.position(), window.size(), super::notch::bundled()); }
        let known = self.notch && self.notch_strip().is_some();
        self.below = if known { 0.0 } else { band.unwrap_or(0.0) };
    }

    /// The `notch` command when the part of the picture that the notch hides has changed since
    /// the last one: none unless `notch` is on, and the height 0 out of full screen, when the
    /// window stops below the notch and on a display with no notch (or a system that does not say).
    pub fn notch_command(&mut self) -> Option<Command> {
        if !self.notch {
            return None;
        }
        let want = match (self.notch_strip(), self.canvas.output_size()) {
            (Some(s), Ok(out)) => fullscreen::notch(
                s,
                self.canvas.window().size(),
                out,
                self.rect(out),
                self.size,
            ),
            _ => None,
        }
        .unwrap_or((0, 0, 0));
        (want != std::mem::replace(&mut self.sent, want))
            .then_some(Command::Notch(want.0, want.1, want.2))
    }

    /// The pixel of the game under the cursor at `at`, in points of the window.
    pub fn pointer(&self, at: (f32, f32)) -> Result<(i32, i32), CliError> {
        let out = self.canvas.output_size()?;
        Ok(fullscreen::pointer(
            at,
            self.canvas.window().size(),
            out,
            self.rect(out),
            self.size,
        ))
    }
}

/// A factor in output pixels as a factor in points of a window of pixel density `density`; a
/// density that is not a positive number counts as 1.
fn in_points(factor: f32, density: f32) -> f32 {
    let density = if density.is_finite() && density > 0.0 {
        density
    } else {
        1.0
    };
    factor / density
}

/// The desktop of the primary display: width, height and bits per pixel (ui layout 16.3).
pub fn desktop(video: &sdl3::VideoSubsystem) -> Option<rustyzoo::app::Display> {
    let mode = video.get_primary_display().ok()?.get_mode().ok()?;
    Some((mode.w, mode.h, i32::from(mode.format.bits_per_pixel())))
}

/// Opens the window for the game size `size` (the ini file's, cut to the display, when `None`).
/// When the game follows the window (the enhanced profile, `ui` is its interface scale), the window
/// has that size in pixels whatever the display scale: the game takes the size of the output
/// divided by the scale, not the other way round.
pub fn open(
    video: &sdl3::VideoSubsystem,
    ini: &Config,
    size: Option<(u32, u32)>,
    ui: Option<UiScale>,
) -> Result<Screen, CliError> {
    let display = video.get_primary_display()?;
    let usable = display.get_usable_bounds()?;
    let usable = (usable.width(), usable.height());
    // The scale of the display, before there is a window: its content scale and pixel density.
    let density = display.get_mode().map_or(1.0, |m| m.pixel_density);
    let scale = display.get_content_scale().unwrap_or(1.0) * density;
    let follows = ui.is_some();
    let scale = if follows { 1.0 } else { scale };
    // `--size` is not cut, but the factor still gives way when the window does not fit.
    let size = size.unwrap_or_else(|| {
        let pixels = |n: u32| (n as f32 * density) as u32;
        clamp(ini_size(ini), (pixels(usable.0), pixels(usable.1)))
    });
    let (k, want) = plan(size, scale, density, usable);
    let mut window = video
        .window("RustyZoo", want.0, want.1)
        .high_pixel_density()
        // The maximise button, which goes to full screen, needs a resizable window.
        .resizable()
        .build()?;
    set_icon(&mut window);
    // The game keeps its size; the window may come out another size.
    let points = window.size();
    let pixels = window.size_in_pixels();
    let (scale, density) = (window.display_scale(), window.pixel_density());
    let canvas = sdl3::render::create_renderer(window, None)?;
    let output = canvas.output_size()?;
    // The game follows the window from the start: its size is in the log header.
    let size = ui.map_or(size, |ui| game_size(output, ui));
    println!("game {}x{} factor {k}", size.0, size.1);
    println!(
        "window {}x{} pixels {}x{} output {}x{}",
        points.0, points.1, pixels.0, pixels.1, output.0, output.1
    );
    println!("display scale {scale} pixel density {density}");
    if output != pixels {
        return Err(
            format!("the output is {output:?} but the window has {pixels:?} pixels").into(),
        );
    }
    // At a fractional scale the window may have an odd pixel more, left as a border.
    if !follows && fullscreen::whole(pixels, size) != k {
        rustyzoo::logln!("rustyzoo: the window has {pixels:?} pixels, not the game size times {k}");
    }
    Ok(Screen {
        big: None,
        canvas,
        size,
        ui,
        fullscreen: false,
        fit: Fit::default(),
        notch: false,
        below: 0.0,
        sent: (0, 0, 0),
        no_smooth: false,
    })
}

/// The application icon, the native 32 pixel drawing (packaging/icon).
const ICON: &[u8] = include_bytes!("../../packaging/icon/png/rustyzoo-32.png");

/// The 32 by 32 RGBA pixels of the icon.
pub(crate) fn icon_pixels() -> Result<(u32, Vec<u8>), png::DecodingError> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(ICON)).read_info()?;
    let mut pixels = vec![0; reader.output_buffer_size().unwrap_or(0)];
    let info = reader.next_frame(&mut pixels)?;
    pixels.truncate(info.buffer_size());
    Ok((info.width, pixels))
}

/// Gives the window the application icon; a failure only prints a warning.
pub(crate) fn set_icon(window: &mut Window) {
    let made = icon_pixels()
        .map_err(|e| e.to_string())
        .and_then(|(side, mut rgba)| {
            let surface = Surface::from_data(&mut rgba, side, side, side * 4, PixelFormat::RGBA32)
                .map_err(|e| e.to_string())?;
            window.set_icon(surface);
            Ok(())
        });
    if let Err(e) = made {
        rustyzoo::logln!("rustyzoo: warning: window icon: {e}");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_cursor_factor_is_in_points_of_the_window() {
        for (factor, density, want) in [
            (2.0, 1.0, 2.0),
            (2.0, 2.0, 1.0),
            (2.75, 2.0, 1.375),
            (1.75, 1.0, 1.75),
            (2.0, 0.0, 2.0),
            (2.0, -1.0, 2.0),
            (2.0, f32::NAN, 2.0),
            (2.0, f32::INFINITY, 2.0),
        ] {
            assert_eq!(
                super::in_points(factor, density),
                want,
                "{factor} {density}"
            );
        }
    }

    use super::*;

    /// The embedded icon is a 32 by 32 picture with a clear corner and a drawn centre.
    #[test]
    fn the_icon_decodes_to_32_square_rgba() {
        let (side, pixels) = icon_pixels().unwrap();
        assert_eq!((side, pixels.len()), (32, 32 * 32 * 4));
        assert_eq!(pixels[3], 0, "corner is transparent");
        assert_eq!(pixels[(16 * 32 + 16) * 4 + 3], 255, "centre is drawn");
    }

    /// A game resized in full screen sizes the window for the way back (16.9 point 2): nothing
    /// at the resize, one fit when the window is back, none after.
    #[test]
    fn a_resize_in_full_screen_fits_the_window_when_it_is_left() {
        let mut fit = Fit::default();
        assert!(!fit.resized(true), "no window to size in full screen");
        assert!(!fit.due(true), "still full screen");
        assert!(fit.due(false), "back in a window");
        assert!(!fit.due(false), "once");
        assert!(
            fit.resized(false) && !fit.due(false),
            "in a window: at once"
        );
    }
}
