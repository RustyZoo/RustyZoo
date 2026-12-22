//! The commands of the outside world: applied and logged in the enhanced profile, refused in the
//! faithful one, and read back from the log by a replay.

use super::*;
use crate::entity::Catalogue;
use crate::render::tests::{cache_install, frame_file, tile_with};
use crate::vfs::Vfs;

/// A run of six passes of 70 ms from seed 1 on a map with a guest (id 1) and an animal (id 2),
/// with the external commands on or not: its log and the state hash and the two names at its end.
fn run(name: &str, external: bool, script: &[(u64, Command)]) -> (Vec<String>, u64, [String; 2]) {
    let install = cache_install(name, frame_file());
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let mut zoo = tile_with(&[("guests", "man", ""), ("animals", "lion", "m")]);
    zoo.entities[1].common.as_mut().unwrap().id = 2;
    let renderer = MapRenderer::new(&vfs, &catalogue);
    let timers = Timers::new(66, 16, 200);
    let mut app = App::new(renderer, zoo, Settings::default(), timers, (64, 48)).unwrap();
    app.external_commands(external);
    app.set_seed(1);
    let mut log = Vec::new();
    for pass in 0..6 {
        let due: Vec<Command> = script.iter().filter(|c| c.0 == pass).map(|c| c.1).collect();
        app.pass(pass * 70, &due);
        log.extend(app.log_lines(pass, pass * 70));
    }
    let game = app.game.as_ref().unwrap();
    let hash = crate::sim::hash::state(&app.sim, &game.world, &game.money);
    let named = |at: usize| {
        game.world.zoo.entities[at]
            .common
            .as_ref()
            .unwrap()
            .name
            .clone()
    };
    (log, hash, [named(0), named(1)])
}

fn name(id: u32, text: &'static str) -> Command {
    Command::External(External::Name(id, text))
}

/// The external commands of a log, at their pass, as a replay reads them.
fn read_back(log: &[String]) -> Vec<(u64, Command)> {
    let command = |line: &String| {
        let mut words = line.splitn(4, ' ');
        let pass = words.nth(1)?.parse().ok()?;
        let rest = words.nth(1)?;
        rest.starts_with("external ")
            .then(|| (pass, rest.parse().unwrap()))
    };
    log.iter().filter_map(command).collect()
}

#[test]
fn an_enhanced_run_with_external_commands_replays_to_the_same_state() {
    let script = [
        (1, name(1, "Ann Smith")),
        (3, name(2, "Leo")),
        // Nothing has the id, or the name has no visible character: nothing changes.
        (4, name(0, "Zero")),
        (4, name(u32::MAX, "Huge")),
        (4, name(2, "é")), // The longest name the game's fields take.
        (5, name(2, "Leo Seventeen 17c")),
    ];
    // A text the log would not read back as it, or a name over 17 characters, is refused and
    // left out of the log.
    let refused = [
        " Bob",
        "Bob ",
        "Bob\nEve",
        "\u{a0}",
        "",
        "Bob Eighteen chars",
    ];
    let refused = refused.map(|t| (5, name(1, t)));
    let (log, hash, names) = run("external-run", true, &[&script[..], &refused].concat());
    assert_eq!(names, ["Ann Smith", "Leo Seventeen 17c"]);
    assert!(log.contains(&"pass 1 t=70 external name 1 Ann Smith".to_string()));
    let replayed = read_back(&log);
    assert_eq!(replayed, script);
    let (again, replay_hash, replay_names) = run("external-replay", true, &replayed);
    assert_eq!((replay_hash, replay_names), (hash, names));
    assert_eq!(again, log);
    // The names are in the state hash.
    assert_ne!(run("external-none", true, &[]).1, hash);
}

#[test]
fn the_faithful_profile_refuses_external_commands() {
    let (log, hash, names) = run("external-faithful", false, &[(1, name(1, "Ann"))]);
    assert_eq!(names, ["", ""]);
    assert!(log.iter().all(|l| !l.contains("external")), "{log:?}");
    let (plain, plain_hash, _) = run("external-faithful-none", false, &[]);
    assert_eq!((log, hash), (plain, plain_hash));
}

