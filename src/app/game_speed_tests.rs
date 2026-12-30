//! The game speed of the enhanced profile (x1, x4, x8, x16): the steps a pass runs, what stops
//! them, the button and the key, and what the original keeps as it was.

use std::time::Duration;

use super::game_speed::{RIM, SPEED_BUTTON, SPEED_KEY, TIP, plates};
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
    [a]\ntype=ZTMapView\nid=7000\ndx=whole\ndy=whole\ntransparent=0\nlayer=-5\n\
    forecolor=255\nforecolor=218\nforecolor=90\n\
    [b]\ntype=UIButton\nid=1071\nx=40\ny=70\ndx=8\ndy=8\ncolorasicon=1\nlayer=5\n\
    [c]\ntype=UIButton\nid=1072\nx=40\ny=70\ndx=8\ndy=8\ncolorasicon=1\nlayer=5\nstate=1\n\
    [d]\ntype=UIText\nid=1030\nx=50\ny=70\ndx=20\ndy=8\nlayer=5\n\
    [e]\ntype=UIText\nid=7003\nlayer=10\nx=0\ny=0\ndx=1\ndy=1\nborder=1\ntimed=1\n\
    showborder=1\ntransparent=0\nstate=1025\n";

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
    // A fixed seed: the wall clock would make two games differ on both sides of a second.
    app.sim.set_seed(1);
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
    // The buttons of the layout show, as in the game's main panel.
    let ui = app.interface().unwrap();
    ui.show(1);
    ui.conceal(1072, true);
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
        // The plate is out while the pointer is over the pause button.
        app.pass(100, &[Command::Mouse(Mouse::Move(PAUSE_AT.0, PAUSE_AT.1))]);
        assert_eq!(label(app), "x1");
        let ui = app.interface().unwrap();
        let button = &ui.tree.elements[ui.tree.find(SPEED_BUTTON).unwrap()];
        assert!(!button.help_id.is_empty(), "a tooltip");
        for want in ["x4", "x8", "x16", "x1", "x4"] {
            app.pass(101, &[Command::Press(SPEED_BUTTON)]);
            assert_eq!(label(app), want);
        }
        // The key presses the same button, as often as it is pressed in a pass.
        app.pass(103, &[X, X]);
        assert_eq!(label(app), "x16");
        // The paused game takes it too; and a game started is at x1, whatever the last one was.
        app.pass(104, &[Command::Pause, X]);
        assert_eq!(label(app), "x1");
        app.pass(105, &[X]);
        app.open_game(tile_with(&[]), Money::default()).unwrap();
        assert_eq!(speed(app), 1);
        app.pass(400, &[]);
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

/// The pointer over the pause button, the date slot, the plate when it is out, and nowhere.
const PAUSE_AT: (i32, i32) = (44, 74);
const DATE_AT: (i32, i32) = (55, 74);
const PLATE_AT: (i32, i32) = (90, 35);
const NOWHERE: (i32, i32) = (5, 5);

fn at(app: &mut App, now: u64, (x, y): (i32, i32)) {
    app.pass(now, &[Command::Mouse(Mouse::Move(x, y))]);
}

fn tap(app: &mut App, now: u64, (x, y): (i32, i32)) {
    let hit = [Mouse::Move(x, y), Mouse::Down, Mouse::Up].map(Command::Mouse);
    app.pass(now, &hit);
}

/// Whether the plate is drawn (any part of it).
fn out(app: &mut App) -> bool {
    app.interface().unwrap().shown(SPEED_BUTTON)
}

/// The plate is 40 by 20, right of the pause button: the whole plate takes a click but its cut top
/// corners, and nothing next to it does.
#[test]
fn the_whole_plate_is_the_button() {
    with_game("speed-plate", true, |app| {
        at(app, 100, PAUSE_AT);
        at(app, 150, PAUSE_AT);
        let ui = app.interface().unwrap();
        let (x, y) = ui.tree.screen(ui.tree.find(SPEED_BUTTON).unwrap());
        // The pause button is at 40,70 and 8 by 8; the offset is the real one, for a pause button 32
        // high, so the plate is 53 above the test's bottom edge of the button.
        assert_eq!((x, y), (74, 25));
        let mut now = 150;
        let mut after = |app: &mut App, p| {
            now += 100;
            tap(app, now, p);
            speed(app)
        };
        // The cut corner, the pixels around the plate and the row under it are not the button.
        for out in [
            (x, y),
            (x + 39, y),
            (x - 1, y + 10),
            (x + 40, y + 10),
            (x + 20, y - 1),
        ] {
            assert_eq!(after(app, out), 1, "{out:?}");
        }
        // Its corners (below the cut), its middle and its bottom row are.
        for (i, inside) in [
            (x + 3, y + 3),
            (x + 20, y + 10),
            (x + 39, y + 19),
            (x, y + 19),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(after(app, inside), [4, 8, 16, 1][i], "{inside:?}");
        }
    });
}

