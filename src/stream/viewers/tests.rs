use super::*;
use crate::fixtures::TempDir;

const T: u64 = 1_800_000_000;

/// The guests of a zoo, by id.
fn zoo(guests: &[(u32, &str)]) -> Names {
    let named = |g: &(u32, &str)| ((Kind::Guest, g.0), g.1.to_string());
    guests.iter().map(named).collect()
}

fn ask(number: u32, kind: Kind, viewer: &str, name: &str) -> Intent {
    Intent::Ask(Request {
        number,
        kind,
        viewer: viewer.into(),
        name: name.into(),
    })
}

/// What the feed was told since the last call: the number and the state of each line, with the
/// reason.
fn told(v: &mut Viewers) -> Vec<String> {
    let lines = v.take_told();
    let line = |l: &str| {
        let line = json::parse(l).unwrap();
        let text = |key| line.get(key).and_then(Json::as_str).unwrap_or("");
        let number = line.get("request").and_then(Json::as_f64).unwrap();
        let told = format!("{number} {} {}", text("state"), text("why"));
        told.trim().to_string()
    };
    lines.lines().map(line).collect()
}

/// Whether the viewer may join as `name` at `now`; the game then makes the guest `id`.
fn join(v: &mut Viewers, zoo: &mut Names, who: (&str, &str, u32), now: u64) -> bool {
    let (viewer, name, id) = who;
    let commands = v.decide(ask(0, Kind::Guest, viewer, name), zoo, now);
    let taken = !commands.is_empty();
    if taken {
        let wanted: Vec<Command> = vec![format!("external join {name}").parse().unwrap()];
        assert_eq!(commands, wanted);
        zoo.insert((Kind::Guest, id), name.into());
    }
    v.note(taken.then(|| (id, format!("Guest {id}"))), now);
    taken
}

fn texts(commands: Vec<Command>) -> Vec<String> {
    let mut texts: Vec<String> = commands.iter().map(Command::to_string).collect();
    texts.sort();
    texts
}

fn setting(dir: &TempDir, text: &str) {
    dir.write("zoo.ini", format!("[RustyZoo]\n{text}\n").as_bytes());
}

#[test]
fn a_viewer_has_one_living_guest_and_waits_before_the_next() {
    let dir = TempDir::new("viewers-one");
    let (mut v, mut zoo) = (Viewers::open(&dir.0, T), zoo(&[]));
    assert!(join(&mut v, &mut zoo, ("a", "Ann", 7), T));
    assert!(join(&mut v, &mut zoo, ("b", "Bob", 8), T + PAUSE));
    // The guest lives, under another display name too.
    assert!(!join(&mut v, &mut zoo, ("a", "Anna", 9), T + 20));
    // Both left, but Bob's own time is not over.
    zoo.clear();
    let bob = T + PAUSE + u64::from(COOLDOWN.1);
    assert!(!join(&mut v, &mut zoo, ("b", "Bob", 9), bob - 1));
    assert!(join(&mut v, &mut zoo, ("b", "Bob", 9), bob));
    // A guest the player named otherwise is no longer the viewer's.
    zoo.insert((Kind::Guest, 9), "Eve".into());
    assert!(join(&mut v, &mut zoo, ("b", "Bob", 10), bob + 10_000));
    // A clock that was set back does not lock the viewers out.
    assert!(join(&mut v, &mut zoo, ("c", "Cid", 11), T - 100_000));
}

#[test]
fn a_join_the_zoo_could_not_take_starts_no_cooldown() {
    let dir = TempDir::new("viewers-refused");
    let mut v = Viewers::open(&dir.0, T);
    let wish = || ask(1, Kind::Guest, "a", "Ann");
    assert_eq!(v.decide(wish(), &zoo(&[]), T).len(), 1);
    v.note(None, T);
    assert_eq!(told(&mut v), ["1 refused zoo"]);
    assert!(!dir.0.join(LIST_FILE).exists());
    assert_eq!(v.decide(wish(), &zoo(&[]), T).len(), 1);
}

