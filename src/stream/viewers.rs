//! What is decided about the viewers before a command reaches the game, and the list of the guests
//! that carry their names, `viewers.json` in the user folder (its owner's only on Unix). A row
//! holds the viewer's id, the name, the guest with its own name and the date, and goes after
//! [`KEPT`]. The list is told nowhere else: no save, log, report or statistic reads it.
//!
//! Ids are not unique across zoos and saved games, so a row counts only while the guest with its id
//! carries its name ([`Viewers::living`]).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::Intent;
use crate::app::{Command, External, NAME_LIMIT};
use crate::mcp::json::{self, Json};
use crate::{profile, userdir};

pub const LIST_FILE: &str = "viewers.json";
/// The settings under `[RustyZoo]`: the most viewer guests in the zoo, and the seconds before a
/// viewer may join again.
pub const CAP: (&str, u32) = ("viewerGuests", 50);
pub const COOLDOWN: (&str, u32) = ("viewerCooldown", 300);
/// The seconds between two joins, whoever they are.
const PAUSE: u64 = 5;
/// The seconds a row is kept: 30 days.
const KEPT: u64 = 30 * 24 * 60 * 60;

/// A guest that was given a viewer's name.
#[derive(Debug, Clone, PartialEq)]
struct Row {
    viewer: String,
    name: String,
    guest: u32,
    /// The guest's own name.
    original: String,
    /// Seconds since 1970.
    date: u64,
}

/// The list and the limits. Every date is given by the caller, in seconds since 1970; a clock that
/// was set back counts as one that went on.
pub struct Viewers {
    dir: PathBuf,
    /// Oldest first.
    rows: Vec<Row>,
    /// The joins that a cooldown still counts, oldest first; kept in memory only.
    recent: Vec<(String, u64)>,
    /// The viewer and the name of the join handed to the game.
    asked: Option<(String, String)>,
    cap: u32,
    cooldown: u64,
}

