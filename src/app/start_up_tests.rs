//! The saved game of the command line and the warning about user-made types, at the end of the
//! start-up (main menu 3.5 points 4 to 6).

use super::start_tests::{click, key, shown, with_game_held};
use super::*;
use super::start_up::own_warning;
use crate::fixtures::Install;
use crate::ui::layout::{HIDDEN, NEVER_SHOWN};

const FIRST: &str = "scenario/scn01a/scn01a.scn";
const DONE: &str = "[UI]\nstartedFirstTutorial=1\nstartedDinoTutorial=1\nstartedAquaTutorial=1\n";
const BOX: (i32, i32) = (15, 25);
const OK: (i32, i32) = (35, 15);

fn scn(savegame: &str) -> Vec<u8> {
    format!("[start]\nsavegame={savegame}\n").into_bytes()
}

/// Runs the end of the start-up over a menu with `ini`, `types` saying whether the catalogue held
/// a user-made type, then `body`.
fn started_up(
    name: &str,
    ini: &str,
    types: bool,
    files: &[(&str, Vec<u8>)],
    path: Option<&str>,
    body: impl FnOnce(&mut App, &Install),
) {
    started_up_fixed(name, ini, types, files, path, false, body);
}

/// [`started_up`] with the original's bugs fixed when `fixes`.
fn started_up_fixed(
    name: &str,
    ini: &str,
    types: bool,
    files: &[(&str, Vec<u8>)],
    path: Option<&str>,
    fixes: bool,
    body: impl FnOnce(&mut App, &Install),
) {
    let held = path.is_some_and(|p| !p.is_empty());
    with_game_held(name, ini, 0, files, None, held, |app, install| {
        app.fix_original_bugs(fixes);
        app.menu.as_mut().unwrap().set_user_types(types);
        app.start_up(path);
        body(app, install);
    });
}

fn settings(install: &Install) -> String {
    std::fs::read_to_string(install.0.join("user/zoo.ini")).unwrap_or_default()
}

fn messages<'a>(app: &'a App) -> Vec<&'a String> {
    (app.menu_events.iter())
        .filter(|l| l.starts_with("message "))
        .collect()
}

/// Whether the element and its layouts are drawn and hit.
fn visible(app: &mut App, id: i32) -> bool {
    app.interface().unwrap().shown(id)
}

/// Whether the element is back to hidden and never shown by its layout, as the file has it.
fn put_away(app: &mut App, id: i32) -> bool {
    let ui = app.interface().unwrap();
    let i = ui.tree.find(id).unwrap();
    ui.tree.elements[i].state & (HIDDEN | NEVER_SHOWN) == HIDDEN | NEVER_SHOWN
}

fn asking(app: &mut App) -> bool {
    app.interface().unwrap().modal_open() && shown(app, 45500)
}

#[test]
fn the_command_line_opens_the_game_and_the_menu_never_shows() {
    let ini = format!("{DONE}[user]\nlastfile=bad.zoo\n");
    started_up(
        "cl-open",
        &ini,
        true,
        &[],
        Some("saved.zoo"),
        |app, install| {
            assert!(app.camera().is_some() && !shown(app, 26));
            assert!(
                app.menu_events
                    .contains(&"game start load saved.zoo".into())
            );
            assert!(messages(app).is_empty() && !asking(app));
            // Continue keeps naming the last file: the path is not written.
            assert!(!settings(install).contains("lastfile"));
        },
    );
}

#[test]
fn the_menu_steps_do_not_run_when_the_command_line_game_starts() {
    // `lastfile` names a missing file: the Continue check would empty it.
    let ini = format!("{DONE}[user]\nlastfile=gone.zoo\n");
    started_up(
        "cl-gone",
        &ini,
        false,
        &[],
        Some("saved.zoo"),
        |app, install| {
            assert!(app.camera().is_some());
            assert!(!app.menu_events.iter().any(|l| l.starts_with("continue")));
            assert!(!settings(install).contains("lastfile"));
        },
    );
    // A path that does not open leaves the menu: its steps run, as without a path.
    for path in [Some("ghost.zoo"), Some("bad.zoo")] {
        started_up("cl-gone2", &ini, false, &[], path, |app, install| {
            assert!(shown(app, 26) && app.camera().is_none(), "{path:?}");
            assert!(app.menu_events.contains(&"continue disabled".into()));
            assert!(settings(install).contains("lastfile="), "{path:?}");
        });
    }
}