#[test]
fn an_external_name_reads_back_from_its_text() {
    for text in [
        "external name 7 Bob",
        "external name 0 Ann  Smith",
        "external name 4294967295 X",
        "external join 7 Bob  Lee",
    ] {
        let command: Command = text.parse().unwrap();
        assert_eq!(command.to_string(), text);
    }
    assert_eq!(
        "  external  name 3  Bob Lee ".parse(),
        Ok(name(3, "Bob Lee"))
    );
    for bad in [
        "external",
        "external name",
        "external name 7",
        "external name -1 Bob",
        "external name 4294967296 Bob",
        "external name x Bob",
        "external rename 7 Bob",
        "external name 7 Bob\tLee",
        "external join",
        "external join Bob\tLee",
    ] {
        assert!(bad.parse::<Command>().is_err(), "{bad:?}");
    }
}

/// A game of passes of 70 ms from seed 1 on a zoo with a zebra on show and no guest.
fn zoo_game<T>(external: bool, play: impl FnOnce(&mut App) -> T) -> T {
    let install = cache_install("external-zoo", frame_file());
    let vfs = Vfs::open(&install.0).unwrap();
    let mut catalogue = crate::guest::tests::types();
    let fence = "[HabitatFence]\ncHeight=1\n";
    catalogue.push(crate::fixtures::ty("fences", "", "", fence));
    let zoo = crate::guest::tests::zoo(true).zoo;
    let renderer = MapRenderer::new(&vfs, &catalogue);
    let timers = Timers::new(66, 16, 200);
    let mut app = App::new(renderer, zoo, Settings::default(), timers, (64, 48)).unwrap();
    app.external_commands(external);
    app.set_seed(1);
    play(&mut app)
}

fn state(app: &App) -> u64 {
    let game = app.game.as_ref().unwrap();
    crate::sim::hash::state(&app.sim, &game.world, &game.money)
}

/// The names of the units of this kind, in the order of their ids.
fn named(app: &App, kind: Kind) -> Vec<String> {
    let names = app.unit_names().into_iter();
    let names: std::collections::BTreeMap<_, _> = names
        .filter(|((k, _), _)| *k == kind)
        .map(|((_, id), name)| (id, name))
        .collect();
    names.into_values().collect()
}

fn guests(app: &App) -> Vec<String> {
    named(app, Kind::Guest)
}

fn join(text: &'static str) -> Command {
    Command::External(External::Join(text))
}

/// Forty passes with the commands of `script`: the log, the state hash and the guests' names.
fn joined(external: bool, script: &[(u64, Command)]) -> (Vec<String>, u64, Vec<String>) {
    zoo_game(external, |app| {
        let mut log = Vec::new();
        for pass in 0..40 {
            let due: Vec<Command> = script.iter().filter(|c| c.0 == pass).map(|c| c.1).collect();
            app.pass(pass * 70, &due);
            log.extend(app.log_lines(pass, pass * 70));
        }
        (log, state(app), guests(app))
    })
}

#[test]
fn a_run_with_joins_replays_to_the_same_state_and_names() {
    let script = [(2, join("Ann Smith")), (2, join("Bob")), (20, join("Zoé"))];
    let refused = [(3, join("Bob Eighteen chars")), (3, join(" Eve"))];
    let (log, hash, names) = joined(true, &[&script[..], &refused].concat());
    assert_eq!(names, ["Ann Smith", "Bob", "Zoé"]);
    let told = |pass: u64, text: &str| {
        let line = format!("pass {pass} t={} {text}", pass * 70);
        log.iter().filter(|l| l.starts_with(&line)).count()
    };
    assert_eq!(told(2, "external join Ann Smith"), 1);
    // They come in as the game's own guests, admission included.
    assert_eq!((told(2, "guest add "), told(20, "guest add ")), (2, 1));
    let replayed = read_back(&log);
    assert_eq!(replayed, script);
    assert_eq!(joined(true, &replayed), (log, hash, names));
    assert_ne!(joined(true, &[]).1, hash);
}

#[test]
fn the_faithful_profile_refuses_a_join() {
    let plain = joined(false, &[]);
    assert_eq!(joined(false, &[(2, join("Ann"))]), plain);
    assert_eq!(plain.2, Vec::<String>::new());
}

