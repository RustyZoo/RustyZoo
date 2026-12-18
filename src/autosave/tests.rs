use super::*;
use crate::fixtures::TempDir;

const NOON: fn() -> Option<String> = || Some("2026-01-01 12.00".into());

fn ini(text: &str) -> Config {
    Config::parse(text.as_bytes()).unwrap()
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Writes `file` with the one modified time every test file shares: the stamp alone then decides,
/// whatever the file clock of the host.
fn write_same_time(file: &Path, text: &[u8]) {
    std::fs::write(file, text).unwrap();
    let when = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    File::options()
        .write(true)
        .open(file)
        .unwrap()
        .set_modified(when)
        .unwrap();
}

fn markers(dir: &Path) -> usize {
    names(dir).iter().filter(|n| n.starts_with(MARKER)).count()
}

#[test]
fn the_slot_name_is_the_clean_zoo_name_and_the_local_stamp() {
    let at = "2026-12-17 09.05";
    assert_eq!(file_name("My Zoo", at), "My Zoo 2026-12-17 09.05.zoo");
    assert_eq!(
        file_name("a/b\\c:d?*", at),
        "a_b_c_d__ 2026-12-17 09.05.zoo"
    );
    assert_eq!(file_name("  ..", at), "Zoo 2026-12-17 09.05.zoo");
    assert_eq!(file_name("", at), "Zoo 2026-12-17 09.05.zoo");
    assert_eq!(file_name(&"x".repeat(500), at).len(), 64 + 1 + 16 + 4);
    assert_eq!(slot("My Zoo 2026-12-17 09.05.zoo"), Some(("My Zoo", at)));
    for other in [
        "My Zoo.zoo",
        "My Zoo 2026-12-17 09.05.zoo.tmp",
        "My Zoo 2026-12-17 0905.zoo",
        "My Zoo2026-12-17 09.05.zoo",
        " 2026-12-17 09.05.zoo",
        "2026-12-17 09.05.zoo",
        "My Zoo 2026-12-17 09.05.ZOO",
    ] {
        assert_eq!(slot(other), None, "{other}");
    }
}

#[test]
fn pruning_keeps_the_newest_three_of_the_zoo_and_removes_nothing_else() {
    let dir = TempDir::new("autosave-prune");
    let days = ["01", "02", "03", "04", "05"];
    for day in days {
        write_same_time(&dir.0.join(format!("Zoo A 2026-01-{day} 10.00.zoo")), b"a");
    }
    let others = [
        "Zoo B 2026-01-01 10.00.zoo",
        "Zoo A.zoo",
        "Zoo A 2026-01-01 10.00.txt",
        "Zoo A 2025-01-01 10.00.zoo.tmp",
    ];
    for other in others {
        write_same_time(&dir.0.join(other), b"o");
    }
    // A folder with the name of an old autosave is not a file to remove.
    std::fs::create_dir(dir.0.join("Zoo A 2020-01-01 10.00.zoo")).unwrap();
    prune(&dir.0, "Zoo A", "Zoo A 2026-01-05 10.00.zoo");
    let mut kept = vec![
        "Zoo A 2020-01-01 10.00.zoo".to_string(),
        "Zoo A 2026-01-03 10.00.zoo".into(),
        "Zoo A 2026-01-04 10.00.zoo".into(),
        "Zoo A 2026-01-05 10.00.zoo".into(),
    ];
    kept.extend(others.map(String::from));
    kept.sort();
    assert_eq!(names(&dir.0), kept);
    // Pruning again, or another zoo with one file, or a missing folder, removes nothing.
    prune(&dir.0, "Zoo A", "Zoo A 2026-01-05 10.00.zoo");
    prune(&dir.0, "Zoo B", "x");
    prune(&dir.0.join("none"), "Zoo A", "x");
    assert_eq!(names(&dir.0), kept);
    assert_eq!(
        newest(&dir.0),
        Some(dir.0.join("Zoo A 2026-01-05 10.00.zoo"))
    );
    assert_eq!(newest(&dir.0.join("none")), None);
}

#[test]
fn the_interval_counts_month_ends_and_0_or_less_never_saves() {
    let due = |text: &str, months: usize| {
        let user = TempDir::absent("autosave-every");
        let mut a = Autosave::new(&ini(text), &user.0, &user.0, NOON);
        (0..months).filter(|_| a.month_ended()).count()
    };
    assert_eq!(due("", 12), 12, "missing: every month");
    assert_eq!(due("[RustyZoo]\nautosaveMonths=x\n", 5), 5);
    assert_eq!(due("[RustyZoo]\nautosaveMonths=1\n", 5), 5);
    assert_eq!(due("[RustyZoo]\nautosaveMonths=3\n", 12), 4);
    assert_eq!(due("[RustyZoo]\nautosaveMonths=3\n", 2), 0);
    assert_eq!(due("[RustyZoo]\nautosaveMonths=0\n", 100), 0);
    assert_eq!(due("[RustyZoo]\nautosaveMonths=-2\n", 100), 0);
    assert_eq!(due("[RustyZoo]\nautosaveMonths=1000000\n", 100), 0);
    assert_eq!(
        months(&ini("[RustyZoo]\nautosaveMonths=1000000\n")),
        1_000_000
    );
    // A game that starts counts again from 0.
    let user = TempDir::absent("autosave-restart");
    let mut a = Autosave::new(
        &ini("[RustyZoo]\nautosaveMonths=2\n"),
        &user.0,
        &user.0,
        NOON,
    );
    a.playing(true);
    assert!(!a.month_ended());
    a.playing(false);
    a.playing(true);
    assert!(!a.month_ended());
    assert!(a.month_ended());
}

#[test]
fn the_marker_lives_while_a_game_is_played_and_a_left_one_offers_the_newest_autosave() {
    let user = TempDir::absent("autosave-marker");
    let saved = user.0.join("Saved Games");
    let markers = || markers(&user.0);
    let mut a = Autosave::new(&Config::default(), &user.0, &saved, NOON);
    assert_eq!(a.recover, None);
    assert!(a.playing(true) && markers() == 1);
    assert!(!a.playing(true));
    assert!(a.playing(false) && markers() == 0);
    assert!(!a.playing(false));
    // A run that ended while playing leaves the marker: with no autosave, nothing to offer.
    a.playing(true);
    drop(a);
    let a = Autosave::new(&Config::default(), &user.0, &saved, NOON);
    assert_eq!(a.recover, None);
    let folder = saved.join(FOLDER);
    std::fs::create_dir_all(&folder).unwrap();
    for file in ["B 2026-03-01 08.00.zoo", "A 2026-02-01 09.00.zoo", "C.zoo"] {
        write_same_time(&folder.join(file), b"z");
    }
    let mut a = Autosave::new(&Config::default(), &user.0, &saved, NOON);
    assert_eq!(markers(), 1);
    assert_eq!(a.recover, Some(folder.join("B 2026-03-01 08.00.zoo")));
    // The game that starts takes the offer away, and a clean end removes the marker.
    a.playing(true);
    assert_eq!(a.recover, None);
    a.playing(false);
    assert_eq!(
        Autosave::new(&Config::default(), &user.0, &saved, NOON).recover,
        None
    );
    // A marker that cannot be written is a warning, not a stop.
    let blocked = user.0.join("file");
    std::fs::write(&blocked, b"").unwrap();
    let mut a = Autosave::new(&Config::default(), &blocked, &saved, NOON);
    assert!(a.playing(true));
    assert!(a.playing(false));
}

#[test]
fn a_marker_held_by_another_running_game_is_not_stale_and_stays_when_this_one_ends() {
    let user = TempDir::absent("autosave-two");
    let saved = user.0.join("Saved Games");
    let folder = saved.join(FOLDER);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("A 2026-02-01 09.00.zoo"), b"z").unwrap();
    let new = || Autosave::new(&Config::default(), &user.0, &saved, NOON);
    let mut first = new();
    first.playing(true);
    // The second game offers nothing, and its return to the menu keeps the marker of the first.
    let mut second = new();
    assert_eq!(second.recover, None);
    second.playing(true);
    second.playing(false);
    assert_eq!(markers(&user.0), 1);
    // The first one ends badly: its marker stays, nobody holds it, and the next start offers.
    drop(first);
    let third = new();
    assert_eq!(third.recover, Some(folder.join("A 2026-02-01 09.00.zoo")));
}

