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
    ] {
        assert!(bad.parse::<Command>().is_err(), "{bad:?}");
    }
}

#[cfg(not(target_os = "emscripten"))]
#[test]
fn an_intent_of_the_stream_api_replays_from_the_log() {
    use crate::stream::tests::{TOKEN, ask, post, start};
    let stream = start();
    let auth = format!("Authorization: Bearer {TOKEN}\n");
    let body = r#"{"intent":"name","id":1,"text":"Ann\nSmith"}"#;
    assert!(ask(stream.port, &post(&auth), body).contains("202"));
    let script: Vec<_> = stream.intents().into_iter().map(|c| (1, c)).collect();
    let (log, hash, names) = run("stream-run", true, &script);
    assert_eq!(names[0], "AnnSmith");
    assert!(log.contains(&"pass 1 t=70 external name 1 AnnSmith".to_string()));
    let (_, replay_hash, replay_names) = run("stream-replay", true, &read_back(&log));
    assert_eq!((replay_hash, replay_names), (hash, names));
}
