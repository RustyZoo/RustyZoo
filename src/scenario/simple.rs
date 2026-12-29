//! The rule and the verdict of a simple goal (scenarios 4.2, 6).

use super::*;

impl Simple {
    /// The value of the rule (6): rule 13 reads the ids of the section, the others `rule`.
    pub(super) fn read(&self, env: &Env, states: &[u8], gui: &Gui) -> i32 {
        match self.rule[0] {
            13 => rules::research(&self.ids, env),
            _ => rules::eval(&self.rule, self.value(env), env, states, gui),
        }
    }

    /// The `value` of the goal: with the fixes, the animal care award goals the file gives none
    /// take 3 sick animals (awards 6.4 point 1).
    pub(super) fn value(&self, env: &Env) -> i32 {
        match self.care && env.game.is_some_and(|g| g.world.fixes) {
            true => 3,
            false => self.value,
        }
    }

    /// With the fixes, a goal of rule 1 of a "below" type waits for its month (awards 6.4 point 2).
    pub(super) fn waits(&self, env: &Env) -> bool {
        let below = matches!(self.kind, 1 | 4 | 7);
        let fixes = env.game.is_some_and(|g| g.world.fixes);
        fixes && below && self.rule[0] == 1 && self.rule[2] > env.total_months()
    }

    /// The state the rule value gives (4.2), or none for a type that is not 0 to 8.
    pub(super) fn judge(&self, r: i32, value: i32) -> Option<u8> {
        let (met, yes, no) = match self.kind {
            0..=8 => {
                let met = match self.kind % 3 {
                    0 => r >= value,
                    1 => r < value,
                    _ => r == value,
                };
                match self.kind / 3 {
                    0 => (met, 1, 0),
                    1 => (met, 2, 0),
                    _ => (met, 1, 2),
                }
            }
            _ => return None,
        };
        Some(if met { yes } else { no })
    }
}
