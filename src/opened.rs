//! The saved game that the system asks to open (a double click in the Finder, a tap in Files):
//! SDL reports it as a drop-file event, which can come while the intro, the launcher or the game
//! polls. Whoever polls notes it here (the launcher then plays at once, when it can); the game takes
//! it once it is up and opens it from the main menu.

use std::sync::Mutex;

use sdl3::event::Event;

static ASKED: Mutex<Option<String>> = Mutex::new(None);

/// The path of the saved game that `event` asks to open: a drop of a file named `*.zoo`.
fn zoo_of(event: &Event) -> Option<&str> {
    let Event::DropFile { filename, .. } = event else {
        return None;
    };
    let ext = std::path::Path::new(filename).extension()?;
    ext.eq_ignore_ascii_case("zoo").then_some(filename.as_str())
}

/// Remembers the saved game that `event` asks to open, replacing an earlier one that was not
/// taken; whether it was one. Any other event is no business of this module.
pub fn note(event: &Event) -> bool {
    let Some(path) = zoo_of(event) else {
        return false;
    };
    #[cfg(target_os = "ios")]
    crate::ios::open_scope(path);
    if let Ok(mut asked) = ASKED.lock() {
        *asked = Some(path.to_string());
    }
    true
}

/// The saved game that was asked for since the last call, if any.
pub fn take() -> Option<String> {
    ASKED.lock().ok()?.take()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dropped(name: &str) -> Event {
        Event::DropFile {
            timestamp: 0,
            window_id: 0,
            filename: name.into(),
        }
    }

    /// The slot is global: one test drives it.
    #[test]
    fn only_a_dropped_zoo_file_is_kept_until_taken() {
        assert_eq!(take(), None);
        for other in ["a.txt", "zoo", "a.zoo.bak", "", "/saves/"] {
            assert!(!note(&dropped(other)));
            assert_eq!(take(), None, "{other:?}");
        }
        assert!(!note(&Event::Quit { timestamp: 0 }));
        assert_eq!(take(), None);
        assert!(note(&dropped("/saves/one.zoo")));
        assert!(note(&dropped("/saves/Two.ZOO")));
        assert_eq!(
            take().as_deref(),
            Some("/saves/Two.ZOO"),
            "the last one wins"
        );
        assert_eq!(take(), None, "taken once");
    }
}
