//! Platform-free core of RustyZoo. It draws into memory; the shell in `main.rs` presents it.

pub mod anim;
pub mod animal;
pub mod app;
pub mod autosave;
pub mod avail;
pub mod award;
pub mod behaviour;
pub mod bitmap;
pub mod bookmark;
pub mod bugreport;
pub mod build;
pub mod building;
pub mod camera;
pub mod changelog;
pub mod cheat;
pub mod config;
pub mod crash;
pub mod cursor;
pub mod entity;
pub mod exhibit;
#[cfg(test)]
mod fixtures;
mod flight;
pub mod framelog;
pub mod goal;
pub mod ground;
pub mod guest;
pub mod install;
pub mod intro;
pub mod lists;
pub mod logfile;
pub mod marketing;
pub mod mcp;
pub mod menu;
mod minimap;
pub mod modcheck;
pub mod modfiles;
pub mod mods;
pub mod money;
pub mod month;
pub mod movie;
pub mod music;
pub mod panel;
pub mod path;
pub mod pe;
pub mod place;
pub mod profile;
pub mod render;
pub mod research;
pub mod rubble;
pub mod savesync;
pub mod scenario;
pub mod show;
pub mod sim;
mod snapshot;
mod soundscape;
pub mod sprite;
pub mod staff;
pub mod startup;
pub mod stats;
pub mod status;
// The web build has no sockets and no random numbers.
#[cfg(not(target_os = "emscripten"))]
pub mod stream;
pub mod streamer;
pub mod strings;
pub mod terrain;
pub mod text;
pub mod tga;
pub mod timing;
pub mod touch;
pub mod trials;
pub mod ui;
pub mod unit;
pub mod update;
pub mod userdir;
pub mod usertext;
pub mod vfs;
pub mod world;
pub mod zoo;
pub mod zoom;

/// The result of one operation of the original's 24-bit floating point unit: rounded to `f32`
/// (nearest, ties to even) and kept in `f64` (main loop 5.4).
pub(crate) fn single(x: f64) -> f64 {
    f64::from(x as f32)
}

/// An RGBA8 image: four bytes per pixel in the order R, G, B, A, rows from top to bottom.
#[derive(Clone)]
pub struct Framebuffer {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Framebuffer {
    /// A transparent black framebuffer.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; width as usize * height as usize * 4],
        }
    }

    /// Sets every pixel to `rgba`.
    pub fn fill(&mut self, rgba: [u8; 4]) {
        self.pixels.as_chunks_mut::<4>().0.fill(rgba);
    }

    /// Fills the framebuffer with an opaque gradient: red grows to the right,
    /// green grows downwards, blue is constant.
    pub fn fill_test_pattern(&mut self) {
        let (w, h) = (self.width as usize, self.height as usize);
        let (pixels, _) = self.pixels.as_chunks_mut::<4>();
        for (i, px) in pixels.iter_mut().enumerate() {
            let (x, y) = (i % w, i / w);
            *px = [(x * 256 / w) as u8, (y * 256 / h) as u8, 128, 255];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Framebuffer;

    #[test]
    fn test_pattern_is_a_gradient() {
        let mut fb = Framebuffer::new(4, 2);
        fb.fill_test_pattern();
        assert_eq!(fb.pixels.len(), 4 * 2 * 4);
        assert_eq!(&fb.pixels[..4], [0, 0, 128, 255], "top left");
        assert_eq!(&fb.pixels[28..], [192, 128, 128, 255], "bottom right");
    }
}