#[test]
fn a_join_is_refused_while_the_zoo_takes_no_guest() {
    zoo_game(true, |app| {
        let refuses = |app: &mut App, why: &str| {
            let before = (state(app), guests(app));
            app.pass(0, &[join("Ann")]);
            assert_eq!(app.take_joined(), None, "{why}");
            assert_eq!((state(app), guests(app)), before, "{why}");
            assert!(app.log_lines(0, 0).iter().all(|l| !l.contains("external")));
        };
        // The clock stands at 0: no step runs, so only the join could change the state.
        app.pass(0, &[]);
        app.game.as_mut().unwrap().paused = true;
        refuses(app, "a pause");
        app.game.as_mut().unwrap().paused = false;
        let max = std::mem::replace(&mut app.sim.ai.max_guests, 0);
        refuses(app, "a full zoo");
        app.sim.ai.max_guests = max;
        let zoo = |app: &mut App, entrance| {
            std::mem::replace(&mut app.game.as_mut().unwrap().world.zoo.entrance, entrance)
        };
        let entrance = zoo(app, (0, 0));
        refuses(app, "no entrance");
        zoo(app, entrance);
        app.pass(0, &[join("Ann")]);
        assert!(app.take_joined().is_some_and(|j| j.1 == "Guest 1"));
        assert_eq!((guests(app), app.take_joined()), (vec!["Ann".into()], None));
        // The animal on show goes: nobody comes to an empty zoo.
        assert!(app.game.as_mut().unwrap().world.remove(500));
        refuses(app, "no animal on show");
        app.game = None;
        app.pass(0, &[join("Bob")]);
        assert_eq!(app.take_joined(), None);
    });
}

/// Posts `body` to the API of `stream`; whether it was handed to the game.
#[cfg(not(target_os = "emscripten"))]
fn posted(stream: &crate::stream::Stream, body: &str) -> bool {
    use crate::stream::tests::{TOKEN, ask, post};
    let auth = format!("Authorization: Bearer {TOKEN}\n");
    ask(stream.port, &post(&auth), body).contains("202")
}

#[cfg(not(target_os = "emscripten"))]
#[test]
fn an_intent_of_the_stream_api_replays_from_the_log() {
    let mut stream = crate::stream::tests::start();
    let body = r#"{"intent":"name","id":1,"text":"Ann\nSmith"}"#;
    assert!(posted(&stream, body));
    let asked = zoo_game(true, |app| stream.commands(app));
    let script: Vec<_> = asked.into_iter().map(|c| (1, c)).collect();
    let (log, hash, names) = run("stream-run", true, &script);
    assert_eq!(names[0], "AnnSmith");
    assert!(log.contains(&"pass 1 t=70 external name 1 AnnSmith".to_string()));
    let (_, replay_hash, replay_names) = run("stream-replay", true, &read_back(&log));
    assert_eq!((replay_hash, replay_names), (hash, names));
}

