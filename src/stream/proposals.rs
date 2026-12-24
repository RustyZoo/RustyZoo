//! The names the viewers propose for the next newborn animal. While a round runs ([`super::votes`])
//! each viewer has one proposal, the last one. At its end one of them is drawn, each viewer having
//! the same chance, and waits for a newborn.
//!
//! The threads that hear the viewers put the proposals here, so a rush costs the game nothing. The
//! filter of the names reads a file, so only what is drawn goes through it; until then a proposal is
//! told to the feed of the bots alone, never to the overlay, a log or a file.

use std::collections::BTreeMap;

use super::viewers::line;

/// The most viewers with a proposal in a round.
const VIEWERS: usize = 10_000;
/// The most proposals drawn before none is kept.
const TRIES: usize = 50;
/// The most new proposals told to the feed at a time: a rush would close it.
const TOLD: usize = 50;

/// A name that a viewer proposes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    /// The number of the request; 0 until it has one.
    pub number: u32,
    pub viewer: String,
    /// The viewer's own name, as [`super::names::cut`] makes it; empty when a bot sent it, which
    /// gives the id only.
    pub by: String,
    /// The proposed name, as [`super::names::short`] makes it: not filtered yet.
    pub name: String,
}

impl Proposal {
    fn told(&self, state: &str, why: Option<&str>) -> String {
        let told = (self.number, "propose", &*self.viewer, &*self.name);
        line(told, state, why)
    }

    /// Whether `who` is its number, or the name of its viewer in any case.
    fn is(&self, who: &str) -> bool {
        who.parse() == Ok(self.number) || self.by.to_lowercase() == who.to_lowercase()
    }
}

struct Row {
    proposal: Proposal,
    /// It can be drawn: the streamer accepted it, or need not.
    accepted: bool,
    /// The feed knows it.
    told: bool,
}

#[derive(Default)]
pub(super) struct Proposals {
    /// The streamer accepts each one.
    approval: bool,
    /// A round runs.
    open: bool,
    /// By the viewer's id.
    rows: BTreeMap<String, Row>,
    /// The drawn one, its name filtered, which waits for a newborn until the run ends.
    drawn: Option<Proposal>,
    /// The drawn name was taken back since the last [`Proposals::taken_back`].
    back: bool,
    /// The lines for the feed.
    told: String,
}

impl Proposals {
    pub(super) fn new(approval: bool) -> Proposals {
        Proposals {
            approval,
            ..Proposals::default()
        }
    }

    /// Starts a round, or ends one without a draw. The drawn name stays.
    pub(super) fn open(&mut self, open: bool) {
        self.open = open;
        self.rows.clear();
    }

    /// The viewer has this proposal in place of the last; nothing happens when no round runs.
    pub(super) fn propose(&mut self, proposal: Proposal) {
        let room = self.rows.len() < VIEWERS || self.rows.contains_key(&proposal.viewer);
        if self.open && room {
            let row = Row {
                accepted: !self.approval,
                told: false,
                proposal,
            };
            self.rows.insert(row.proposal.viewer.clone(), row);
        }
    }

    /// The number of the oldest proposal that `who`, a number or a viewer's name, can mean: one the
    /// streamer has not accepted (`yes`), or any, the drawn one too.
    pub(super) fn called(&self, yes: bool, who: &str) -> Option<u32> {
        let rows = self.rows.values().filter(|r| !yes || !r.accepted);
        let drawn = self.drawn.iter().filter(|_| !yes);
        let all = rows.map(|r| &r.proposal).chain(drawn);
        all.filter(|p| p.is(who)).map(|p| p.number).min()
    }

    /// The streamer accepts the proposal with this number.
    pub(super) fn accept(&mut self, number: u32) {
        let mut rows = self.rows.values_mut();
        if let Some(row) = rows.find(|r| !r.accepted && r.proposal.number == number) {
            (row.accepted, row.told) = (true, true);
            self.told += &row.proposal.told("waiting", None);
        }
    }

    /// Drops the proposals `of` picks, the drawn one too.
    pub(super) fn drop_all(&mut self, of: impl Fn(&Proposal) -> bool, why: &str) {
        let gone = self.rows.extract_if(.., |_, r| of(&r.proposal));
        let mut gone: Vec<_> = gone.map(|r| r.1.proposal).collect();
        let drawn = self.drawn.take_if(|p| of(p));
        self.back |= drawn.is_some();
        gone.extend(drawn);
        for proposal in &gone {
            self.told += &proposal.told("refused", Some(why));
        }
    }

    /// Ends the round and draws the name that waits for a newborn, among those that can be drawn;
    /// one that `fit` refuses gives its place to another. `Err` without a name: whether there was
    /// a proposal.
    pub(super) fn draw(&mut self, fit: impl Fn(&str) -> Option<String>) -> Result<String, bool> {
        self.open = false;
        let rows = std::mem::take(&mut self.rows);
        let any = !rows.is_empty();
        let mut rows: Vec<_> = rows.into_values().filter(|r| r.accepted).collect();
        for _ in 0..TRIES.min(rows.len()) {
            let mut proposal = rows.swap_remove(super::votes::pick(rows.len())).proposal;
            if let Some(name) = fit(&proposal.name) {
                proposal.name.clone_from(&name);
                self.told += &proposal.told("drawn", None);
                self.drawn = Some(proposal);
                return Ok(name);
            }
            self.told += &proposal.told("refused", Some("name"));
        }
        Err(any)
    }

    /// Whether a drawn name waits for a newborn.
    pub(super) fn waits(&self) -> bool {
        self.drawn.is_some()
    }

    /// The drawn name, for the newborn that takes it now.
    pub(super) fn give(&mut self) -> Option<String> {
        let drawn = self.drawn.take()?;
        self.told += &drawn.told("taken", None);
        Some(drawn.name)
    }

    /// Whether the drawn name was refused or its viewer forgotten since the last call.
    pub(super) fn taken_back(&mut self) -> bool {
        std::mem::take(&mut self.back)
    }

    /// The lines for the feed since the last call, the oldest of the new proposals first.
    pub(super) fn take_told(&mut self) -> String {
        let state = if self.approval { "approval" } else { "waiting" };
        let mut new: Vec<_> = self.rows.values_mut().filter(|r| !r.told).collect();
        new.sort_by_key(|r| r.proposal.number);
        for row in new.into_iter().take(TOLD) {
            row.told = true;
            self.told += &row.proposal.told(state, None);
        }
        std::mem::take(&mut self.told)
    }
}

#[cfg(test)]
mod tests;
