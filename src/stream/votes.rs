//! The votes of the viewers on what happens in the zoo. The streamer starts one with a key, the
//! chat or a bot, or they start by themselves; the viewers type the number of a choice in the
//! chat, or a bot sends it. All of it (the draw, the count, the clock) is decided here, outside
//! the simulation and with random numbers of its own; the game gets the result and the words to
//! the streamer only, as `external` commands.
//!
//! The clock is real time: a vote goes on while the game stands still, and its result waits until
//! the game runs. Another zoo, or none, cancels it. The threads that hear the votes count them
//! ([`Ballot`]), so the game does the same work however many come.
//!
//! Two events go on in the chat instead of changing the zoo. One opens a round where the viewers
//! propose a name for the next newborn ([`Proposals`]). The other starts a second vote, between
//! species; the one that wins is a challenge that the overlay shows until the player adopts one.
//!
//! A new event is an [`Event`], its line in [`SETTINGS`] and its words.

use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::proposals::Proposals;
use super::viewers::{APPROVAL, number};
use super::{Intent, names, overlay};
use crate::app::{App, Command, External};
use crate::cheat::Cheats;
use crate::mcp::json::Json;

/// The settings under `[RustyZoo]`: the seconds a vote lasts and those between two votes, whether
/// (not 0) they start by themselves, then whether each of [`EVENTS`] may be a choice.
pub const SETTINGS: [(&str, u32); 8] = [
    ("voteSeconds", 60),
    ("voteWait", 600),
    ("voteAuto", 0),
    ("voteDonation", 1),
    ("voteGuests", 1),
    ("voteExpense", 0),
    ("voteName", 1),
    ("voteExhibit", 1),
];
const EVENTS: [Event; 5] = [
    Event::Donation,
    Event::Guests,
    Event::Expense,
    Event::Name,
    Event::Exhibit,
];
/// The most choices of a vote, and the least.
pub(super) const MOST: usize = 3;
const LEAST: usize = 2;
/// The most viewers counted in a vote.
const VOTERS: usize = 100_000;
/// How long the overlay shows a result, or a challenge that is done.
const RESULT: Duration = Duration::from_secs(10);
/// What the donation and the expense amount to, and how many guests a group has.
const AMOUNT: i32 = 1000;
const GROUP: u32 = 10;

/// The values of [`SETTINGS`] in the folder `dir`, as the game takes them: a vote of 10 seconds to
/// 10 minutes, a wait of a minute to a day, and 0 or 1.
pub fn read(dir: Option<&Path>) -> [u32; 8] {
    let mut values = SETTINGS.map(|s| dir.map_or(s.1, |dir| number(dir, s)));
    values[0] = values[0].clamp(10, 600);
    values[1] = values[1].clamp(60, 24 * 60 * 60);
    values[2..].iter_mut().for_each(|v| *v = (*v).min(1));
    values
}

/// A choice the viewers can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Donation,
    Guests,
    Expense,
    /// A round of names for the next newborn.
    Name,
    /// A second vote, between species.
    Exhibit,
    /// The species with this name id, in that second vote.
    Species(i32),
}