#[test]
fn the_guests_of_viewers_have_a_cap() {
    let dir = TempDir::new("viewers-cap");
    setting(&dir, "viewerGuests=2");
    let (mut v, mut zoo) = (Viewers::open(&dir.0, T), zoo(&[(1, "Guest 1")]));
    assert!(join(&mut v, &mut zoo, ("a", "Ann", 7), T));
    assert!(join(&mut v, &mut zoo, ("b", "Bob", 8), T + 10));
    assert!(!join(&mut v, &mut zoo, ("c", "Cid", 9), T + 20));
    zoo.remove(&(Kind::Guest, 7));
    assert!(join(&mut v, &mut zoo, ("c", "Cid", 9), T + 20));
}

#[test]
fn the_limits_come_from_the_settings() {
    let dir = TempDir::new("viewers-settings");
    let limits = || {
        let v = Viewers::open(&dir.0, T);
        (v.cap, v.cooldown)
    };
    assert_eq!(limits(), (50, 300));
    for (value, cap, cooldown) in [
        ("0", 0, 0),
        (" 7 ", 7, 7),
        ("-1", 50, 300),
        ("4294967295", u32::MAX, u64::from(u32::MAX)),
        ("99999999999999999999", 50, 300),
        ("many", 50, 300),
    ] {
        setting(
            &dir,
            &format!("viewerGuests={value}\nviewerCooldown={value}"),
        );
        assert_eq!(limits(), (cap, cooldown), "{value}");
    }
    // 0 guests lets nobody in; 0 seconds leaves the pause between two joins.
    setting(&dir, "viewerGuests=0");
    let mut v = Viewers::open(&dir.0, T);
    assert!(!join(&mut v, &mut zoo(&[]), ("a", "Ann", 7), T));
    setting(&dir, "viewerCooldown=0");
    let mut v = Viewers::open(&dir.0, T);
    assert!(join(&mut v, &mut zoo(&[]), ("a", "Ann", 7), T));
    assert!(!join(&mut v, &mut zoo(&[]), ("a", "Ann", 8), T + PAUSE - 1));
    assert_eq!(v.turn(&zoo(&[]), T + PAUSE).len(), 1);
}

#[test]
fn a_row_is_kept_over_a_restart_and_for_30_days() {
    let dir = TempDir::new("viewers-expiry");
    let mut zoo = zoo(&[]);
    let mut v = Viewers::open(&dir.0, T);
    assert!(join(&mut v, &mut zoo, ("a", "Ann \"A\"", 7), T));
    assert!(join(&mut v, &mut zoo, ("b", "Zoé", 8), T + 100));
    assert_eq!(Viewers::open(&dir.0, T + KEPT - 1).rows, v.rows);
    let ids = |v: &Viewers| -> Vec<String> { v.rows.iter().map(|r| r.viewer.clone()).collect() };
    assert_eq!(ids(&Viewers::open(&dir.0, T + KEPT)), ["b"]);
    // It went from the file too, and in a run that lasts.
    let text = || std::fs::read_to_string(dir.0.join(LIST_FILE)).unwrap();
    assert!(!text().contains("Ann") && text().contains("Zoé"));
    v.expire(T + 100 + KEPT);
    assert_eq!((v.rows.len(), text().as_str()), (0, "[]"));
}

#[test]
fn forget_and_restore_give_the_own_names_back_and_clear_the_list() {
    let dir = TempDir::new("viewers-forget");
    let mut zoo = zoo(&[]);
    let mut v = Viewers::open(&dir.0, T);
    for (n, who) in [("a", "Ann", 7), ("b", "Bob", 8), ("c", "Cid", 9)]
        .into_iter()
        .enumerate()
    {
        assert!(join(&mut v, &mut zoo, who, T + 10 * n as u64));
    }
    assert!(v.decide(Intent::Forget("x".into()), &zoo, T).is_empty());
    let back = v.decide(Intent::Forget("b".into()), &zoo, T);
    assert_eq!(texts(back), ["external name 8 Guest 8"]);
    zoo.insert((Kind::Guest, 8), "Guest 8".into());
    // Cid's guest left the zoo: nothing to give back, but the row goes.
    zoo.remove(&(Kind::Guest, 9));
    let mut again = Viewers::open(&dir.0, T);
    let back = again.decide(Intent::Restore, &zoo, T);
    assert_eq!(texts(back), ["external name 7 Guest 7"]);
    assert!(Viewers::open(&dir.0, T).rows.is_empty());
}