#[test]
fn no_path_an_empty_one_or_a_file_that_does_not_open_leaves_the_menu_and_says_nothing() {
    for (i, path) in [None, Some(""), Some("ghost.zoo"), Some("sub/ghost.zoo")]
        .into_iter()
        .enumerate()
    {
        started_up(&format!("cl-none{i}"), DONE, false, &[], path, |app, _| {
            assert!(app.camera().is_none() && shown(app, 26), "{path:?}");
            assert!(messages(app).is_empty() && !asking(app), "{path:?}");
        });
    }
}

#[test]
fn with_the_fixes_a_path_that_does_not_open_shows_the_cannot_open_message_over_the_menu() {
    for (i, path) in ["ghost.zoo", "sub/ghost.zoo"].into_iter().enumerate() {
        started_up_fixed(
            &format!("cl-fix{i}"),
            DONE,
            true,
            &[],
            Some(path),
            true,
            |app, _| {
                assert!(app.camera().is_none() && shown(app, 26), "{path}");
                assert_eq!(messages(app), ["message text-318"], "{path}");
                assert!(app.interface().unwrap().modal_open(), "{path}");
                // The command line failed: no warning about user-made types.
                assert!(!asking(app), "{path}");
            },
        );
    }
    // The profile is applied after the start-up: the message comes with it, once.
    started_up(
        "cl-fix-late",
        DONE,
        false,
        &[],
        Some("ghost.zoo"),
        |app, _| {
            assert!(messages(app).is_empty() && !app.interface().unwrap().modal_open());
            app.fix_original_bugs(true);
            assert_eq!(messages(app), ["message text-318"]);
            assert!(app.interface().unwrap().modal_open());
            app.fix_original_bugs(true);
            assert_eq!(messages(app).len(), 1);
        },
    );
    started_up(
        "cl-fix-never",
        DONE,
        false,
        &[],
        Some("ghost.zoo"),
        |app, _| {
            app.fix_original_bugs(false);
            app.fix_original_bugs(true);
            assert!(messages(app).is_empty());
        },
    );
    // No path, an empty one and a file that opens are as before.
    for path in [None, Some("")] {
        started_up_fixed("cl-fix-none", DONE, false, &[], path, true, |app, _| {
            assert!(messages(app).is_empty() && shown(app, 26), "{path:?}");
        });
    }
    started_up_fixed(
        "cl-fix-bad",
        DONE,
        false,
        &[],
        Some("bad.zoo"),
        true,
        |app, _| {
            let said = messages(app);
            assert!(said.len() == 1 && said[0].contains("bad.zoo"), "{said:?}");
        },
    );
    started_up_fixed(
        "cl-fix-ok",
        DONE,
        false,
        &[],
        Some("saved.zoo"),
        true,
        |app, _| {
            assert!(app.camera().is_some() && messages(app).is_empty());
        },
    );
}

#[test]
fn a_file_that_does_not_load_shows_the_loader_message_over_the_menu() {
    started_up("cl-bad", DONE, false, &[], Some("bad.zoo"), |app, _| {
        assert!(app.camera().is_none() && shown(app, 26));
        let said = messages(app);
        assert!(said.len() == 1 && said[0].contains("bad.zoo"), "{said:?}");
        assert!(app.interface().unwrap().modal_open());
    });
}

#[test]
fn a_failed_tutorial_falls_through_to_the_command_line_and_a_started_one_skips_it() {
    // The tutorial's map does not open: nothing is written and the saved game opens.
    let ghost = [(FIRST, scn("ghost.zoo"))];
    started_up(
        "cl-fall",
        "",
        false,
        &ghost,
        Some("saved.zoo"),
        |app, install| {
            assert!(app.camera().is_some() && !shown(app, 26));
            assert!(!settings(install).contains("started"));
        },
    );
    // The tutorial starts: the command line is not tried, so its bad file says nothing.
    let good = [(FIRST, scn("saved.zoo"))];
    started_up(
        "cl-skip",
        "",
        true,
        &good,
        Some("bad.zoo"),
        |app, install| {
            assert!(app.camera().is_some() && messages(app).is_empty() && !asking(app));
            assert!(settings(install).contains("startedFirstTutorial=1"));
            assert!(!app.menu_events.iter().any(|l| l.contains("load bad.zoo")));
        },
    );
}

#[test]
fn the_warning_shows_once_with_ok_alone_and_an_unticked_box() {
    started_up("warn-shape", DONE, true, &[], None, |app, install| {
        assert!(asking(app) && shown(app, 26));
        assert!(visible(app, 45514) && visible(app, 45515));
        assert!(shown(app, 45512));
        assert!(!shown(app, 45510), "Yes is not there");
        assert!(!app.interface().unwrap().is_down(45514));
        // OK writes nothing, closes the box and hides the check box again.
        app.pass(66, &click(OK.0, OK.1));
        assert!(!asking(app) && put_away(app, 45514) && put_away(app, 45515));
        assert!(!settings(install).contains("showUserEntityWarning"));
        // The flag was read once: nothing asks again.
        app.start_up(None);
        assert!(!asking(app));
    });
}