impl Event {
    /// Its word in the feed.
    fn word(self) -> &'static str {
        match self {
            Event::Donation => "donation",
            Event::Guests => "guests",
            Event::Expense => "expense",
            Event::Name => "name",
            Event::Exhibit => "exhibit",
            Event::Species(_) => "species",
        }
    }

    /// What the viewers read.
    fn text(self, app: &App, french: bool) -> String {
        let amount = app.amount(AMOUNT.into());
        match (self, french) {
            (Event::Donation, false) => format!("Donation of {amount}"),
            (Event::Donation, true) => format!("Don de {amount}"),
            (Event::Guests, false) => format!("Group of {GROUP} guests"),
            (Event::Guests, true) => format!("Groupe de {GROUP} visiteurs"),
            (Event::Expense, false) => format!("Surprise expense of {amount}"),
            (Event::Expense, true) => format!("Dépense surprise de {amount}"),
            (Event::Name, false) => "Name the next newborn".into(),
            (Event::Name, true) => "Nommer le prochain bébé".into(),
            (Event::Exhibit, false) => "Choose the next exhibit".into(),
            (Event::Exhibit, true) => "Choisir le prochain enclos".into(),
            (Event::Species(id), _) => {
                let mut species = app.species().into_iter();
                species
                    .find(|s| s.id == id)
                    .map_or(String::new(), |s| s.name)
            }
        }
    }

    /// Whether something would come of it now.
    fn possible(self, app: &App) -> bool {
        match self {
            Event::Donation | Event::Name | Event::Species(_) => true,
            Event::Exhibit => app.species().len() >= LEAST,
            Event::Guests => app.takes_guests(),
            Event::Expense => app.cash().is_some_and(|cash| cash > 0),
        }
    }

    /// What it does to the zoo, if anything.
    fn command(self) -> Option<Command> {
        Some(Command::External(match self {
            Event::Donation => External::Cash(AMOUNT),
            Event::Guests => External::Guests(GROUP),
            Event::Expense => External::Cash(-AMOUNT),
            Event::Name | Event::Exhibit | Event::Species(_) => return None,
        }))
    }
}

/// The count of the vote that runs, kept by the threads that hear the viewers: one vote each, the
/// last one. A viewer is a number made from their id with a secret of this run.
#[derive(Default)]
pub(super) struct Ballot {
    secret: RandomState,
    count: Mutex<Count>,
    orders: Mutex<Orders>,
    proposals: Mutex<Proposals>,
    /// The number of the next request.
    next: AtomicU32,
}

/// What the streamer and the moderators asked for since the last pass, in the chat or with a bot:
/// a vote, and the viewers paused (true) or let back.
type Orders = (bool, Option<bool>);

#[derive(Default)]
struct Count {
    /// How many choices there are, 0 while no vote runs.
    choices: usize,
    viewers: HashMap<u64, usize>,
    votes: [u32; MOST],
}

impl Ballot {
    /// A number that no other request of the run has.
    pub(super) fn number(&self) -> u32 {
        self.next.fetch_add(1, Ordering::Relaxed)
    }

    /// The proposed names; none of a thread that failed is kept.
    pub(super) fn proposals(&self) -> std::sync::MutexGuard<'_, Proposals> {
        self.proposals.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Does what `intent` asks if it is about the votes, else gives it back: no queue, so a rush
    /// neither delays nor drops any of it.
    pub(super) fn take(&self, intent: Intent) -> Option<Intent> {
        match intent {
            Intent::Vote(viewer, choice) => self.cast(&viewer, choice),
            Intent::Propose(mut proposal) => {
                if proposal.number == 0 {
                    proposal.number = self.number();
                }
                self.proposals().propose(proposal);
            }
            // Here too, so that a name proposed after it stays.
            Intent::Forget(ref viewer) => {
                (self.proposals()).drop_all(|p| p.viewer == *viewer, "forgotten");
                return Some(intent);
            }
            Intent::StartVote => drop(self.orders.lock().map(|mut o| o.0 = true)),
            Intent::Pause(on) => drop(self.orders.lock().map(|mut o| o.1 = Some(on))),
            other => return Some(other),
        }
        None
    }

    /// The orders since the last call.
    fn orders(&self) -> Orders {
        let orders = self.orders.lock();
        orders.map_or((false, None), |mut o| std::mem::take(&mut *o))
    }

    /// `viewer` votes for `choice`, from 1; nothing happens when no vote with that choice runs.
    fn cast(&self, viewer: &str, choice: usize) {
        let Ok(mut count) = self.count.lock() else {
            return;
        };
        if !(1..=count.choices).contains(&choice) {
            return;
        }
        let viewer = self.secret.hash_one(viewer);
        if count.viewers.len() >= VOTERS && !count.viewers.contains_key(&viewer) {
            return;
        }
        if let Some(before) = count.viewers.insert(viewer, choice) {
            count.votes[before - 1] -= 1;
        }
        count.votes[choice - 1] += 1;
    }