#[test]
fn a_list_of_another_zoo_renames_nobody() {
    let dir = TempDir::new("viewers-other-zoo");
    let mut first = zoo(&[]);
    let mut v = Viewers::open(&dir.0, T);
    assert!(join(&mut v, &mut first, ("a", "Ann", 7), T));
    // Another zoo, where the ids are other guests: the viewer may join there as well.
    let mut other = zoo(&[(7, "Guest 3"), (8, "Ann")]);
    assert!(join(&mut v, &mut other, ("a", "Ann", 9), T + 1000));
    other.remove(&(Kind::Guest, 9));
    assert!(v.decide(Intent::Restore, &other, T + 1000).is_empty());
    assert_eq!(v.rows, []);
}

#[test]
fn the_newest_row_of_a_guest_decides_its_own_name() {
    let dir = TempDir::new("viewers-newest");
    let mut v = Viewers::open(&dir.0, T);
    // Two zoos gave the same id to the guests of two viewers of one name.
    assert!(join(&mut v, &mut zoo(&[]), ("a", "Ann", 7), T));
    let mut zoo = zoo(&[]);
    assert!(join(&mut v, &mut zoo, ("b", "Ann", 7), T + 10));
    v.rows[1].original = "Guest 2".into();
    assert!(
        v.decide(Intent::Forget("a".into()), &zoo, T + 10)
            .is_empty()
    );
    let back = v.decide(Intent::Restore, &zoo, T + 10);
    assert_eq!(texts(back), ["external name 7 Guest 2"]);
}

#[test]
fn a_damaged_list_is_not_read_and_a_long_own_name_is_cut() {
    let dir = TempDir::new("viewers-damaged");
    for bad in ["", "{}", "[1]", r#"[{"viewer":"a"}]"#, "[", "\u{1}"] {
        dir.write(LIST_FILE, bad.as_bytes());
        assert_eq!(Viewers::open(&dir.0, T).rows, [], "{bad:?}");
    }
    let mut v = Viewers::open(&dir.0, T);
    v.decide(ask(1, Kind::Guest, "a", "Ann"), &zoo(&[]), T);
    v.note(Some((7, "Guest of the zoo 1".into())), T);
    let back = v.decide(Intent::Restore, &zoo(&[(7, "Ann")]), T);
    assert_eq!(texts(back), ["external name 7 Guest of the zoo"]);
}

#[cfg(unix)]
#[test]
fn the_list_is_private_even_over_an_open_file() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("viewers-mode");
    dir.write(LIST_FILE, b"[]");
    let mut v = Viewers::open(&dir.0, T);
    assert!(join(&mut v, &mut zoo(&[]), ("a", "Ann", 7), T));
    let mode = std::fs::metadata(dir.0.join(LIST_FILE))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600, "{mode:o}");
}

/// The names given to the `newborns`, by id, as commands; the zoo then holds them.
fn christen(v: &mut Viewers, zoo: &mut Names, newborns: &[u32], now: u64) -> Vec<String> {
    for &id in newborns {
        zoo.insert((Kind::Animal, id), format!("Lion {id}"));
    }
    let commands = v.christen(newborns, || None, zoo, now);
    for command in &commands {
        let Command::External(External::Name(id, name)) = *command else {
            panic!("{command}");
        };
        zoo.insert((Kind::Animal, id), name.into());
    }
    commands.iter().map(Command::to_string).collect()
}

