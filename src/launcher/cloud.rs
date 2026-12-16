//! The iCloud line of the launcher, on iOS: on, or off and why (see [`crate::icloud`]).

use rustyzoo::Framebuffer;
use rustyzoo::text::{Justify, to_cp1252};

use super::{Fonts, INK, W, text, write};
use crate::icloud::{self, Icloud, Why};

/// The words of `state`; none off iOS.
fn words(state: &Icloud) -> Option<&'static text::Tr> {
    match state {
        Icloud::Ready(_) => Some(&text::ICLOUD_ON),
        Icloud::Off(Why::Platform) => None,
        Icloud::Off(Why::Checking) => Some(&text::ICLOUD_CHECKING),
        Icloud::Off(Why::NoAccount) => Some(&text::ICLOUD_NO_ACCOUNT),
        Icloud::Off(Why::NoContainer) => Some(&text::ICLOUD_NO_CONTAINER),
    }
}

/// Draws the line of the state now, on the row of the folder's title, at its right end.
pub(super) fn paint(fb: &mut Framebuffer, fonts: &mut Fonts, french: bool) {
    let Some(words) = words(&icloud::status()) else {
        return;
    };
    let at = (&mut fonts.body, 24, W - 24, 74);
    write(fb, at, &to_cp1252(words.get(french)), INK, Justify::Right);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_state_has_its_line_right_of_the_title_and_none_off_ios() {
        assert!(words(&Icloud::Off(Why::Platform)).is_none());
        let fonts = Fonts::new();
        for state in [
            Icloud::Ready("/c".into()),
            Icloud::Off(Why::Checking),
            Icloud::Off(Why::NoAccount),
            Icloud::Off(Why::NoContainer),
        ] {
            for french in [false, true] {
                let line = words(&state).unwrap().get(french);
                assert!(line.starts_with("iCloud"), "{state:?}");
                let title = fonts.bold.width(&to_cp1252(text::GAME_FOLDER.get(french)));
                let width = fonts.body.width(&to_cp1252(line));
                assert!(24 + title + 16 <= W - 24 - width, "{line}");
            }
        }
    }
}
