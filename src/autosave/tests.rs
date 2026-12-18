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
        std::fs::write(dir.0.join(format!("Zoo A 2026-01-{day} 10.00.zoo")), b"a").unwrap();
    }
    let others = [
        "Zoo B 2026-01-01 10.00.zoo",
        "Zoo A.zoo",
        "Zoo A 2026-01-01 10.00.txt",
        "Zoo A 2025-01-01 10.00.zoo.tmp",
    ];
    for other in others {
        std::fs::write(dir.0.join(other), b"o").unwrap();
    }
    // A folder with the name of an old autosave is not a file to remove.
    std::fs::create_dir(dir.0.join("Zoo A 2020-01-01 10.00.zoo")).unwrap();
    prune(&dir.0, "Zoo A");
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
    prune(&dir.0, "Zoo A");
    prune(&dir.0, "Zoo B");
    prune(&dir.0.join("none"), "Zoo A");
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
    let marker = user.0.join(MARKER);
    let mut a = Autosave::new(&Config::default(), &user.0, &saved, NOON);
    assert_eq!(a.recover, None);
    assert!(a.playing(true) && marker.is_file());
    assert!(!a.playing(true));
    assert!(a.playing(false) && !marker.exists());
    assert!(!a.playing(false));
    // A run that ended while playing leaves the marker: with no autosave, nothing to offer.
    a.playing(true);
    let a = Autosave::new(&Config::default(), &user.0, &saved, NOON);
    assert_eq!(a.recover, None);
    let folder = saved.join(FOLDER);
    std::fs::create_dir_all(&folder).unwrap();
    for file in ["B 2026-03-01 08.00.zoo", "A 2026-02-01 09.00.zoo", "C.zoo"] {
        std::fs::write(folder.join(file), b"z").unwrap();
    }
    let mut a = Autosave::new(&Config::default(), &user.0, &saved, NOON);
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
