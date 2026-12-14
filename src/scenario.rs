//! The scenario: the file read when a scenario or freeform map is chosen, its goals and the goal
//! manager that evaluates them every 1.5 s of simulated time (scenarios 3, 4.1 to 4.4, 5.1).
//!
//! The goal list is the timer, the goals of the file's `[goals]`, then those of each `[start]
//! extragoals` file. A goal is simple, complex (all children) or chain (children in order).
//! The rules a simple goal reads are in [`rules`]: the accounts, the zoo status, the exhibits, the
//! entities, the research tree (rule 13), the shows (rule 15) and the interface (rules 10 and 11). The
//! triggers 1 to 10 do their work (messages, popups and elements, cash, availability, a
//! boxed animal, an award, removal, the sell switch, forced research), and every trigger is also logged as
//! `scenario trigger`. The objectives list (4.5) and the end (5.4, 9) are here, and so are the
//! goal states of a saved game: [`Scenario::states`] writes them and [`Scenario::resume`] reads them (5.3).
//!
//! Trigger 2 (scenarios 7.1) and the interface rules 10 and 11 reach the interface through
//! [`gui::Gui`]: a trigger leaves an [`Effect`] for the application, which tells back which
//! elements are shown and which were pressed. Popups and blocks are read when the goal is made.
//!
//! The log (family `sim`): `scenario start FILE GOALS` when a scenario is prepared, `scenario
//! trigger WHO STATE TRULEA TRULEB TARGA TARGB` for each trigger fired with a non-zero `trulea`,
//! and `scenario end won|lost`; the application adds `scenario popup LAYOUT modal|open`,
//! `scenario hint LAYOUT` and `scenario element ID disable|enable|hide|show|press` for what it
//! did to the interface.

use crate::config::{Config, Section, to_int};
use crate::vfs::Vfs;

pub(crate) use apply::{Marks, built_line, objective_rows};
pub(crate) use gui::{Act, Avail, Deed, Effect, Gui, Tell, Which};
pub(crate) use popup::{Op, Popup};
pub(crate) use rules::Game;

mod deed;
pub(crate) use deed::{boxed, cash, remove};

mod apply;
mod gui;
mod popup;
mod rules;
mod tutorial;
pub(crate) use tutorial::{end_text, is_tutorial, next_tutorial};

#[cfg(test)]
mod chain_tests;
#[cfg(test)]
mod order_tests;
#[cfg(test)]
mod shipped_tests;
#[cfg(test)]
mod tests;

/// The question layout a trigger 2 of `truleb` 11 shows.
const QUESTION: i32 = 45000;
/// The milliseconds the manager gathers between two passes.
const PERIOD: u32 = 1500;
/// Goals one scenario holds, children included, and how deep goals nest: a hostile file whose
/// sections name each other must not grow the list without bound.
const MAX_GOALS: u32 = 4096;
const MAX_DEPTH: u32 = 16;

/// What the rules read from the game. Without a `game` the rules that read the zoo give 0.
#[derive(Default)]
pub(crate) struct Env<'a> {
    /// The accounts' month index (1 to 12) and year index (0 to 19).
    pub month: i32,
    pub year: i32,
    pub game: Option<Game<'a>>,
    cache: rules::Cache,
}

impl<'a> Env<'a> {
    pub(crate) fn new(month: i32, year: i32, game: Option<Game<'a>>) -> Env<'a> {
        Env {
            month,
            year,
            game,
            cache: Default::default(),
        }
    }

    /// The month index plus 12 times the year index: 1 on the first day of a scenario.
    fn total_months(&self) -> i32 {
        self.month.saturating_add(self.year.saturating_mul(12))
    }
}

/// Whether the manager runs, or how the scenario ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Run {
    On,
    Won,
    Lost,
}

/// What a goal does when its state changes: `trulea`, `truleb`, `targa`, `targb`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Trigger {
    v: [i32; 4],
    /// What trigger 2 leaves for the interface.
    effect: Option<Box<Effect>>,
    /// What trigger 4 or 7 leaves for the application.
    avail: Option<Avail>,
    /// What trigger 1, 3, 5, 8 or 9 leaves for the application.
    deed: Option<Box<Deed>>,
}