#[test]
fn newborns_take_the_waiting_names_first_come_first() {
    let dir = TempDir::new("viewers-animals");
    let (mut v, mut zoo) = (Viewers::open(&dir.0, T), zoo(&[]));
    // Nobody waited for it: it keeps its name, also for those who come after.
    assert!(christen(&mut v, &mut zoo, &[4], T).is_empty());
    // No pause between two viewers, and a guest is apart.
    assert!(join(&mut v, &mut zoo, ("a", "Ann", 1), T));
    v.take_told();
    for (n, viewer, name) in [(1, "a", "Ann"), (2, "b", "Bob"), (3, "a", "Anna")] {
        let commands = v.decide(ask(n, Kind::Animal, viewer, name), &zoo, T);
        assert_eq!(commands, []);
    }
    assert_eq!(told(&mut v), ["1 waiting", "2 waiting", "3 refused asked"]);
    // One that is gone by now takes no name; more young than viewers keep their own.
    assert_eq!(v.christen(&[5], || None, &zoo, T), []);
    assert_eq!(
        christen(&mut v, &mut zoo, &[6, 7, 8], T),
        ["external name 6 Ann", "external name 7 Bob"]
    );
    assert_eq!(told(&mut v), ["1 taken", "2 taken"]);
    // One living animal per viewer, then their own time.
    let again = |v: &mut Viewers, zoo: &Names, now| {
        v.decide(ask(4, Kind::Animal, "a", "Ann"), zoo, now);
        told(v).concat()
    };
    let later = T + u64::from(COOLDOWN.1);
    assert_eq!(again(&mut v, &zoo, later), "4 refused here");
    // The player named it otherwise: it is no longer the viewer's.
    zoo.insert((Kind::Animal, 6), "Rex".into());
    assert_eq!(again(&mut v, &zoo, later - 1), "4 refused cooldown");
    assert_eq!(again(&mut v, &zoo, later), "4 waiting");
}

#[test]
fn a_viewer_whose_animal_lives_in_a_zoo_loaded_since_leaves_the_list() {
    let dir = TempDir::new("viewers-animal-back");
    let (mut v, mut first) = (Viewers::open(&dir.0, T), zoo(&[]));
    v.decide(ask(1, Kind::Animal, "a", "Ann"), &first, T);
    assert_eq!(christen(&mut v, &mut first, &[6], T).len(), 1);
    let (mut other, later) = (zoo(&[]), T + 1000);
    v.decide(ask(2, Kind::Animal, "a", "Ann"), &other, later);
    v.decide(ask(3, Kind::Animal, "b", "Bob"), &other, later);
    v.take_told();
    // A guest with the id and the name of the animal is not it.
    other.insert((Kind::Guest, 6), "Ann".into());
    assert!(!v.lives(Kind::Animal, "a", &other));
    assert_eq!(
        christen(&mut v, &mut first, &[9], later),
        ["external name 9 Bob"]
    );
    assert_eq!(told(&mut v), ["2 refused here", "3 taken"]);
}

#[test]
fn the_list_for_an_animal_is_bounded() {
    let dir = TempDir::new("viewers-animal-full");
    let mut v = Viewers::open(&dir.0, T);
    for n in 0..=QUEUE as u32 {
        v.decide(ask(n, Kind::Animal, &n.to_string(), "Ann"), &zoo(&[]), T);
    }
    assert_eq!(v.waiting.len(), QUEUE);
    assert_eq!(told(&mut v)[QUEUE], format!("{QUEUE} refused full"));
}

#[test]
fn forget_and_restore_cover_the_animals_and_the_requests() {
    let dir = TempDir::new("viewers-animal-forget");
    setting(&dir, "viewerApproval=1");
    let (mut v, mut zoo) = (Viewers::open(&dir.0, T), zoo(&[]));
    for (n, viewer) in ["a", "b", "c"].into_iter().enumerate() {
        v.decide(ask(n as u32, Kind::Animal, viewer, "Ann"), &zoo, T);
        v.decide(Intent::Accept(n as u32), &zoo, T);
    }
    // The first two have an animal, the third waits for one; two more wait for the streamer.
    christen(&mut v, &mut zoo, &[6, 7], T);
    v.decide(ask(3, Kind::Guest, "a", "Ann"), &zoo, T);
    v.decide(ask(4, Kind::Guest, "b", "Bob"), &zoo, T);
    v.take_told();
    let back = v.decide(Intent::Forget("a".into()), &zoo, T);
    assert_eq!(texts(back), ["external name 6 Lion 6"]);
    assert_eq!(told(&mut v), ["3 refused forgotten"]);
    zoo.insert((Kind::Animal, 6), "Lion 6".into());
    let back = v.decide(Intent::Restore, &zoo, T);
    assert_eq!(texts(back), ["external name 7 Lion 7"]);
    assert_eq!(told(&mut v), ["4 refused forgotten", "2 refused forgotten"]);
    assert!(Viewers::open(&dir.0, T).rows.is_empty());
    // The next newborn finds nobody, and nothing is left to accept.
    assert!(christen(&mut v, &mut zoo, &[8], T).is_empty());
    assert!(v.decide(Intent::Accept(4), &zoo, T).is_empty());
}

