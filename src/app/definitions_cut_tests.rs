//! The line a game says when the definition files were too many to read all.

use super::*;
use crate::render::tests::{cache_install, frame_file};
use crate::vfs::Vfs;

/// What the message line holds after a zoo opens on a catalogue that was `cut` or not.
fn opened(cut: bool) -> Vec<Vec<u8>> {
    let install = cache_install("definitions-cut", frame_file());
    let vfs = Vfs::open(&install.0).unwrap();
    let mut catalogue = crate::guest::tests::types();
    catalogue.definitions_cut = cut;
    let zoo = crate::guest::tests::zoo(true).zoo;
    let renderer = MapRenderer::new(&vfs, &catalogue);
    let timers = Timers::new(66, 16, 200);
    let mut app = App::new(renderer, zoo, Settings::default(), timers, (64, 48)).unwrap();
    app.set_interface(super::votes_tests::message_line());
    let zoo = app.game.as_ref().unwrap().world.zoo.clone();
    app.open_game(zoo, Money::default()).unwrap();
    app.interface().unwrap().history()
}

#[test]
fn a_zoo_opened_over_cut_definitions_says_so_once_on_the_message_line() {
    let words = &crate::entity::DEFINITIONS_CUT;
    let root = cache_install("definitions-cut-root", frame_file());
    let fr = crate::bugreport::french(&root.0);
    let text = to_cp1252(if fr { words.1 } else { words.0 });
    assert_eq!(opened(true), [text]);
    assert!(opened(false).is_empty());
}
