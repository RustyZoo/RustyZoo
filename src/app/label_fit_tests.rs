//! The labels of the buttons RustyZoo adds fit inside the art of the buttons they copy.

use super::*;
use crate::strings::StringTables;
use crate::text::Fonts;
use crate::ui::interface::Interface;
use crate::ui::layout::{Tree, installed_expansions};
use crate::ui::widgets::Row;
use crate::vfs::Vfs;

/// The room left on each side of a label, for the rounded ends of the art.
const MARGIN: i32 = 8;

/// The interface of the install in `dir`, as a run builds it.
fn interface(dir: &std::ffi::OsStr) -> Interface {
    let vfs = Vfs::open(std::path::Path::new(dir)).unwrap();
    let tables = StringTables::open(vfs.root()).unwrap();
    let mut tree = Tree::load(&vfs, "ui/gamescrn.lyt", installed_expansions(&vfs));
    let mut fonts = Fonts::default();
    tree.resolve(800, 600, |font| {
        let (face, points) = font.map_or(("Arial", "8"), |(face, points)| {
            let string = |n: i32| u32::try_from(n).map_or("", |n| tables.string(n));
            (string(face), string(points))
        });
        fonts.get(face, points).line_height()
    });
    assert_eq!(tree.failure, None);
    Interface::new(tree, Box::new(tables))
}

/// Every added button copies an original one (the main menu's Exit, the options window's Exit
/// Game), whose art is as wide as it is and whose font it draws in: its label, in English and in
/// French, leaves `MARGIN` pixels on each side. Checked on the install of `ZT_DATA_DIR` and on
/// the one of `ZT_DATA_DIR_FR` when it is set.
#[test]
#[ignore = "needs the game: set ZT_DATA_DIR to the install folder"]
fn the_labels_of_the_added_buttons_fit_their_art() {
    let dirs = ["ZT_DATA_DIR", "ZT_DATA_DIR_FR"].map(std::env::var_os);
    assert!(dirs[0].is_some(), "ZT_DATA_DIR is not set");
    let added = [
        (menu::EXIT, settings_entry::TEXT),
        (EXIT_BUTTON, settings_entry::GAME_TEXT),
        (menu::EXIT, saves::RESUME_TEXT),
        (EXIT_BUTTON, crate::bugreport::BUTTON),
    ];
    for dir in dirs.iter().flatten() {
        let mut ui = interface(dir);
        for (template, words) in added {
            let i = ui.tree.find(template).unwrap();
            let e = ui.tree.elements[i].clone();
            let art = e.placed.unwrap().dx;
            for text in [words.0, words.1] {
                let width = ui.text_width(&e, &to_cp1252(text));
                assert!(
                    width > 0 && width + 2 * MARGIN <= art,
                    "{template}: {width} pixels for an art of {art}"
                );
            }
        }
    }
}

/// The open list of the expansion selector has room for five rows (All, three expansions and Mods)
/// without scrolling. Its size is a number of its layout: the same in every window.
#[test]
#[ignore = "needs the game: set ZT_DATA_DIR to the install folder"]
fn the_list_of_the_selector_has_room_for_the_mods_row() {
    let dirs = ["ZT_DATA_DIR", "ZT_DATA_DIR_FR"].map(std::env::var_os);
    assert!(dirs[0].is_some(), "ZT_DATA_DIR is not set");
    for dir in dirs.iter().flatten() {
        let mut ui = interface(dir);
        // An install without expansions has no selector.
        if ui.tree.find(crate::build::SELECTOR_LIST).is_none() {
            continue;
        }
        let texts = ["All", "Zoo Tycoon", "Dinosaur Digs", "Marine Mania", "Mods"];
        let row = |t: &str| Row {
            text: t.into(),
            ..Row::default()
        };
        ui.set_rows(crate::build::SELECTOR_LIST, texts.map(row).into());
        ui.set_top(crate::build::SELECTOR_LIST, 1);
        assert_eq!(ui.top(crate::build::SELECTOR_LIST), 0, "nothing to scroll");
    }
}
