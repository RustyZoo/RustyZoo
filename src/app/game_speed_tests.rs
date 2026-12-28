//! The game speed of the enhanced profile (x1, x4, x8, x16): the steps a pass runs, what stops
//! them, the button and the key, and what the original keeps as it was.

use std::time::Duration;

use super::game_speed::{SPEED_BUTTON, SPEED_KEY};
use super::*;
use crate::entity::Catalogue;
use crate::menu::Start;
use crate::money::Money;
use crate::render::tests::{cache_install_with, frame_file, tile_with};
use crate::ui::layout::Tree;
use crate::vfs::Vfs;

const SIZE: (u32, u32) = (128, 96);

/// The map view and the pause and play buttons, and a scenario that never ends.
const ROOT: &str = "[LayoutInfo]\nid=1\nx=0\ny=0\ndx=whole\ndy=whole\n\
    [a]\ntype=ZTMapView\nid=7000\ndx=whole\ndy=whole\ntransparent=0\n\
    forecolor=255\nforecolor=218\nforecolor=90\n\
    [b]\ntype=UIButton\nid=1071\nx=40\ny=70\ndx=8\ndy=8\ncolorasicon=1\nlayer=5\n\
    [c]\ntype=UIButton\nid=1072\nx=40\ny=70\ndx=8\ndy=8\ncolorasicon=1\nlayer=5\nstate=1\n";

/// Runs `body` on a game of the scenario `s/a.scn` that never ends, with the interface above it,
/// of the enhanced profile or not.
fn with_game(name: &str, enhanced: bool, body: impl FnOnce(&mut App)) {
    let files = [
        ("s/a.scn", b"[duration]\nnummonths=-1\n".to_vec()),
        ("ui/root.lyt", ROOT.as_bytes().to_vec()),
    ];
    let install = cache_install_with(name, frame_file(), &files);
    let vfs = Vfs::open(&install.0).unwrap();
    let cat = Catalogue::default();
    let mut app = App::empty(
        MapRenderer::new(&vfs, &cat),
        Timers::new(66, 16, 200),
        SIZE,
        Settings::default(),
    )
    .unwrap();
    app.open_game(tile_with(&[]), Money::default()).unwrap();
    app.begin(&Start {
        path: "scenario.zoo".into(),
        label: "scenario".into(),
        forget_last: true,
        freeform: false,
        cash: Default::default(),
        reset: false,
        reset_fences: false,
        scenario: Some("s/a.scn".into()),
    });
    let mut tree = Tree::load(&vfs, "ui/root.lyt", 0);
    assert_eq!(tree.failure, None);
    tree.resolve(SIZE.0 as i32, SIZE.1 as i32, |_| 12);
    app.set_interface(Interface::new(tree, Box::new(super::tests::NoTexts)));
    app.game_speed(enhanced);
    // The first pass fires the first step, the cap; the passes of the tests follow 67 ms apart.
    app.pass(0, &[]);
    body(&mut app);
}

const X: Command = Command::Char(SPEED_KEY);

/// The hash of the simulation's state.
fn hash(app: &App) -> u64 {
    let game = app.game.as_ref().unwrap();
    crate::sim::hash::state(&app.sim, &game.world, &game.money)
}

/// The steps of the last pass (`sim step N` lines of its log).
fn steps(app: &App) -> usize {
    let log = app.log_lines(0, 0);
    log.iter().filter(|l| l.contains(" sim step ")).count()
}

fn label(app: &mut App) -> String {
    let text = app.interface().unwrap().text(SPEED_BUTTON);
    String::from_utf8(text.unwrap_or_default()).unwrap()
}

fn speed(app: &App) -> u32 {
    app.speed.steps()
}

/// A game of the profile (the enhanced one when `on`) with the speed key pressed `presses` times
/// in a pass in which no step is due, then `passes` passes 67 ms apart. Gives the hash, the steps
/// of the last pass and the label of the button.
fn play(on: bool, presses: usize, passes: u64, budget: Option<Duration>) -> (u64, usize, String) {
    let mut out = None;
    with_game("speed", on, |app| {
        app.step_budget(budget);
        for _ in 0..presses {
            app.pass(4, &[X]);
        }
        for pass in 1..=passes {
            app.pass(67 * pass, &[]);
        }
        out = Some((hash(app), steps(app), label(app)));
    });
    out.unwrap()
}

#[test]
fn n_frames_at_x4_leave_the_state_of_4n_steps_at_x1() {
    let (x1, steps1, _) = play(true, 0, 20, None);
    let (x4, steps4, label) = play(true, 1, 5, None);
    assert_eq!((steps1, steps4, label.as_str()), (1, 4, "x4"));
    assert_eq!(x4, x1);
    // The steps count: 5 passes at x1 are not 20, and the state moved.
    assert_ne!(play(true, 0, 5, None).0, x1);
    assert_ne!(play(true, 0, 0, None).0, x1);
    // x8 and x16 are the same run in half the frames: 80 steps.
    let (x16, steps16, _) = play(true, 3, 5, None);
    assert_eq!(steps16, 16);
    assert_eq!(play(true, 2, 10, None).0, x16);
    assert_eq!(play(true, 0, 80, None).0, x16);
}

#[test]
fn the_speed_key_is_logged_as_a_command_and_a_line() {
    with_game("speed-log", true, |app| {
        app.pass(4, &[X]);
        let log = app.log_lines(0, 4);
        assert!(log.iter().any(|l| l.ends_with("char 120")), "{log:?}");
        assert!(log.iter().any(|l| l.ends_with(" dev steps 4")), "{log:?}");
    });
}