    /// Counts anew a vote between `choices`, or stops with 0; gives the votes of the last one.
    fn open(&self, choices: usize) -> [u32; MOST] {
        let new = Count {
            choices,
            ..Count::default()
        };
        let count = self.count.lock();
        count.map_or_else(|_| [0; MOST], |mut c| std::mem::replace(&mut *c, new).votes)
    }

    pub(super) fn votes(&self) -> [u32; MOST] {
        self.count.lock().map_or([0; MOST], |c| c.votes)
    }
}

enum Stage {
    Idle,
    /// The choices with their words, the end, and the seconds left that the overlay shows. Without
    /// a choice the viewers propose names.
    Running(Vec<(Event, String)>, Duration, u64),
    /// The result is shown until then; whether it is a drawn name.
    Over(Duration, bool),
}

/// The species the viewers chose for the next exhibit.
struct Challenge {
    id: i32,
    name: String,
    /// The player adopted one: it is shown until then.
    done: Option<Duration>,
}

/// The votes of a run. Every time is given by the caller, counted from the start of the run.
pub(super) struct Votes {
    french: bool,
    /// The user folder.
    dir: PathBuf,
    settings: [u32; 8],
    pub(super) ballot: Arc<Ballot>,
    stage: Stage,
    /// The event that won and waits until the game runs.
    won: Option<Event>,
    challenge: Option<Challenge>,
    /// The number of the open zoo.
    zoo: Option<u32>,
    /// From when the key starts a vote, and from when one starts by itself.
    next: Duration,
    auto: Duration,
    /// The keys pressed since the last pass: a vote, and the suspension.
    pressed: (bool, bool),
    /// The streamer stopped everything the viewers can do.
    pub(super) suspended: bool,
    /// The time of the last pass.
    last: Duration,
    /// The message with the vote for the overlay, empty before the first one.
    pub(super) board: String,
    /// The one with the challenge, in the same way.
    pub(super) panel: String,
    /// The lines for the feed and the words for the streamer, since they were last taken.
    pub(super) told: String,
    said: Vec<String>,
}

impl Votes {
    /// The votes with the settings of the user folder `dir`, in French or English; the requests are
    /// numbered from `next`.
    pub(super) fn open(dir: &Path, french: bool, next: u32) -> Votes {
        Votes {
            french,
            dir: dir.into(),
            settings: read(Some(dir)),
            ballot: Arc::new(Ballot {
                next: AtomicU32::new(next),
                proposals: Mutex::new(Proposals::new(number(dir, APPROVAL) != 0)),
                ..Ballot::default()
            }),
            stage: Stage::Idle,
            won: None,
            challenge: None,
            zoo: None,
            next: Duration::ZERO,
            auto: Duration::ZERO,
            pressed: (false, false),
            suspended: false,
            last: Duration::ZERO,
            board: String::new(),
            panel: String::new(),
            told: String::new(),
            said: Vec::new(),
        }
    }

    /// The streamer pressed the key of the votes, or the one that suspends the viewers.
    pub(super) fn press(&mut self, vote: bool, suspend: bool) {
        self.pressed.0 |= vote;
        self.pressed.1 |= suspend;
    }

    /// The votes at the time `now`, before a pass of the game: the command of the event that won,
    /// once the game runs.
    pub(super) fn tick(&mut self, app: &App, now: Duration) -> Option<Command> {
        let past = now.saturating_sub(std::mem::replace(&mut self.last, now));
        let (key, toggle) = std::mem::take(&mut self.pressed);
        let (order, pause) = self.ballot.orders();
        if self.zoo != app.zoo_number() {
            self.cancel(now);
            self.challenge(None);
            self.zoo = app.zoo_number();
            self.auto = now + self.wait();
        }
        let back = self.ballot.proposals().taken_back();
        self.zoo?;
        if back {
            if let Stage::Over(_, true) = self.stage {
                self.clear();
            }
            self.say(BACK);
        }
        self.adopted(app, now);
        if self.suspended {
            // The waits stand still.
            self.next += past;
            self.auto += past;
        }
        let suspend = pause.unwrap_or(self.suspended ^ toggle);
        if suspend != self.suspended {
            self.suspended = suspend;
            if suspend {
                self.cancel(now);
                self.say(SUSPENDED);
            } else {
                self.say(RESUMED);
            }
        }
        if key || order {
            self.asked(app, now);
        }
        if self.suspended {
            return None;
        }
        match self.stage {
            Stage::Running(_, end, _) if now >= end => self.close(app, now),
            Stage::Running(_, end, left) if seconds(end - now) != left => self.show(now),
            Stage::Over(end, _) if now >= end => self.clear(),
            Stage::Idle if self.settings[2] != 0 && now >= self.auto && !app.held() => {
                self.start(app, now);
            }
            _ => {}
        }
        let won = self.won.take_if(|_| !app.held())?;
        // It was possible when the vote started.
        if !won.possible(app) {
            self.say(IMPOSSIBLE);
            return None;
        }
        won.command()
    }

