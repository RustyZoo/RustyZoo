//! The votes of the viewers in a game: the count and its result, the waits, the keys, and what
//! the outside commands they give do to the zoo.

use std::io::BufRead;
use std::time::Duration;

use super::external_tests::{
    guests, named, pair_game, posted, read_back, state, until_birth, zoo_game,
};
use super::*;
use crate::fixtures::TempDir;
use crate::mcp::json::{self, Json};
use crate::stream::{Stream, tests, twitch};

/// A run with a stream whose settings are `ini`, without the events that go on in the chat unless
/// it names them.
pub(super) struct Run {
    pub(super) stream: Stream,
    pub(super) pass: u64,
    pub(super) log: Vec<String>,
    pub(super) dir: TempDir,
}

impl Run {
    pub(super) fn new(name: &str, ini: &str) -> Run {
        let dir = TempDir::new(&format!("votes-{name}"));
        let mut ini = format!("[RustyZoo]\n{ini}");
        for key in ["voteName", "voteExhibit"] {
            if !ini.contains(key) {
                ini += &format!("{key}=0\n");
            }
        }
        dir.write("zoo.ini", ini.as_bytes());
        Run {
            stream: tests::start_in(&dir.0),
            pass: 0,
            log: Vec::new(),
            dir,
        }
    }

    /// A pass when the clock of the votes is at `at` seconds; what the streamer is told.
    pub(super) fn at(&mut self, app: &mut App, at: u64) -> Vec<String> {
        let commands = self.stream.commands_at(app, Duration::from_secs(at));
        app.pass(self.pass * 70, &commands);
        self.stream.passed(app);
        self.log.extend(app.log_lines(self.pass, self.pass * 70));
        self.pass += 1;
        let said = commands.iter().filter_map(|c| match c {
            Command::External(External::Say(text)) => Some(text.to_string()),
            _ => None,
        });
        said.collect()
    }

    /// The same after the key that starts a vote.
    pub(super) fn start(&mut self, app: &mut App, at: u64) -> Vec<String> {
        self.stream.press(true, false);
        self.at(app, at)
    }

    /// The same after the key that suspends the viewers.
    pub(super) fn suspend(&mut self, app: &mut App, at: u64) -> Vec<String> {
        self.stream.press(false, true);
        self.at(app, at)
    }

