//! The game speed of the enhanced profile (not in the original): x1, x4, x8 or x16. A faster speed
//! runs more simulation steps in the pass where one is due; a step is what it is at x1 (the
//! same length, the same order, the same draws), so a run at x8 is the run at x1 with eight
//! times the steps. The speed shows on a plate that slides out of the bar's top edge while the
//! pointer is near it, and stays out above x1. The interface, the camera and the viewers' votes keep real time: they are not
//! part of a step. The pause, a question and a scenario's hold stop the steps
//! at any speed, and a pass that runs out of its time budget (a window only) runs fewer steps and
//! never makes them up later.

use std::time::{Duration, Instant};

use super::main_buttons::{PAUSE, PLAY};
use super::*;
use crate::tga::Texture;

/// The most time one pass of a window spends on steps.
pub const STEP_BUDGET: Duration = Duration::from_millis(50);

/// The speed button: a text beside the pause button (no layout has it, so its id is far above
/// the ones of the layouts, but low enough for its tooltip's string number to be its own).
pub(super) const SPEED_BUTTON: i32 = 1_100_000_005;
/// The key that presses it: the typed character x.
pub(super) const SPEED_KEY: u8 = b'x';

/// The plate's size, at least a finger's (40 by 20), and its place: right of the pause button,
/// resting on the top edge of the bar (the pause button is 32 high and the bar's edge one pixel
/// above it; the offset counts from the far edge of the button and grows as the plate slides out).
const PLATE: (usize, usize) = (40, 20);
const X_AT: i32 = 34;
const SLIDE_MS: u64 = 150;

/// The plate's `y` from the far edge of the pause button when `px` pixels of it are out.
fn plate_y(px: i32) -> i32 {
    -(33 + px)
}
/// How long the plate stays out after the pointer left, and after a tap (real time).
const STAY_MS: u64 = 1500;
const TAP_MS: u64 = 4000;
/// The colours of the text: the bar's quiet green at x1, gold above it; lit and pressed.
const QUIET: [u8; 3] = [96, 176, 96];
const GOLD: [u8; 3] = [240, 200, 90];
const LIT: [u8; 3] = [255, 255, 190];
const PRESSED: [u8; 3] = [255, 160, 40];

