//! The game speed of the enhanced profile (not in the original): x1, x4, x8 or x16. A faster speed
//! runs more simulation steps in the pass where one is due; a step is what it is at x1 (the
//! same length, the same order, the same draws), so a run at x8 is the run at x1 with eight
//! times the steps. The interface, the camera and the viewers' votes keep real time: they are not
//! part of a step. The pause, a question and a scenario's hold stop the steps
//! at any speed, and a pass that runs out of its time budget (a window only) runs fewer steps and
//! never makes them up later.

use std::time::{Duration, Instant};

use super::main_buttons::PAUSE;
use super::*;
use crate::tga::Texture;

/// The most time one pass of a window spends on steps.
pub const STEP_BUDGET: Duration = Duration::from_millis(50);

/// The speed button: a text beside the pause button (no layout has it, so its id is far above
/// the ones of the layouts, but low enough for its tooltip's string number to be its own).
pub(super) const SPEED_BUTTON: i32 = 1_100_000_005;
/// The key that presses it: the typed character x.
pub(super) const SPEED_KEY: u8 = b'x';

/// The plate's place, from the top left of the pause button: right of it, on the top edge of the
/// bar (the plate is 22 high and the pause button 32, the offset counts from the far edge).
const AT: (i32, i32) = (34, -(32 + PLATE.1 as i32));
const PLATE: (usize, usize) = (44, 22);
/// The colours of the text: the bar's quiet green at x1, gold above it; lit and pressed.
const QUIET: [u8; 3] = [96, 176, 96];
const GOLD: [u8; 3] = [240, 200, 90];
const LIT: [u8; 3] = [255, 255, 190];
const PRESSED: [u8; 3] = [255, 160, 40];

const TIP: (&str, &str) = (
    "Game speed: x1, x4, x8 or x16 (key X)",
    "Vitesse du jeu : x1, x4, x8 ou x16 (touche X)",
);

/// The steps a due step of the simulation runs, as an index into [`Speed::STEPS`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Speed(usize);

impl Speed {
    const STEPS: [u32; 4] = [1, 4, 8, 16];

    pub(super) fn steps(self) -> u32 {
        Self::STEPS[self.0]
    }

    /// x1 after x16, else the next one.
    fn next(self) -> Speed {
        Speed((self.0 + 1) % Self::STEPS.len())
    }

    fn label(self) -> String {
        format!("x{}", self.steps())
    }
}

/// The three plates (at rest, lit, pressed): dark green with a light top and left edge and a dark
/// bottom and right one (the other way round when pressed), the top corners cut, the bottom row
/// the bar's own rim so that the plate is a part of the bar. The key colour is not drawn.
fn plates() -> [Texture; 3] {
    const KEY: [u8; 3] = [255, 0, 255];
    const RIM: [u8; 3] = [123, 125, 90];
    let make = |fill: [u8; 3], light: [u8; 3], dark: [u8; 3]| {
        let (w, h) = PLATE;
        let mut rgb = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            for x in 0..w {
                let cut = y + x < 3 || y + (w - 1 - x) < 3;
                rgb.extend(match () {
                    _ if cut => KEY,
                    _ if y == h - 1 => RIM,
                    _ if y == 0 || x == 0 => light,
                    _ if y == h - 2 || x == w - 1 => dark,
                    _ => fill,
                });
            }
        }
        Texture {
            width: w,
            height: h,
            rgb,
        }
    };
    let (light, dark) = ([120, 145, 92], [16, 28, 16]);
    [
        make([33, 48, 24], light, dark),
        make([52, 74, 38], [150, 175, 118], dark),
        make([20, 30, 14], dark, light),
    ]
}