impl Trigger {
    fn read(cfg: &Config, name: &[u8]) -> Trigger {
        let s = cfg.section(name);
        let v = ["trulea", "truleb", "targa", "targb"].map(|k| int(s, k));
        let effect = (v[0] == 2).then(|| effect(cfg, v)).flatten().map(Box::new);
        Trigger {
            v,
            effect,
            avail: avail(cfg, v),
            deed: deed(cfg, v).map(Box::new),
        }
    }

    fn fire(&self, who: &str, state: &str, fresh: bool, log: &mut Vec<String>, gui: &Gui) {
        if self.v[0] != 0 {
            let [a, b, c, d] = self.v;
            log.push(format!("scenario trigger {who} {state} {a} {b} {c} {d}"));
        }
        self.run(fresh, gui);
    }

    /// The trigger runs, fresh or again after a load (7): an availability trigger tells nothing
    /// when run again.
    fn run(&self, fresh: bool, gui: &Gui) {
        if let Some(avail) = &self.avail {
            let tell = avail.tell.clone().filter(|_| fresh);
            gui.push_avail(Avail {
                tell,
                ..avail.clone()
            });
        }
        if self.v[0] == 10 {
            gui.push_forced(self.v[2] > 0);
        }
        let deed = self.deed.as_deref().cloned();
        if let Some(deed) = deed.and_then(|d| if fresh { Some(d) } else { d.quiet() }) {
            gui.push_deed(deed);
        }
        let effect = self.effect.as_deref().cloned();
        if let Some(effect) = effect.and_then(|e| if fresh { Some(e) } else { e.quiet() }) {
            gui.push(effect);
        }
    }
}

/// Triggers 4 and 7 (7.3): `truleb` is tested against the listed values only, so 0, 2, 4 (and 6, 8
/// for trigger 4) make the types available and every other value unavailable. `targa` is the name
/// id or the block of ids; `targb` the string of the message (2, 3) or the popup (4, 5). Trigger 4
/// only: 6 / 7 every animal type, 8 / 9 every type, 10 the permanent unlock.
fn avail(cfg: &Config, [a, b, t, p]: [i32; 4]) -> Option<Avail> {
    let ids = || popup::ids(cfg, t);
    let (which, on) = match (a, b) {
        (4, 10) => (Which::Unlock(t), true),
        (4, 6..=9) => (if b < 8 { Which::Animals } else { Which::All }, b % 2 == 0),
        (4, _) => (Which::Name(t), matches!(b, 0 | 2 | 4)),
        (7, _) => (Which::Names(ids()), matches!(b, 0 | 2 | 4)),
        _ => return None,
    };
    let tell = match b {
        2 | 3 if p > 0 => Some(Tell::Message(p, (a == 4).then_some(t))),
        4 | 5 => Popup::read(cfg, p).map(|p| Tell::Popup(Box::new(p))),
        _ => None,
    };
    Some(Avail { which, on, tell })
}

/// Triggers 1, 3, 5, 6, 8 and 9 (7.2, 7.4, 7.5): a `truleb` trigger 3 or 8 does not know changes nothing,
/// but their message or popup still follows; trigger 5 with one does nothing.
fn deed(cfg: &Config, [a, b, t, p]: [i32; 4]) -> Option<Deed> {
    let popup = || Popup::read(cfg, p);
    match (a, b) {
        (1, _) => Some(Deed::Say {
            kind: b,
            text: t,
            value: p,
        }),
        (3, _) => Some(Deed::Cash {
            how: b,
            amount: t,
            text: p,
        }),
        (5, 0..=2) => Some(Deed::Boxed {
            sub: b"mfy"[b as usize],
            name: t,
            popup: popup(),
        }),
        (6, _) => Some(Deed::Award {
            give: b == 0,
            id: t,
            text: p,
        }),
        (8, _) => Some(Deed::Remove {
            by: b,
            id: t,
            popup: popup(),
        }),
        (9, _) => Some(Deed::Sale {
            allowed: t > 0,
            popup: popup(),
        }),
        _ => None,
    }
}

