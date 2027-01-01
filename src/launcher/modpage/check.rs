//! What the Mods page says is wrong with a mod: the findings of `modcheck` that a player can do
//! something about, looked for in the background.
//!
//! Most mods of players have small faults that change nothing they would notice, and a mod that
//! works must not look broken. So these findings stay in the `check-mods` command: some missing
//! pictures, a missing icon, behaviour calls and rows that lead nowhere, long picture paths, goal
//! files that sort early, two things of one name, patches of no use and the slips of its maker
//! (see [`of_report`]).

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::SystemTime;

use rustyzoo::modcheck::{self, Finding, Idle, Report};
use rustyzoo::mods::{Mod, display};

use super::{ModHit, Page};
use crate::cli::CliError;
use crate::launcher::text::{self, Tr};

/// The archives kept open in each of the two copies of the game that the check holds. Few: Play
/// may start the game, which keeps 128 open, before a check ends, and macOS allows 256 in all.
const KEEP: usize = 16;

/// What is wrong with a mod, or worth knowing about it.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Problem {
    /// The file is no archive, or a damaged one.
    NotZip,
    /// The system does not give the file.
    Unreadable,
    /// Nothing in it that the game reads.
    Empty,
    /// Some of its files cannot be read.
    Part,
    /// It changes the same things as the mod of this file name, which wins.
    Clash(String),
    /// It adds things whose name is in no language library.
    NoName,
    /// It adds things without any picture.
    Unseen,
    /// It patches files that are not there.
    NoTarget,
}

impl Problem {
    /// Whether the mod does not work at all, or else works with something worth knowing.
    pub(super) fn is_bad(&self) -> bool {
        matches!(self, Problem::NotZip | Problem::Unreadable | Problem::Empty)
    }

    /// The mod that wins over this one, as the player reads it; empty when that is not the problem.
    pub(super) fn winner(&self) -> &str {
        match self {
            Problem::Clash(winner) => display(winner, false),
            _ => "",
        }
    }

    /// What is wrong, then what to do; a hole is for the name of the mod that wins.
    pub(super) fn words(&self) -> [&'static Tr; 2] {
        match self {
            Problem::NotZip => [&text::MOD_BAD, &text::MOD_BAD_FIX],
            Problem::Unreadable => [&text::MOD_UNREADABLE, &text::MOD_UNREADABLE_FIX],
            Problem::Empty => [&text::MOD_EMPTY, &text::MOD_EMPTY_FIX],
            Problem::Part => [&text::MOD_PART, &text::MOD_BAD_FIX],
            Problem::Clash(_) => [&text::MOD_CLASH, &text::MOD_CLASH_FIX],
            Problem::NoName => [&text::MOD_NO_NAME, &text::MOD_NO_NAME_FIX],
            Problem::Unseen => [&text::MOD_UNSEEN, &text::MOD_UNSEEN_FIX],
            Problem::NoTarget => [&text::MOD_NO_TARGET, &text::MOD_NO_TARGET_FIX],
        }
    }
}

/// The problems of the mods, each with the file name of its mod.
pub(super) type Found = Arc<Vec<(String, Problem)>>;

/// Whether the mod `option` is an option of the mod `main` (see `modfiles::Added`).
fn is_option(option: &str, main: &str) -> bool {
    let rest = option.strip_prefix(display(main, false));
    rest.is_some_and(|rest| rest.starts_with(", "))
}

/// What the page says of the findings of `report`, whose mods are named by file name.
fn of_report(report: &Report) -> Vec<(String, Problem)> {
    let mut out: Vec<(String, Problem)> = Vec::new();
    let mut say = |name: &String, problem: Problem| {
        let said = (name.clone(), problem);
        if !out.contains(&said) {
            out.push(said);
        }
    };
    for finding in &report.findings {
        match finding {
            Finding::Unusable { name, .. } => say(name, Problem::NotZip),
            Finding::Empty { name } => say(name, Problem::Empty),
            Finding::Damaged { name, .. } => say(name, Problem::Part),
            Finding::SameFile { mods, .. }
            | Finding::SameKey { mods, .. }
            | Finding::SameType { mods, .. } => {
                let (winner, losers) = mods
                    .split_first()
                    .map_or((None, mods.as_slice()), |s| (Some(s.0), s.1));
                for loser in losers {
                    // An option is turned on to win over its mod: nothing to say.
                    if let Some(winner) = winner.filter(|w| !is_option(w, loser)) {
                        say(loser, Problem::Clash(winner.clone()));
                    }
                }
            }
            Finding::NoName { name, .. } => say(name, Problem::NoName),
            Finding::Broken { name, problem, .. } => {
                if let modcheck::Problem::NoAnimation { .. }
                | modcheck::Problem::MissingPictures { all: true, .. } = problem
                {
                    say(name, Problem::Unseen);
                }
            }
            Finding::IdlePatch {
                name,
                why: Idle::NoFile,
                ..
            } => say(name, Problem::NoTarget),
            // Two things of one name both work, a saved zoo keeps its goals by name, and only the
            // maker of the mod can do something about the other patches.
            Finding::SameId { .. }
            | Finding::GoalOrder { .. }
            | Finding::IdlePatch { .. }
            | Finding::NewKeys { .. }
            | Finding::Streamed { .. }
            | Finding::TextEnding { .. } => {}
        }
    }
    out
}

/// What to look at: the game folder and the mods that are on, in order.
pub(super) struct Job {
    pub(super) install: PathBuf,
    pub(super) on: Vec<Mod>,
}

