//! Smooth scrolling (the enhanced profile, `[RustyZoo] smoothScroll=1`): the held scroll keys and
//! the screen edge move the view by pixels at a speed that eases in and out, through the
//! [`Command::Pan`] of the fingers, instead of in steps.

use rustyzoo::app::Command;
use rustyzoo::config::Config;
use rustyzoo::profile::{Profile, SECTION};
use rustyzoo::timing::ini_whole;

/// The setting: 1 turns it on.
pub const KEY: &str = "smoothScroll";

/// How fast the speed nears the one asked for, in seconds.
const TAU_S: f32 = 0.08;
/// Under this speed, in pixels a second, a view that nothing moves stops.
const STOP: f32 = 12.0;
/// The longest time one turn moves the view for: a slow turn is no jump.
const MAX_DT_MS: u64 = 50;

/// Whether the settings `ini` ask for it: off when missing or not a number.
pub fn wanted(ini: &Config) -> bool {
    ini_whole(ini, SECTION, KEY).is_some_and(|n| n != 0)
}

/// The movement of the view.
#[derive(Debug, Default)]
pub struct Glide {
    /// Pixels of the game a second.
    speed: (f32, f32),
    /// The part of a pixel left over.
    carry: (f32, f32),
    /// The time of the last turn, while the view moves.
    last: Option<u64>,
}

impl Glide {
    /// The glide of a player's window, if the settings turn it on.
    pub fn open(ini: &Config, profile: Profile) -> Option<Glide> {
        (wanted(ini) && profile == Profile::Enhanced).then(Glide::default)
    }

    /// Whether the view moves.
    #[cfg(test)]
    fn moving(&self) -> bool {
        self.last.is_some()
    }

    /// A turn at `now` (ms) that asks for the speed `target`: the pan it makes, if any.
    pub fn tick(&mut self, now: u64, target: (f32, f32)) -> Option<Command> {
        if target == (0.0, 0.0) && self.speed.0.hypot(self.speed.1) < STOP {
            *self = Glide::default();
            return None;
        }
        // The first turn only starts the clock: the loop may have slept.
        let last = self.last.replace(now).unwrap_or(now);
        let dt = now.saturating_sub(last).min(MAX_DT_MS) as f32 / 1000.0;
        let decay = (-dt / TAU_S).exp();
        let axis = |speed: &mut f32, carry: &mut f32, target: f32| {
            let moved = *carry + target * dt + (*speed - target) * TAU_S * (1.0 - decay);
            *speed = target + (*speed - target) * decay;
            *carry = moved.fract();
            moved as i32
        };
        let x = axis(&mut self.speed.0, &mut self.carry.0, target.0);
        let y = axis(&mut self.speed.1, &mut self.carry.1, target.1);
        ((x, y) != (0, 0)).then_some(Command::Pan(x, y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pixels of each turn of `step` ms: `held` ms at 960 pixels a second, then let go.
    fn run(step: u64, held: u64) -> Vec<i32> {
        let mut glide = Glide::default();
        let mut moves = Vec::new();
        for now in (0..3000).step_by(step as usize) {
            let target = if now < held { 960.0 } else { 0.0 };
            moves.push(match glide.tick(now, (target, 0.0)) {
                Some(Command::Pan(x, 0)) => x,
                None => 0,
                other => panic!("{other:?}"),
            });
        }
        assert!(!glide.moving(), "it stops");
        moves
    }

    #[test]
    fn it_eases_in_and_out_and_goes_as_far_at_any_frame_rate() {
        for step in [4, 8, 16, 33] {
            let moves = run(step, 1000);
            let total: i32 = moves.iter().sum();
            assert!((920..=990).contains(&total), "{step} ms: {total}");
            assert!(moves.iter().all(|&x| x >= 0), "{step} ms: never back");
            let most = *moves.iter().max().unwrap();
            assert!(most <= (960 * step / 1000) as i32 + 1, "{step} ms: {most}");
        }
        let moves = run(8, 1000);
        assert!(moves[1] < moves[60], "eases in");
        assert!(moves[127] > 0 && moves[127] < moves[60], "eases out");
    }

    #[test]
    fn a_long_turn_is_no_jump_and_rest_asks_for_nothing() {
        let mut glide = Glide::default();
        assert_eq!(glide.tick(0, (0.0, 0.0)), None);
        assert!(!glide.moving());
        assert_eq!(glide.tick(60_000, (0.0, -960.0)), None, "starts the clock");
        assert!(glide.moving());
        let Some(Command::Pan(0, y)) = glide.tick(120_000, (0.0, -960.0)) else {
            panic!("no pan");
        };
        assert!((-48..0).contains(&y), "{y}");
    }

    #[test]
    fn only_the_setting_in_the_enhanced_profile_turns_it_on() {
        let on = |text: &str, profile| {
            Glide::open(&Config::parse(text.as_bytes()).unwrap(), profile).is_some()
        };
        assert!(on("[RustyZoo]\nsmoothScroll=1\n", Profile::Enhanced));
        assert!(!on("[RustyZoo]\nsmoothScroll=1\n", Profile::Faithful));
        for text in [
            "",
            "[RustyZoo]\nsmoothScroll=0\n",
            "[RustyZoo]\nsmoothScroll=x\n",
        ] {
            assert!(!on(text, Profile::Enhanced), "{text:?}");
        }
    }
}