    /// The challenge is done when the player adopted an animal of its species in the last pass, and
    /// goes a little later.
    fn adopted(&mut self, app: &App, now: Duration) {
        match &mut self.challenge {
            Some(Challenge { id, done, name }) if done.is_none() && app.adopted().contains(id) => {
                *done = Some(now + RESULT);
                let fields = [("challenge", "done"), ("text", name)];
                self.told += &line(fields.map(|(key, text)| (key, Json::text(text))));
                self.panel = panel(self.french, self.challenge.as_ref());
                self.say(DONE);
            }
            Some(Challenge { done, .. }) if done.is_some_and(|end| now >= end) => {
                self.challenge(None);
            }
            _ => {}
        }
    }

    /// The overlay shows this challenge from now on, or none.
    fn challenge(&mut self, challenge: Option<Challenge>) {
        if self.challenge.is_some() || challenge.is_some() {
            self.panel = panel(self.french, challenge.as_ref());
            self.challenge = challenge;
        }
    }

    /// The words to the streamer since the last call, as one text: a second one would drive the
    /// first off the message line. They are a command, so that a replay shows them too.
    pub(super) fn words(&mut self) -> Option<Command> {
        let text = std::mem::take(&mut self.said).join(" ");
        (!text.is_empty()).then(|| Command::External(External::Say(Box::leak(text.into()))))
    }

    fn wait(&self) -> Duration {
        Duration::from_secs(self.settings[1].into())
    }

    /// The streamer asks for a vote.
    fn asked(&mut self, app: &App, now: Duration) {
        if self.suspended {
            self.say(SUSPENDED);
        } else if let Stage::Running(choices, ..) = &self.stage {
            let names = choices.is_empty();
            self.say(if names { NAMING } else { ALREADY });
        } else if self.won.is_some() {
            self.say(UNPAUSE);
        } else if now < self.next {
            let left = match seconds(self.next - now) {
                s @ 0..60 => format!("{s} s"),
                s => format!("{} min", s.div_ceil(60)),
            };
            let (en, fr) = WAIT;
            self.said
                .push(if self.french { fr } else { en }.replace("{}", &left));
        } else {
            self.start(app, now);
        }
    }

    /// Starts a vote between the events that are ticked and possible, if there are enough.
    fn start(&mut self, app: &App, now: Duration) {
        let ticked = EVENTS.into_iter().zip(&self.settings[3..]);
        // One drawn name at a time waits for a newborn.
        let waits = self.ballot.proposals().waits();
        let free = |event| !(waits && event == Event::Name);
        let possible =
            ticked.filter(|(event, on)| **on != 0 && free(*event) && event.possible(app));
        let choices = drawn(possible.map(|p| p.0).collect());
        if choices.len() < LEAST {
            // By itself, a vote is tried again after another wait.
            self.auto = now + self.wait();
            self.say(TOO_FEW);
            return;
        }
        self.run(choices, app, now);
    }