/// Trigger 2 (7.1): `truleb` says what, `targa` and `targb` which element or block and which popup.
fn effect(cfg: &Config, [_, b, a, p]: [i32; 4]) -> Option<Effect> {
    let popup = || Popup::read(cfg, p);
    let one = |op| Effect::Set {
        ops: vec![(a, op)],
        popup: popup(),
        always: false,
    };
    let block = |op| Effect::Set {
        ops: popup::ids(cfg, a).into_iter().map(|i| (i, op)).collect(),
        popup: popup(),
        always: false,
    };
    Some(match b {
        0 => Effect::Popup(Popup::read(cfg, a)?),
        1 | 2 => Effect::Press(a, popup()),
        3 | 4 => one(Op::Disable),
        5 | 6 => one(Op::Enable),
        7 | 8 => one(Op::Hide),
        9 | 10 => one(Op::Show),
        11 => Effect::Popup(Popup {
            layout: QUESTION,
            short: [a, 0],
            ok: true,
            modal: p > 0,
            ..Popup::default()
        }),
        12 => block(Op::Disable),
        13 => block(Op::Enable),
        14 => block(Op::Hide),
        15 => block(Op::Show),
        16 => Effect::Set {
            ops: popup::entries(cfg, a),
            popup: popup(),
            always: true,
        },
        _ => return None,
    })
}

/// A line of the objectives list (4.5): the string of its text, the values that go into it and
/// the state of its goal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Line {
    pub text: i32,
    pub values: [i32; 3],
    pub state: u8,
}

/// A row of an objectives list (main menu 5.3.1): its line, and the name of its icon picture
/// (empty: none). The timer's line has text 0 when the file gives it none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Objective {
    pub line: Line,
    pub icon: String,
}

/// A simple goal: one rule compared with `value` by `kind`.
#[derive(Clone, Debug)]
struct Simple {
    /// `text` and `hidden`: the goal shows a line when it has a text and is not hidden.
    text: i32,
    hidden: bool,
    /// `rulea`, `ruleb`, `arga`, `argb`.
    rule: [i32; 4],
    /// Every `arga` value of the section, which rule 13 reads as research ids.
    ids: Vec<i32>,
    kind: i32,
    value: i32,
    /// The goal is a freeform award goal the file gives no `value` (scenarios 6, awards 6.4).
    care: bool,
    sticky: bool,
    trigger: Trigger,
}

#[derive(Clone, Debug)]
enum Body {
    Timer(i32),
    Simple(Simple),
    Complex(Vec<Goal>),
    Chain(Vec<Goal>),
}

/// One entry of the list. The state is 0 in progress, 1 completed, 2 failed, 3 completed and over.
#[derive(Clone, Debug)]
pub(crate) struct Goal {
    name: String,
    state: u8,
    optional: bool,
    body: Body,
}

fn int(s: Option<&Section>, key: &str) -> i32 {
    s.and_then(|s| s.get(key)).and_then(to_int).unwrap_or(0)
}

impl Simple {
    /// The value of the rule (6): rule 13 reads the ids of the section, the others `rule`.
    fn read(&self, env: &Env, states: &[u8], gui: &Gui) -> i32 {
        match self.rule[0] {
            13 => rules::research(&self.ids, env),
            _ => rules::eval(&self.rule, self.value(env), env, states, gui),
        }
    }

    /// The `value` of the goal: with the fixes, the animal care award goals the file gives none
    /// take 3 sick animals (awards 6.4 point 1).
    fn value(&self, env: &Env) -> i32 {
        match self.care && env.game.is_some_and(|g| g.world.fixes) {
            true => 3,
            false => self.value,
        }
    }

    /// With the fixes, a goal of rule 1 of a "below" type waits for its month (awards 6.4 point 2).
    fn waits(&self, env: &Env) -> bool {
        let below = matches!(self.kind, 1 | 4 | 7);
        let fixes = env.game.is_some_and(|g| g.world.fixes);
        fixes && below && self.rule[0] == 1 && self.rule[2] > env.total_months()
    }