impl App<'_> {
    /// A game opens: the simulation's clock starts again, and the speed is x1.
    pub(super) fn restart_simulation(&mut self) {
        self.timers.forget_simulation();
        self.speed = Speed::default();
    }

    /// The steps a due step runs now: 1 except in a game of the enhanced profile at a faster
    /// speed.
    fn speed_steps(&self) -> u32 {
        match self.game.is_some() && self.options.speeds {
            true => self.speed.steps(),
            false => 1,
        }
    }

    /// The button, added once beside the pause button (the enhanced profile only), and its label,
    /// which follows the speed.
    pub(super) fn speed_button(&mut self) {
        if self.game.is_none() || !self.options.speeds {
            return;
        }
        let (label, fast) = (self.speed.label().into_bytes(), self.speed.steps() > 1);
        let size = (self.frame.width as i32, self.frame.height as i32);
        let fr = crate::bugreport::french(self.renderer.vfs().root());
        let Some(ui) = &mut self.ui else { return };
        if ui.text(SPEED_BUTTON).is_none() {
            let colors = [QUIET, LIT, PRESSED];
            let added =
                ui.add_plate_button((PAUSE, STATUS_DATE), SPEED_BUTTON, AT, plates(), colors);
            if !added {
                return;
            }
            ui.set_tip(SPEED_BUTTON, (if fr { TIP.1 } else { TIP.0 }).into());
            ui.reveal(SPEED_BUTTON, true);
            ui.resize(size.0, size.1);
        }
        if ui.text(SPEED_BUTTON).as_deref() != Some(&label) {
            ui.set_text(SPEED_BUTTON, &label);
            // Gold above x1, so that a fast game is seen at a glance.
            ui.set_fore_color(SPEED_BUTTON, if fast { GOLD } else { QUIET });
        }
    }

    /// The speed after the one now (the button, the key, the pad).
    pub(super) fn cycle_speed(&mut self) {
        if self.game.is_none() || !self.options.speeds {
            return;
        }
        self.speed = self.speed.next();
        self.lines.dev.push(format!("steps {}", self.speed.steps()));
        self.speed_button();
    }

    /// The simulation's part of a pass: one step of `step` ms, then, at a faster speed, the
    /// same step again for as many times as the speed says. Between two steps the pass does what
    /// the end of one pass and the start of the next do, so that `n` steps of one pass leave the
    /// game as `n` passes at x1 would. A pause, a question, a hold of the scenario or the time
    /// budget ends the run of steps. Gives whether the last step ended a month, and the hashes of
    /// the months that ended earlier.
    pub(super) fn run_steps(&mut self, step: u32, modal: bool, held: bool) -> (bool, Vec<String>) {
        let began = Instant::now();
        let mut month_end = self.one_step(step, modal, held);
        let mut hashes = Vec::new();
        for _ in 1..self.speed_steps() {
            if month_end.is_none() || self.step_budget.is_some_and(|b| began.elapsed() >= b) {
                break;
            }
            let ended = month_end.take().unwrap_or(false);
            self.autosaves(ended);
            self.scenario_effects();
            if !self.scenario_held() && !self.question_open() {
                self.scenario_over();
            }
            if let (true, Some(game)) = (ended, &self.game) {
                let hash = crate::sim::hash::state(&self.sim, &game.world, &game.money);
                hashes.push(format!("hash {hash:016x}"));
            }
            if !self.marks.waiting() {
                self.scenario_effects();
            }
            self.scenario_sync();
            month_end = self.one_step(step, self.modal(), self.scenario_held());
        }
        (month_end.unwrap_or(false), hashes)
    }

    /// One step of the simulation and what the app does with its report. `None` when no step ran
    /// (the game is paused, a question is open or the scenario holds the game); else whether
    /// the step ended a month.
    fn one_step(&mut self, step: u32, modal: bool, held: bool) -> Option<bool> {
        let game = self
            .game
            .as_mut()
            .filter(|g| !(g.paused || modal || held))?;
        let data = Library {
            catalogue: self.renderer.catalogue(),
            vfs: self.renderer.vfs(),
            timings: &self.timings,
        };
        // The session flags go in with the step, and come back as the rules left them.
        game.world.units.cheat = self.cheats.flags;
        game.world.units.hearing = game.hearing();
        game.world.units.eggs_hatch_fast = self.cheats.eggs_hatch_fast;
        let (season, cat) = (&mut self.cheats.season, self.renderer.catalogue());
        let (vehicles, mut trio) = (&mut game.vehicles, false);
        let report = self.sim.step_hooked(crate::sim::Step {
            data: &data,
            cat,
            world: &mut game.world,
            money: &mut game.money,
            ms: step,
            update: &mut |_, _, _| {},
            created: &mut |sim, world| {
                trio = world.units.cheat.lions_tigers_bears;
                crate::cheat::guest_flights(season, &data, cat, sim, world, vehicles)
            },
        });
        self.cheats.flags = game.world.units.cheat;
        if report.month_end {
            self.money_events.push(format!(
                "month {} year {}",
                game.money.month, game.money.year
            ));
        }
        if report.water_moved {
            self.exhibits_told();
        }
        self.status_told(report.bars);
        if report.arrived {
            self.guest_created(trio);
        }
        self.research_done();
        Some(report.month_end)
    }
}
