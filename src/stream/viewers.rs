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
/// The most requests that wait for the streamer, and the most that wait for an animal.
const QUEUE: usize = 100;
/// The seconds a request waits for the streamer.
const PATIENCE: u64 = 300;
/// The seconds a row is kept: 30 days.
const KEPT: u64 = 30 * 24 * 60 * 60;
/// The refusal that only the pause between two joins gives.
const PAUSED: &str = "pause";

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
    /// Those that wait for an animal, first come first.
    waiting: Vec<Request>,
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
        let numbered = |v: &Viewers, n| v.pending.iter().position(|p| p.0.number == n);
        match intent {
            Intent::Name(id, name) => return vec![rename(id, name)],
            Intent::Forget(viewer) => return self.give_back(|v| v == viewer, zoo),
            Intent::Restore => return self.give_back(|_| true, zoo),
            Intent::Subscribed(sub) => self.subscribed(sub),
            Intent::Ask(request) => {
                let full = self.approval && self.pending.len() >= QUEUE;
                let why = self.limit(&request, zoo, now);
                if let Some(why) = why.or(full.then_some("full")) {
                    self.tell(&request, "refused", Some(why));
                } else if self.approval {
                    self.tell(&request, "approval", None);
                    self.pending.push((request, now));
                } else {
                    return self.grant(request);
                }
            }
            Intent::Answer(yes, who) => {
                let Some(n) = self.called(&who) else {
                    return Vec::new();
                };
                let answer = if yes { Intent::Accept } else { Intent::Refuse };
                return self.decide(answer(n), zoo, now);
            }
            Intent::Accept(n) => {
                if let Some(at) = numbered(self, n) {
                    let (request, date) = self.pending.remove(at);
                    match self.limit(&request, zoo, now) {
                        None => return self.grant(request),
                        // It is over in a moment: the streamer may accept it again.
                        Some(PAUSED) => {
                            self.tell(&request, "approval", Some(PAUSED));
                            self.pending.insert(at, (request, date));
                        }
                        why => self.tell(&request, "refused", why),
                    }
                }
            }
            Intent::Refuse(n) => {
                if let Some(at) = numbered(self, n) {
                    let request = self.pending.remove(at).0;
                    self.tell(&request, "refused", Some("streamer"));
                }
            }
        }
        Vec::new()
    }

    /// The number of the request that waits for the streamer under the number `who`, else of the
    /// oldest under the name `who`, in any case.
    fn called(&self, who: &str) -> Option<u32> {
        let mut waiting = self.pending.iter().map(|p| &p.0);
        let number = who.parse().ok();
        let name = who.to_lowercase();
        (waiting.clone().find(|r| Some(r.number) == number))
            .or_else(|| waiting.find(|r| r.name.to_lowercase() == name))
            .map(|r| r.number)
    }

    /// Why the viewer cannot have what `request` asks for now, if so.
    fn limit(&self, request: &Request, zoo: &Names, now: u64) -> Option<&'static str> {
        let (kind, viewer) = (request.kind, &request.viewer);
        let mut queued = self.pending.iter().map(|p| &p.0).chain(&self.waiting);
        let full = match kind {
            Kind::Guest => {
                let guests = self.living(zoo).iter().filter(|r| r.kind == kind).count();
                guests >= self.cap as usize
            }
            Kind::Animal => self.waiting.len() >= QUEUE,
        };
        let within = |r: &(Kind, String, u64), time| r.0 == kind && now.abs_diff(r.2) < time;
        let mut recent = self.recent.iter();
        if self.lives(kind, viewer, zoo) {
            Some("here")
        } else if queued.any(|r| r.kind == kind && r.viewer == *viewer) {
            Some("asked")
        } else if full {
            Some("full")
        } else if recent.any(|r| r.1 == *viewer && within(r, self.cooldown)) {
            Some("cooldown")
        } else {
            let paused = kind == Kind::Guest && self.recent.iter().any(|r| within(r, PAUSE));
            paused.then_some(PAUSED)
        }
    }

    /// Hands a join to the game, or puts the viewer on the list for an animal.
    fn grant(&mut self, request: Request) -> Vec<Command> {
        match request.kind {
            Kind::Guest => {
                let name = Box::leak(request.name.clone().into());
                self.asked = Some(request);
                vec![Command::External(External::Join(name))]
            }
            Kind::Animal => {
                self.tell(&request, "waiting", None);
                self.waiting.push(request);
                Vec::new()
            }
        }
    }

    /// The commands that give the `newborns` (ids) the names that wait, first come first. A viewer
    /// who has an animal by now, in a zoo loaded since, leaves the list without one.
    pub(super) fn christen(&mut self, newborns: &[u32], zoo: &Names, now: u64) -> Vec<Command> {
        let mut commands = Vec::new();
        for &id in newborns {
            let Some(own) = zoo.get(&(Kind::Animal, id)) else {
                continue;
            };
            while !self.waiting.is_empty() {
                let request = self.waiting.remove(0);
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
        let mut fields = vec![
            ("request".into(), Json::Num(request.number.into())),
            ("intent".into(), Json::text(intent(request.kind))),
            ("viewer".into(), Json::text(&*request.viewer)),
            ("name".into(), Json::text(&*request.name)),
            ("state".into(), Json::text(state)),
        ];
        fields.extend(why.map(|why| ("why".into(), Json::text(why))));
        self.told += &format!("{}\n", Json::Obj(fields));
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
        let gone: Vec<Request> = (self.pending.extract_if(.., |p| of(&p.0.viewer)))
            .map(|p| p.0)
            .chain(self.waiting.extract_if(.., |r| of(&r.viewer)))
            .collect();
        for request in &gone {
            self.tell(request, "refused", Some("forgotten"));
        }
        let before = self.rows.len();
        self.rows.retain(|r| !of(&r.viewer));
        if self.rows.len() < before {
            self.save();
        }
        back
    }

    /// Drops what is too old: rows, cooldowns and requests the streamer did not answer.
    pub(super) fn expire(&mut self, now: u64) {
        let longest = self.cooldown.max(PAUSE);
        self.recent.retain(|r| now.abs_diff(r.2) < longest);
        let old = |p: &mut (Request, u64)| now.abs_diff(p.1) >= PATIENCE;
        let gone: Vec<_> = self.pending.extract_if(.., old).collect();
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