    /// The state the rule value gives (4.2), or none for a type that is not 0 to 8.
    fn judge(&self, r: i32, value: i32) -> Option<u8> {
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

impl Goal {
    fn make(cfg: &Config, name: &[u8], awards: bool, depth: u32, left: &mut u32) -> Option<Goal> {
        if depth > MAX_DEPTH || *left == 0 {
            return None;
        }
        *left -= 1;
        // A name with no section makes the empty simple goal, which completes at the first pass.
        let s = cfg.section(name);
        let children = |left: &mut u32| -> Vec<Goal> {
            let names = s.map_or(&[][..], |s| s.get_all("child"));
            let made = names
                .iter()
                .map(|n| Goal::make(cfg, n, awards, depth + 1, left));
            made.flatten().collect()
        };
        let body = match int(s, "rtype") {
            1 => Body::Complex(children(left)),
            2 => Body::Chain(children(left)),
            _ => Body::Simple(Simple {
                text: int(s, "text"),
                hidden: int(s, "hidden") != 0,
                rule: ["rulea", "ruleb", "arga", "argb"].map(|k| int(s, k)),
                ids: (s.map_or(&[][..], |s| s.get_all("arga")).iter())
                    .map(|v| to_int(v).unwrap_or(0))
                    .collect(),
                kind: int(s, "type"),
                value: int(s, "value"),
                care: awards
                    && s.is_some_and(|s| s.get("value").is_none())
                    && matches!(name, b"animal_care" | b"animal_care_popup"),
                sticky: int(s, "sticky") != 0,
                trigger: Trigger::read(cfg, name),
            }),
        };
        Some(Goal {
            name: String::from_utf8_lossy(name).into_owned(),
            state: 0,
            optional: int(s, "optional") != 0,
            body,
        })
    }

    /// Reads this goal's state word and its children's (5.3). Without `groups` (a save before
    /// version 86) a complex or chain goal and its children read nothing.
    fn load(
        &mut self,
        words: &mut impl Iterator<Item = u32>,
        groups: bool,
        gui: &Gui,
        log: &mut Vec<String>,
    ) {
        if !groups && matches!(self.body, Body::Complex(_) | Body::Chain(_)) {
            return;
        }
        self.state = words.next().filter(|&w| w <= 3).map_or(0, |w| w as u8);
        match &mut self.body {
            Body::Timer(_) => {}
            Body::Simple(s) => {
                if self.state != 0 {
                    s.trigger
                        .fire(&self.name, &self.state.to_string(), false, log, gui);
                }
            }
            Body::Complex(c) | Body::Chain(c) => {
                c.iter_mut().for_each(|g| g.load(words, groups, gui, log))
            }
        }
    }

    /// Adds this goal's state word and its children's (5.3).
    fn save(&self, out: &mut Vec<u32>) {
        out.push(u32::from(self.state));
        if let Body::Complex(c) | Body::Chain(c) = &self.body {
            c.iter().for_each(|g| g.save(out));
        }
    }

    /// Registers the elements this goal's rule 10 reads whether they are shown (8.2).
    fn watch(&self, gui: &Gui) {
        match &self.body {
            Body::Timer(_) => {}
            Body::Simple(s) => {
                if s.rule[0] == 10 && s.rule[1] == 0 {
                    gui.watch(s.rule[2]);
                }
            }
            Body::Complex(c) | Body::Chain(c) => c.iter().for_each(|g| g.watch(gui)),
        }
    }

    /// The rows this goal adds to the objectives list: its own, or its children's. The icon follows
    /// the stored state: 0 in progress, 1 and 3 completed, 2 failed (`icons` in that order).
    fn rows(&self, icons: &[String; 3], out: &mut Vec<Objective>) {
        match &self.body {
            Body::Timer(_) => {}
            Body::Simple(_) => out.extend(self.text().map(|line| {
                Objective {
                    line,
                    icon: icons[match self.state {
                        0 => 0,
                        2 => 2,
                        _ => 1,
                    }]
                    .clone(),
                }
            })),
            Body::Complex(c) | Body::Chain(c) => c.iter().for_each(|c| c.rows(icons, out)),
        }
    }

    /// The line this goal's text is built from (`getText`, 4.2): none when hidden or without a
    /// text; a complex or chain goal gives the text of its first child whose state is 0 (4.4).
    fn text(&self) -> Option<Line> {
        match &self.body {
            Body::Timer(_) => None,
            Body::Simple(s) if s.text != 0 && !s.hidden => Some(Line {
                text: s.text,
                values: [s.value, s.rule[2], s.rule[3]],
                state: self.state,
            }),
            Body::Simple(_) => None,
            Body::Complex(c) | Body::Chain(c) => {
                c.iter().find(|c| c.reported() == 0).and_then(Goal::text)
            }
        }
    }

    /// The state the manager and the groups see: 1 for an optional goal.
    fn reported(&self) -> u8 {
        if self.optional { 1 } else { self.state }
    }

    /// One update of a simple goal (4.2): its state and, when it moves to 1 to 3, its trigger at
    /// once. Whether the trigger ran. A group is updated by [`Scenario::update_node`].
    fn update_simple(
        &mut self,
        env: &Env,
        states: &[u8],
        gui: &Gui,
        log: &mut Vec<String>,
    ) -> bool {
        let Body::Simple(s) = &mut self.body else {
            return false;
        };
        if s.sticky && self.state != 0 {
            return false;
        }
        if s.waits(env) {
            return false;
        }
        let Some(new) = s.judge(s.read(env, states, gui), s.value(env)) else {
            return false;
        };
        let fire = matches!(new, 1..=3) && new != self.state;
        self.state = new;
        if fire {
            s.trigger.fire(&self.name, &new.to_string(), true, log, gui);
        }
        fire
    }
}

/// The goal at `path` (a top-level index, then child indexes).
fn node<'a>(goals: &'a mut [Goal], path: &[usize]) -> &'a mut Goal {
    let mut goal = &mut goals[path[0]];
    for &i in &path[1..] {
        goal = match &mut goal.body {
            Body::Complex(c) | Body::Chain(c) => &mut c[i],
            _ => unreachable!("a path goes through groups"),
        };
    }
    goal
}