#[test]
fn ticking_writes_0_at_once_and_unticking_1_and_ok_keeps_what_is_there() {
    started_up("warn-tick", DONE, true, &[], None, |app, install| {
        let value = |app: &mut App, now, at: (i32, i32)| {
            app.pass(now, &click(at.0, at.1));
            settings(install)
        };
        assert!(value(app, 66, BOX).contains("showUserEntityWarning=0"));
        assert!(asking(app), "the box stays open");
        assert!(value(app, 132, BOX).contains("showUserEntityWarning=1"));
        assert!(value(app, 198, BOX).contains("showUserEntityWarning=0"));
        // Enter answers OK: the key stays as it was.
        app.pass(264, &key(Key::Enter));
        assert!(!asking(app) && put_away(app, 45514));
        assert!(settings(install).contains("showUserEntityWarning=0"));
    });
}

#[test]
fn the_setting_decides_and_only_a_menu_that_shows_untouched_asks() {
    let mut on = vec![DONE.to_string()];
    for value in ["-1", "7", "", "x", "2147483647"] {
        on.push(format!("{DONE}[user]\nshowUserEntityWarning={value}\n"));
    }
    for (i, ini) in on.iter().enumerate() {
        started_up(&format!("warn-on{i}"), ini, true, &[], None, |app, _| {
            assert!(asking(app), "{ini:?}");
        });
    }
    let off = format!("{DONE}[user]\nshowUserEntityWarning=0\n");
    started_up("warn-off", &off, true, &[], None, |app, _| {
        assert!(!asking(app))
    });
    started_up("warn-none", DONE, false, &[], None, |app, _| {
        assert!(!asking(app));
    });
    // A command line that failed or opened a game, and a tutorial that started, skip it.
    for (i, path) in ["bad.zoo", "ghost.zoo", "saved.zoo"]
        .into_iter()
        .enumerate()
    {
        started_up(
            &format!("warn-line{i}"),
            DONE,
            true,
            &[],
            Some(path),
            |app, _| {
                assert!(!asking(app), "{path}");
            },
        );
    }
    let good = [(FIRST, scn("saved.zoo"))];
    started_up("warn-tut", "", true, &good, None, |app, _| {
        assert!(app.camera().is_some() && !asking(app));
    });
}

/// The message of the warning over the menu, as drawn, for a game of the language `number` (the
/// text of string 22015) with the fixes on or off.
fn warning_text(name: &str, number: &str, fixes: bool) -> Vec<u8> {
    let mut text = vec![];
    with_game_held(name, DONE, 0, &[], None, false, |app, _| {
        app.fix_original_bugs(fixes);
        app.interface().unwrap().set_string(22015, number.into());
        app.menu.as_mut().unwrap().set_user_types(true);
        app.start_up(None);
        assert!(asking(app));
        text = app.interface().unwrap().text(45506).unwrap();
    });
    text
}

#[test]
fn the_enhanced_profile_words_the_warning_in_english_and_french_only() {
    let game = to_cp1252("text-162");
    let ours = |text: &str| to_cp1252(text);
    let (en, fr) = (own_warning(1033).unwrap(), own_warning(1036).unwrap());
    assert!(en.starts_with("Animals or objects made by players") && fr.starts_with("Des animaux"));
    {
        let mods = !cfg!(target_os = "emscripten");
        assert_eq!(en.ends_with("in RustyZoo Settings."), mods);
        assert_eq!(fr.ends_with("dans Réglages RustyZoo."), mods);
    }
    // The faithful profile and any other language keep the game's own string.
    assert_eq!(warning_text("warn-orig", "1033", false), game);
    assert_eq!(warning_text("warn-orig-fr", "1036", false), game);
    assert_eq!(warning_text("warn-de", "1031", true), game);
    assert_eq!(warning_text("warn-ja", "1041", true), game);
    // English and French, the regional ones too; no number is the shipped English.
    assert_eq!(warning_text("warn-en", "1033", true), ours(&en));
    assert_eq!(warning_text("warn-en-gb", "2057", true), ours(&en));
    assert_eq!(warning_text("warn-en-none", "", true), ours(&en));
    assert_eq!(warning_text("warn-fr", "1036", true), ours(&fr));
    assert_eq!(warning_text("warn-fr-ca", "3084", true), ours(&fr));
    assert!(own_warning(0x7ff).is_none() && own_warning(0).is_none());
}
