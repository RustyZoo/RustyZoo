//! The "RustyZoo settings" entry of the main menu and of the options window, on the made-up
//! interface of the start tests.

use super::start_tests::{key, started, with_menu};
use super::*;

/// The words of the entry in the interface, in the game's language.
fn label(app: &mut App, id: i32) -> Option<String> {
    let text = app.interface().unwrap().text(id)?;
    String::from_utf8(text).ok()
}

fn words(label: &str) -> bool {
    label == super::settings_entry::TEXT.0 || label == super::settings_entry::TEXT.1
}

#[test]
fn the_main_menu_has_an_entry_that_asks_for_the_settings() {
    with_menu("settings-menu", "", |app, _| {
        app.pass(0, &[]);
        let text = label(app, SETTINGS_MENU_BUTTON).expect("the entry is there");
        assert!(words(&text), "{text}");
        let ui = app.interface().unwrap();
        let key = ui.tree.elements[ui.tree.find(SETTINGS_MENU_BUTTON).unwrap()].help_id[0];
        assert!(ui.string(key).contains("Game folder") || ui.string(key).contains("Dossier"));
        // Only one, whatever the passes.
        app.pass(66, &[]);
        assert!(!app.take_settings_request());
        app.pass(132, &[Command::Press(SETTINGS_MENU_BUTTON)]);
        assert!(app.quit(), "the menu has no game to save: it ends at once");
        assert!(app.take_settings_request());
        assert!(!app.take_settings_request(), "once");
    });
}

#[test]
fn the_options_window_entry_asks_first_whether_to_save() {
    with_menu("settings-game", "[user]\nlastfile=saved.zoo\n", |app, _| {
        let mut now = started(app);
        app.interface().unwrap().show(5);
        now += 66;
        app.pass(now, &[]);
        assert!(words(
            &label(app, SETTINGS_GAME_BUTTON).expect("in the options window")
        ));
        // The menu's entry is not pressed in a game.
        now += 66;
        app.pass(now, &[Command::Press(SETTINGS_MENU_BUTTON)]);
        assert!(!app.quit() && !app.take_settings_request());
        // Cancel stays in the game.
        now += 66;
        app.pass(now, &[Command::Press(SETTINGS_GAME_BUTTON)]);
        assert!(app.interface().unwrap().modal_open() && !app.quit());
        now += 66;
        app.pass(now, &key(Key::Escape));
        assert!(!app.quit() && !app.take_settings_request());
        // No leaves without saving: the game ends and the launcher is asked for.
        now += 66;
        app.pass(now, &[Command::Press(SETTINGS_GAME_BUTTON)]);
        now += 66;
        app.pass(now, &key(Key::N));
        assert!(app.quit() && app.take_settings_request());
    });
}