/// How a scenario ended (5.4): the file, the result and the types a win unlocks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Ended {
    pub file: String,
    pub won: bool,
    pub unlocks: Vec<i32>,
    /// The objectives list as the goals stand at the end (main menu 5.3.1 point 8).
    pub rows: Vec<Objective>,
}

/// A scenario being played.
#[derive(Debug)]
pub(crate) struct Scenario {
    file: String,
    /// `[desc]`: the string of the name, the name of the story's text, the pictures of the three
    /// goal states (in progress, completed, failed).
    name: i32,
    story: Vec<u8>,
    icons: [String; 3],
    /// `[duration] text`: the string of the timer's line, and `[duration] icon` its picture.
    timer_text: i32,
    timer_icon: String,
    /// `[completion] unlock`: the types a win makes available.
    unlocks: Vec<i32>,
    /// Whether the end was told.
    told: bool,
    goals: Vec<Goal>,
    /// The state each goal of the list reports, kept in step with the goals for rule 9.
    reported: Vec<u8>,
    /// `[ambients] id`: the name ids of the ambient types the zoo gets (ambients 7 point 1).
    ambients: Vec<i32>,
    /// The sections `[start] triggers` names, fired at the start, and those of `[resume]`, fired
    /// at a load of a saved game.
    start: Vec<(String, Trigger)>,
    resume: Vec<(String, Trigger)>,
    gathered: u32,
    run: Run,
    gui: Gui,
}