#[cfg(not(target_os = "emscripten"))]
#[test]
fn a_viewer_joins_over_the_stream_api_and_is_forgotten() {
    let dir = crate::fixtures::TempDir::new("external-viewers");
    let mut stream = crate::stream::tests::start_in(&dir.0);
    let list = || std::fs::read_to_string(dir.0.join("viewers.json")).unwrap_or_default();
    let ann = r#"{"intent":"join","viewer":"id-12","text":"Ann"}"#;
    let (log, hash, names) = zoo_game(true, |app| {
        let mut log = Vec::new();
        let mut pass = |stream: &mut crate::stream::Stream, app: &mut App, n: u64| {
            let commands = stream.commands(app);
            app.pass(n * 70, &commands);
            stream.passed(app);
            log.extend(app.log_lines(n, n * 70));
        };
        // A second wish waits for the next pass, where the guest of the first is known.
        assert!(posted(&stream, ann) && posted(&stream, ann));
        pass(&mut stream, app, 0);
        pass(&mut stream, app, 1);
        assert_eq!(guests(app), ["Ann"]);
        assert!(list().contains("id-12") && list().contains("Guest 1"));
        assert!(posted(&stream, r#"{"intent":"forget","viewer":"id-12"}"#));
        pass(&mut stream, app, 2);
        assert_eq!((guests(app), list()), (vec!["Guest 1".into()], "[]".into()));
        (log, state(app), guests(app))
    });
    assert!(log.iter().all(|l| !l.contains("id-12")));
    let script = read_back(&log);
    assert_eq!(script.len(), 2);
    zoo_game(true, |app| {
        for n in 0..3 {
            let due: Vec<_> = script.iter().filter(|c| c.0 == n).map(|c| c.1).collect();
            app.pass(n * 70, &due);
        }
        assert_eq!((state(app), guests(app)), (hash, names));
    });
}

/// Posts the wish of `viewer` for an animal called `name`.
#[cfg(not(target_os = "emscripten"))]
fn wish(stream: &crate::stream::Stream, viewer: &str, name: &str) {
    let body = format!(r#"{{"intent":"animal","viewer":"{viewer}","text":"{name}"}}"#);
    assert!(posted(stream, &body));
}

/// One pass as the window makes it, with the commands of the API first; its log lines.
#[cfg(not(target_os = "emscripten"))]
fn streamed(
    stream: &mut crate::stream::Stream,
    app: &mut App,
    n: u64,
    others: &[Command],
) -> Vec<String> {
    let commands = [&stream.commands(app)[..], others].concat();
    app.pass(n * 70, &commands);
    stream.passed(app);
    app.log_lines(n, n * 70)
}

/// A game from seed 1 on a pen with a pair that breeds (600 and 601).
fn pair_game<T>(play: impl FnOnce(&mut App) -> T) -> T {
    use crate::animal::tests::breed::{breeders, pen};
    let install = cache_install("external-pair", frame_file());
    let vfs = Vfs::open(&install.0).unwrap();
    let mut catalogue = breeders("");
    let fence = "[HabitatFence]\ncHeight=1\n";
    catalogue.push(crate::fixtures::ty("fences", "", "f", fence));
    let mut zoo = pen(&[(600, "m"), (601, "f")]).zoo;
    // So that it can be saved.
    zoo.version = 106;
    let file = crate::zoo::tests::naming(super::start_tests::map(), None);
    zoo.kept = Zoo::parse(&file).unwrap().kept;
    for e in zoo.entities.iter_mut().filter(|e| e.class == "fences") {
        e.common.as_mut().unwrap().fence = Some(crate::zoo::Fence {
            strength: 300,
            life: 10,
            timers: [0; 2],
            portal: false,
            open: false,
        });
    }
    let renderer = MapRenderer::new(&vfs, &catalogue);
    let timers = Timers::new(66, 16, 200);
    let mut app = App::new(renderer, zoo, Settings::default(), timers, (64, 48)).unwrap();
    app.external_commands(true);
    app.set_seed(1);
    play(&mut app)
}

/// The passes until an animal is born; its log and the number of the pass after it.
#[cfg(not(target_os = "emscripten"))]
fn until_birth(stream: &mut crate::stream::Stream, app: &mut App, from: u64) -> (Vec<String>, u64) {
    let mut log = Vec::new();
    for n in from..from + 20_000 {
        log.extend(streamed(stream, app, n, &[]));
        if !app.newborns().is_empty() {
            return (log, n + 1);
        }
    }
    panic!("no birth");
}

#[cfg(not(target_os = "emscripten"))]
#[test]
fn a_newborn_takes_a_waiting_name_and_the_run_replays_without_the_api() {
    let dir = crate::fixtures::TempDir::new("external-birth");
    let mut stream = crate::stream::tests::start_in(&dir.0);
    let (log, end, hash, names) = pair_game(|app| {
        wish(&stream, "id-12", "Ann");
        let (mut log, n) = until_birth(&mut stream, app, 0);
        assert_eq!(app.newborns().len(), 2);
        log.extend(streamed(&mut stream, app, n, &[]));
        (log, n, state(app), named(app, Kind::Animal))
    });
    // The first of the two young has the name; the pair and the other keep theirs.
    assert_eq!((names.len(), &*names[2]), (4, "Ann"));
    assert_eq!(names.iter().filter(|n| *n == "Ann").count(), 1);
    assert!(log.iter().all(|l| !l.contains("id-12")));
    let script = read_back(&log);
    assert_eq!(script.len(), 1);
    pair_game(|app| {
        let mut again = Vec::new();
        for n in 0..=end {
            let due: Vec<_> = script.iter().filter(|c| c.0 == n).map(|c| c.1).collect();
            app.pass(n * 70, &due);
            again.extend(app.log_lines(n, n * 70));
        }
        assert_eq!((state(app), named(app, Kind::Animal)), (hash, names));
        assert_eq!(again, log);
    });
}

#[cfg(not(target_os = "emscripten"))]
#[test]
fn an_adopted_animal_takes_a_waiting_name_and_the_run_replays_without_the_api() {
    use super::adopt_tests::{hold, point, with_app};
    let clicks = |app: &App| {
        let at = point(app.camera().unwrap(), 20 * 64 + 10, 20 * 64 + 10);
        [at, Command::Mouse(Mouse::Down), Command::Mouse(Mouse::Up)]
    };
    let dir = crate::fixtures::TempDir::new("external-adoption");
    let mut stream = crate::stream::tests::start_in(&dir.0);
    let mut kept = None;
    with_app("external-adopt", |app| {
        app.external_commands(true);
        app.set_seed(1);
        hold(app, 2);
        wish(&stream, "a", "Ann");
        let mut log = Vec::new();
        for (n, click) in (1..).zip(clicks(app)) {
            log.extend(streamed(&mut stream, app, n, &[click]));
        }
        assert_eq!(named(app, Kind::Animal), ["text5004 1"]);
        log.extend(streamed(&mut stream, app, 4, &[]));
        kept = Some((log, state(app), named(app, Kind::Animal)));
    });
    let (log, hash, names) = kept.unwrap();
    assert_eq!(names, ["Ann"]);
    with_app("external-adopt-replay", |app| {
        app.external_commands(true);
        app.set_seed(1);
        hold(app, 2);
        let mut script: Vec<_> = (1..).zip(clicks(app)).collect();
        script.extend(read_back(&log));
        let mut again = Vec::new();
        for n in 1..=4 {
            let due: Vec<_> = script.iter().filter(|c| c.0 == n).map(|c| c.1).collect();
            app.pass(n * 70, &due);
            again.extend(app.log_lines(n, n * 70));
        }
        assert_eq!((state(app), named(app, Kind::Animal)), (hash, names));
        assert_eq!(again, log);
    });
}

#[cfg(not(target_os = "emscripten"))]
#[test]
fn loading_a_save_names_none_of_its_animals() {
    let dir = crate::fixtures::TempDir::new("external-load");
    let mut stream = crate::stream::tests::start_in(&dir.0);
    let file = dir.0.join("made.zoo").to_string_lossy().into_owned();
    let file: &'static str = Box::leak(file.into_boxed_str());
    pair_game(|app| {
        // Saved with two newborns; the load comes in a pass with newborns too.
        let (_, n) = until_birth(&mut stream, app, 0);
        streamed(&mut stream, app, n, &[Command::Save(file)]);
        let names = named(app, Kind::Animal);
        let (_, n) = until_birth(&mut stream, app, n + 1);
        assert_ne!(named(app, Kind::Animal), names);
        // The wish comes after them, and the zoo is loaded at once.
        wish(&stream, "a", "Ann");
        let log = streamed(&mut stream, app, n, &[Command::Load(file)]);
        assert!(
            log.iter().any(|l| l.contains("menu game start load")),
            "{log:?}"
        );
        assert_eq!(app.newborns(), [0; 0]);
        for n in n + 1..n + 10 {
            streamed(&mut stream, app, n, &[]);
        }
        assert_eq!(named(app, Kind::Animal), names);
        // The viewer still waits: the next one born has the name.
        let (_, n) = until_birth(&mut stream, app, n + 10);
        streamed(&mut stream, app, n, &[]);
        assert!(named(app, Kind::Animal).contains(&"Ann".to_string()));
    });
}

#[cfg(not(target_os = "emscripten"))]
#[test]
fn the_streamer_accepts_over_the_api_and_the_feed_alone_tells_it() {
    use crate::stream::tests::{TOKEN, feed, post, start_in, whole_answer};
    use std::io::BufRead;
    let dir = crate::fixtures::TempDir::new("external-approval");
    dir.write("zoo.ini", b"[RustyZoo]\nviewerApproval=1\n");
    let mut stream = start_in(&dir.0);
    let mut feed = feed(&stream);
    let mut told = move || {
        let mut line = String::new();
        feed.read_line(&mut line).unwrap();
        line
    };
    let auth = format!("Authorization: Bearer {TOKEN}\n");
    let port = stream.port;
    let body = r#"{"intent":"join","viewer":"id-12","text":"Ann of the long name"}"#;
    let answer = whole_answer(port, &post(&auth), body);
    let number = answer.split_once("\r\n\r\n").unwrap().1;
    let number = number.strip_prefix(r#"{"request":"#).unwrap();
    let number: u32 = number.strip_suffix('}').unwrap().parse().unwrap();
    let line = |state: &str| {
        let who = r#""intent":"join","viewer":"id-12","name":"Ann of the long n""#;
        format!("{{\"request\":{number},{who},\"state\":\"{state}\"}}\n")
    };
    zoo_game(true, |app| {
        let mut log = streamed(&mut stream, app, 0, &[]);
        assert_eq!(told(), line("approval"));
        assert_eq!(guests(app), Vec::<String>::new());
        assert!(posted(
            &stream,
            &format!(r#"{{"intent":"accept","request":{number}}}"#)
        ));
        let last = streamed(&mut stream, app, 1, &[]);
        assert_eq!(told(), line("taken"));
        stream.publish(&last);
        assert!(told().contains("external join Ann of the long n\""));
        assert_eq!(guests(app), ["Ann of the long n"]);
        log.extend(last);
        for private in ["id-12", "request", "approval"] {
            assert!(log.iter().all(|l| !l.contains(private)), "{private}");
        }
    });
}
