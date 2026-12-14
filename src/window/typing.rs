//! The typed characters of the game window, and the on-screen keyboard of the systems that have
//! one (Steam Deck, Big Picture): there, the keyboard shows only while a text field has the
//! focus, in the enhanced profile (the one that has the gamepads). Elsewhere typing stays on, as
//! the keys of the map view come as characters too.

use sdl3::sys::keyboard::{
    SDL_CAPITALIZE_NONE, SDL_HasScreenKeyboardSupport, SDL_PROP_TEXTINPUT_AUTOCORRECT_BOOLEAN,
    SDL_PROP_TEXTINPUT_CAPITALIZATION_NUMBER, SDL_PROP_TEXTINPUT_MULTILINE_BOOLEAN,
    SDL_PROP_TEXTINPUT_TYPE_NUMBER, SDL_StartTextInputWithProperties, SDL_StopTextInput,
    SDL_TEXTINPUT_TYPE_TEXT,
};
use sdl3::sys::properties::{
    SDL_CreateProperties, SDL_DestroyProperties, SDL_SetBooleanProperty, SDL_SetNumberProperty,
};
use sdl3::video::Window;

use rustyzoo::profile::Profile;

/// Starts text input in `window`: plain text on one line, no correction. A refusal is a warning.
pub(crate) fn start_text_input(window: &Window) {
    // SAFETY: the window is open for the whole call; the properties are made and freed here.
    let started = unsafe {
        let props = SDL_CreateProperties();
        SDL_SetNumberProperty(
            props,
            SDL_PROP_TEXTINPUT_TYPE_NUMBER,
            SDL_TEXTINPUT_TYPE_TEXT.0.into(),
        );
        SDL_SetNumberProperty(
            props,
            SDL_PROP_TEXTINPUT_CAPITALIZATION_NUMBER,
            SDL_CAPITALIZE_NONE.0.into(),
        );
        SDL_SetBooleanProperty(props, SDL_PROP_TEXTINPUT_AUTOCORRECT_BOOLEAN, false);
        SDL_SetBooleanProperty(props, SDL_PROP_TEXTINPUT_MULTILINE_BOOLEAN, false);
        let started = SDL_StartTextInputWithProperties(window.raw(), props);
        SDL_DestroyProperties(props);
        started
    };
    if !started {
        rustyzoo::logln!("rustyzoo: warning: no text input: {}", sdl3::get_error());
    }
}

/// Whether the on-screen keyboard is kept out of the way until a field asks for it: a system that
/// has one, a game with an interface, and the enhanced profile; the original profile has no
/// gamepad to replace the typed keys of its map view. On a touch screen (`touch`: iOS) it is on
/// demand in either profile: the map view is played with the fingers, and a keyboard that stays up
/// covers it.
fn keyboard_on_demand(
    screen_keyboard: bool,
    interface: bool,
    profile: Profile,
    touch: bool,
) -> bool {
    screen_keyboard && interface && (profile == Profile::Enhanced || touch)
}

/// Whether typing is on, and whether the system has an on-screen keyboard to keep out of the way.
pub(super) struct Typing {
    screen_keyboard: bool,
    on: bool,
}

impl Typing {
    /// Typing starts on in a game with an interface, unless the keyboard is on demand
    /// ([`keyboard_on_demand`]): then a field has to ask for it.
    pub(super) fn new(window: &Window, interface: bool, profile: Profile) -> Typing {
        // SAFETY: SDL is started (the window exists).
        let screen_keyboard = unsafe { SDL_HasScreenKeyboardSupport() };
        let screen_keyboard =
            keyboard_on_demand(screen_keyboard, interface, profile, cfg!(target_os = "ios"));
        let on = interface && !screen_keyboard;
        if on {
            start_text_input(window);
        }
        Typing {
            screen_keyboard,
            on,
        }
    }

    /// Shows the on-screen keyboard while a text field of the game has the focus, hides it after.
    pub(super) fn follow(&mut self, window: &Window, app: &mut rustyzoo::app::App) {
        let field = app.interface().is_some_and(|ui| ui.text_focus());
        if !self.screen_keyboard || field == self.on {
            return;
        }
        if field {
            start_text_input(window);
        } else {
            // SAFETY: the window is open.
            unsafe { SDL_StopTextInput(window.raw()) };
        }
        self.on = field;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_original_profile_keeps_typing_on() {
        for (keyboard, interface) in [(false, false), (false, true), (true, false), (true, true)] {
            assert!(!keyboard_on_demand(
                keyboard,
                interface,
                Profile::Faithful,
                false
            ));
        }
        // Only the enhanced profile with an interface on a system with a keyboard asks for it.
        assert!(keyboard_on_demand(true, true, Profile::Enhanced, false));
        assert!(!keyboard_on_demand(false, true, Profile::Enhanced, false));
        assert!(!keyboard_on_demand(true, false, Profile::Enhanced, false));
        // A touch screen asks for it in the original profile too, but only with a keyboard and
        // an interface.
        assert!(keyboard_on_demand(true, true, Profile::Faithful, true));
        assert!(!keyboard_on_demand(false, true, Profile::Faithful, true));
        assert!(!keyboard_on_demand(true, false, Profile::Faithful, true));
    }
}