impl Scenario {
    /// Reads and prepares the scenario `file` (4.1). `None` when the file cannot be read: missing,
    /// empty or without a section header (zoo format 7.2). An
    /// extra file that cannot be read is skipped.
    pub(crate) fn prepare(vfs: &Vfs, file: &str) -> Option<Scenario> {
        let read = |name: &str| Config::parse(&vfs.read(name).ok()?).ok();
        let main = read(file)?;
        // An empty file or one with no section header is as unreadable as a missing one.
        if !main.has_header() {
            return None;
        }
        // An `extragoals` value is a pattern: the text before its last dot is the prefix, the dot
        // and the rest the suffix. A value with no dot, or ending in one, lists nothing.
        let extra = |s: Option<&Section>| -> Vec<(String, Config)> {
            let values = s.map_or(&[][..], |s| s.get_all("extragoals"));
            let names = values.iter().flat_map(|v| {
                let value = String::from_utf8_lossy(v);
                match value.rfind('.') {
                    Some(dot) if dot + 1 < value.len() => vfs.listed(&value[..dot], &value[dot..]),
                    _ => Vec::new(),
                }
            });
            names.filter_map(|n| Some((n.clone(), read(&n)?))).collect()
        };
        Some(Scenario::build(file, &main, &extra(main.section("start"))))
    }

    /// `extras` are the extra goal files with their names; the goals of `freeform/awards.scn` get
    /// the award fixes (awards 6.4).
    fn build(file: &str, main: &Config, extras: &[(String, Config)]) -> Scenario {
        let mut left = MAX_GOALS;
        let months = int(main.section("duration"), "nummonths");
        let timer = Goal {
            name: "timer".to_string(),
            // No limit stated: nothing to wait for.
            state: u8::from(months == 0),
            optional: false,
            body: Body::Timer(months),
        };
        let mut goals = vec![timer];
        let files = std::iter::once((false, main));
        let extra = extras
            .iter()
            .map(|(n, c)| (n.eq_ignore_ascii_case("freeform/awards.scn"), c));
        for (awards, cfg) in files.chain(extra) {
            let names = cfg.section("goals").map_or(&[][..], |s| s.get_all("goal"));
            goals.extend(
                names
                    .iter()
                    .filter_map(|n| Goal::make(cfg, n, awards, 0, &mut left)),
            );
        }
        let listed = |section: &str| -> Vec<(String, Trigger)> {
            let names = main
                .section(section)
                .map_or(&[][..], |s| s.get_all("triggers"));
            let read = |n: &Vec<u8>| {
                (
                    String::from_utf8_lossy(n).into_owned(),
                    Trigger::read(main, n),
                )
            };
            names.iter().map(read).collect()
        };
        // The elements rule 10 reads are known from the start, so the first sync tells them.
        let gui = Gui::default();
        goals.iter().for_each(|g| g.watch(&gui));
        let desc = main.section("desc");
        let icon = |k: &str| {
            let name = desc.and_then(|d| d.get(k)).unwrap_or_default();
            crate::vfs::name_from_bytes(name)
        };
        let unlock = main
            .section("completion")
            .map_or(&[][..], |s| s.get_all("unlock"));
        Scenario {
            file: file.to_string(),
            reported: goals.iter().map(Goal::reported).collect(),
            name: int(desc, "name"),
            story: desc
                .and_then(|d| d.get("story"))
                .unwrap_or_default()
                .to_vec(),
            icons: ["iconp", "iconc", "iconf"].map(icon),
            timer_text: int(main.section("duration"), "text"),
            timer_icon: crate::vfs::name_from_bytes(
                main.section("duration")
                    .and_then(|d| d.get("icon"))
                    .unwrap_or_default(),
            ),
            unlocks: unlock.iter().filter_map(|v| to_int(v)).collect(),
            told: false,
            goals,
            ambients: (main
                .section("ambients")
                .map_or(&[][..], |s| s.get_all("id")))
            .iter()
            .filter_map(|v| to_int(v))
            .collect(),
            start: listed("start"),
            resume: listed("resume"),
            gathered: 0,
            run: Run::On,
            gui,
        }
    }

    /// What the scenario and the interface tell one another.
    pub(crate) fn gui(&self) -> &Gui {
        &self.gui
    }

    /// The effects the triggers left since the last call.
    #[cfg(test)]
    pub(crate) fn effects(&self) -> Vec<Effect> {
        self.gui.take_effects()
    }

    /// The oldest thing the triggers left, in the order they ran.
    pub(crate) fn next_act(&self) -> Option<Act> {
        self.gui.take_run()
    }