/// The files a result was made from: path, size and time of each.
type Stamp = Vec<(PathBuf, u64, Option<SystemTime>)>;

/// The files of `job` as they are now.
fn stamp(job: &Job) -> Stamp {
    let mut all = Stamp::new();
    all.push((job.install.clone(), 0, None));
    for m in &job.on {
        let mut todo = vec![m.path.clone()];
        while let Some(path) = todo.pop() {
            // The mod itself may be a link, what is in it is not followed (as `Vfs` does).
            let meta = if path == m.path {
                std::fs::metadata(&path)
            } else {
                std::fs::symlink_metadata(&path)
            };
            let Ok(meta) = meta else { continue };
            if meta.is_dir() {
                let mut inside: Vec<PathBuf> = (std::fs::read_dir(&path).into_iter().flatten())
                    .filter_map(|e| Some(e.ok()?.path()))
                    .collect();
                inside.sort();
                todo.extend(inside);
            }
            all.push((path, meta.len(), meta.modified().ok()));
        }
    }
    all
}

/// The check of the mods of `job`; one that cannot be made is a warning and finds nothing.
fn run(job: &Job) -> Vec<(String, Problem)> {
    if job.on.is_empty() {
        return Vec::new();
    }
    match crate::cli::files::mods_report(&job.install, &job.on, |m| &m.name, KEEP) {
        Ok(report) => of_report(&report),
        Err(e) => {
            let why = match e {
                CliError::Failed(e) => e.to_string(),
                CliError::Usage => String::new(),
            };
            rustyzoo::sayln!("rustyzoo: warning: the mods are not checked: {why}");
            Vec::new()
        }
    }
}

#[derive(Default)]
struct Inner {
    /// The check asked last, not started yet.
    next: Option<Job>,
    /// A thread is at work; it takes `next` when it is done.
    busy: bool,
    /// The last result and what it was made from.
    kept: Option<(Stamp, Found)>,
    /// The answer to the check asked last, for the page.
    answer: Option<Found>,
}

/// Checks the mods in a thread, one check at a time, and keeps the last result as long as the
/// list and the files are the same. A copy shares the result: the launcher holds one, so that a
/// page opened again finds it.
#[derive(Clone, Default)]
pub(in crate::launcher) struct Checker(Arc<Mutex<Inner>>);

impl Checker {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Asks for the check of `job`, in place of any asked before.
    pub(super) fn ask(&self, job: Job) {
        let mut inner = self.lock();
        inner.next = Some(job);
        inner.answer = None;
        if inner.busy {
            return;
        }
        let me = self.clone();
        let started = std::thread::Builder::new().spawn(move || me.work(run));
        inner.busy = started.is_ok();
        if let Err(e) = started {
            rustyzoo::sayln!("rustyzoo: warning: the mods are not checked: {e}");
        }
    }

    /// The answer to the check asked last, once.
    pub(super) fn answer(&self) -> Option<Found> {
        self.lock().answer.take()
    }

    /// Does what is asked with `run` until nothing is.
    fn work(&self, run: impl Fn(&Job) -> Vec<(String, Problem)>) {
        loop {
            let mut inner = self.lock();
            let Some(job) = inner.next.take() else {
                inner.busy = false;
                return;
            };
            drop(inner);
            let stamp = stamp(&job);
            let kept = self.lock().kept.clone().filter(|k| k.0 == stamp);
            let found = kept.map_or_else(|| Arc::new(run(&job)), |k| k.1);
            let mut inner = self.lock();
            inner.kept = Some((stamp, Arc::clone(&found)));
            // Asked again meanwhile: this answer is about an older list.
            if inner.next.is_none() {
                inner.answer = Some(found);
            }
        }
    }
}

impl Page {
    /// The page with the mods checked by `checker` for the game in the folder `game`: none, and
    /// only the archives are tested.
    pub(in crate::launcher) fn checked(self, game: Option<PathBuf>, checker: &Checker) -> Page {
        let checker = checker.clone();
        let page = Page {
            game,
            checker,
            ..self
        };
        page.check();
        page
    }

    /// Asks for a check of the mods that are on; what was found before stays until the answer.
    pub(super) fn check(&self) {
        if let Some(install) = self.game.clone() {
            let on = self.lines.iter().filter(|l| l.m.on && l.problem.is_none());
            let on = on.map(|l| l.m.clone()).collect();
            self.checker.ask(Job { install, on });
        }
    }

    /// What to say of the mod on row `i`. A clash is said as long as the list agrees with it: the
    /// winner is on and comes first.
    pub(super) fn problems(&self, i: usize) -> Vec<&Problem> {
        let Some(line) = self.lines.get(i) else {
            return Vec::new();
        };
        if line.problem.is_some() || !line.m.on {
            return line.problem.iter().collect();
        }
        let above = |name: &str| (self.lines[..i].iter()).any(|l| l.m.on && l.m.name == name);
        let found = self.found.iter().filter(|f| f.0 == line.m.name);
        found
            .map(|f| &f.1)
            .filter(|p| !matches!(p, Problem::Clash(winner) if !above(winner)))
            .collect()
    }

    /// Whether the row of `hit` has that button.
    pub(super) fn has(&self, hit: ModHit) -> bool {
        match hit {
            ModHit::Read(i) => !self.ios && self.lines.get(i).is_some_and(|l| l.readme.is_some()),
            ModHit::Why(i) => !self.problems(i).is_empty(),
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests;
