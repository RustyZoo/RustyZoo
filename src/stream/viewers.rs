//! What is decided about the viewers before a command reaches the game, and the list of the guests
//! and animals that carry their names, `viewers.json` in the user folder (its owner's only on
//! Unix). A row holds the viewer's id, the name, the guest or the animal with its own name and the
//! date, and goes after [`KEPT`]. The list is told nowhere else: no save, log, report or statistic
//! reads it. What became of a request goes to the event feed only.
//!
//! Ids are not unique across zoos and saved games, so a row counts only while the unit with its id
//! carries its name ([`Viewers::living`]).

use std::path::{Path, PathBuf};

use super::{Intent, Request, Sub};
use crate::app::{Command, External, Kind, NAME_LIMIT, Names};
use crate::mcp::json::{self, Json};
use crate::{profile, userdir};

pub const LIST_FILE: &str = "viewers.json";
/// The settings under `[RustyZoo]`: the most viewer guests in the zoo, the seconds before a
/// viewer may join again or have another animal, and whether (not 0) the streamer must accept each
/// request.
pub const CAP: (&str, u32) = ("viewerGuests", 50);
pub const COOLDOWN: (&str, u32) = ("viewerCooldown", 300);
pub const APPROVAL: (&str, u32) = ("viewerApproval", 0);
/// The seconds between two joins, whoever they are.
const PAUSE: u64 = 5;
/// The most requests that wait for the streamer, for an animal, and for their turn to join.
const QUEUE: usize = 100;
/// The seconds a request waits for the streamer, and then a guest for their turn.
const PATIENCE: u64 = 300;
/// The seconds a row is kept: 30 days.
const KEPT: u64 = 30 * 24 * 60 * 60;

/// A guest or an animal that was given a viewer's name.
#[derive(Debug, Clone, PartialEq)]
struct Row {
    viewer: String,
    name: String,
    kind: Kind,
    id: u32,
    /// The unit's own name.
    original: String,
    /// Seconds since 1970.
    date: u64,
}

/// A name given to a unit, without the viewer's id: for the overlay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Given {
    pub kind: Kind,
    pub name: String,
    /// The unit's own name.
    pub own: String,
}

/// The list and the limits. Every date is given by the caller, in seconds since 1970; a clock that
/// was set back counts as one that went on.
pub struct Viewers {
    dir: PathBuf,
    /// Oldest first.
    rows: Vec<Row>,
    /// The names given that a cooldown still counts, oldest first; kept in memory only, like all
    /// that follows.
    recent: Vec<(Kind, String, u64)>,
    /// The join handed to the game.
    asked: Option<Request>,
    /// The requests that wait for the streamer, and since when.
    pending: Vec<(Request, u64)>,
    /// Those that wait for an animal, or for their turn to join, and since when, first come first.
    waiting: Vec<(Request, u64)>,
    /// Whether the game stands still, so that nobody can come in, and when that was last told.
    held: (bool, u64),
    /// The lines for the feed since the last [`Viewers::take_told`].
    told: String,
    /// The names given since the last pass began.
    pub(super) given: Vec<Given>,
    /// Who subscribed since the last pass began, if the name may be shown.
    pub(super) subs: Vec<Sub>,
    cap: u32,
    cooldown: u64,
    approval: bool,
}

