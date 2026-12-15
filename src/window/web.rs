//! The browser's loop of the web build: the page cannot be blocked, so the game is a turn that the
//! browser's timer calls (`emscripten_set_main_loop_arg`), and `main` returns after the first
//! turn is set. The game lives on the heap until the run is over. The turn says when it is to be
//! called again; the end of the run is the exit of the program.

use std::ffi::c_void;

use super::game::Game;
use crate::CliError;

// "C-unwind": the exit of the program is an exception that the browser's code catches.
unsafe extern "C-unwind" {
    fn emscripten_set_main_loop_arg(
        turn: extern "C-unwind" fn(*mut c_void),
        arg: *mut c_void,
        fps: i32,
        simulate_infinite_loop: i32,
    );
    fn emscripten_set_main_loop_timing(mode: i32, value: i32) -> i32;
    fn emscripten_cancel_main_loop();
    fn emscripten_force_exit(status: i32) -> !;
    /// A number that the page changes when the saved games changed (`web/page.js`).
    fn rustyzoo_saves_generation() -> i32;
    /// Tells the page that the start-up is over (`web/page.js`).
    fn rustyzoo_started();
}

/// Tells the page that the start-up is over.
pub fn started() {
    // SAFETY: a call to the page, which takes no argument.
    unsafe { rustyzoo_started() }
}

/// The page's number of changes of the saved games.
pub fn saves_generation() -> i32 {
    // SAFETY: a call to the page, which reads a number.
    unsafe { rustyzoo_saves_generation() }
}

/// The timing mode of a call after a number of milliseconds (`EM_TIMING_SETTIMEOUT`).
const AFTER: i32 = 0;

/// Hands the game to the browser's timer, which calls its turns from now on.
pub fn start(game: Game<'_>) {
    let game: *mut Game<'_> = Box::into_raw(Box::new(game));
    // SAFETY: the game is kept until the last turn takes it back; the lifetime of its data (the
    // game files) is the page's, as `window::run` says.
    unsafe {
        emscripten_set_main_loop_arg(turn, game.cast(), 0, 0);
        emscripten_set_main_loop_timing(AFTER, 0);
    }
}

extern "C-unwind" fn turn(arg: *mut c_void) {
    // SAFETY: `arg` is the game of `start`, which only the turns use, one at a time.
    let game = unsafe { &mut *arg.cast::<Game<'static>>() };
    match rustyzoo::crash::guard(|| game.frame()) {
        Ok(true) => {
            // SAFETY: called from a turn of the loop.
            unsafe { emscripten_set_main_loop_timing(AFTER, game.next.clamp(1, 1000) as i32) };
        }
        done => {
            // SAFETY: the last turn: the game is not used again.
            let game = unsafe { Box::from_raw(arg.cast::<Game<'static>>()) };
            // SAFETY: called from a turn of the loop.
            unsafe { emscripten_cancel_main_loop() };
            let ended = done.and_then(|_| game.finish());
            let code = match ended {
                Ok(()) => 0,
                Err(CliError::Failed(err)) => {
                    eprintln!("rustyzoo: {err}");
                    1
                }
                Err(CliError::Usage) => 2,
            };
            // SAFETY: the program ends; the page hears of it by `onExit`.
            unsafe { emscripten_force_exit(code) }
        }
    }
}