pub(super) const TIP: (&str, &str) = (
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

/// The colour of the bar's top edge at the place of the plate, and the colour that is not drawn.
pub(super) const RIM: [u8; 3] = [115, 121, 82];
const KEY: [u8; 3] = [255, 0, 255];

/// The three plates (at rest, lit, pressed): a slot in the colours of the bar, framed by its rim
/// (the top and the two sides, the top corners cut) and one darker line inside. Nothing is drawn
/// on the bar's own top edge, which the sides run into, so the plate is a part of it. The key
/// colour is not drawn.
pub(super) fn plates() -> [Texture; 3] {
    let make = |fill: [u8; 3], shade: [u8; 3]| {
        let (w, h) = PLATE;
        let mut rgb = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            for x in 0..w {
                let cut = x + y < 2 || (w - 1 - x) + y < 2;
                rgb.extend(match () {
                    _ if cut => KEY,
                    _ if y == 0 || x == 0 || x == w - 1 => RIM,
                    _ if y == 1 || x == 1 || x == w - 2 => shade,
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
    [
        make([30, 44, 22], [57, 60, 41]),
        make([48, 68, 36], [74, 85, 58]),
        make([18, 26, 12], [33, 32, 24]),
    ]
}

/// The plate's drawer: how far out of the bar it is and how long it stays. Interface only: no
/// step, no log line, nothing saved.
#[derive(Default)]
pub(super) struct Drawer {
    /// The clock (ms) up to which it stays out, and how far out it is, in ms of the slide.
    stay: u64,
    out: u64,
    /// The clock of the last pass, and of the one before.
    pub(super) now: u64,
    seen: u64,
    /// A window of a player slides it; a scripted run shows or hides it at once.
    pub(super) slides: bool,
    /// The pointer is a finger's: it stays where the finger was, so it is no hover.
    pub(super) touch: bool,
}

impl Drawer {
    fn keep(&mut self, ms: u64) {
        self.stay = self.stay.max(self.now.saturating_add(ms));
    }

    /// How many pixels of the plate are out.
    fn pixels(&self) -> i32 {
        (self.out * PLATE.1 as u64 / SLIDE_MS) as i32
    }
}

impl App<'_> {
    /// A game opens: the simulation's clock starts again, and the speed is x1.
    pub(super) fn restart_simulation(&mut self) {
        self.timers.forget_simulation();
        self.speed = Speed::default();
        (self.drawer.stay, self.drawer.out) = (0, 0);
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
            let at = (X_AT, plate_y(0));
            let added =
                ui.add_plate_button((PAUSE, STATUS_DATE), SPEED_BUTTON, at, plates(), colors);
            if !added {
                return;
            }
            ui.set_tip(SPEED_BUTTON, (if fr { TIP.1 } else { TIP.0 }).into());
            // Behind the bar until the drawer says (`speed_drawer`).
            ui.reveal(SPEED_BUTTON, false);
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
        // Back at x1 the plate stays a moment, then goes; above it, it stays out.
        self.drawer.keep(STAY_MS);
    }

    /// Whether the pointer is over the pause (or play) button, the date slot or the part of the
    /// plate that is out.
    fn pointer_over_drawer(&self) -> bool {
        let Some(ui) = &self.ui else { return false };
        let (px, py) = (i64::from(ui.pointer().0), i64::from(ui.pointer().1));
        let inside = |r: Option<(i32, i32, i32, i32)>| {
            r.is_some_and(|(x, y, w, h)| {
                (i64::from(x)..i64::from(x) + i64::from(w)).contains(&px)
                    && (i64::from(y)..i64::from(y) + i64::from(h)).contains(&py)
            })
        };
        let plate = ui
            .rect_of(SPEED_BUTTON)
            .map(|(x, y, w, _)| (x, y, w, self.drawer.pixels()));
        [PAUSE, PLAY, STATUS_DATE]
            .iter()
            .any(|&id| inside(ui.rect_of(id)))
            || inside(plate)
    }

    /// A press of the pointer: on a touch screen, a tap on the pause button, the date slot or the
    /// plate brings the plate out for a while (the hover of a mouse does that otherwise).
    pub(super) fn speed_tap(&mut self) {
        if self.options.speeds && self.drawer.touch && self.pointer_over_drawer() {
            self.drawer.keep(TAP_MS);
        }
    }

    /// The plate's drawer, at the clock of the pass: out while the speed is above x1, while the
    /// pointer is over the pause button, the date slot or the plate and for a moment after, and
    /// after a tap; it slides out of the bar and back in `SLIDE_MS` (at once in a run that is not
    /// a player's window), so that the picture of a scripted run does not depend on the machine.
    pub(super) fn speed_drawer(&mut self) {
        if self.game.is_none() || !self.options.speeds {
            return;
        }
        let hovered = !self.drawer.touch && self.pointer_over_drawer();
        let fast = self.speed.steps() > 1;
        let d = &mut self.drawer;
        let now = d.now;
        // A clock that went back (a new script) cannot keep it out for long.
        d.stay = d.stay.min(now.saturating_add(TAP_MS));
        let dt = now.saturating_sub(d.seen);
        d.seen = now;
        if hovered {
            d.keep(STAY_MS);
        }
        let want = fast || now < d.stay;
        d.out = match (d.slides, want) {
            (false, _) => {
                if want {
                    SLIDE_MS
                } else {
                    0
                }
            }
            (true, true) => (d.out + dt).min(SLIDE_MS),
            (true, false) => d.out.saturating_sub(dt),
        };
        let px = d.pixels();
        let size = (self.frame.width as i32, self.frame.height as i32);
        if let Some(ui) = &mut self.ui
            && ui.slide_plate(SPEED_BUTTON, plate_y(px), px > 0)
        {
            ui.resolve_again(size.0, size.1);
        }
        // The tooltip goes above the plate as it is once out, so that the label can be read.
        if let Some(ui) = &mut self.ui
            && let Some((_, y, ..)) = ui.rect_of(SPEED_BUTTON)
        {
            ui.set_tip_top(SPEED_BUTTON, y + px - PLATE.1 as i32);
        }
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
