//! The form's window: a modal child of the game's window, so that it stays over the game and a
//! click on the game does not bring the game over it.

use std::ffi::CString;

use sdl3::VideoSubsystem;
use sdl3::sys::properties::{
    SDL_CreateProperties, SDL_DestroyProperties, SDL_SetBooleanProperty, SDL_SetNumberProperty,
    SDL_SetPointerProperty, SDL_SetStringProperty,
};
use sdl3::sys::video::{
    SDL_CreateWindowWithProperties, SDL_PROP_WINDOW_CREATE_HEIGHT_NUMBER,
    SDL_PROP_WINDOW_CREATE_HIGH_PIXEL_DENSITY_BOOLEAN, SDL_PROP_WINDOW_CREATE_MODAL_BOOLEAN,
    SDL_PROP_WINDOW_CREATE_PARENT_POINTER, SDL_PROP_WINDOW_CREATE_TITLE_STRING,
    SDL_PROP_WINDOW_CREATE_WIDTH_NUMBER,
};
use sdl3::video::Window;

/// A high pixel density window of `size` that is a modal child of `parent`, the owner of the
/// window on Windows and the child window on macOS and X11/Wayland. It is made with its parent, as
/// SDL advises, not attached afterwards.
pub fn child(
    video: &VideoSubsystem,
    parent: &Window,
    title: &str,
    size: (u32, u32),
) -> Result<Window, String> {
    let title = CString::new(title).map_err(|e| e.to_string())?;
    // SAFETY: the properties are made, filled and destroyed here, on the main thread; `parent` is an
    // open window that outlives the call; the title is copied by SDL.
    let raw = unsafe {
        let props = SDL_CreateProperties();
        SDL_SetStringProperty(props, SDL_PROP_WINDOW_CREATE_TITLE_STRING, title.as_ptr());
        SDL_SetNumberProperty(props, SDL_PROP_WINDOW_CREATE_WIDTH_NUMBER, size.0.into());
        SDL_SetNumberProperty(props, SDL_PROP_WINDOW_CREATE_HEIGHT_NUMBER, size.1.into());
        SDL_SetPointerProperty(
            props,
            SDL_PROP_WINDOW_CREATE_PARENT_POINTER,
            parent.raw().cast(),
        );
        SDL_SetBooleanProperty(props, SDL_PROP_WINDOW_CREATE_MODAL_BOOLEAN, true);
        SDL_SetBooleanProperty(
            props,
            SDL_PROP_WINDOW_CREATE_HIGH_PIXEL_DENSITY_BOOLEAN,
            true,
        );
        let raw = SDL_CreateWindowWithProperties(props);
        SDL_DestroyProperties(props);
        raw
    };
    if raw.is_null() {
        return Err(sdl3::get_error().to_string());
    }
    // SAFETY: `raw` is a new window that nothing else owns.
    Ok(unsafe { Window::from_ll(video.clone(), raw, std::ptr::null_mut()) })
}
