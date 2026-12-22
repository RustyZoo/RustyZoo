use super::*;
use crate::fixtures::TempDir;

const T: u64 = 1_800_000_000;

/// The guests of a zoo, by id.
fn zoo(guests: &[(u32, &str)]) -> HashMap<u32, String> {
    guests.iter().map(|g| (g.0, g.1.to_string())).collect()
}

/// Whether the viewer may join as `name` at `now`; the game then makes the guest `id`.
fn join(v: &mut Viewers, zoo: &mut HashMap<u32, String>, who: (&str, &str, u32), now: u64) -> bool {
    let (viewer, name, id) = who;
    let commands = v.decide(Intent::Join(viewer.into(), name.into()), zoo, now);
    let taken = !commands.is_empty();
    if taken {
        let wanted: Vec<Command> = vec![format!("external join {name}").parse().unwrap()];
        assert_eq!(commands, wanted);
        zoo.insert(id, name.into());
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
    // The pause between two joins, for everybody.
    assert!(!join(&mut v, &mut zoo, ("b", "Bob", 8), T + PAUSE - 1));
    assert!(join(&mut v, &mut zoo, ("b", "Bob", 8), T + PAUSE));
    // The guest lives, under another display name too.
    assert!(!join(&mut v, &mut zoo, ("a", "Anna", 9), T + 20));
    // Both left, but Bob's own time is not over.
    zoo.clear();
    let bob = T + PAUSE + u64::from(COOLDOWN.1);
    assert!(!join(&mut v, &mut zoo, ("b", "Bob", 9), bob - 1));
    assert!(join(&mut v, &mut zoo, ("b", "Bob", 9), bob));
    // A guest the player named otherwise is no longer the viewer's.
    zoo.insert(9, "Eve".into());
    assert!(join(&mut v, &mut zoo, ("b", "Bob", 10), bob + 10_000));
    // A clock that was set back does not lock the viewers out.
    assert!(join(&mut v, &mut zoo, ("c", "Cid", 11), T - 100_000));
}

#[test]
fn a_join_the_zoo_could_not_take_starts_no_cooldown() {
    let dir = TempDir::new("viewers-refused");
    let mut v = Viewers::open(&dir.0, T);
    let wish = || Intent::Join("a".into(), "Ann".into());
    assert_eq!(v.decide(wish(), &zoo(&[]), T).len(), 1);
    v.note(None, T);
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
    zoo.remove(&7);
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
    assert!(join(&mut v, &mut zoo(&[]), ("a", "Ann", 8), T + PAUSE));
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
    assert!(
        v.decide(Intent::Forget("x".into()), &zoo, T + 100 + KEPT)
            .is_empty()
    );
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
    zoo.insert(8, "Guest 8".into());
    // Cid's guest left the zoo: nothing to give back, but the row goes.
    zoo.remove(&9);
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
    other.remove(&9);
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
    v.decide(Intent::Join("a".into(), "Ann".into()), &zoo(&[]), T);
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