    #[cfg(test)]
    pub(crate) fn run(&self) -> Run {
        self.run
    }

    /// The scenario file.
    pub(crate) fn file(&self) -> &str {
        &self.file
    }

    /// The string id of the name and the name of the text of the story (`[desc]`).
    pub(crate) fn title(&self) -> (i32, &[u8]) {
        (self.name, &self.story)
    }

    /// The picture names of a goal in progress, completed and failed.
    #[cfg(test)]
    pub(crate) fn icons(&self) -> &[String; 3] {
        &self.icons
    }

    /// The timer's line, when it has a text (3.3).
    fn timer_line(&self) -> Option<Line> {
        match self.goals.first() {
            Some(Goal {
                body: Body::Timer(months),
                state,
                ..
            }) if self.timer_text != 0 => Some(Line {
                text: self.timer_text,
                values: [*months, 0, 0],
                state: *state,
            }),
            _ => None,
        }
    }

    /// The rows of the objectives list (4.5, main menu 5.3.1): the timer's first, always, with its
    /// own icon whatever its state, then the goals' with the icon of their stored state.
    pub(crate) fn rows(&self) -> Vec<Objective> {
        let timer = match self.goals.first() {
            Some(Goal {
                body: Body::Timer(months),
                state,
                ..
            }) => Some(Objective {
                line: Line {
                    text: self.timer_text,
                    values: [*months, 0, 0],
                    state: *state,
                },
                icon: self.timer_icon.clone(),
            }),
            _ => None,
        };
        let mut out: Vec<Objective> = timer.into_iter().collect();
        self.goals
            .iter()
            .for_each(|g| g.rows(&self.icons, &mut out));
        out
    }

    /// The line a hint of -1 shows (8.3): the first goal in progress, timer first, that has a text.
    pub(crate) fn hint_line(&self) -> Option<Line> {
        self.goals.iter().find_map(|g| match g.body {
            _ if g.reported() != 0 => None,
            Body::Timer(_) => self.timer_line(),
            _ => g.text(),
        })
    }

    /// How the scenario ended, once, when it has (5.4).
    pub(crate) fn ended(&mut self) -> Option<Ended> {
        let won = match self.run {
            Run::On => return None,
            Run::Won => true,
            Run::Lost => false,
        };
        let told = std::mem::replace(&mut self.told, true);
        (!told).then(|| Ended {
            rows: self.rows(),
            file: self.file.clone(),
            won,
            unlocks: if won {
                self.unlocks.clone()
            } else {
                Vec::new()
            },
        })
    }

    /// The ambient types the scenario's set-up adds to the spawn list, in the order listed.
    pub(crate) fn ambients(&self) -> &[i32] {
        &self.ambients
    }

    /// The pass counter (5.1) the manager had when the game began: it belongs to the program, not to
    /// the scenario (5.2).
    pub(crate) fn set_gathered(&mut self, ms: u32) {
        self.gathered = ms;
    }

    /// The milliseconds gathered towards the next pass.
    pub(crate) fn gathered(&self) -> u32 {
        self.gathered
    }

    /// The start triggers fire, in the order listed.
    pub(crate) fn start(&self, log: &mut Vec<String>) {
        log.push(format!("scenario start {} {}", self.file, self.goals.len()));
        let mark = self.gui.mark();
        for (name, trigger) in &self.start {
            trigger.fire(name, "start", true, log, &self.gui);
        }
        self.gui.hint(mark, &|| self.hint_line());
    }

    /// A saved game that holds this scenario loads (5.3): the `[resume]` triggers run as fresh ones,
    /// then the goals read their states from `words`, one `u32` each in list order (a complex or
    /// chain goal writes its own, then its children's). A word above 3 reads as 0, a missing one
    /// leaves 0 and extra ones are skipped; a simple goal with a state runs its trigger again,
    /// quietly. A save before version 51 has no words, and one before version 86 has none for
    /// complex and chain goals (`groups` false): they and their children stay at 0.
    pub(crate) fn resume(&mut self, words: &[u32], groups: bool, log: &mut Vec<String>) {
        log.push(format!(
            "scenario resume {} {}",
            self.file,
            self.goals.len()
        ));
        for (name, trigger) in &self.resume {
            trigger.fire(name, "resume", true, log, &self.gui);
        }
        let mut words = words.iter().copied();
        for g in &mut self.goals {
            g.load(&mut words, groups, &self.gui, log);
        }
        self.reported = self.goals.iter().map(Goal::reported).collect();
    }