    pub(super) fn vote(&self, viewer: &str, choice: u32) {
        let body = format!(r#"{{"intent":"vote","viewer":"{viewer}","choice":{choice}}}"#);
        assert!(posted(&self.stream, &body));
    }

    /// The outside commands of the run so far, but the words to the streamer.
    pub(super) fn given(&self) -> Vec<String> {
        let all = read_back(&self.log).into_iter();
        let all = all.map(|c| c.1.to_string());
        all.filter(|c| !c.starts_with("external say ")).collect()
    }
}

const STARTED: &str = "Vote in the chat: 1 = Donation of $1,000, 2 = Group of 10 guests.";
const SUSPENDED: &str =
    "Viewers are paused: they can't vote or come in. Ctrl+U or !resume lets them back.";
const BACK: &str = "Viewers can take part again.";
const NONE: [&str; 0] = [];

fn cash(app: &App) -> f32 {
    app.game.as_ref().unwrap().money.cash
}

fn pause(app: &mut App, on: bool) {
    app.game.as_mut().unwrap().paused = on;
}

fn external(event: External) -> Command {
    Command::External(event)
}

#[test]
fn the_winner_reaches_the_zoo_and_the_run_replays_without_the_votes() {
    let mut run = Run::new("replay", "voteExpense=1\nvoteWait=60\n");
    let (hash, names) = zoo_game(true, |app| {
        app.game.as_mut().unwrap().money.cash = 400.5;
        run.at(app, 0);
        let mut at = 5;
        for choice in [1, 2, 3] {
            run.start(app, at);
            run.vote("id-1", 1);
            run.vote("id-1", choice);
            run.vote("id-2", choice);
            assert_eq!(run.at(app, at + 59), NONE);
            run.at(app, at + 60);
            at += 120;
        }
        assert_eq!(cash(app), 400.5 + guest_money(app));
        assert_eq!(guests(app).len(), 10);
        (state(app), guests(app))
    });
    assert_eq!(
        run.given(),
        [
            "external cash 1000",
            "external guests 10",
            "external cash -1000"
        ]
    );
    assert!(run.log.iter().all(|l| !l.contains("id-")));
    zoo_game(true, |app| {
        app.game.as_mut().unwrap().money.cash = 400.5;
        let script = read_back(&run.log);
        let mut again = Vec::new();
        for n in 0..run.pass {
            let due: Vec<_> = script.iter().filter(|c| c.0 == n).map(|c| c.1).collect();
            app.pass(n * 70, &due);
            again.extend(app.log_lines(n, n * 70));
        }
        assert_eq!((state(app), guests(app)), (hash, names));
        assert_eq!(again, run.log);
    });
}

/// What the guests paid at the entrance.
fn guest_money(app: &App) -> f32 {
    app.game.as_ref().unwrap().money.total[crate::money::ADMISSIONS_INCOME]
}

#[test]
fn a_tie_is_drawn_among_the_first_and_nobody_gives_nothing() {
    let mut run = Run::new("tie", "voteExpense=1\nvoteWait=60\n");
    zoo_game(true, |app| {
        app.game.as_mut().unwrap().money.cash = 1e6;
        run.at(app, 0);
        let mut at = 0;
        let mut seen = [0; 2];
        while seen.contains(&0) {
            run.start(app, at);
            run.vote("a", 1);
            run.vote("b", 3);
            run.at(app, at + 60);
            let given = run.given();
            let last = given.last().unwrap();
            let i = ["external cash 1000", "external cash -1000"]
                .iter()
                .position(|c| c == last);
            seen[i.unwrap()] += 1;
            assert!(seen[0] + seen[1] < 200, "{seen:?}");
            at += 120;
        }
        let before = (run.given().len(), cash(app));
        run.start(app, at);
        assert_eq!(run.at(app, at + 60), ["Nobody voted. Nothing happens."]);
        run.at(app, at + 61);
        assert_eq!((run.given().len(), cash(app)), before);
    });
}

#[test]
fn the_key_waits_after_each_vote_and_tells_why() {
    let mut run = Run::new("wait", "");
    zoo_game(true, |app| {
        // At once: only votes that ended make it wait.
        assert_eq!(run.start(app, 1), [STARTED]);
        assert_eq!(run.start(app, 2), ["A vote is already running."]);
        run.vote("a", 1);
        assert_eq!(run.at(app, 61), ["The chat chose: Donation of $1,000."]);
        for (at, left) in [(62, "10 min"), (601, "1 min"), (602, "59 s"), (660, "1 s")] {
            let told = format!("The next vote can start in {left}.");
            assert_eq!(run.start(app, at), [told]);
        }
        assert_eq!(run.start(app, 661), [STARTED]);
        // Never by itself.
        run.at(app, 721);
        assert_eq!(run.at(app, 100_000), NONE);
    });
}

#[test]
fn votes_start_by_themselves_after_each_wait_when_the_box_is_ticked() {
    let mut run = Run::new("auto", "voteAuto=1\nvoteSeconds=30\nvoteWait=60\n");
    zoo_game(true, |app| {
        run.at(app, 10);
        assert_eq!(run.at(app, 69), NONE);
        // None starts while the game stands still.
        pause(app, true);
        assert_eq!(run.at(app, 75), NONE);
        pause(app, false);
        assert_eq!(run.at(app, 80), [STARTED]);
        assert_eq!(run.at(app, 110).len(), 1);
        assert_eq!(run.at(app, 169), NONE);
        assert_eq!(run.at(app, 170), [STARTED]);
    });
}

#[test]
fn a_vote_needs_two_ticked_events_that_can_happen() {
    let few = "No vote: at least two of the events you ticked must be possible right now.";
    let mut run = Run::new("few", "voteGuests=0\n");
    zoo_game(true, |app| assert_eq!(run.start(app, 1), [few]));
    let mut run = Run::new("broke", "voteGuests=0\nvoteExpense=1\n");
    zoo_game(true, |app| {
        for (money, starts) in [(0.0, false), (-5.0, false), (0.4, false), (1.0, true)] {
            app.game.as_mut().unwrap().money.cash = money;
            let said = run.start(app, 1);
            assert_eq!(said[0] != few, starts, "{money} {said:?}");
        }
    });
    // By itself it is tried again, and told, once a wait.
    let mut run = Run::new("lonely", "voteAuto=1\nvoteWait=60\n");
    zoo_game(true, |app| {
        app.game.as_mut().unwrap().world.zoo.entrance = (0, 0);
        run.at(app, 0);
        let said: Vec<_> = (60..=120).flat_map(|at| run.at(app, at)).collect();
        assert_eq!(said, [few; 2]);
    });
}

#[test]
fn a_vote_goes_on_in_a_pause_and_its_result_waits_for_the_game() {
    let mut run = Run::new("held", "voteWait=60\n");
    zoo_game(true, |app| {
        run.start(app, 1);
        run.vote("a", 1);
        pause(app, true);
        assert_eq!(run.at(app, 61).len(), 1);
        run.at(app, 62);
        assert_eq!(
            run.start(app, 130),
            ["The last result is still waiting. Unpause the game first."]
        );
        assert_eq!((run.given(), cash(app)), (vec![], 0.0));
        pause(app, false);
        run.at(app, 131);
        run.at(app, 132);
        assert_eq!(run.given(), ["external cash 1000"]);
        assert_eq!(cash(app), 1000.0);
    });
}

#[test]
fn another_zoo_or_none_cancels_the_vote_and_a_result_that_waits() {
    let mut run = Run::new("left", "voteWait=60\n");
    let mut feed = tests::feed(&run.stream);
    let mut told = move || {
        let mut line = String::new();
        feed.read_line(&mut line).unwrap();
        let line = json::parse(&line).unwrap();
        line.get("vote").unwrap().as_str().unwrap().to_string()
    };
    zoo_game(true, |app| {
        run.start(app, 1);
        run.vote("a", 1);
        // The number that a load gives the zoo.
        app.opened += 1;
        run.at(app, 30);
        run.at(app, 61);
        assert_eq!([told(), told()], ["start", "cancel"]);
        // The wait counts from there, and a result that waits is dropped too.
        run.start(app, 90);
        run.vote("a", 1);
        pause(app, true);
        run.at(app, 150);
        app.opened += 1;
        pause(app, false);
        run.at(app, 151);
        assert_eq!([told(), told(), told()], ["start", "result", "cancel"]);
        assert_eq!(run.given(), NONE);
        run.start(app, 300);
        run.vote("a", 1);
        app.game = None;
        run.at(app, 400);
        assert_eq!([told(), told()], ["start", "cancel"]);
        // The keys do nothing in the menu.
        assert_eq!(run.suspend(app, 500), NONE);
        assert_eq!(run.start(app, 501), NONE);
    });
}

#[test]
fn a_result_that_is_no_longer_possible_is_told_and_changes_nothing() {
    let sorry = "It can't happen right now, so nothing changes.";
    for paused in [false, true] {
        let mut run = Run::new("impossible", "");
        zoo_game(true, |app| {
            run.start(app, 1);
            run.vote("a", 2);
            run.at(app, 2);
            // The zoo fills up during the vote.
            app.sim.ai.max_guests = 0;
            pause(app, paused);
            let chose = "The chat chose: Group of 10 guests.";
            if paused {
                assert_eq!(run.at(app, 61), [chose]);
                pause(app, false);
                assert_eq!(run.at(app, 62), [sorry]);
            } else {
                // One text: both are read.
                assert_eq!(run.at(app, 61), [format!("{chose} {sorry}")]);
            }
            assert_eq!(run.at(app, 63), NONE);
            assert_eq!((run.given().len(), guests(app).len()), (0, 0));
        });
    }
}

/// The map view with the message line of a game over it.
pub(super) fn message_line() -> Interface {
    struct NoTexts;
    impl crate::ui::draw::Strings for NoTexts {
        fn string(&self, _: i32) -> String {
            String::new()
        }
        fn text_entry(&self, _: &[u8]) -> Vec<u8> {
            vec![]
        }
    }
    let root = "[LayoutInfo]\nid=1\nx=0\ny=0\ndx=whole\ndy=whole\n\
        [a]\ntype=ZTMapView\nid=7000\ndx=whole\ndy=whole\n\
        [b]\ntype=ZTMessageQueue\nid=7001\nx=2\ny=2\ndx=60\ndy=20\ntransparent=0\ntimed=1\n\
        timerDuration=400\nstate=1025\n";
    let files = [("ui/root.lyt", root.as_bytes().to_vec())];
    let install = crate::fixtures::Install::new("votes-line", &files);
    let vfs = crate::vfs::Vfs::open(&install.0).unwrap();
    let mut tree = crate::ui::layout::Tree::load(&vfs, "ui/root.lyt", 0);
    tree.resolve(64, 48, |_| 12);
    Interface::new(tree, Box::new(NoTexts))
}

#[test]
fn a_click_on_the_words_to_the_streamer_replays_with_the_same_pictures() {
    let mut run = Run::new("line", "");
    let hash = zoo_game(true, |app| {
        app.set_interface(message_line());
        run.start(app, 1);
        assert_eq!(app.interface().unwrap().text(7001), Some(STARTED.into()));
        let click = ["mouse 10 10", "down", "up"].map(|c| c.parse().unwrap());
        app.pass(run.pass * 70, &click);
        run.log.extend(app.log_lines(run.pass, run.pass * 70));
        run.pass += 1;
        run.vote("a", 1);
        run.at(app, 30);
        run.at(app, 61);
        for at in 62..70 {
            run.at(app, at);
        }
        state(app)
    });
    let script: Vec<(u64, Command)> = (run.log.iter())
        .filter_map(|line| {
            let mut words = line.splitn(4, ' ');
            let pass = words.nth(1)?.parse().ok()?;
            Some((pass, words.nth(1)?.parse().ok()?))
        })
        .collect();
    let replay = |script: &[(u64, Command)]| {
        zoo_game(true, |app| {
            app.set_interface(message_line());
            let mut log = Vec::new();
            for n in 0..run.pass {
                let due: Vec<_> = script.iter().filter(|c| c.0 == n).map(|c| c.1).collect();
                app.pass(n * 70, &due);
                log.extend(app.log_lines(n, n * 70));
            }
            (log, state(app))
        })
    };
    assert!(run.log.iter().any(|l| l.contains(" draw ")));
    let on_map = |log: &[String]| log.iter().any(|l| l.contains(" tool down "));
    assert!(!on_map(&run.log), "the line takes the click");
    let mut silent = script.clone();
    silent.retain(|c| !matches!(c.1, Command::External(External::Say(_))));
    assert_eq!(script.len() - silent.len(), 2);
    assert!(on_map(&replay(&silent).0), "without it the map does");
    assert_eq!(replay(&script), (run.log.clone(), hash));
}

#[test]
fn a_notice_to_the_player_shows_on_the_message_line_and_leaves_the_log_and_the_state() {
    let notice = "Port 1 cannot be opened.";
    // The same passes with the notice and without it.
    let play = |say: bool| {
        zoo_game(true, |app| {
            app.set_interface(message_line());
            let mut log = Vec::new();
            for n in 0..4 {
                if say && n == 2 {
                    assert!(app.say_outside(notice));
                    assert_eq!(app.interface().unwrap().text(7001), Some(notice.into()));
                }
                app.pass(n * 70, &[]);
                log.extend(app.log_lines(n, n * 70));
            }
            // No zoo open: the notice waits.
            let hash = state(app);
            app.game = None;
            assert!(!app.say_outside(notice));
            (
                hash,
                log.into_iter()
                    .filter(|l| !l.contains(" draw "))
                    .collect::<Vec<_>>(),
            )
        })
    };
    assert_eq!(play(true), play(false));
}

#[test]
fn the_words_to_the_streamer_have_a_limit_and_need_the_enhanced_profile() {
    let long = |n: usize| -> &'static str { Box::leak("é".repeat(n).into()) };
    for (enhanced, text, taken) in [
        (true, "Zoé", true),
        (true, long(SAY_LIMIT), true),
        (true, long(SAY_LIMIT + 1), false),
        (true, "", false),
        (true, " a", false),
        (true, "a\nb", false),
        (false, "Zoé", false),
    ] {
        zoo_game(enhanced, |app| {
            app.pass(0, &[external(External::Say(text))]);
            let logged = app.log_lines(0, 0).iter().any(|l| l.contains("external"));
            assert_eq!(logged, taken, "{enhanced} {text:?}");
            app.game = None;
            app.pass(0, &[external(External::Say(text))]);
            assert!(app.log_lines(0, 0).iter().all(|l| !l.contains("external")));
        });
    }
}

#[test]
fn the_number_of_the_zoo_changes_when_one_opens() {
    zoo_game(true, |app| {
        let first = app.zoo_number().unwrap();
        app.open_game(
            app.game.as_ref().unwrap().world.zoo.clone(),
            Money::default(),
        )
        .unwrap();
        assert_ne!(app.zoo_number().unwrap(), first);
        app.game = None;
        assert_eq!(app.zoo_number(), None);
    });
}

#[test]
fn a_suspension_stops_the_vote_and_the_joins_and_the_waits_stand_still() {
    let mut run = Run::new("suspended", "voteAuto=1\nvoteWait=60\n");
    zoo_game(true, |app| {
        run.start(app, 1);
        run.vote("a", 1);
        assert_eq!(run.suspend(app, 11), [SUSPENDED]);
        run.vote("a", 1);
        assert!(posted(
            &run.stream,
            r#"{"intent":"join","viewer":"b","text":"Ann"}"#
        ));
        assert!(posted(
            &run.stream,
            r#"{"intent":"name","id":500,"text":"Leo"}"#
        ));
        for at in 12..200 {
            assert_eq!(run.at(app, at), NONE);
        }
        assert_eq!(run.start(app, 200), [SUSPENDED]);
        assert_eq!((run.given(), guests(app).len()), (vec![], 0));
        assert_eq!(run.suspend(app, 201), [BACK]);
        // Ann waited for her turn; the name of a bot is gone.
        assert_eq!(run.given(), ["external join Ann"]);
        // The vote was cancelled at 11, and 190 of the seconds since then do not count.
        assert_eq!(run.at(app, 260), NONE);
        assert_eq!(run.at(app, 261), [STARTED]);
    });
}

#[test]
fn a_suspension_names_no_newborn_and_still_gives_the_names_back() {
    let mut run = Run::new("newborn", "");
    let wish = r#"{"intent":"animal","viewer":"a","text":"Ann"}"#;
    pair_game(|app| {
        run.suspend(app, 1);
        assert!(posted(&run.stream, wish));
        let (_, n) = until_birth(&mut run.stream, app, 1);
        run.pass = n;
        run.at(app, 2);
        assert!(named(app, Kind::Animal).iter().all(|n| n != "Ann"));
        run.suspend(app, 3);
        let (_, n) = until_birth(&mut run.stream, app, run.pass);
        run.pass = n;
        run.at(app, 4);
        assert!(named(app, Kind::Animal).contains(&"Ann".to_string()));
        run.suspend(app, 5);
        assert!(posted(&run.stream, r#"{"intent":"restore"}"#));
        run.at(app, 6);
        assert!(named(app, Kind::Animal).iter().all(|n| n != "Ann"));
    });
}

#[test]
fn an_expense_takes_at_most_the_cash_there_is() {
    zoo_game(true, |app| {
        app.pass(0, &[]);
        for (before, units, after) in [
            (5000.0, -1000, 4000.0),
            (300.5, -1000, 0.0),
            (0.0, -1000, 0.0),
            (-70.0, -1000, -70.0),
            (10.0, i32::MIN, 0.0),
            (10.0, 0, 10.0),
            (-70.0, 1000, 930.0),
        ] {
            app.game.as_mut().unwrap().money.cash = before;
            app.pass(0, &[external(External::Cash(units))]);
            assert_eq!(cash(app), after, "{before} {units}");
        }
        let money = &app.game.as_ref().unwrap().money;
        assert_eq!(money.total[crate::money::DONATIONS], 1000.0);
        assert_eq!(money.total[crate::money::BUILDING_UPKEEP], 1310.5);
        pause(app, true);
        app.pass(0, &[external(External::Cash(1000))]);
        assert_eq!(cash(app), 930.0, "a pause");
    });
}

#[test]
fn a_group_is_as_large_as_the_zoo_has_room_for() {
    for (asked, room, came) in [(0, 500, 0), (10, 500, 10), (u32::MAX, 500, 100), (10, 3, 3)] {
        zoo_game(true, |app| {
            app.pass(0, &[]);
            app.sim.ai.max_guests = room;
            let group = [external(External::Guests(asked))];
            app.pass(0, &group);
            assert_eq!(guests(app).len(), came, "{asked}");
            // Each has its own name, and a group of nobody is not in the log.
            assert!(guests(app).iter().all(|n| n.starts_with("Guest ")));
            let logged = app.log_lines(0, 0).iter().any(|l| l.contains("external"));
            assert_eq!(logged, came > 0);
            pause(app, true);
            app.pass(0, &group);
            assert_eq!(guests(app).len(), came, "a pause");
        });
    }
}

#[test]
fn the_faithful_profile_refuses_the_cash_and_the_groups() {
    let play = |commands: &[Command]| {
        zoo_game(false, |app| {
            app.pass(0, commands);
            (state(app), app.log_lines(0, 0))
        })
    };
    let events = [
        External::Cash(1000),
        External::Cash(-1),
        External::Guests(10),
    ];
    assert_eq!(play(&events.map(external)), play(&[]));
}

#[test]
fn a_rush_of_votes_in_the_chat_takes_no_place_of_the_wishes() {
    let mut run = Run::new("rush", "");
    let server = twitch::tests::Server::new();
    let mut client = tests::chat(&mut run.stream, &server);
    let said = twitch::tests::said;
    zoo_game(true, |app| {
        // Before a vote a number is only a number.
        client.say(&said("1", "Ann", "", "1"));
        run.start(app, 1);
        let rush: String = (0..3000)
            .map(|i| {
                said(
                    &i.to_string(),
                    "Bob",
                    "",
                    if i % 3 == 0 { "1" } else { "2 !" },
                )
            })
            .collect();
        client.say(&rush);
        for no in ["12", "3", "0", "-1", "1!", "vote 1", "4"] {
            client.say(&said("x", "Eve", "", no));
        }
        client.say(&said("9", "Zoe", "", "!zoo"));
        run.at(app, 2);
        assert_eq!(guests(app), ["Zoe"]);
        assert_eq!(tests::votes(&run.stream), [1000, 2000, 0]);
        run.at(app, 61);
        assert_eq!(run.given(), ["external join Zoe", "external guests 10"]);
    });
}

#[test]
fn the_chat_and_the_api_start_a_vote_and_pause_the_viewers_as_the_keys_do() {
    for api in [false, true] {
        let mut run = Run::new("orders", "voteWait=60\n");
        let server = twitch::tests::Server::new();
        let mut client = tests::chat(&mut run.stream, &server);
        zoo_game(true, |app| {
            let mut ask = |run: &mut Run, app: &mut App, at, orders: &[&str]| {
                for order in orders {
                    if api {
                        let intent = order.replace("vote", "vote_start");
                        let body = format!(r#"{{"intent":"{intent}"}}"#);
                        assert!(posted(&run.stream, &body));
                    } else {
                        let text = format!("!{order}");
                        client.say(&twitch::tests::said("1", "Mia", "moderator/1", &text));
                    }
                }
                run.at(app, at)
            };
            assert_eq!(ask(&mut run, app, 1, &["resume"]), NONE);
            assert_eq!(ask(&mut run, app, 1, &["vote"]), [STARTED]);
            let already = ["A vote is already running."];
            assert_eq!(ask(&mut run, app, 2, &["vote", "vote"]), already);
            // No toggle: the second one changes nothing and says nothing.
            assert_eq!(ask(&mut run, app, 3, &["pause"]), [SUSPENDED]);
            assert_eq!(ask(&mut run, app, 4, &["pause", "pause"]), NONE);
            assert_eq!(ask(&mut run, app, 5, &["vote"]), [SUSPENDED]);
            assert_eq!(ask(&mut run, app, 6, &["resume"]), [BACK]);
            assert_eq!(ask(&mut run, app, 7, &["resume"]), NONE);
            // The pause cancelled the vote, and the same wait counts.
            let wait = ["The next vote can start in 59 s."];
            assert_eq!(ask(&mut run, app, 7, &["vote"]), wait);
            // The last one of a pass counts, with the key too, and the words come once.
            assert_eq!(ask(&mut run, app, 8, &["resume", "pause"]), [SUSPENDED]);
            assert_eq!(
                ask(&mut run, app, 9, &["resume", "vote", "pause"]),
                [SUSPENDED]
            );
            run.stream.press(false, true);
            assert_eq!(ask(&mut run, app, 10, &["pause"]), NONE);
            assert_eq!(run.suspend(app, 11), [BACK]);
            run.stream.press(false, true);
            assert_eq!(ask(&mut run, app, 12, &["pause", "vote"]), [SUSPENDED]);
            assert_eq!(ask(&mut run, app, 13, &["resume"]), [BACK]);
            // Without an open zoo nothing happens, then or later.
            let game = app.game.take();
            assert_eq!(ask(&mut run, app, 500, &["vote", "pause"]), NONE);
            app.game = game;
            assert_eq!(run.at(app, 501), NONE);
            assert_eq!(ask(&mut run, app, 502, &["vote"]), [STARTED]);
            assert_eq!(run.given(), NONE);
        });
    }
}

#[test]
fn a_rush_in_the_chat_does_not_hold_the_streamer_up() {
    let mut run = Run::new("rush-orders", "");
    let server = twitch::tests::Server::new();
    let mut client = tests::chat(&mut run.stream, &server);
    let said = twitch::tests::said;
    // More than the game reads in a second and than can wait for it.
    let rush: String = (0..600)
        .flat_map(|i| ["1", "!zoo", "!forgetme"].map(|text| said(&i.to_string(), "Bob", "", text)))
        .collect();
    zoo_game(true, |app| {
        for (order, words, at) in [
            ("!vote", STARTED, 1),
            ("!pause", SUSPENDED, 2),
            ("!resume", BACK, 3),
            ("!pause", SUSPENDED, 4),
        ] {
            client.say(&(rush.clone() + &said("7", "Mia", "moderator/1", order)));
            assert_eq!(run.at(app, at), [words]);
        }
    });
}

/// The next message about the vote on the feed of an overlay.
pub(super) fn vote_shown(feed: &mut impl BufRead) -> Json {
    shown(feed, "vote")
}

/// The next message about `what` there.
pub(super) fn shown(feed: &mut impl BufRead, what: &str) -> Json {
    loop {
        let mut lines = [String::new(), String::new(), String::new()];
        lines
            .iter_mut()
            .for_each(|l| assert!(feed.read_line(l).unwrap() > 0));
        if lines[0] == format!("event: {what}\n") {
            return json::parse(lines[1].strip_prefix("data: ").unwrap()).unwrap();
        }
    }
}

#[test]
fn the_feed_and_the_overlay_tell_the_vote_and_no_viewer() {
    let mut run = Run::new("told", "");
    let mut feed = tests::feed(&run.stream);
    let mut overlay = tests::overlay_feed(&run.stream);
    let mut line = move || {
        let mut line = String::new();
        feed.read_line(&mut line).unwrap();
        line.trim_end().to_string()
    };
    zoo_game(true, |app| {
        let mut shown = |run: &Run, app: &App| {
            run.stream.show(app, &[]);
            vote_shown(&mut overlay).to_string()
        };
        run.start(app, 1);
        assert_eq!(
            line(),
            r#"{"vote":"start","seconds":60,"choices":[{"choice":1,"event":"donation","text":"Donation of $1,000"},{"choice":2,"event":"guests","text":"Group of 10 guests"}]}"#
        );
        let running = |time: &str, votes: [u32; 2]| {
            format!(
                r#"{{"lang":"en","title":"What happens next?","note":"Type 1 or 2 in the chat","time":"{time}","choices":[{{"number":1,"text":"Donation of $1,000","votes":{}}},{{"number":2,"text":"Group of 10 guests","votes":{}}}],"over":false}}"#,
                votes[0], votes[1]
            )
        };
        assert_eq!(shown(&run, app), running("1:00", [0, 0]));
        run.vote("id-7", 2);
        // Told once a second, whoever votes.
        run.at(app, 1);
        run.stream.show(app, &[]);
        run.at(app, 2);
        assert_eq!(shown(&run, app), running("0:59", [0, 1]));
        run.at(app, 61);
        assert_eq!(
            line(),
            r#"{"vote":"result","choice":2,"event":"guests","votes":[0,1]}"#
        );
        assert_eq!(
            shown(&run, app),
            r#"{"lang":"en","title":"The chat chose","note":"","time":"","choices":[{"number":2,"text":"Group of 10 guests","votes":1}],"over":true}"#
        );
        run.at(app, 71);
        assert_eq!(shown(&run, app), "null");
        run.start(app, 700);
        run.suspend(app, 701);
        line();
        assert_eq!(line(), r#"{"vote":"cancel"}"#);
        // Nobody voted: no choice.
        run.suspend(app, 702);
        run.start(app, 2000);
        run.at(app, 2060);
        line();
        assert_eq!(line(), r#"{"vote":"result","votes":[0,0]}"#);
    });
}
