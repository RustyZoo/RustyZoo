//! The typed characters of the game window, and the on-screen keyboard of the systems that have
//! one (Steam Deck, Big Picture): there, the keyboard shows only while a text field has the
//! focus. Elsewhere typing stays on, as the keys of the map view come as characters too.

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

/// Whether typing is on, and whether the system has an on-screen keyboard to keep out of the way.
pub(super) struct Typing {
    screen_keyboard: bool,
    on: bool,
}

impl Typing {
    /// Typing starts on in a game with an interface, unless the system has an on-screen keyboard:
    /// then a field has to ask for it.
    pub(super) fn new(window: &Window, interface: bool) -> Typing {
        // SAFETY: SDL is started (the window exists).
        let screen_keyboard = unsafe { SDL_HasScreenKeyboardSupport() };
        let on = interface && !screen_keyboard;
        if on {
            start_text_input(window);
        }
        Typing {
            screen_keyboard: screen_keyboard && interface,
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
