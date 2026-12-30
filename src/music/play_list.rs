//! When the building sounds may start (guest buildings 10.2 points 3 and 8, sound 9.2). A voice that
//! played stays in the play list until a sweep, about every 2 seconds, releases it, and takes no
//! new start before. The clock is the program's, not the simulation's: the sounds of a step only
//! ask, and nothing of this reaches the game, its hash or a replay.

use super::{LoopTurn, START_LIMIT};
use std::collections::BTreeSet;

/// The sweep comes once more than this of unpaused time has gone by, in milliseconds.
const SWEEP_MS: u64 = 2000;
/// The most `B + X` of a building's ambient sound may be, the global term left out.
const AMBIENT_LIMIT: i32 = 2200;
/// The time from the start of one building's ambient sound to the next one's.
const AMBIENT_MS: u64 = 1000;

/// The voices in the play list and the next start of an ambient sound. Times are in milliseconds
/// of the program.
#[derive(Debug, Default)]
pub struct PlayList {
    listed: BTreeSet<String>,
    now: u64,
    since: u64,
    next: u64,
}

impl PlayList {
    /// The time is `now`: the sweep releases the voices that are not `playing`. A paused game
    /// sweeps nothing.
    pub fn advance(&mut self, now: u64, paused: bool, playing: impl Fn(&str) -> bool) {
        let gone = now.saturating_sub(std::mem::replace(&mut self.now, now));
        if paused {
            return;
        }
        self.since = self.since.saturating_add(gone);
        if self.since > SWEEP_MS {
            self.since = 0;
            self.listed.retain(|voice| playing(voice));
        }
    }

    /// Whether `voice` may start: it is not in the list, and now it is, whether its sum lets it
    /// play or not.
    pub fn takes(&mut self, voice: &str) -> bool {
        self.listed.insert(voice.to_string())
    }

    /// Another zoo opened: its buildings have voices of their own.
    pub fn clear(&mut self) {
        self.listed.clear();
    }

    /// The turn of the ambient sound `voice` of a building, `near` being its `B + X` and `global`
    /// the global term. The buildings take their turns in entity list order, and one of them
    /// starts in each second; a start refused for its whole sum uses that second up too.
    pub fn ambient(&mut self, voice: &str, playing: bool, near: i32, global: i32) -> LoopTurn {
        match (playing, near <= AMBIENT_LIMIT) {
            (true, true) => LoopTurn::Refresh,
            (true, false) => LoopTurn::Stop,
            (false, true) if self.now >= self.next && self.takes(voice) => {
                self.next = self.now.saturating_add(AMBIENT_MS);
                match global.saturating_add(near) <= START_LIMIT {
                    true => LoopTurn::Start,
                    false => LoopTurn::Idle,
                }
            }
            (false, _) => LoopTurn::Idle,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use LoopTurn::*;

    #[test]
    fn a_voice_takes_no_new_start_before_the_sweep_released_it() {
        let mut list = PlayList::default();
        assert!(list.takes("a"));
        assert!(!list.takes("a"), "it plays");
        assert!(list.takes("b"), "each building has its own");
        // It ended, and waits for the sweep, which a pause holds up.
        list.advance(2000, false, |_| false);
        list.advance(9000, true, |_| false);
        assert!(!list.takes("a"));
        list.advance(9001, false, |v| v == "b");
        assert!(list.takes("a"));
        assert!(!list.takes("b"), "it still plays");
        list.clear();
        assert!(list.takes("b"));
    }

    #[test]
    fn an_ambient_sound_starts_and_stops_at_2200_without_the_global_term() {
        let mut list = PlayList::default();
        assert_eq!(list.ambient("a", false, 2201, 0), Idle);
        assert_eq!(list.ambient("a", false, 2200, 1485), Start);
        assert_eq!(list.ambient("a", true, 2200, 1485), Refresh);
        assert_eq!(list.ambient("a", true, 2201, 0), Stop);
        // Near again: it waits for the sweep.
        list.advance(1500, false, |_| false);
        assert_eq!(list.ambient("a", false, 0, 0), Idle);
        list.advance(2001, false, |_| false);
        assert_eq!(list.ambient("a", false, i32::MIN, i32::MIN), Start);
    }

    #[test]
    fn one_ambient_sound_starts_in_each_second_in_list_order() {
        let mut list = PlayList::default();
        let mut started: Vec<(u64, &str)> = Vec::new();
        for now in (0..=3000).step_by(20) {
            let on: Vec<&str> = started.iter().map(|s| s.1).collect();
            list.advance(now, false, |v| on.contains(&v));
            for voice in ["c", "a", "b"] {
                if list.ambient(voice, on.contains(&voice), 100, 0) == Start {
                    started.push((now, voice));
                }
            }
        }
        assert_eq!(started, [(0, "c"), (1000, "a"), (2000, "b")]);
    }

    #[test]
    fn a_start_refused_by_the_main_volume_uses_its_second_up() {
        let mut list = PlayList::default();
        assert_eq!(list.ambient("far", false, 1001, 5000), Idle);
        assert_eq!(list.ambient("near", false, 1000, 5000), Idle);
        list.advance(1000, false, |_| false);
        assert_eq!(list.ambient("far", false, 1001, 5000), Idle);
        assert_eq!(list.ambient("near", false, 1000, 5000), Start);
    }
}
