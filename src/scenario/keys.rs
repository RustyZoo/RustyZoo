//! The goals of a scenario by name (mods 27): each state word of a saved zoo has a key, the goal
//! file and the section the goal is made from, so that a goal file a mod adds or takes away does not
//! shift the states of the others.

use std::collections::{HashMap, VecDeque};

use super::{Body, Goal, Scenario};
use crate::vfs::normalise;
use crate::zoo::Goals;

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
    /// The goal files and the key of each state word [`Scenario::states`] writes.
    pub(crate) fn goal_names(&self) -> Goals {
        let mut words = Vec::new();
        for (goal, file) in self.goals.iter().zip(&self.origin.of_goal) {
            goal.keys(*file, &mut words);
        }
        Goals {
            files: self.origin.files.clone(),
            words,
        }
    }

    /// The state words of a saved zoo, `words`, given to the goals of today by name: the k-th goal
    /// of today with a key takes the word of the k-th saved entry with the same key, a goal with
    /// none takes 0. `None` when the saved names cannot be used, and the words go by position as
    /// the original does: the entries are not as many as the words, or the first file is not this
    /// scenario's.
    pub(crate) fn words_by_name(&self, saved: &Goals, words: &[u32]) -> Option<Vec<u32>> {
        let first = self.origin.files.first()?;
        if saved.words.len() != words.len() || saved.files.first() != Some(first) {
            return None;
        }
        let mut waiting: HashMap<(&str, &str), VecDeque<u32>> = HashMap::new();
        for ((file, name), word) in saved.words.iter().zip(words) {
            let Some(file) = saved.files.get(*file as usize) else {
                continue;
            };
            waiting
                .entry((file, name))
                .or_default()
                .push_back(*word);
        }
        let today = self.goal_names();
        Some(
            (today.words.iter())
                .map(|(file, name)| {
                    let key = (today.files[*file as usize].as_str(), name.as_str());
                    waiting.get_mut(&key).and_then(VecDeque::pop_front)
                })
                .map(|word| word.unwrap_or(0))
                .collect(),
        )
    }
}
