//! The mouse cursor of the window: the original's, read from the install at the first time it is
//! shown, else the system's arrow. A cursor that cannot be made only warns.

use std::collections::HashMap;
use std::path::Path;

use rustyzoo::cursor;
use sdl3::mouse::{Cursor, SystemCursor};
use sdl3::pixels::PixelFormat;
use sdl3::surface::Surface;

pub struct Cursors<'a> {
    install: &'a Path,
    /// The pixels read from the install, once per cursor.
    read: HashMap<u32, Option<cursor::Cursor>>,
    /// The cursors of the window at `factor`, the size of a pixel of the picture.
    made: HashMap<u32, Option<Cursor>>,
    shown: Option<u32>,
    factor: f32,
}

impl<'a> Cursors<'a> {
    pub fn new(install: &'a Path) -> Self {
        Cursors {
            install,
            read: HashMap::new(),
            made: HashMap::new(),
            shown: None,
            factor: 1.0,
        }
    }

    /// Shows cursor `base` (the alternate one if `alternate`) for a picture drawn at `factor`
    /// times the game.
    pub fn show_at(&mut self, base: u32, alternate: bool, factor: f32) {
        self.set_factor(factor);
        self.show(cursor::number(base, alternate));
    }

    /// The cursors are made again at the size of a picture drawn at `factor` times the game, and
    /// the next [`show`](Self::show) sets the one in use. Nothing changes when it is the same.
    fn set_factor(&mut self, factor: f32) {
        if factor != self.factor {
            self.factor = factor;
            self.made.clear();
            self.shown = None;
        }
    }

    /// Shows cursor `number` (with the 50 of the alternate set added), if it is not shown yet.
    pub fn show(&mut self, number: u32) {
        if self.shown.replace(number) == Some(number) {
            return;
        }
        let (install, factor) = (self.install, self.factor);
        let read = self.read.entry(number).or_insert_with(|| {
            let read = cursor::load(install, number);
            if read.is_none() {
                rustyzoo::logln!(
                    "rustyzoo: warning: no cursor {number} in the install, the arrow is used"
                );
            }
            read
        });
        if let Some(cursor) = self
            .made
            .entry(number)
            .or_insert_with(|| make(number, read.as_ref(), factor))
        {
            cursor.set();
        }
    }
}

fn make(number: u32, read: Option<&cursor::Cursor>, factor: f32) -> Option<Cursor> {
    let made = read.map(|c| {
        let mut c = c.scaled(factor);
        let surface = Surface::from_data(
            &mut c.rgba,
            c.width,
            c.height,
            c.width * 4,
            PixelFormat::RGBA32,
        )?;
        Cursor::from_surface(surface, c.hot.0 as i32, c.hot.1 as i32)
    });
    match made {
        Some(Ok(cursor)) => return Some(cursor),
        Some(Err(e)) => rustyzoo::logln!("rustyzoo: warning: cursor {number}: {e}"),
        None => {}
    }
    match Cursor::from_system(SystemCursor::Arrow) {
        Ok(cursor) => Some(cursor),
        Err(e) => {
            rustyzoo::logln!("rustyzoo: warning: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cursors_are_made_again_only_when_the_factor_changes() {
        let mut cursors = Cursors::new(Path::new(""));
        cursors.made.insert(209, None);
        cursors.shown = Some(209);
        cursors.set_factor(1.0);
        assert_eq!((cursors.made.len(), cursors.shown), (1, Some(209)));
        for factor in [2.0, 1.75, 2.75] {
            cursors.made.insert(209, None);
            cursors.shown = Some(209);
            cursors.set_factor(factor);
            assert_eq!((cursors.made.len(), cursors.shown), (0, None), "{factor}");
            cursors.made.insert(209, None);
            cursors.set_factor(factor);
            assert_eq!(cursors.made.len(), 1, "{factor} again");
        }
    }
}