#[test]
fn the_plate_is_hidden_at_x1_and_a_click_there_reaches_the_map() {
    with_game("speed-hidden", true, |app| {
        app.pass(100, &[]);
        assert!(!out(app));
        // Nothing is there: the pointer is on the map, and a click does not touch the speed.
        at(app, 200, PLATE_AT);
        assert!(app.on_map);
        tap(app, 300, PLATE_AT);
        assert_eq!(speed(app), 1);
        assert!(app.on_map);
        // Out, the plate is what is under the pointer.
        at(app, 400, PAUSE_AT);
        at(app, 500, PLATE_AT);
        assert!(out(app) && !app.on_map);
    });
}

#[test]
fn the_plate_comes_out_over_each_of_three_places_and_goes_after_the_delay() {
    for (name, place) in [("pause", PAUSE_AT), ("date", DATE_AT)] {
        with_game(&format!("speed-hover-{name}"), true, |app| {
            at(app, 100, place);
            at(app, 200, place);
            assert!(out(app), "{name}");
            // Gone 1.5 s after the last pass with the pointer over it, not before.
            at(app, 300, NOWHERE);
            at(app, 1600, NOWHERE);
            assert!(out(app), "{name} at 1.5 s");
            at(app, 1700, NOWHERE);
            assert!(!out(app), "{name} after the delay");
            // The play button of a paused game is at the same place.
            app.pass(1800, &[Command::Pause]);
            at(app, 1900, place);
            at(app, 2000, place);
            assert!(out(app), "{name} paused");
        });
    }
    // The plate itself holds it out, and the delay counts from the pointer leaving it.
    with_game("speed-hover-plate", true, |app| {
        at(app, 100, PAUSE_AT);
        at(app, 200, PLATE_AT);
        for now in [1000, 2000, 5000] {
            at(app, now, PLATE_AT);
            assert!(out(app), "{now}");
        }
        at(app, 5100, NOWHERE);
        at(app, 6400, NOWHERE);
        assert!(out(app));
        at(app, 6700, NOWHERE);
        assert!(!out(app));
    });
}

#[test]
fn the_plate_stays_out_above_x1_and_the_key_brings_it_out() {
    with_game("speed-stays", true, |app| {
        app.pass(100, &[]);
        assert!(!out(app));
        app.pass(200, &[X]);
        app.pass(300, &[]);
        assert!(out(app));
        for now in [5_000, 60_000, 600_000] {
            app.pass(now, &[]);
            assert!(out(app), "{now}");
        }
        // Up to x16, then back to x1: it stays 1.5 s more, then hides.
        app.pass(700_000, &[X, X]);
        assert_eq!(speed(app), 16);
        app.pass(800_000, &[X]);
        assert_eq!(speed(app), 1);
        app.pass(801_400, &[]);
        assert!(out(app));
        app.pass(801_700, &[]);
        assert!(!out(app));
    });
}

#[test]
fn a_tap_on_the_pause_button_or_the_date_slot_brings_the_plate_out_for_4_s() {
    for (name, place) in [("pause", PAUSE_AT), ("date", DATE_AT)] {
        with_game(&format!("speed-tap-{name}"), true, |app| {
            app.touch_pointer(true);
            // The pointer of a finger stays where it was: that is no hover.
            at(app, 100, place);
            at(app, 200, place);
            assert!(!out(app), "{name} without a tap");
            tap(app, 300, place);
            app.pass(400, &[]);
            assert!(out(app), "{name}");
            app.pass(4200, &[]);
            assert!(out(app), "{name} at 3.9 s");
            app.pass(4400, &[]);
            assert!(!out(app), "{name} after 4 s");
            // A tap elsewhere does nothing.
            tap(app, 4500, NOWHERE);
            app.pass(4600, &[]);
            assert!(!out(app));
        });
    }
    // The tap on the pause button still pauses.
    with_game("speed-tap-pause", true, |app| {
        app.touch_pointer(true);
        tap(app, 100, PAUSE_AT);
        app.pass(300, &[]);
        app.pass(400, &[]);
        assert!(app.game.as_ref().unwrap().paused);
        assert!(out(app));
    });
}