#[test]
fn a_list_of_the_first_version_is_read_and_an_animal_is_kept_in_it() {
    let dir = TempDir::new("viewers-old-list");
    let old =
        format!(r#"[{{"viewer":"a","name":"Ann","guest":7,"original":"Guest 7","date":{T}}}]"#);
    dir.write(LIST_FILE, old.as_bytes());
    let mut v = Viewers::open(&dir.0, T);
    let mut zoo = zoo(&[(7, "Ann")]);
    v.decide(ask(1, Kind::Animal, "a", "Ann"), &zoo, T);
    christen(&mut v, &mut zoo, &[7], T);
    let mut again = Viewers::open(&dir.0, T);
    assert_eq!((again.rows.len(), &again.rows), (2, &v.rows));
    let back = again.decide(Intent::Restore, &zoo, T);
    assert_eq!(
        texts(back),
        ["external name 7 Guest 7", "external name 7 Lion 7"]
    );
}

#[test]
fn the_approval_is_off_unless_the_setting_is_a_number_but_0() {
    let dir = TempDir::new("viewers-approval-setting");
    let on = || Viewers::open(&dir.0, T).approval;
    assert!(!on());
    for (value, wanted) in [
        ("0", false),
        ("1", true),
        ("4294967295", true),
        ("-1", false),
        ("99999999999999999999", false),
        ("yes", false),
    ] {
        setting(&dir, &format!("viewerApproval={value}"));
        assert_eq!(on(), wanted, "{value}");
    }
}

#[test]
fn a_request_waits_for_the_streamer_when_the_setting_says_so() {
    let dir = TempDir::new("viewers-approval");
    setting(&dir, "viewerApproval=1");
    let (mut v, mut zoo) = (Viewers::open(&dir.0, T), zoo(&[]));
    for (n, viewer) in [(1, "a"), (2, "b"), (3, "c"), (4, "a")] {
        assert_eq!(v.decide(ask(n, Kind::Guest, viewer, "Ann"), &zoo, T), []);
    }
    v.decide(ask(5, Kind::Animal, "a", "Ann"), &zoo, T);
    assert_eq!(
        told(&mut v),
        [
            "1 approval",
            "2 approval",
            "3 approval",
            "4 refused asked",
            "5 approval"
        ]
    );
    // Nobody takes a name before the answer.
    assert!(christen(&mut v, &mut zoo, &[20], T).is_empty());
    assert_eq!(v.decide(Intent::Accept(9), &zoo, T), []);
    assert_eq!(v.decide(Intent::Refuse(9), &zoo, T), []);
    assert_eq!(
        texts(v.decide(Intent::Accept(1), &zoo, T)),
        ["external join Ann"]
    );
    v.note(Some((7, "Guest 7".into())), T);
    zoo.insert((Kind::Guest, 7), "Ann".into());
    // Too soon after it: the request stays accepted, and is taken when its turn comes.
    assert_eq!(v.decide(Intent::Accept(2), &zoo, T), []);
    assert_eq!(v.decide(Intent::Refuse(3), &zoo, T), []);
    assert_eq!(v.decide(Intent::Accept(3), &zoo, T), []);
    assert_eq!(v.turn(&zoo, T + PAUSE).len(), 1);
    v.note(Some((8, "Guest 8".into())), T + PAUSE);
    v.decide(Intent::Accept(5), &zoo, T + PAUSE);
    assert_eq!(
        told(&mut v),
        [
            "1 taken",
            "2 waiting",
            "3 refused streamer",
            "2 taken",
            "5 waiting"
        ]
    );
    assert_eq!(
        christen(&mut v, &mut zoo, &[21], T + PAUSE),
        ["external name 21 Ann"]
    );
}

#[test]
fn a_request_is_answered_by_the_name_of_its_viewer() {
    let dir = TempDir::new("viewers-approval-name");
    setting(&dir, "viewerApproval=1");
    let (mut v, zoo) = (Viewers::open(&dir.0, T), zoo(&[]));
    let names = ["Ann", "Bob", "ANN", "Zoé", "7", "8"];
    for (n, name) in (5..).zip(names) {
        v.decide(ask(n, Kind::Animal, &n.to_string(), name), &zoo, T);
    }
    v.take_told();
    let mut answer = |yes, who: &str| {
        assert_eq!(v.decide(Intent::Answer(yes, who.into()), &zoo, T), []);
        told(&mut v)
    };
    for nobody in ["", "An", "Anna", "4", "-1", "4294967296"] {
        assert_eq!(answer(true, nobody), [""; 0], "{nobody}");
    }
    // The oldest of two with the same name first.
    assert_eq!(answer(true, "ann"), ["5 waiting"]);
    // A number is a request that waits (the one of "ANN"), then a name.
    assert_eq!(answer(false, "7"), ["7 refused streamer"]);
    assert_eq!(answer(true, "7"), ["9 waiting"]);
    assert_eq!(answer(true, "7"), [""; 0]);
    assert_eq!(answer(true, "Ann"), [""; 0]);
    assert_eq!(answer(false, "ZOÉ"), ["8 refused streamer"]);
}

#[test]
fn the_limits_are_checked_again_when_the_streamer_accepts() {
    let dir = TempDir::new("viewers-approval-limits");
    setting(&dir, "viewerApproval=1\nviewerGuests=1");
    let (mut v, mut zoo) = (Viewers::open(&dir.0, T), zoo(&[]));
    v.decide(ask(1, Kind::Guest, "a", "Ann"), &zoo, T);
    v.decide(ask(2, Kind::Guest, "b", "Bob"), &zoo, T);
    v.decide(Intent::Accept(1), &zoo, T);
    v.note(Some((7, "Guest 7".into())), T);
    zoo.insert((Kind::Guest, 7), "Ann".into());
    assert_eq!(v.decide(Intent::Accept(2), &zoo, T + 10), []);
    assert_eq!(
        told(&mut v),
        ["1 approval", "2 approval", "1 taken", "2 refused full"]
    );
    assert_eq!(v.pending, []);
}

#[test]
fn a_request_nobody_answers_expires_and_their_number_is_bounded() {
    let dir = TempDir::new("viewers-approval-expiry");
    setting(&dir, "viewerApproval=1");
    let (mut v, zoo) = (Viewers::open(&dir.0, T), zoo(&[]));
    for n in 0..=QUEUE as u32 {
        v.decide(ask(n, Kind::Guest, &n.to_string(), "Ann"), &zoo, T);
    }
    assert_eq!(told(&mut v)[QUEUE], format!("{QUEUE} refused full"));
    v.expire(T + PATIENCE - 1);
    assert_eq!((v.pending.len(), told(&mut v).len()), (QUEUE, 0));
    v.expire(T + PATIENCE);
    assert_eq!((v.pending.len(), told(&mut v).len()), (0, QUEUE));
    assert!(v.decide(Intent::Accept(0), &zoo, T + PATIENCE).is_empty());
    v.decide(ask(7, Kind::Guest, "a", "Ann"), &zoo, T);
    v.take_told();
    v.expire(T + 2 * PATIENCE);
    assert_eq!(told(&mut v), ["7 expired"]);
}

#[test]
fn a_line_of_the_feed_names_the_request_and_the_viewer() {
    let dir = TempDir::new("viewers-feed-line");
    let mut v = Viewers::open(&dir.0, T);
    v.decide(ask(7, Kind::Animal, "id \"1\"", "Zoé"), &zoo(&[]), T);
    v.decide(ask(8, Kind::Animal, "id \"1\"", "Zoé"), &zoo(&[]), T);
    assert_eq!(
        v.take_told(),
        concat!(
            r#"{"request":7,"intent":"animal","viewer":"id \"1\"","name":"Zoé","state":"waiting"}"#,
            "\n",
            r#"{"request":8,"intent":"animal","viewer":"id \"1\"","name":"Zoé","state":"refused","why":"asked"}"#,
            "\n",
        )
    );
}

impl Viewers {
    /// Makes the names given and the requests `seconds` older.
    pub(in crate::stream) fn age(&mut self, seconds: u64) {
        self.recent.iter_mut().for_each(|r| r.2 -= seconds);
        let requests = self.pending.iter_mut().chain(&mut self.waiting);
        requests.for_each(|w| w.1 -= seconds);
    }
}

/// Who comes in at `now` because it is their turn, as the guest `id`.
fn turn(v: &mut Viewers, zoo: &mut Names, id: u32, now: u64) -> Vec<String> {
    let commands = v.turn(zoo, now);
    if let [Command::External(External::Join(name))] = commands[..] {
        zoo.insert((Kind::Guest, id), name.into());
        v.note(Some((id, format!("Guest {id}"))), now);
    }
    texts(commands)
}

/// The zoo at [`T`], where Ann just came in (the request 0) and each of `names`, a viewer of that
/// name, asked after her (from 1), accepted at once when the settings want it.
fn queue(dir: &TempDir, names: &[&str]) -> (Viewers, Names) {
    let (mut v, mut zoo) = (Viewers::open(&dir.0, T), zoo(&[]));
    for (n, name) in (0..).zip([&["Ann"], names].concat()) {
        let mut commands = v.decide(ask(n, Kind::Guest, name, name), &zoo, T);
        commands.extend(v.decide(Intent::Accept(n), &zoo, T));
        assert_eq!(commands.len(), usize::from(n == 0), "{name}");
        if n == 0 {
            zoo.insert((Kind::Guest, 100), name.into());
            v.note(Some((100, "Guest 100".into())), T);
        }
    }
    (v, zoo)
}

#[test]
fn joins_within_the_pause_come_in_one_by_one_in_their_order() {
    let dir = TempDir::new("viewers-turns");
    for approval in [0, 1] {
        setting(&dir, &format!("viewerApproval={approval}"));
        let (mut v, mut zoo) = queue(&dir, &["Bob", "Cid"]);
        let mut lines = told(&mut v);
        lines.retain(|l| !l.ends_with("approval"));
        assert_eq!(lines, ["0 taken", "1 waiting", "2 waiting"]);
        // They cannot ask twice, and a newborn takes none of them.
        v.decide(ask(3, Kind::Guest, "Bob", "Bob"), &zoo, T);
        assert_eq!(told(&mut v), ["3 refused asked"]);
        assert!(christen(&mut v, &mut zoo, &[50], T).is_empty());
        assert_eq!(turn(&mut v, &mut zoo, 1, T + PAUSE - 1), [""; 0]);
        let bob = T + PAUSE + 1;
        assert_eq!(turn(&mut v, &mut zoo, 1, bob), ["external join Bob"]);
        assert_eq!(turn(&mut v, &mut zoo, 2, bob + PAUSE - 1), [""; 0]);
        let cid = bob + PAUSE;
        assert_eq!(turn(&mut v, &mut zoo, 2, cid), ["external join Cid"]);
        assert_eq!(turn(&mut v, &mut zoo, 3, cid + PAUSE), [""; 0]);
        assert_eq!(told(&mut v), ["1 taken", "2 taken"]);
    }
}

#[test]
fn a_guest_who_waits_is_refused_forgotten_or_expires() {
    let dir = TempDir::new("viewers-turns-end");
    let (mut v, mut zoo) = queue(&dir, &["Bob", "Cid", "Dan", "Eve"]);
    // The wish of the same viewer for an animal stays through all of it.
    v.decide(ask(9, Kind::Animal, "Bob", "Bob"), &zoo, T);
    v.take_told();
    for yes in [true, false, false] {
        v.decide(Intent::Answer(yes, "bob".into()), &zoo, T);
    }
    v.decide(Intent::Refuse(2), &zoo, T);
    v.decide(Intent::Refuse(9), &zoo, T);
    v.decide(Intent::Forget("Dan".into()), &zoo, T);
    v.expire(T + PATIENCE - 1);
    assert_eq!(
        told(&mut v),
        [
            "1 refused streamer",
            "2 refused streamer",
            "3 refused forgotten"
        ]
    );
    v.expire(T + PATIENCE);
    assert_eq!(told(&mut v), ["4 expired"]);
    assert_eq!(turn(&mut v, &mut zoo, 1, T + PATIENCE), [""; 0]);
    let named = christen(&mut v, &mut zoo, &[50], T + PATIENCE);
    assert_eq!(named, ["external name 50 Bob"]);
}

#[test]
fn those_who_wait_count_against_the_cap_and_their_number_is_bounded() {
    let dir = TempDir::new("viewers-turns-cap");
    setting(&dir, "viewerGuests=3");
    let (mut v, mut zoo) = queue(&dir, &["Bob", "Cid", "Dan"]);
    assert_eq!(told(&mut v)[3], "3 refused full");
    for (id, now) in [(1, T + 10), (2, T + 20)] {
        assert_eq!(turn(&mut v, &mut zoo, id, now).len(), 1);
    }
    assert_eq!(told(&mut v), ["1 taken", "2 taken"]);
    setting(&dir, "viewerGuests=1000");
    let names: Vec<_> = (0..=QUEUE).map(|n| n.to_string()).collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let (mut v, zoo) = queue(&dir, &names);
    assert_eq!(v.waiting.len(), QUEUE);
    let last = format!("{} refused full", QUEUE + 1);
    assert_eq!(told(&mut v).pop(), Some(last));
    // The list for an animal is apart.
    v.decide(ask(999, Kind::Animal, "a", "Ann"), &zoo, T);
    assert_eq!(told(&mut v), ["999 waiting"]);
}

#[test]
fn the_limits_are_checked_again_when_the_turn_comes() {
    let dir = TempDir::new("viewers-turns-limits");
    setting(&dir, "viewerGuests=3");
    let (mut v, _) = queue(&dir, &["Bob"]);
    for (n, viewer) in [(2, "Cid"), (3, "Dan")] {
        v.decide(ask(n, Kind::Guest, viewer, viewer), &zoo(&[]), T);
    }
    v.take_told();
    // A zoo loaded since has the guest of Bob and another: one more fits, the first in the list.
    let row = |viewer: &str, id| Row {
        viewer: viewer.into(),
        name: viewer.into(),
        kind: Kind::Guest,
        id,
        original: "Guest".into(),
        date: T,
    };
    v.rows = vec![row("Bob", 7), row("Zed", 8)];
    let mut loaded = zoo(&[(7, "Bob"), (8, "Zed")]);
    let late = T + PAUSE;
    assert_eq!(turn(&mut v, &mut loaded, 9, late), ["external join Cid"]);
    assert_eq!(turn(&mut v, &mut loaded, 10, late + PAUSE), [""; 0]);
    assert_eq!(
        told(&mut v),
        ["1 refused here", "2 taken", "3 refused full"]
    );
}

#[test]
fn nobody_has_a_turn_and_no_time_runs_while_the_game_stands_still() {
    let dir = TempDir::new("viewers-turns-held");
    let (mut v, mut zoo) = queue(&dir, &["Bob"]);
    // Bob waited for 100 seconds of a game that ran, then for an hour of a pause.
    v.hold(false, T + 100);
    let end = T + 100 + 3600;
    for now in [T + 101, T + 1000, end] {
        v.hold(true, now);
        v.expire(now);
        assert_eq!(turn(&mut v, &mut zoo, 1, now), [""; 0]);
    }
    assert_eq!(v.decide(ask(2, Kind::Guest, "Cid", "Cid"), &zoo, end), []);
    assert_eq!(told(&mut v), ["0 taken", "1 waiting", "2 waiting"]);
    // A clock that was set back moves nothing.
    v.hold(true, T);
    v.hold(false, end);
    v.expire(end + PATIENCE - 101);
    assert_eq!(told(&mut v), [""; 0]);
    v.expire(end + PATIENCE - 100);
    assert_eq!(told(&mut v), ["1 expired"]);
    assert_eq!(turn(&mut v, &mut zoo, 1, end), ["external join Cid"]);
}