#[test]
fn the_pause_wins_over_any_speed() {
    with_game("speed-pause", true, |app| {
        app.pass(4, &[X, X, X]);
        assert_eq!(speed(app), 16);
        app.pass(67, &[]);
        assert_eq!(steps(app), 16);
        app.pass(70, &[Command::Pause]);
        let held = hash(app);
        for pass in 2..8 {
            app.pass(67 * pass, &[]);
            assert_eq!(steps(app), 0);
        }
        assert_eq!(hash(app), held);
        // The speed is kept through the pause.
        app.pass(67 * 8, &[Command::Pause]);
        assert_eq!((steps(app), speed(app)), (16, 16));
        assert_ne!(hash(app), held);
    });
}

#[test]
fn the_original_has_no_speed_button_and_ignores_the_key() {
    let (original, ..) = play(false, 0, 20, None);
    let (pressed, steps, label) = play(false, 3, 20, None);
    assert_eq!((pressed, steps, label.as_str()), (original, 1, ""));
    with_game("speed-orig", false, |app| {
        app.pass(4, &[X, Command::Press(SPEED_BUTTON)]);
        assert!(app.interface().unwrap().text(SPEED_BUTTON).is_none());
        assert_eq!(speed(app), 1);
        assert!(!app.log_lines(0, 4).iter().any(|l| l.contains(" dev steps")));
        app.pass(5, &[Command::Char(b'X')]);
        assert_eq!(speed(app), 1);
    });
    // The switch is the profile's: on in the enhanced one only.
    assert_eq!(
        crate::profile::Profile::Faithful.on("game_speed"),
        Some(false)
    );
    assert_eq!(
        crate::profile::Profile::Enhanced.on("game_speed"),
        Some(true)
    );
}

#[test]
fn the_button_cycles_the_speeds_and_a_new_game_is_at_x1() {
    with_game("speed-cycle", true, |app| {
        app.pass(1, &[]);
        assert_eq!(label(app), "x1");
        let ui = app.interface().unwrap();
        let button = &ui.tree.elements[ui.tree.find(SPEED_BUTTON).unwrap()];
        assert!(!button.help_id.is_empty(), "a tooltip");
        for want in ["x4", "x8", "x16", "x1", "x4"] {
            app.pass(2, &[Command::Press(SPEED_BUTTON)]);
            assert_eq!(label(app), want);
        }
        // The key presses the same button, as often as it is pressed in a pass.
        app.pass(3, &[X, X]);
        assert_eq!(label(app), "x16");
        // The paused game takes it too; and a game started is at x1, whatever the last one was.
        app.pass(4, &[Command::Pause, X]);
        assert_eq!(label(app), "x1");
        app.pass(5, &[X]);
        app.open_game(tile_with(&[]), Money::default()).unwrap();
        assert_eq!(speed(app), 1);
        app.pass(300, &[]);
        assert_eq!(label(app), "x1");
    });
}

#[test]
fn a_pass_out_of_time_runs_fewer_steps_and_never_makes_them_up() {
    // No bound, or a huge one: all 16. None left: one, and the next pass is one more, not 31.
    let (full, steps, _) = play(true, 3, 4, None);
    assert_eq!(steps, 16);
    assert_eq!(
        play(true, 3, 4, Some(Duration::MAX)),
        (full, 16, "x16".into())
    );
    let (late, steps, _) = play(true, 3, 4, Some(Duration::ZERO));
    assert_eq!(steps, 1);
    assert_eq!(late, play(true, 0, 4, None).0);
    // A bound of 0 stops nothing at x1.
    assert_eq!(play(true, 0, 4, Some(Duration::ZERO)).0, late);
}

/// The plate is 44 by 22, right of the pause button: the whole plate takes a click but its cut top
/// corners, and nothing next to it does.
#[test]
fn the_whole_plate_is_the_button() {
    with_game("speed-plate", true, |app| {
        app.pass(1, &[]);
        let ui = app.interface().unwrap();
        let at = ui.tree.screen(ui.tree.find(SPEED_BUTTON).unwrap());
        // The pause button is at 40,70 and 8 by 8; the offset is the real one, for a pause button 32
        // high, so the plate is 54 above the test's bottom edge of the button.
        assert_eq!(at, (74, 24));
        let click = |app: &mut App, (x, y): (i32, i32), now| {
            let hit = [Mouse::Move(x, y), Mouse::Down, Mouse::Up].map(Command::Mouse);
            app.pass(now, &hit);
            speed(app)
        };
        let (x, y) = at;
        let mut now = 100;
        let mut after = |app: &mut App, p| {
            now += 100;
            click(app, p, now)
        };
        // The cut corner, the pixels around the plate and the row under it are not the button.
        for out in [
            (x, y),
            (x + 43, y),
            (x - 1, y + 10),
            (x + 44, y + 10),
            (x + 20, y - 1),
        ] {
            assert_eq!(after(app, out), 1, "{out:?}");
        }
        // Its corners (below the cut), its middle and its bottom row are.
        for (i, inside) in [
            (x + 3, y + 3),
            (x + 22, y + 11),
            (x + 43, y + 21),
            (x, y + 21),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(after(app, inside), [4, 8, 16, 1][i], "{inside:?}");
        }
    });
}