#[test]
fn the_plate_slides_by_the_clock_and_changes_nothing_in_the_game() {
    let run = |slides: bool, hover: bool| {
        let mut done = None;
        with_game("speed-slide", true, |app| {
            if slides {
                app.slide_speed_plate();
            }
            let y = |app: &mut App| {
                let ui = app.interface().unwrap();
                ui.tree.screen(ui.tree.find(SPEED_BUTTON).unwrap()).1
            };
            let place = if hover { PAUSE_AT } else { NOWHERE };
            app.pass(1000, &[]);
            // 75 ms in, half of the 20 pixels are out; 150 ms in, all of them.
            at(app, 1075, place);
            let half = (out(app), y(app));
            at(app, 1150, place);
            at(app, 1225, place);
            let full = (out(app), y(app));
            done = Some((half, full, hash(app)));
        });
        done.unwrap()
    };
    let (half, full, hashed) = run(true, true);
    assert_eq!((half, full), ((true, 35), (true, 25)));
    // A scripted run has no slide: out at once.
    assert_eq!(run(false, true).0, (true, 25));
    assert_eq!(run(false, true).2, hashed);
    // Out of the pointer's reach it stays in, and the game is the same.
    assert_eq!(run(true, false).0, (false, 45));
    assert_eq!(run(true, false).2, hashed);
}

#[test]
fn the_plate_is_under_the_bar_and_at_least_a_finger() {
    with_game("speed-under", true, |app| {
        app.pass(100, &[]);
        let ui = app.interface().unwrap();
        let plate = ui.tree.find(SPEED_BUTTON).unwrap();
        let e = &ui.tree.elements[plate];
        let siblings = &ui.tree.elements[e.parent.unwrap()].children;
        // Before the pause button and the date slot in its layout (the map view is lower still):
        // the pictures of the bar are drawn over it, and it is hit after them.
        let place = |id| siblings.iter().position(|&c| ui.tree.elements[c].id == id);
        assert!(place(SPEED_BUTTON) < place(1071) && place(SPEED_BUTTON) < place(1030));
        assert!(e.layer < 0);
        let (_, _, w, h) = ui.tree.rect(plate);
        assert!(w >= 40 && h >= 20, "{w}x{h}");
    });
}

/// Wherever the pointer is on the plate, while it slides too, and whatever the width of the text:
/// one line, two lines, wider than the window (128).
#[test]
fn the_tooltip_of_the_plate_leaves_its_label_free() {
    for text in ["Speed", "Game speed: x1 or x4 (key X)", TIP.0, TIP.1] {
        for (slides, x) in [(false, 75), (false, 113), (true, 80)] {
            with_game("speed-tip", true, |app| {
                if slides {
                    app.slide_speed_plate();
                }
                at(app, 1000, NOWHERE);
                at(app, 1040, PAUSE_AT);
                at(app, 1070, PAUSE_AT);
                app.interface()
                    .unwrap()
                    .set_tip(SPEED_BUTTON, text.to_string());
                for now in [1080, 1140, 1170, 1210, 1280, 1400] {
                    at(app, now, (x, 44));
                }
                let ui = app.interface().unwrap();
                assert!(ui.shown(7003) && ui.text(7003) == Some(crate::text::to_cp1252(text)));
                let (tip, plate) = (ui.rect_of(7003).unwrap(), ui.rect_of(SPEED_BUTTON).unwrap());
                assert_eq!(tip.1 + tip.3, plate.1, "{text} at {x}: just above");
                assert!(tip.0 >= 0 && tip.0 <= x, "{text} at {x}");
                // The one of another button is where it was: 30 under the pointer, or above it.
                ui.set_tip(1071, "Pause".into());
                at(app, 1500, PAUSE_AT);
                at(app, 1600, PAUSE_AT);
                let tip = app.interface().unwrap().rect_of(7003).unwrap();
                assert_eq!((tip.0, tip.1 + tip.3), PAUSE_AT);
            });
        }
    }
}

/// The sides run down into the bar's own top edge: its colour, on the sides and the top, and no
/// foot or line of another colour at the bottom edge (the rim under it is the bar's).
#[test]
fn the_plate_continues_the_rim_of_the_bar() {
    for plate in plates() {
        let (w, h) = (plate.width, plate.height);
        assert!(w >= 40 && h >= 20);
        let px = |x: usize, y: usize| plate.rgb[(y * w + x) * 3..][..3].to_vec();
        // Cut top corners, rim on the top and the sides down to the last row.
        assert_eq!(
            (px(0, 0), px(w - 1, 0)),
            (vec![255, 0, 255], vec![255, 0, 255])
        );
        for (x, y) in [
            (w / 2, 0),
            (0, h / 2),
            (w - 1, h / 2),
            (0, h - 1),
            (w - 1, h - 1),
        ] {
            assert_eq!(px(x, y), RIM, "{x},{y}");
        }
        // The inside runs down to the last row: no second rim line over the bar's.
        assert_ne!(px(w / 2, h - 1), RIM);
        assert_eq!(px(w / 2, h - 1), px(w / 2, h - 2));
    }
}
