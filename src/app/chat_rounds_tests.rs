//! What the viewers do in the chat after a vote, in a game: the names they propose for the next
//! newborn, and the second vote on the next exhibit with its challenge.

use std::io::BufRead;

use super::adopt_tests::{hold, point, with_app};
use super::external_tests::{guests, named, pair_game, posted, read_back, state, until_birth};
use super::votes_tests::{Run, shown, vote_shown};
use super::*;
use crate::mcp::json::Json;
use crate::stream::{tests, twitch};

/// Donation or a name, so that the choice 2 opens a round.
const NAMES: &str = "voteGuests=0\nvoteName=1\nvoteWait=60\n";
/// Donation or an exhibit.
const EXHIBITS: &str = "voteGuests=0\nvoteExhibit=1\nvoteWait=60\n";
const ROUND: &str = "A name for the next newborn. Type !name and a name in the chat.";
const NONE: [&str; 0] = [];

fn propose(run: &Run, viewer: &str, name: &str) {
    let body = format!(r#"{{"intent":"propose","viewer":"{viewer}","text":"{name}"}}"#);
    assert!(posted(&run.stream, &body));
}

fn intent(run: &Run, body: &str) {
    assert!(posted(&run.stream, body));
}

/// A vote from `at` on that the event with a round or a second vote wins, 60 seconds later.
fn win(run: &mut Run, app: &mut App, at: u64) -> Vec<String> {
    run.start(app, at);
    run.vote("a", 2);
    run.at(app, at + 60)
}

/// Passes until the next births, and the one that names them.
fn birth(run: &mut Run, app: &mut App) {
    let (log, n) = until_birth(&mut run.stream, app, run.pass);
    run.log.extend(log);
    run.pass = n;
    run.at(app, 0);
}

fn animals(app: &App) -> Vec<String> {
    named(app, Kind::Animal)
}

/// The next line of a feed.
fn line(feed: &mut impl BufRead) -> String {
    let mut line = String::new();
    feed.read_line(&mut line).unwrap();
    line.trim_end().into()
}

#[test]
fn a_drawn_name_goes_to_the_next_newborn_before_those_who_wait_and_the_run_replays() {
    let mut run = Run::new("names", NAMES);
    let ann = r#"{"intent":"animal","viewer":"id-9","text":"Ann"}"#;
    let (hash, names) = pair_game(|app| {
        intent(&run, ann);
        assert_eq!(win(&mut run, app, 1), [ROUND]);
        propose(&run, "id-1", "Leo");
        propose(&run, "id-1", "Zoé");
        assert_eq!(run.at(app, 120), NONE);
        assert_eq!(run.start(app, 120), ["The chat is still picking a name."]);
        let drawn = "The next newborn will be called Zoé.";
        assert_eq!(run.at(app, 121), [drawn]);
        birth(&mut run, app);
        (state(app), animals(app))
    });
    // The pair, then its young.
    assert_eq!(names[2..], ["Zoé", "Ann"]);
    let kept = std::fs::read_to_string(run.dir.0.join("viewers.json")).unwrap();
    assert!(kept.contains("Ann") && !kept.contains("Zoé"), "{kept}");
    let all = run.log.join("\n");
    assert!(!all.contains("id-") && !all.contains("Leo"));
    let script = read_back(&run.log);
    pair_game(|app| {
        let mut again = Vec::new();
        for n in 0..run.pass {
            let due: Vec<_> = script.iter().filter(|c| c.0 == n).map(|c| c.1).collect();
            app.pass(n * 70, &due);
            again.extend(app.log_lines(n, n * 70));
        }
        assert_eq!((state(app), animals(app)), (hash, names));
        assert_eq!(again, run.log);
    });
}

#[test]
fn a_round_without_a_good_name_says_so_and_the_next_vote_waits_from_its_end() {
    let mut run = Run::new("names-none", NAMES);
    run.dir.write("viewer-blocklist.txt", b"leo\n");
    pair_game(|app| {
        win(&mut run, app, 1);
        assert_eq!(run.at(app, 121), ["Nobody proposed a name."]);
        assert_eq!(run.start(app, 180), ["The next vote can start in 1 s."]);
        win(&mut run, app, 181);
        propose(&run, "a", "L3o");
        assert_eq!(run.at(app, 301), ["No name was picked."]);
        win(&mut run, app, 400);
        propose(&run, "a", "L3o");
        propose(&run, "b", "Mia");
        assert_eq!(run.at(app, 520), ["The next newborn will be called Mia."]);
        assert_eq!(run.given(), NONE);
    });
}

#[test]
fn a_pause_or_another_zoo_cancels_the_round_and_a_drawn_name_waits() {
    let few = "No vote: at least two of the events you ticked must be possible right now.";
    let mut run = Run::new("names-left", NAMES);
    let mut feed = tests::feed(&run.stream);
    pair_game(|app| {
        let mut at = 0;
        for pause in [true, false] {
            win(&mut run, app, at);
            propose(&run, "a", "Leo");
            if pause {
                run.suspend(app, at + 61);
                propose(&run, "b", "Mia");
                run.suspend(app, at + 62);
            } else {
                app.opened += 1;
                run.at(app, at + 61);
            }
            let told: Vec<_> = (0..4).map(|_| line(&mut feed)).collect();
            assert_eq!(told[2], r#"{"vote":"names","seconds":60}"#);
            assert_eq!(told[3], r#"{"vote":"cancel"}"#);
            propose(&run, "a", "Leo");
            assert_eq!(run.at(app, at + 130), NONE);
            at += 200;
        }
        win(&mut run, app, at);
        propose(&run, "a", "Leo");
        run.at(app, at + 120);
        // While it waits the event is not offered.
        assert_eq!(run.start(app, at + 200), [few]);
        app.opened += 1;
        run.suspend(app, at + 201);
        birth(&mut run, app);
        assert!(!animals(app).contains(&"Leo".into()));
        run.suspend(app, at + 202);
        birth(&mut run, app);
        assert!(animals(app).contains(&"Leo".into()));
        let started = "Vote in the chat: 1 = Donation of $1,000, 2 = Name the next newborn.";
        // Births take no time of the votes.
        assert_eq!(run.start(app, at + 5000), [started]);
    });
}

#[test]
fn a_name_is_accepted_and_refused_in_the_chat_and_over_the_api() {
    let back = "The next newborn keeps its own name.";
    let mut run = Run::new("names-approval", &format!("{NAMES}viewerApproval=1\n"));
    let server = twitch::tests::Server::new();
    let mut client = tests::chat(&mut run.stream, &server);
    let said = twitch::tests::said;
    let mut feed = tests::feed(&run.stream);
    let mut overlay = tests::overlay_feed(&run.stream);
    pair_game(|app| {
        win(&mut run, app, 1);
        run.stream.show(app, &[]);
        assert_eq!(
            vote_shown(&mut overlay).to_string(),
            r#"{"lang":"en","title":"A name for the next newborn","note":"Type !name and a name in the chat","time":"1:00","choices":[],"over":false}"#
        );
        client.say(&said("1", "Bob", "", "!name Leo"));
        propose(&run, "2", "Mia");
        run.at(app, 62);
        // Only the feed of the bots tells them.
        let told: Vec<_> = (0..5).map(|_| line(&mut feed)).collect();
        assert!(told[3].contains(r#""viewer":"1","name":"Leo","state":"approval""#));
        assert!(told[4].contains(r#""viewer":"2","name":"Mia","state":"approval""#));
        run.stream.show(app, &[]);
        let clock = vote_shown(&mut overlay).to_string();
        assert!(!clock.contains("Leo") && !clock.contains("Mia"), "{clock}");
        client.say(&said("1", "Bob", "", "!accept Bob"));
        client.say(&said("3", "Eve", "moderator/1", "!accept bob"));
        run.at(app, 63);
        assert!(line(&mut feed).contains(r#""name":"Leo","state":"waiting""#));
        run.at(app, 121);
        assert_eq!(line(&mut feed), r#"{"vote":"named","name":"Leo"}"#);
        assert!(line(&mut feed).contains(r#""name":"Leo","state":"drawn""#));
        run.stream.show(app, &[]);
        let result = vote_shown(&mut overlay).to_string();
        assert!(result.contains("The next newborn will be called Leo."));
        // Refused after the draw: it goes from the overlay at once.
        client.say(&said("3", "Eve", "moderator/1", "!refuse @Bob"));
        run.at(app, 122);
        assert_eq!(run.at(app, 123), [back]);
        run.stream.show(app, &[]);
        assert_eq!(vote_shown(&mut overlay).to_string(), "null");
        assert!(line(&mut feed).contains(r#""state":"refused","why":"streamer""#));
        birth(&mut run, app);
        assert_eq!(run.given(), NONE);
    });
}

#[test]
fn an_answer_to_a_name_is_for_the_oldest_request_of_the_viewer() {
    let mut run = Run::new("names-oldest", &format!("{NAMES}viewerApproval=1\n"));
    let server = twitch::tests::Server::new();
    let mut client = tests::chat(&mut run.stream, &server);
    let said = twitch::tests::said;
    pair_game(|app| {
        win(&mut run, app, 1);
        client.say(&said("1", "Bob", "", "!name Leo"));
        run.at(app, 62);
        client.say(&said("1", "Bob", "", "!animal"));
        run.at(app, 63);
        client.say(&said("3", "Eve", "moderator/1", "!refuse Bob"));
        client.say(&said("3", "Eve", "moderator/1", "!accept Bob"));
        run.at(app, 64);
        assert_eq!(run.at(app, 121), ["Nobody proposed a name."]);
        birth(&mut run, app);
        assert_eq!(animals(app)[2], "Bob");
    });
}

#[test]
fn a_forgotten_viewer_has_no_proposal_before_or_after_the_draw() {
    for (body, late) in [
        (r#"{"intent":"forget","viewer":"a"}"#, false),
        (r#"{"intent":"forget","viewer":"a"}"#, true),
        (r#"{"intent":"restore"}"#, false),
        (r#"{"intent":"restore"}"#, true),
    ] {
        let mut run = Run::new("names-forget", NAMES);
        pair_game(|app| {
            win(&mut run, app, 1);
            propose(&run, "a", "Leo");
            intent(&run, r#"{"intent":"forget","viewer":"b"}"#);
            if late {
                run.at(app, 121);
            }
            intent(&run, body);
            let said = [run.at(app, 121), run.at(app, 121)].concat();
            let gone = match (late, body.contains("restore")) {
                (true, _) => "The next newborn keeps its own name.",
                (false, false) => "Nobody proposed a name.",
                // Too late for the draw of its own pass.
                (false, true) => "The next newborn will be called Leo. ",
            };
            assert!(said.concat().starts_with(gone.trim()), "{body} {said:?}");
            // The event is offered again.
            assert!(run.start(app, 200)[0].contains("newborn"));
            birth(&mut run, app);
            assert_eq!(run.given(), NONE);
        });
    }
}

#[test]
fn a_rush_of_names_in_the_chat_takes_no_place_of_the_wishes() {
    let mut run = Run::new("names-rush", NAMES);
    let server = twitch::tests::Server::new();
    let mut client = tests::chat(&mut run.stream, &server);
    let said = twitch::tests::said;
    super::external_tests::zoo_game(true, |app| {
        win(&mut run, app, 1);
        let rush: String = (0..3000)
            .map(|i| said(&i.to_string(), "Bob", "", "!name Leo"))
            .collect();
        client.say(&rush);
        client.say(&said("9", "Zoe", "", "!zoo"));
        run.at(app, 62);
        assert_eq!(guests(app), ["Zoe"]);
        assert_eq!(run.at(app, 121), ["The next newborn will be called Leo."]);
    });
}

/// Adopts an animal of the type `ty`, in the next free quarter of the pen.
fn adopt(run: &mut Run, app: &mut App, ty: usize) {
    hold(app, ty);
    let n = animals(app).len() as i32;
    let at = (20 * 64 + 10 + n % 2 * 40, 20 * 64 + 10 + n / 2 * 40);
    let at = point(app.camera().unwrap(), at.0, at.1);
    for command in [at, Command::Mouse(Mouse::Down), Command::Mouse(Mouse::Up)] {
        app.pass(run.pass * 70, &[command]);
        run.pass += 1;
    }
    assert_eq!(app.adopted().len(), 1);
}

#[test]
fn the_species_are_those_the_player_can_adopt() {
    with_app("rounds-species", |app| {
        let species = |app: &App| -> Vec<(i32, String, bool)> {
            let all = app.species().into_iter();
            all.map(|s| (s.id, s.name, s.had)).collect()
        };
        let all = |had| {
            let one = |id: i32| (id, format!("text{id}"), had && id == 5006);
            [5005, 5006, 5007].map(one)
        };
        assert_eq!(species(app), all(false));
        let mut run = Run::new("species", EXHIBITS);
        adopt(&mut run, app, 11);
        assert_eq!(app.adopted(), [5006]);
        assert_eq!(species(app), all(true));
        app.pass(run.pass * 70, &[]);
        assert_eq!(app.adopted(), [0; 0]);
        // Not yet researched, or closed by a scenario.
        let cat = app.renderer.catalogue();
        let build = &mut app.game.as_mut().unwrap().build;
        let ui = app.ui.as_mut().unwrap();
        build.set_available(ui, app.renderer.vfs(), cat, 5005, false, &mut Vec::new());
        assert_eq!(species(app), all(true)[1..]);
        app.game = None;
        assert_eq!(species(app), []);
    });
}

#[test]
fn the_exhibit_is_offered_only_with_two_species() {
    for (closed, offered) in [(&[][..], true), (&[5005], true), (&[5005, 5007], false)] {
        with_app("rounds-few", |app| {
            app.external_commands(true);
            for &id in closed {
                let cat = app.renderer.catalogue();
                let build = &mut app.game.as_mut().unwrap().build;
                let ui = app.ui.as_mut().unwrap();
                build.set_available(ui, app.renderer.vfs(), cat, id, false, &mut Vec::new());
            }
            let mut run = Run::new("rounds-few", EXHIBITS);
            let said = run.start(app, 1);
            assert_eq!(said[0].contains("2 = Choose the next exhibit"), offered);
        });
    }
}

/// What the message `told` about the challenge or the vote says.
fn text(told: &Json, key: &str) -> String {
    told.get(key).unwrap().as_str().unwrap().into()
}

#[test]
fn the_chosen_exhibit_is_a_challenge_until_its_animal_is_adopted() {
    with_app("rounds-exhibit", |app| {
        app.external_commands(true);
        let mut run = Run::new("exhibit", EXHIBITS);
        let mut overlay = tests::overlay_feed(&run.stream);
        let mut feed = tests::feed(&run.stream);
        // The zoo has a lynx, so it comes last.
        adopt(&mut run, app, 11);
        run.at(app, 0);
        let said = win(&mut run, app, 1);
        let lead = "Which animal gets the next exhibit? 1 = ";
        assert!(said[0].starts_with(lead), "{said:?}");
        assert!(said[0].ends_with(", 3 = text5006."), "{said:?}");
        run.stream.show(app, &[]);
        let vote = vote_shown(&mut overlay);
        assert_eq!(text(&vote, "title"), "Which animal gets the next exhibit?");
        assert_eq!(text(&vote, "note"), "Type 1, 2 or 3 in the chat");
        // The one it has already: that one does not count.
        run.vote("a", 3);
        assert_eq!(run.at(app, 121), ["The chat chose: text5006."]);
        run.stream.show(app, &[]);
        let wanted = r#"{"lang":"en","title":"Next exhibit","text":"text5006","done":false}"#;
        assert_eq!(shown(&mut overlay, "challenge").to_string(), wanted);
        // The game got words alone.
        assert_eq!(run.given(), NONE);
        // Another species changes nothing, nor do the viewers paused.
        adopt(&mut run, app, 10);
        assert_eq!(run.at(app, 122), NONE);
        run.suspend(app, 123);
        adopt(&mut run, app, 11);
        assert_eq!(run.at(app, 130), ["Challenge done!"]);
        run.stream.show(app, &[]);
        let done = shown(&mut overlay, "challenge");
        assert_eq!(text(&done, "title"), "Challenge done!");
        run.at(app, 139);
        run.stream
            .show(app, &["pass 1 t=70 sim scenario end won".into()]);
        run.at(app, 140);
        run.stream.show(app, &[]);
        assert_eq!(shown(&mut overlay, "challenge").to_string(), "null");
        let told: Vec<_> = (0..5).map(|_| line(&mut feed)).collect();
        assert!(told[2].contains(r#"{"choice":3,"event":"species","text":"text5006"}"#));
        assert_eq!(
            told[3],
            r#"{"vote":"result","choice":3,"event":"species","votes":[0,0,1]}"#
        );
        assert_eq!(told[4], r#"{"challenge":"done","text":"text5006"}"#);
    });
}

#[test]
fn the_species_the_zoo_has_comes_last() {
    with_app("rounds-had", |app| {
        app.external_commands(true);
        let mut run = Run::new("had", EXHIBITS);
        adopt(&mut run, app, 11);
        for i in 0..12 {
            let said = win(&mut run, app, 1 + 200 * i);
            assert!(said[0].ends_with(", 3 = text5006."), "{said:?}");
            run.at(app, 121 + 200 * i);
        }
    });
}

#[test]
fn a_challenge_ends_with_the_next_one_or_the_zoo() {
    with_app("rounds-replaced", |app| {
        app.external_commands(true);
        let mut run = Run::new("replaced", EXHIBITS);
        let mut overlay = tests::overlay_feed(&run.stream);
        run.at(app, 0);
        let mut at = 1;
        let mut last = String::new();
        for choice in [1, 2, 3, 1, 2, 3] {
            win(&mut run, app, at);
            run.vote("a", choice);
            let said = run.at(app, at + 120);
            run.stream.show(app, &[]);
            let name = said[0].strip_prefix("The chat chose: ").unwrap();
            // The same species again is no news.
            if name != last {
                let told = shown(&mut overlay, "challenge");
                assert_eq!(text(&told, "text") + ".", name);
                last = name.into();
            }
            at += 200;
        }
        // Nobody votes in the second one: the challenge stays.
        win(&mut run, app, at);
        assert_eq!(run.at(app, at + 120), ["Nobody voted. Nothing happens."]);
        app.opened += 1;
        run.at(app, at + 121);
        run.stream.show(app, &[]);
        assert_eq!(shown(&mut overlay, "challenge").to_string(), "null");
        adopt(&mut run, app, 10);
        assert_eq!(run.at(app, at + 122), NONE);
    });
}

#[test]
fn the_longest_words_fit_what_the_game_takes() {
    let long = "é".repeat(40);
    let lead = "Challenge done! Which animal gets the next exhibit?";
    let text = format!("{lead} 1 = {long}, 2 = {long}, 3 = {long}.");
    assert!(text.chars().count() <= SAY_LIMIT, "{text}");
}