impl Viewers {
    /// The list and the settings of the user folder `dir`, without the rows that are too old.
    pub fn open(dir: &Path, now: u64) -> Viewers {
        let mut viewers = Viewers {
            dir: dir.into(),
            rows: Vec::new(),
            recent: Vec::new(),
            asked: None,
            cap: number(dir, CAP),
            cooldown: number(dir, COOLDOWN).into(),
        };
        match std::fs::read_to_string(dir.join(LIST_FILE)) {
            Ok(text) => match rows(&text) {
                Some(rows) => viewers.rows = rows,
                None => crate::logln!("rustyzoo: warning: {LIST_FILE} is damaged, not read"),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => crate::logln!("rustyzoo: warning: cannot read {LIST_FILE}: {e}"),
        }
        viewers.expire(now);
        viewers
    }

    pub(super) fn dir(&self) -> &Path {
        &self.dir
    }

    /// The commands that carry out `intent`, none when it is refused. `guests` are the names of the
    /// guests in the zoo by id. The game must apply them before anything else changes the zoo.
    pub(super) fn decide(
        &mut self,
        intent: Intent,
        guests: &HashMap<u32, String>,
        now: u64,
    ) -> Vec<Command> {
        self.expire(now);
        match intent {
            Intent::Name(id, name) => vec![rename(id, name)],
            Intent::Join(viewer, name) => {
                let living = self.living(guests);
                let here = living.iter().any(|r| r.viewer == viewer);
                let full = living.len() >= self.cap as usize;
                let since = |r: &(String, u64)| now.abs_diff(r.1);
                let soon = self.recent.last().is_some_and(|r| since(r) < PAUSE)
                    || (self.recent.iter()).any(|r| r.0 == viewer && since(r) < self.cooldown);
                if here || full || soon {
                    return Vec::new();
                }
                self.asked = Some((viewer, name.clone()));
                vec![Command::External(External::Join(Box::leak(name.into())))]
            }
            Intent::Forget(viewer) => self.give_back(|r| r.viewer == viewer, guests),
            Intent::Restore => self.give_back(|_| true, guests),
        }
    }

    /// Notes what came of the join handed to the game: the guest `joined` and its own name, or
    /// none when the zoo could not take it, which starts no cooldown.
    pub(super) fn note(&mut self, joined: Option<(u32, String)>, now: u64) {
        let (Some((viewer, name)), Some((guest, original))) = (self.asked.take(), joined) else {
            return;
        };
        self.recent.push((viewer.clone(), now));
        // As long as a name the game takes back.
        let original: String = original.chars().take(NAME_LIMIT).collect();
        self.rows.push(Row {
            viewer,
            name,
            guest,
            original: original.trim().into(),
            date: now,
        });
        self.save();
    }

    /// The rows whose guest is in the zoo with the viewer's name, one per guest: the newest.
    fn living(&self, guests: &HashMap<u32, String>) -> Vec<&Row> {
        let mut living: Vec<&Row> = Vec::new();
        for row in self.rows.iter().rev() {
            if guests.get(&row.guest) == Some(&row.name)
                && living.iter().all(|r| r.guest != row.guest)
            {
                living.push(row);
            }
        }
        living
    }

    /// Clears the rows `of` picks; the commands that give their guests their own names back.
    fn give_back(
        &mut self,
        of: impl Fn(&Row) -> bool,
        guests: &HashMap<u32, String>,
    ) -> Vec<Command> {
        let mut living = self.living(guests);
        living.retain(|r| of(r));
        let give = |r: &&Row| rename(r.guest, r.original.clone());
        let back = living.iter().map(give).collect();
        let before = self.rows.len();
        self.rows.retain(|r| !of(r));
        if self.rows.len() < before {
            self.save();
        }
        back
    }

    fn expire(&mut self, now: u64) {
        let longest = self.cooldown.max(PAUSE);
        self.recent.retain(|r| now.abs_diff(r.1) < longest);
        let before = self.rows.len();
        self.rows.retain(|r| now.abs_diff(r.date) < KEPT);
        if self.rows.len() < before {
            self.save();
        }
    }

    fn save(&self) {
        let rows = self.rows.iter().map(|r| {
            Json::obj([
                ("viewer", Json::text(&*r.viewer)),
                ("name", Json::text(&*r.name)),
                ("guest", Json::Num(r.guest.into())),
                ("original", Json::text(&*r.original)),
                ("date", Json::Num(r.date as f64)),
            ])
        });
        let text = Json::Arr(rows.collect()).to_string();
        if let Err(e) = super::write_private(&self.dir.join(LIST_FILE), &text) {
            crate::logln!("rustyzoo: warning: cannot write {LIST_FILE}: {e}");
        }
    }
}

fn rename(id: u32, name: String) -> Command {
    Command::External(External::Name(id, Box::leak(name.into())))
}

/// The rows of the list `text`; none when it is not a list this program wrote.
fn rows(text: &str) -> Option<Vec<Row>> {
    let Json::Arr(rows) = json::parse(text).ok()? else {
        return None;
    };
    let row = |r: &Json| {
        let text = |key| Some(r.get(key)?.as_str()?.to_string());
        Some(Row {
            viewer: text("viewer")?,
            name: text("name")?,
            guest: super::whole(r.get("guest")?)?,
            original: text("original")?,
            date: r.get("date")?.as_f64()? as u64,
        })
    };
    rows.iter().map(row).collect()
}

/// The setting `key` of the folder `dir`, `default` when it is missing or, with a warning, not a
/// number from 0.
fn number(dir: &Path, (key, default): (&str, u32)) -> u32 {
    let Some(value) = userdir::setting(dir, profile::SECTION, key) else {
        return default;
    };
    value.trim().parse().unwrap_or_else(|_| {
        crate::logln!("rustyzoo: warning: {key}={value:?} is not a number from 0, {default} used");
        default
    })
}

#[cfg(test)]
mod tests;
