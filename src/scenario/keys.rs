//! The goals of a scenario by name (mods 27): each state word of a saved zoo has a key, the goal
//! file and the section the goal is made from, so that a goal file a mod adds or takes away does not
//! shift the states of the others.

use std::collections::{HashMap, VecDeque};

use super::{Body, Goal, Scenario};
use crate::vfs::normalise;
use crate::zoo::Goals;

/// A goal state a missing mod parked: the normalised goal file, the section and the state.
pub(super) type Parked = (String, String, u32);

/// Where the goals of the list come from: the goal files (normalised, each once, the scenario file
/// first) and the file of each top-level goal.
#[derive(Debug, Default)]
pub(super) struct Origin {
    files: Vec<String>,
    at: HashMap<String, u32>,
    of_goal: Vec<u32>,
}

impl Origin {
    /// The origin of a list that holds the timer, which belongs to the scenario file `main`.
    pub(super) fn new(main: &str) -> Origin {
        let mut origin = Origin::default();
        origin.add(main, 1);
        origin
    }

    /// `n` more top-level goals come from the file `name`.
    pub(super) fn add(&mut self, name: &str, n: usize) {
        let name = normalise(name);
        let next = self.files.len() as u32;
        let at = *self.at.entry(name.clone()).or_insert(next);
        if at == next {
            self.files.push(name);
        }
        self.of_goal.extend(std::iter::repeat_n(at, n));
    }
}

impl Goal {
    /// The key of this goal's state word and of its children's, depth first like the words. The
    /// timer's section name is empty.
    fn keys(&self, file: u32, out: &mut Vec<(u32, String)>) {
        let name = match self.body {
            Body::Timer(_) => String::new(),
            _ => self.name.clone(),
        };
        out.push((file, name));
        if let Body::Complex(c) | Body::Chain(c) = &self.body {
            c.iter().for_each(|g| g.keys(file, out));
        }
    }
}

impl Scenario {
    /// The goal files and the key of each state word [`Scenario::states`] writes, and the goals a
    /// missing mod parked (their files come after the files of the goals, when they are new).
    pub(crate) fn goal_names(&self) -> Goals {
        let mut words = Vec::new();
        for (goal, file) in self.goals.iter().zip(&self.origin.of_goal) {
            goal.keys(*file, &mut words);
        }
        let mut files = self.origin.files.clone();
        let mut parked = Vec::new();
        for (file, name, state) in &self.parked {
            let at = files.iter().position(|f| f == file).unwrap_or_else(|| {
                files.push(file.clone());
                files.len() - 1
            });
            parked.push((at as u32, name.clone(), *state));
        }
        Goals {
            files,
            words,
            parked,
        }
    }

    /// The state words of a saved zoo, `words`, given to the goals of today by name: the k-th goal
    /// of today with a key takes the word of the k-th saved entry with the same key, a goal with
    /// none takes 0. `None` when the saved names cannot be used, and the words go by position as
    /// the original does: the entries are not as many as the words, or the first file is not this
    /// scenario's.
    pub(crate) fn words_by_name(&self, saved: &Goals, words: &[u32]) -> Option<Vec<u32>> {
        self.match_words(saved, words, false)
            .map(|(words, _)| words)
    }

    /// [`Scenario::words_by_name`] for the Enhanced version, which parks the states that no goal of
    /// today takes (mods 27 point 6): the goals parked before stand after the saved entries, and
    /// what is still not taken, with a state other than 0, is parked for the next save.
    pub(crate) fn words_parking(&mut self, saved: &Goals, words: &[u32]) -> Option<Vec<u32>> {
        let (words, parked) = self.match_words(saved, words, true)?;
        self.parked = parked;
        Some(words)
    }

    fn match_words(
        &self,
        saved: &Goals,
        words: &[u32],
        parking: bool,
    ) -> Option<(Vec<u32>, Vec<Parked>)> {
        let first = self.origin.files.first()?;
        let files: Vec<String> = saved.files.iter().map(|f| normalise(f)).collect();
        if saved.words.len() != words.len() || files.first() != Some(first) {
            return None;
        }
        // Every saved entry, in order: the file, the section and the state; the parked ones last.
        let entries: Vec<(&str, &str, u32)> = (saved.words.iter().zip(words))
            .map(|((file, name), word)| (*file, name.as_str(), *word))
            .chain(
                (saved.parked.iter().filter(|_| parking))
                    .map(|(file, name, state)| (*file, name.as_str(), *state)),
            )
            .filter_map(|(file, name, state)| {
                Some((files.get(file as usize)?.as_str(), name, state))
            })
            .collect();
        let mut waiting: HashMap<(&str, &str), VecDeque<usize>> = HashMap::new();
        for (i, (file, name, _)) in entries.iter().enumerate() {
            waiting.entry((file, name)).or_default().push_back(i);
        }
        let today = self.goal_names();
        let mut taken = vec![false; entries.len()];
        let states = today.words.iter().map(|(file, name)| {
            let key = (today.files[*file as usize].as_str(), name.as_str());
            let at = waiting.get_mut(&key).and_then(VecDeque::pop_front);
            at.inspect(|&i| taken[i] = true).map_or(0, |i| entries[i].2)
        });
        let states: Vec<u32> = states.collect();
        let parked = (entries.iter().zip(&taken))
            .filter(|((_, _, state), taken)| parking && !**taken && *state != 0)
            .map(|((file, name, state), _)| (file.to_string(), name.to_string(), *state))
            .collect();
        Some((states, parked))
    }
}