impl Viewers {
    /// The list and the settings of the user folder `dir`, without the rows that are too old.
    pub fn open(dir: &Path, now: u64) -> Viewers {
        let mut viewers = Viewers {
            dir: dir.into(),
            rows: Vec::new(),
            recent: Vec::new(),
            asked: None,
            pending: Vec::new(),
            waiting: Vec::new(),
            held: (false, now),
            told: String::new(),
            given: Vec::new(),
            subs: Vec::new(),
            cap: number(dir, CAP),
            cooldown: number(dir, COOLDOWN).into(),
            approval: number(dir, APPROVAL) != 0,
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

    /// The commands that carry out `intent`, none when it is refused or waits. `zoo` holds the
    /// names in the zoo. The game must apply them before anything else changes the zoo.
    pub(super) fn decide(&mut self, intent: Intent, zoo: &Names, now: u64) -> Vec<Command> {
        match intent {
            Intent::Name(id, name) => return vec![rename(id, name)],
            Intent::Forget(viewer) => return self.give_back(|v| v == viewer, zoo),
            Intent::Restore => return self.give_back(|_| true, zoo),
            Intent::Subscribed(sub) => self.subscribed(sub),
            // Done where they were heard.
            Intent::Vote(..) | Intent::StartVote | Intent::Pause(_) | Intent::Propose(_) => {}
            Intent::Ask(request) => {
                let full = self.approval && self.pending.len() >= QUEUE;
                let why = self.limit(&request, zoo, now);
                if let Some(why) = why.or(full.then_some("full")) {
                    self.tell(&request, "refused", Some(why));
                } else if self.approval {
                    self.tell(&request, "approval", None);
                    self.pending.push((request, now));
                } else {
                    return self.grant(request, now);
                }
            }
            Intent::Answer(yes, who) => {
                let Some(n) = self.called(yes, &who) else {
                    return Vec::new();
                };
                let answer = if yes { Intent::Accept } else { Intent::Refuse };
                return self.decide(answer(n), zoo, now);
            }
            Intent::Accept(n) => {
                if let Some(at) = self.pending.iter().position(|p| p.0.number == n) {
                    let request = self.pending.remove(at).0;
                    match self.limit(&request, zoo, now) {
                        None => return self.grant(request, now),
                        why => self.tell(&request, "refused", why),
                    }
                }
            }
            Intent::Refuse(n) => {
                let of = |p: &mut (Request, u64)| p.0.number == n;
                let gone: Vec<_> = (self.pending.extract_if(.., of))
                    .chain(self.waiting.extract_if(.., |w| joins(w) && of(w)))
                    .collect();
                for (request, _) in &gone {
                    self.tell(request, "refused", Some("streamer"));
                }
            }
        }
        Vec::new()
    }

    /// The number of the request that waits for the streamer under the number `who`, else of the
    /// oldest under the name `who`, in any case. A guest who waits for their turn can still be
    /// refused (not `yes`), after those.
    pub(super) fn called(&self, yes: bool, who: &str) -> Option<u32> {
        let guests = self.waiting.iter().filter(|w| !yes && joins(w));
        let mut waiting = self.pending.iter().chain(guests).map(|p| &p.0);
        let number = who.parse().ok();
        let name = who.to_lowercase();
        (waiting.clone().find(|r| Some(r.number) == number))
            .or_else(|| waiting.find(|r| r.name.to_lowercase() == name))
            .map(|r| r.number)
    }

    /// Why the viewer cannot have what `request` asks for now, if so.
    fn limit(&self, request: &Request, zoo: &Names, now: u64) -> Option<&'static str> {
        let (kind, viewer) = (request.kind, &request.viewer);
        let mut queued = self.pending.iter().chain(&self.waiting).map(|p| &p.0);
        let waiting = self.waiting.iter().filter(|w| w.0.kind == kind).count();
        let capped = || {
            let guests = self.living(zoo).iter().filter(|r| r.kind == kind).count();
            guests + waiting >= self.cap as usize
        };
        let full = waiting >= QUEUE || (kind == Kind::Guest && capped());
        let mut recent = self.recent.iter().filter(|r| r.0 == kind);
        if self.lives(kind, viewer, zoo) {
            Some("here")
        } else if queued.any(|r| r.kind == kind && r.viewer == *viewer) {
            Some("asked")
        } else if full {
            Some("full")
        } else {
            let cools = recent.any(|r| r.1 == *viewer && now.abs_diff(r.2) < self.cooldown);
            cools.then_some("cooldown")
        }
    }

    /// Notes whether the game stands still. The time a guest waits for their turn does not run then.
    pub(super) fn hold(&mut self, held: bool, now: u64) {
        let (_, last) = std::mem::replace(&mut self.held, (held, now));
        if held {
            let guests = self.waiting.iter_mut().filter(|w| joins(w));
            guests.for_each(|w| w.1 += now.saturating_sub(last));
        }
    }

    /// Whether nobody can join now: the game stands still, or the last join is too recent.
    fn paused(&self, now: u64) -> bool {
        let mut recent = self.recent.iter();
        self.held.0 || recent.any(|r| r.0 == Kind::Guest && now.abs_diff(r.2) < PAUSE)
    }

    /// Hands a join to the game, or puts the viewer on the list: for an animal, or for their turn
    /// when the game runs and the pause between two joins is over.
    fn grant(&mut self, request: Request, now: u64) -> Vec<Command> {
        if request.kind == Kind::Guest && !self.paused(now) {
            let name = Box::leak(request.name.clone().into());
            self.asked = Some(request);
            return vec![Command::External(External::Join(name))];
        }
        self.tell(&request, "waiting", None);
        self.waiting.push((request, now));
        Vec::new()
    }

    /// The place on the list of the guest whose turn it is.
    pub(super) fn next(&self, now: u64) -> Option<usize> {
        let first = self.waiting.iter().position(joins);
        first.filter(|_| !self.paused(now))
    }

    /// The command that lets in the guest whose turn it is; one the limits now refuse gives the
    /// turn to the next. Comes before [`Viewers::decide`], which would let a new guest pass them.
    pub(super) fn turn(&mut self, zoo: &Names, now: u64) -> Vec<Command> {
        while let Some(at) = self.next(now) {
            let request = self.waiting.remove(at).0;
            // Those behind take no place from this one.
            let behind = std::mem::take(&mut self.waiting);
            let why = self.limit(&request, zoo, now);
            self.waiting = behind;
            if why.is_none() {
                return self.grant(request, now);
            }
            self.tell(&request, "refused", why);
        }
        Vec::new()
    }

    /// The commands that give the `newborns` (ids) the names that wait, first come first. A viewer
    /// who has an animal by now, in a zoo loaded since, leaves the list without one. The name that
    /// `drawn` gives, if any, comes first; it is no viewer's and gets no row.
    pub(super) fn christen(
        &mut self,
        newborns: &[u32],
        drawn: impl Fn() -> Option<String>,
        zoo: &Names,
        now: u64,
    ) -> Vec<Command> {
        let mut commands = Vec::new();
        for &id in newborns {
            let Some(own) = zoo.get(&(Kind::Animal, id)) else {
                continue;
            };
            if let Some(name) = drawn() {
                commands.push(rename(id, name.clone()));
                self.given.push(Given {
                    kind: Kind::Animal,
                    name,
                    own: own.clone(),
                });
                continue;
            }
            while let Some(at) = self.waiting.iter().position(|w| !joins(w)) {
                let request = self.waiting.remove(at).0;
                if self.lives(Kind::Animal, &request.viewer, zoo) {
                    self.tell(&request, "refused", Some("here"));
                    continue;
                }
                commands.push(rename(id, request.name.clone()));
                self.given(request, id, own, now);
                break;
            }
        }
        commands
    }

    /// Notes what came of the join handed to the game: the guest `joined` and its own name, or
    /// none when the zoo could not take it, which starts no cooldown.
    pub(super) fn note(&mut self, joined: Option<(u32, String)>, now: u64) {
        match (self.asked.take(), joined) {
            (Some(request), Some((guest, own))) => self.given(request, guest, &own, now),
            (Some(request), None) => self.tell(&request, "refused", Some("zoo")),
            (None, _) => {}
        }
    }

    /// The unit `id`, whose own name is `own`, has the name of `request`.
    fn given(&mut self, request: Request, id: u32, own: &str, now: u64) {
        self.tell(&request, "taken", None);
        let Request {
            kind, viewer, name, ..
        } = request;
        self.recent.push((kind, viewer.clone(), now));
        self.given.push(Given {
            kind,
            name: name.clone(),
            own: own.into(),
        });
        // As long as a name the game takes back.
        let original: String = own.chars().take(NAME_LIMIT).collect();
        self.rows.push(Row {
            viewer,
            name,
            kind,
            id,
            original: original.trim().into(),
            date: now,
        });
        self.save();
    }

    /// A line for the feed: `request` is now in this state.
    fn tell(&mut self, request: &Request, state: &str, why: Option<&str>) {
        let intent = intent(request.kind);
        let told = (request.number, intent, &*request.viewer, &*request.name);
        self.told += &line(told, state, why);
    }

    /// A line for the feed, without the name when the filter refused it, and a card for the overlay.
    fn subscribed(&mut self, sub: Sub) {
        let mut fields = vec![
            ("notice".into(), Json::text(sub.kind)),
            ("viewer".into(), Json::text(&*sub.viewer)),
        ];
        if let Some(name) = &sub.name {
            fields.push(("name".into(), Json::text(&**name)));
            self.subs.push(sub);
        }
        self.told += &format!("{}\n", Json::Obj(fields));
    }

    /// The JSON lines for the feed since the last call.
    pub(super) fn take_told(&mut self) -> String {
        std::mem::take(&mut self.told)
    }

    /// The rows whose unit is in the zoo with the viewer's name, one per unit: the newest.
    fn living(&self, zoo: &Names) -> Vec<&Row> {
        let mut living: Vec<&Row> = Vec::new();
        for row in self.rows.iter().rev() {
            let unit = (row.kind, row.id);
            if zoo.get(&unit) == Some(&row.name) && living.iter().all(|r| (r.kind, r.id) != unit) {
                living.push(row);
            }
        }
        living
    }

    /// Whether the viewer has a living unit of this kind.
    fn lives(&self, kind: Kind, viewer: &str, zoo: &Names) -> bool {
        let living = self.living(zoo);
        living.iter().any(|r| r.kind == kind && r.viewer == viewer)
    }

    /// Clears the rows and the requests of the viewers `of` picks; the commands that give their
    /// units their own names back.
    fn give_back(&mut self, of: impl Fn(&str) -> bool, zoo: &Names) -> Vec<Command> {
        let mut living = self.living(zoo);
        living.retain(|r| of(&r.viewer));
        let give = |r: &&Row| rename(r.id, r.original.clone());
        let back = living.iter().map(give).collect();
        let gone: Vec<_> = (self.pending.extract_if(.., |p| of(&p.0.viewer)))
            .chain(self.waiting.extract_if(.., |w| of(&w.0.viewer)))
            .collect();
        for (request, _) in &gone {
            self.tell(request, "refused", Some("forgotten"));
        }
        let before = self.rows.len();
        self.rows.retain(|r| !of(&r.viewer));
        if self.rows.len() < before {
            self.save();
        }
        back
    }

    /// Drops what is too old: rows, cooldowns, requests the streamer did not answer and guests
    /// whose turn did not come.
    pub(super) fn expire(&mut self, now: u64) {
        let longest = self.cooldown.max(PAUSE);
        self.recent.retain(|r| now.abs_diff(r.2) < longest);
        let old = |p: &mut (Request, u64)| now.abs_diff(p.1) >= PATIENCE;
        let gone: Vec<_> = (self.pending.extract_if(.., old))
            .chain(self.waiting.extract_if(.., |w| joins(w) && old(w)))
            .collect();
        for (request, _) in &gone {
            self.tell(request, "expired", None);
        }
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
                (unit_key(r.kind), Json::Num(r.id.into())),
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

/// The line for the feed about a request: its number, its intent, the viewer's id and the name.
pub(super) fn line(
    (number, intent, viewer, name): (u32, &str, &str, &str),
    state: &str,
    why: Option<&str>,
) -> String {
    let mut fields = vec![
        ("request".into(), Json::Num(number.into())),
        ("intent".into(), Json::text(intent)),
        ("viewer".into(), Json::text(viewer)),
        ("name".into(), Json::text(name)),
        ("state".into(), Json::text(state)),
    ];
    fields.extend(why.map(|why| ("why".into(), Json::text(why))));
    format!("{}\n", Json::Obj(fields))
}

/// Whether one on the list waits for their turn to join, not for an animal.
fn joins(waiting: &(Request, u64)) -> bool {
    waiting.0.kind == Kind::Guest
}

/// The intent that asks for a unit of this kind.
fn intent(kind: Kind) -> &'static str {
    match kind {
        Kind::Guest => "join",
        Kind::Animal => "animal",
    }
}

/// The key of the unit's id in a row of the file.
fn unit_key(kind: Kind) -> &'static str {
    match kind {
        Kind::Guest => "guest",
        Kind::Animal => "animal",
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
        let unit = |kind| Some((kind, r.get(unit_key(kind))?));
        let (kind, id) = unit(Kind::Guest).or_else(|| unit(Kind::Animal))?;
        Some(Row {
            viewer: text("viewer")?,
            name: text("name")?,
            kind,
            id: super::whole(id)?,
            original: text("original")?,
            date: r.get("date")?.as_f64()? as u64,
        })
    };
    rows.iter().map(row).collect()
}

/// The setting `key` of the folder `dir`, `default` when it is missing or, with a warning, not a
/// number from 0.
pub fn number(dir: &Path, (key, default): (&str, u32)) -> u32 {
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
