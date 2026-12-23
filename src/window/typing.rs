//! The typed characters of the game window, and the on-screen keyboard of the systems that have
//! one (Steam Deck, Big Picture): there, the keyboard shows only while a text field has the
//! focus, in the enhanced profile (the one that has the gamepads). Elsewhere typing stays on, as
//! the keys of the map view come as characters too.

use sdl3::sys::keyboard::{
    SDL_CAPITALIZE_NONE, SDL_HasScreenKeyboardSupport, SDL_PROP_TEXTINPUT_AUTOCORRECT_BOOLEAN,
    SDL_PROP_TEXTINPUT_CAPITALIZATION_NUMBER, SDL_PROP_TEXTINPUT_MULTILINE_BOOLEAN,
    SDL_PROP_TEXTINPUT_TYPE_NUMBER, SDL_SetTextInputArea, SDL_StartTextInputWithProperties,
    SDL_StopTextInput, SDL_TEXTINPUT_TYPE_TEXT,
};
use sdl3::sys::properties::{
    SDL_CreateProperties, SDL_DestroyProperties, SDL_SetBooleanProperty, SDL_SetNumberProperty,
};
use sdl3::sys::rect::SDL_Rect;
use sdl3::video::Window;

use rustyzoo::profile::Profile;

use super::screen::Screen;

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
    /// The player hid the keyboard with its own key while the field kept the focus: it comes back
    /// on the next tap.
    hidden: bool,
    /// The text input area last given to SDL, in points of the window.
    area: Option<Rect>,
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
            hidden: false,
            area: None,
        }
    }

    /// Shows the on-screen keyboard while a text field of the game has the focus, hides it after.
    /// On iOS the system lifts the picture by what the keyboard covers of the text input area:
    /// that area is the dialog of the field, so all of it stays in view.
    /// `closed`: the system hid the keyboard. A tap on the focused field brings it back.
    pub(super) fn follow(&mut self, screen: &Screen, app: &mut rustyzoo::app::App, closed: bool) {
        let window = screen.canvas.window();
        let focus = app.interface().and_then(|ui| ui.text_focus_area());
        let tapped = app.interface().is_some_and(|ui| ui.field_pressed());
        let field = focus.is_some();
        if !self.screen_keyboard {
            return;
        }
        if let Some(start) = self.step(field, closed, tapped) {
            if start {
                start_text_input(window);
            } else {
                // SAFETY: the window is open.
                unsafe { SDL_StopTextInput(window.raw()) };
            }
        }
        let want = focus
            .filter(|_| cfg!(target_os = "ios"))
            .and_then(|g| screen.window_area(g));
        if let Some(area) = area_change(&mut self.area, want) {
            set_text_input_area(window, area);
        }
    }
}

impl Typing {
    /// What to tell SDL when a text field has (`field`) or lacks the focus: start or stop text
    /// input, or nothing. A keyboard hidden by the system (`closed`) stops text input, and a field
    /// that keeps the focus starts it again when a press lands on it (`tapped`) only: SDL starts it
    /// only from the stopped state, and the keyboard must not come back on its own. It starts
    /// after the press was applied: the system lifts the picture then, and a finger that goes up
    /// after that would land elsewhere.
    fn step(&mut self, field: bool, closed: bool, tapped: bool) -> Option<bool> {
        if closed && self.on {
            (self.on, self.hidden) = (false, field);
            return Some(false);
        }
        self.hidden &= field;
        let want = field && (!self.hidden || tapped);
        self.hidden &= !want;
        (want != std::mem::replace(&mut self.on, want)).then_some(want)
    }
}

/// A rectangle in points of the window: left, top, width and height.
type Rect = (i32, i32, i32, i32);

/// What to tell SDL when the text input area should be `want` and `sent` is the one it holds:
/// nothing when they are the same, else the new one (`None`: no area, which clears it, so that
/// the next field does not lift the picture by the one before). `sent` is updated.
fn area_change(sent: &mut Option<Rect>, want: Option<Rect>) -> Option<Option<Rect>> {
    (std::mem::replace(sent, want) != want).then_some(want)
}

/// Text input for a field of the launcher, on while there is one: `want` is its area, `sent` the
/// one SDL has. A system with an on-screen keyboard shows it meanwhile, and iOS lifts the picture
/// by what the keyboard covers of the area.
pub(crate) fn field_input(window: &Window, sent: &mut Option<Rect>, want: Option<Rect>) {
    let on = sent.is_some();
    if let Some(area) = area_change(sent, want) {
        set_text_input_area(window, area);
    }
    match want {
        Some(_) if !on => start_text_input(window),
        // SAFETY: the window is open.
        None if on => _ = unsafe { SDL_StopTextInput(window.raw()) },
        _ => {}
    }
}

/// Tells SDL where the text field is (`None`: nowhere); a refusal is a warning.
fn set_text_input_area(window: &Window, area: Option<Rect>) {
    let rect = area.map(|(x, y, w, h)| SDL_Rect { x, y, w, h });
    let at = rect.as_ref().map_or(std::ptr::null(), std::ptr::from_ref);
    // SAFETY: the window is open and `at` is null or points to `rect` for the whole call.
    if !unsafe { SDL_SetTextInputArea(window.raw(), at, 0) } {
        rustyzoo::logln!(
            "rustyzoo: warning: no text input area: {}",
            sdl3::get_error()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_input_area_is_sent_once_and_cleared_when_the_field_goes() {
        let a = (10, 20, 300, 200);
        let mut sent = None;
        // No field: nothing to send.
        assert_eq!(area_change(&mut sent, None), None);
        // A field: its area, once.
        assert_eq!(area_change(&mut sent, Some(a)), Some(Some(a)));
        assert_eq!(area_change(&mut sent, Some(a)), None);
        // Another field moves it.
        let b = (0, 0, 0, 0);
        assert_eq!(area_change(&mut sent, Some(b)), Some(Some(b)));
        // The field goes (or is outside the window): the area is cleared, once.
        assert_eq!(area_change(&mut sent, None), Some(None));
        assert_eq!(area_change(&mut sent, None), None);
        // Odd values are passed on as they are.
        let odd = (-5, i32::MAX, i32::MIN, -1);
        assert_eq!(area_change(&mut sent, Some(odd)), Some(Some(odd)));
        assert_eq!(sent, Some(odd));
    }

    #[test]
    fn a_keyboard_hidden_by_its_own_key_comes_back_on_the_next_tap() {
        let mut t = Typing {
            screen_keyboard: true,
            on: false,
            hidden: false,
            area: None,
        };
        // A field gets the focus: the keyboard starts, once.
        assert_eq!(t.step(true, false, false), Some(true));
        assert_eq!(t.step(true, false, false), None);
        // The player hides it: text input stops, and stays stopped while nothing is tapped.
        assert_eq!(t.step(true, true, false), Some(false));
        assert_eq!(t.step(true, false, false), None);
        // A tap on the field starts it again, once.
        assert_eq!(t.step(true, false, true), Some(true));
        assert_eq!(t.step(true, false, true), None);
        // Hidden again, then the field goes: nothing starts at the next tap on the map.
        assert_eq!(t.step(true, true, false), Some(false));
        assert_eq!(t.step(false, false, false), None);
        assert_eq!(t.step(false, false, true), None);
        // A keyboard that was not up needs no stop, and a hide with no field leaves it off.
        assert_eq!(t.step(false, true, false), None);
        assert_eq!(t.step(true, false, false), Some(true));
        assert_eq!(t.step(false, false, false), Some(false));
    }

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