    /// Starts a vote between `choices`.
    fn run(&mut self, choices: Vec<Event>, app: &App, now: Duration) {
        let words = |e: Event| (e, e.text(app, self.french));
        let choices: Vec<_> = choices.into_iter().map(words).collect();
        self.ballot.open(choices.len());
        let texts = choices.iter().enumerate();
        let texts: Vec<_> = texts.map(|(i, c)| format!("{} = {}", i + 1, c.1)).collect();
        let lead = match (choices[0].0, self.french) {
            (Event::Species(_), french) => SPECIES[usize::from(french)],
            (_, false) => "Vote in the chat:",
            (_, true) => "Vote dans le chat :",
        };
        self.said.push(format!("{lead} {}.", texts.join(", ")));
        let told = choices.iter().enumerate().map(|(i, (event, text))| {
            Json::obj([
                ("choice", Json::Num((i + 1) as f64)),
                ("event", Json::text(event.word())),
                ("text", Json::text(&**text)),
            ])
        });
        self.told += &line([
            ("vote", Json::text("start")),
            ("seconds", Json::Num(self.settings[0].into())),
            ("choices", Json::Arr(told.collect())),
        ]);
        self.go(choices, now);
    }

    /// The overlay shows from now on the vote between `choices`, or the round of names without one.
    fn go(&mut self, choices: Vec<(Event, String)>, now: Duration) {
        let end = now + Duration::from_secs(self.settings[0].into());
        self.stage = Stage::Running(choices, end, 0);
        self.show(now);
    }

    /// The viewers can propose names.
    fn names(&mut self, now: Duration) {
        self.ballot.proposals().open(true);
        let (title, note) = NAMES[usize::from(self.french)];
        self.said.push(format!("{title}. {note}."));
        self.told += &line([
            ("vote", Json::text("names")),
            ("seconds", Json::Num(self.settings[0].into())),
        ]);
        self.go(Vec::new(), now);
    }

    /// The time to propose names is over: one is drawn.
    fn draw(&mut self, now: Duration) {
        let fit = |name: &str| names::fit(name, &self.dir, &Cheats::default());
        let drawn = self.ballot.proposals().draw(fit);
        let text = match (&drawn, self.french) {
            (Ok(name), false) => format!("The next newborn will be called {name}."),
            (Ok(name), true) => format!("Le prochain bébé s'appellera {name}."),
            (Err(false), false) => "Nobody proposed a name.".into(),
            (Err(false), true) => "Personne n'a proposé de nom.".into(),
            (Err(true), false) => "No name was picked.".into(),
            (Err(true), true) => "Aucun nom n'a été retenu.".into(),
        };
        let mut fields = vec![("vote", Json::text("named"))];
        fields.extend(drawn.iter().map(|name| ("name", Json::text(&**name))));
        self.told += &line(fields);
        self.board = board(self.french, (&text, "", ""), Vec::new(), true);
        self.said.push(text);
        self.stage = Stage::Over(now + RESULT, drawn.is_ok());
    }

    /// The time of the vote is over: the choice with the most votes wins, one of them by chance
    /// when several have as many, and none without a vote.
    fn close(&mut self, app: &App, now: Duration) {
        let Stage::Running(choices, ..) = std::mem::replace(&mut self.stage, Stage::Idle) else {
            return;
        };
        self.ended(now);
        if choices.is_empty() {
            return self.draw(now);
        }
        let votes = &self.ballot.open(0)[..choices.len()];
        let most = votes.iter().copied().max().unwrap_or(0);
        let first: Vec<usize> = (0..votes.len()).filter(|&i| votes[i] == most).collect();
        let winner = (most > 0).then(|| first[pick(first.len())]);
        let mut fields = vec![("vote", Json::text("result"))];
        if let Some(i) = winner {
            fields.push(("choice", Json::Num((i + 1) as f64)));
            fields.push(("event", Json::text(choices[i].0.word())));
        }
        let all = votes.iter().map(|&n| Json::Num(n.into())).collect();
        fields.push(("votes", Json::Arr(all)));
        self.told += &line(fields);
        match winner.map(|i| choices[i].0) {
            // The chat goes on at once: the words of what comes tell what won.
            Some(Event::Name) => return self.names(now),
            Some(Event::Exhibit) if Event::Exhibit.possible(app) => {
                return self.run(exhibits(app), app, now);
            }
            Some(Event::Species(id)) => {
                let name = choices.iter().find(|c| c.0 == Event::Species(id));
                self.challenge(Some(Challenge {
                    id,
                    name: name.map_or(String::new(), |c| c.1.clone()),
                    done: None,
                }));
            }
            won => self.won = won,
        }
        let (title, note) = match (winner, self.french) {
            (Some(_), false) => ("The chat chose", ""),
            (Some(_), true) => ("Le chat a choisi", ""),
            (None, false) => ("Nobody voted", "Nothing happens."),
            (None, true) => ("Personne n'a voté", "Il ne se passe rien."),
        };
        let shown = winner.map(|i| row(i, &choices[i].1, votes[i]));
        self.said.push(match winner {
            Some(i) if self.french => format!("{title} : {}.", choices[i].1),
            Some(i) => format!("{title}: {}.", choices[i].1),
            None => format!("{title}. {note}"),
        });
        self.board = board(
            self.french,
            (title, note, ""),
            shown.into_iter().collect(),
            true,
        );
        self.stage = Stage::Over(now + RESULT, false);
    }