#[test]
fn pruning_keeps_the_autosave_just_written_even_when_its_stamp_is_the_oldest() {
    let dir = TempDir::new("autosave-clock-back");
    let all = ["10.00", "11.00", "12.00", "13.00"];
    for t in all {
        std::fs::write(dir.0.join(format!("Zoo 2026-10-25 {t}.zoo")), b"a").unwrap();
    }
    // The clock went back an hour: the file just written has the oldest stamp.
    prune(&dir.0, "Zoo", "Zoo 2026-10-25 10.00.zoo");
    assert_eq!(
        names(&dir.0),
        [
            "Zoo 2026-10-25 10.00.zoo",
            "Zoo 2026-10-25 12.00.zoo",
            "Zoo 2026-10-25 13.00.zoo"
        ]
    );
}

#[test]
fn recovery_offers_the_most_recently_modified_autosave_after_the_clock_went_back() {
    let dir = TempDir::new("autosave-newest-mtime");
    let at = |name: &str, ago: u64| {
        let file = File::create(dir.0.join(name)).unwrap();
        file.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(ago))
            .unwrap();
    };
    at("Zoo 2026-10-25 12.00.zoo", 3600);
    at("Zoo 2026-10-25 10.30.zoo", 0);
    assert_eq!(newest(&dir.0), Some(dir.0.join("Zoo 2026-10-25 10.30.zoo")));
    // Same modification time: the stamp decides.
    at("Zoo 2026-10-25 10.30.zoo", 3600);
    let when = std::fs::metadata(dir.0.join("Zoo 2026-10-25 12.00.zoo"))
        .unwrap()
        .modified()
        .unwrap();
    File::options()
        .write(true)
        .open(dir.0.join("Zoo 2026-10-25 10.30.zoo"))
        .unwrap()
        .set_modified(when)
        .unwrap();
    assert_eq!(newest(&dir.0), Some(dir.0.join("Zoo 2026-10-25 12.00.zoo")));
}

#[test]
fn the_marker_is_created_locked_and_leaves_no_temporary_file() {
    let user = TempDir::absent("autosave-marker-temp");
    let mut a = Autosave::new(&Config::default(), &user.0, &user.0.join("S"), NOON);
    a.playing(true);
    let all = names(&user.0);
    assert_eq!(all.len(), 1, "{all:?}");
    assert!(all[0].starts_with(MARKER));
    assert!(stale(&user.0).is_empty());
    a.playing(false);
    assert!(names(&user.0).is_empty());
}