    /// The state words a saved game stores (5.3), one per goal in list order, a complex or chain
    /// goal's own before its children's.
    pub(crate) fn states(&self) -> Vec<u32> {
        let mut out = Vec::new();
        self.goals.iter().for_each(|g| g.save(&mut out));
        out
    }

    /// The timer is the first goal; the others are updated in list order.
    fn update_goal(&mut self, at: usize, env: &Env, log: &mut Vec<String>) {
        if at > 0 {
            self.update_node(&mut vec![at], env, log);
            self.reported[at] = self.goals[at].reported();
            return;
        }
        let total = env.total_months();
        if let Body::Timer(months) = self.goals[0].body
            && self.goals[0].state == 0
            && (0..total).contains(&months)
        {
            self.goals[0].state = 3;
            self.reported[0] = 3;
            for i in 1..self.goals.len() {
                self.update_goal(i, env, log);
            }
            if self.goals[1..]
                .iter()
                .any(|g| !matches!(g.reported(), 1 | 3))
            {
                self.goals[0].state = 2;
            }
            self.reported[0] = self.goals[0].reported();
        }
    }

    /// One update of the goal at `path` (4.2, 4.4). A group updates its children one by one, and
    /// stores its own state after them. The popups a simple goal's trigger left take the hint line
    /// as the goals are at that trigger (8.3, `scenarios.md` 8.6 point 5).
    fn update_node(&mut self, path: &mut Vec<usize>, env: &Env, log: &mut Vec<String>) {
        let goal = node(&mut self.goals, path);
        let (kids, chain) = match &goal.body {
            Body::Timer(_) => return,
            Body::Simple(_) => {
                let mark = self.gui.mark();
                if goal.update_simple(env, &self.reported, &self.gui, log) {
                    self.gui.hint(mark, &|| self.hint_line());
                }
                return;
            }
            Body::Complex(c) => (c.len(), false),
            Body::Chain(c) => (c.len(), true),
        };
        let mut stop = None;
        for i in 0..kids {
            path.push(i);
            self.update_node(path, env, log);
            let state = node(&mut self.goals, path).reported();
            path.pop();
            if chain && state != 1 {
                stop = Some(state);
                break;
            }
        }
        let goal = node(&mut self.goals, path);
        let (Body::Complex(c) | Body::Chain(c)) = &goal.body else {
            return;
        };
        goal.state = match (chain, stop) {
            (true, stop) => stop.unwrap_or(1),
            _ if c.iter().any(|c| c.reported() == 2) => 2,
            _ if c.iter().any(|c| c.reported() == 0) => 0,
            _ => 1,
        };
    }

    /// A step of `ms` milliseconds (5.1): from 1500 ms gathered the pass updates every goal and
    /// reads its state; a failed or finished goal, or none in progress, ends the scenario.
    pub(crate) fn update(&mut self, ms: u32, env: &Env, log: &mut Vec<String>) {
        if self.run != Run::On {
            return;
        }
        self.gathered = self.gathered.saturating_add(ms);
        if self.gathered < PERIOD {
            return;
        }
        self.gathered = 0;
        let (mut open, mut over) = (false, false);
        for at in 0..self.goals.len() {
            self.update_goal(at, env, log);
            match self.goals[at].reported() {
                0 => open = true,
                2 | 3 => {
                    over = true;
                    break;
                }
                _ => {}
            }
        }
        if over || !open {
            for at in 0..self.goals.len() {
                self.update_goal(at, env, log);
            }
            let won = self.goals.iter().all(|g| matches!(g.reported(), 1 | 3));
            self.run = if won { Run::Won } else { Run::Lost };
            log.push(format!("scenario end {}", if won { "won" } else { "lost" }));
        }
    }
}