    /// Nothing comes of the vote that runs, nor of a result that waits.
    fn cancel(&mut self, now: Duration) {
        let running = matches!(self.stage, Stage::Running(..));
        if self.won.take().is_some() || running {
            self.told += &line([("vote", Json::text("cancel"))]);
        }
        if running {
            self.ballot.open(0);
            self.ballot.proposals().open(false);
            self.ended(now);
        }
        self.clear();
    }

    /// The next vote waits from now on.
    fn ended(&mut self, now: Duration) {
        self.next = now + self.wait();
        self.auto = self.next;
    }

    /// The overlay shows no vote.
    fn clear(&mut self) {
        if !matches!(self.stage, Stage::Idle) {
            self.stage = Stage::Idle;
            self.board = overlay::message("vote", &Json::Null);
        }
    }

    /// The overlay shows the vote that runs, with its votes and its time left. Once a second, so
    /// that a busy chat costs no more than a quiet one.
    fn show(&mut self, now: Duration) {
        let votes = self.ballot.votes();
        let Stage::Running(choices, end, left) = &mut self.stage else {
            return;
        };
        *left = seconds(*end - now);
        let time = format!("{}:{:02}", *left / 60, *left % 60);
        let title = match (choices.first(), self.french) {
            (Some((Event::Species(_), _)), french) => SPECIES[usize::from(french)],
            (_, false) => "What happens next?",
            (_, true) => "Que va-t-il se passer ?",
        };
        let (title, note) = match (self.french, choices.len()) {
            (french, 0) => NAMES[usize::from(french)],
            (false, 2) => (title, "Type 1 or 2 in the chat"),
            (false, _) => (title, "Type 1, 2 or 3 in the chat"),
            (true, 2) => (title, "Tapez 1 ou 2 dans le chat"),
            (true, _) => (title, "Tapez 1, 2 ou 3 dans le chat"),
        };
        let rows = choices.iter().zip(votes).enumerate();
        let rows = rows.map(|(i, (c, votes))| row(i, &c.1, votes)).collect();
        self.board = board(self.french, (title, note, &time), rows, false);
    }

    /// Tells the streamer `words`, in English or French, once when they come twice in a row.
    fn say(&mut self, (en, fr): (&str, &str)) {
        self.said.push(if self.french { fr } else { en }.into());
        self.said.dedup();
    }
}

const SUSPENDED: (&str, &str) = (
    "Viewers are paused: they can't vote or come in. Ctrl+U or !resume lets them back.",
    "Les spectateurs sont en pause : ils ne peuvent ni voter ni entrer. Ctrl+U ou !resume pour les laisser revenir.",
);
const RESUMED: (&str, &str) = (
    "Viewers can take part again.",
    "Les spectateurs peuvent de nouveau participer.",
);
/// The title of the second vote, in English and French, and the title and the hint of the round.
const SPECIES: [&str; 2] = [
    "Which animal gets the next exhibit?",
    "Un enclos pour quel animal ?",
];
const NAMES: [(&str, &str); 2] = [
    (
        "A name for the next newborn",
        "Type !name and a name in the chat",
    ),
    (
        "Un nom pour le prochain bébé",
        "Tapez !name et un nom dans le chat",
    ),
];
const NAMING: (&str, &str) = (
    "The chat is still picking a name.",
    "Le chat choisit encore un nom.",
);
const BACK: (&str, &str) = (
    "The next newborn keeps its own name.",
    "Le prochain bébé gardera son propre nom.",
);
const DONE: (&str, &str) = ("Challenge done!", "Défi réussi !");
const ALREADY: (&str, &str) = ("A vote is already running.", "Un vote est déjà en cours.");
const UNPAUSE: (&str, &str) = (
    "The last result is still waiting. Unpause the game first.",
    "Le dernier résultat attend encore. Reprenez d'abord la partie.",
);
const WAIT: (&str, &str) = (
    "The next vote can start in {}.",
    "Le prochain vote sera possible dans {}.",
);
const TOO_FEW: (&str, &str) = (
    "No vote: at least two of the events you ticked must be possible right now.",
    "Pas de vote : il faut au moins deux événements cochés et possibles en ce moment.",
);
const IMPOSSIBLE: (&str, &str) = (
    "It can't happen right now, so nothing changes.",
    "C'est impossible pour l'instant, donc rien ne change.",
);

/// `time` in whole seconds, up.
fn seconds(time: Duration) -> u64 {
    time.as_millis().div_ceil(1000) as u64
}

/// The choices of the second vote: species drawn from those the player can adopt, the ones the zoo
/// does not have first.
fn exhibits(app: &App) -> Vec<Event> {
    let (mut had, mut new): (Vec<_>, Vec<_>) = app.species().into_iter().partition(|s| s.had);
    let mut drawn = Vec::new();
    while drawn.len() < MOST {
        let from = if new.is_empty() { &mut had } else { &mut new };
        if from.is_empty() {
            break;
        }
        drawn.push(Event::Species(from.swap_remove(pick(from.len())).id));
    }
    drawn
}

/// The choices of a vote among `events`: some of them by chance when there are too many.
fn drawn(mut events: Vec<Event>) -> Vec<Event> {
    while events.len() > MOST {
        events.remove(pick(events.len()));
    }
    events
}

/// A random number below `n`, of the system: the simulation's generator is never read.
pub(super) fn pick(n: usize) -> usize {
    let mut bytes = [0; 4];
    // Without random numbers the first one is taken.
    let _ = ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut bytes);
    u32::from_le_bytes(bytes) as usize % n.max(1)
}

/// A line for the feed.
fn line<'a>(fields: impl IntoIterator<Item = (&'a str, Json)>) -> String {
    let fields = fields.into_iter().map(|(key, value)| (key.into(), value));
    format!("{}\n", Json::Obj(fields.collect()))
}

/// The choice `i` on the overlay.
fn row(i: usize, text: &str, votes: u32) -> Json {
    Json::obj([
        ("number", Json::Num((i + 1) as f64)),
        ("text", Json::text(text)),
        ("votes", Json::Num(votes.into())),
    ])
}

/// The message with a vote, or its result when it is `over`.
fn board(
    french: bool,
    (title, note, time): (&str, &str, &str),
    choices: Vec<Json>,
    over: bool,
) -> String {
    let value = Json::obj([
        ("lang", Json::text(if french { "fr" } else { "en" })),
        ("title", Json::text(title)),
        ("note", Json::text(note)),
        ("time", Json::text(time)),
        ("choices", Json::Arr(choices)),
        ("over", Json::Bool(over)),
    ]);
    overlay::message("vote", &value)
}

/// The message with the challenge, or without one.
fn panel(french: bool, challenge: Option<&Challenge>) -> String {
    let value = challenge.map_or(Json::Null, |c| {
        let title = match (c.done.is_some(), french) {
            (false, false) => "Next exhibit",
            (false, true) => "Prochain enclos",
            (true, false) => DONE.0,
            (true, true) => DONE.1,
        };
        Json::obj([
            ("lang", Json::text(if french { "fr" } else { "en" })),
            ("title", Json::text(title)),
            ("text", Json::text(&*c.name)),
            ("done", Json::Bool(c.done.is_some())),
        ])
    });
    overlay::message("challenge", &value)
}

#[cfg(test)]
mod tests;
