//! The goals by name: the keys of the state words, and the words given to the goals of today.

use super::*;
use crate::zoo::Goals;

fn config(text: &str) -> Config {
    Config::parse(text.as_bytes()).unwrap()
}

/// A scenario `s.scn` of the goals `main` and the extra goal files `extras`, each as a list of
/// sections; the goals are simple ones that stay in progress.
fn build(main: &str, extras: &[(&str, &str)]) -> Scenario {
    let extras: Vec<(String, Config)> = (extras.iter())
        .map(|(n, text)| (n.to_string(), config(text)))
        .collect();
    Scenario::build("s.scn", &config(main), &extras)
}

fn goals(names: &[&str]) -> String {
    let list: String = names.iter().map(|n| format!("goal={n}\n")).collect();
    let sections: String = (names.iter())
        .map(|n| format!("[{n}]\nrulea=99\narga=0\nvalue=1\n"))
        .collect();
    format!("[goals]\n{list}{sections}")
}

fn key(file: u32, name: &str) -> (u32, String) {
    (file, name.to_string())
}

/// The states of a scenario that read `words` by name against a saved list.
fn resumed(today: &mut Scenario, saved: &Goals, words: &[u32]) -> Vec<u32> {
    let by_name = today.words_by_name(saved, words).expect("names fit");
    today.resume(&by_name, true, &mut Vec::new());
    today.states()
}

fn saved(files: &[&str], words: &[(u32, &str)]) -> Goals {
    Goals {
        files: files.iter().map(|f| f.to_string()).collect(),
        words: words.iter().map(|(f, n)| (*f, n.to_string())).collect(),
        parked: Vec::new(),
    }
}

#[test]
fn every_word_has_the_key_of_its_file_and_section_and_the_timer_has_an_empty_one() {
    let group =
        "[g]\nrtype=1\nchild=x\nchild=y\n[x]\nrulea=99\n[y]\nrtype=2\nchild=z\n[z]\nrulea=99\n";
    let main = format!("[duration]\nnummonths=3\n[goals]\ngoal=a\ngoal=g\n[a]\nrulea=99\n{group}");
    let s = build(&main, &[("Freeform/B.scn", &goals(&["b"]))]);
    let names = s.goal_names();
    assert_eq!(names.files, ["s.scn", "freeform/b.scn"]);
    let keys: Vec<_> = ["", "a", "g", "x", "y", "z"]
        .iter()
        .map(|n| key(0, n))
        .chain([key(1, "b")])
        .collect();
    assert_eq!(names.words, keys);
    // As many keys as words.
    assert_eq!(names.words.len(), s.states().len());
}

#[test]
fn a_file_that_sorts_first_shifts_nothing_and_neither_does_one_taken_away() {
    let main = goals(&["a", "b"]);
    let was = build(&main, &[("freeform/unlock.scn", &goals(&["u1", "u2"]))]);
    // Timer 0, a 1, b 2, u1 3, u2 1.
    let (names, words) = (was.goal_names(), [0, 1, 2, 3, 1]);
    // A mod adds a file that sorts before it.
    let mut now = build(
        &main,
        &[
            ("freeform/awards0.scn", &goals(&["w1", "w2"])),
            ("freeform/unlock.scn", &goals(&["u1", "u2"])),
        ],
    );
    assert_eq!(resumed(&mut now, &names, &words), [0, 1, 2, 0, 0, 3, 1]);
    // By position the unlocks would have taken the states of the new goals.
    let mut by_position = build(
        &main,
        &[
            ("freeform/awards0.scn", &goals(&["w1", "w2"])),
            ("freeform/unlock.scn", &goals(&["u1", "u2"])),
        ],
    );
    by_position.resume(&words, true, &mut Vec::new());
    assert_eq!(by_position.states(), [0, 1, 2, 3, 1, 0, 0]);
    // The saved zoo had the first file, today it is gone: its states leave nothing behind.
    let with = build(
        &main,
        &[
            ("freeform/awards0.scn", &goals(&["w1", "w2"])),
            ("freeform/unlock.scn", &goals(&["u1", "u2"])),
        ],
    );
    let (names, words) = (with.goal_names(), [0, 1, 2, 2, 2, 3, 1]);
    let mut gone = build(&main, &[("freeform/unlock.scn", &goals(&["u1", "u2"]))]);
    assert_eq!(resumed(&mut gone, &names, &words), [0, 1, 2, 3, 1]);
    // Nothing changed: the words are the file's own.
    let mut same = build(&main, &[("freeform/unlock.scn", &goals(&["u1", "u2"]))]);
    let names = same.goal_names();
    assert_eq!(
        resumed(&mut same, &names, &[0, 3, 2, 1, 0]),
        [0, 3, 2, 1, 0]
    );
}

#[test]
fn an_order_that_changed_changes_nothing_and_a_new_goal_starts_at_zero() {
    let was = build(&goals(&["a", "b", "c"]), &[]);
    let (names, words) = (was.goal_names(), [0, 1, 2, 3]);
    let mut now = build(&goals(&["c", "n", "a"]), &[]);
    assert_eq!(resumed(&mut now, &names, &words), [0, 3, 0, 1]);
}

#[test]
fn goals_of_one_section_name_take_the_saved_ones_in_turn() {
    let was = build(
        &goals(&["d", "d", "e"]).replace("goal=e", "goal=d\ngoal=e"),
        &[],
    );
    // d, d, d, e saved as 1, 2, 3, 1 (after the timer).
    let (names, words) = (was.goal_names(), [0, 1, 2, 3, 1]);
    assert_eq!(names.words.len(), 5);
    let same = |list: &[&str]| {
        build(
            &format!("[goals]\n{}[d]\nrulea=99\n[e]\nrulea=99\n", {
                list.iter()
                    .map(|n| format!("goal={n}\n"))
                    .collect::<String>()
            }),
            &[],
        )
    };
    // The first takes the first: one of three left, then more than were saved.
    assert_eq!(resumed(&mut same(&["d", "e"]), &names, &words), [0, 1, 1]);
    assert_eq!(
        resumed(&mut same(&["d", "d", "d", "d", "e"]), &names, &words),
        [0, 1, 2, 3, 0, 1]
    );
    assert_eq!(resumed(&mut same(&["e", "d"]), &names, &words), [0, 1, 1]);
}

#[test]
fn a_group_whose_children_changed_keeps_the_states_of_the_children_that_stay() {
    let text = |children: &[&str]| {
        let list: String = children.iter().map(|c| format!("child={c}\n")).collect();
        let secs: String = children
            .iter()
            .map(|c| format!("[{c}]\nrulea=99\n"))
            .collect();
        format!("[goals]\ngoal=g\n[g]\nrtype=1\n{list}{secs}")
    };
    let was = build(&text(&["x", "y"]), &[]);
    // Timer, the group and its two children.
    let (names, words) = (was.goal_names(), [0, 1, 2, 3]);
    assert_eq!(
        resumed(&mut build(&text(&["y", "z"]), &[]), &names, &words),
        [0, 1, 3, 0]
    );
    assert_eq!(
        resumed(&mut build(&text(&["y"]), &[]), &names, &words),
        [0, 1, 3]
    );
}

#[test]
fn names_that_do_not_fit_leave_the_words_to_their_positions() {
    let s = build(&goals(&["a", "b"]), &[]);
    let right = s.goal_names();
    assert!(s.words_by_name(&right, &[0, 1, 2]).is_some());
    // Not as many entries as words, in both directions.
    assert_eq!(s.words_by_name(&right, &[0, 1]), None);
    assert_eq!(s.words_by_name(&right, &[0, 1, 2, 3]), None);
    // A first file that is not the scenario of the block, or none.
    let other = saved(&["t.scn"], &[(0, ""), (0, "a"), (0, "b")]);
    assert_eq!(s.words_by_name(&other, &[0, 1, 2]), None);
    assert_eq!(s.words_by_name(&Goals::default(), &[]), None);
    // File names compare normalised.
    let upper = saved(&["S.SCN"], &[(0, ""), (0, "a"), (0, "b")]);
    assert_eq!(s.words_by_name(&upper, &[0, 1, 2]), Some(vec![0, 1, 2]));
    // An entry whose file number is past the list takes nothing and shifts nothing.
    let lost = saved(&["s.scn"], &[(0, ""), (7, "a"), (0, "b")]);
    assert_eq!(s.words_by_name(&lost, &[0, 1, 2]), Some(vec![0, 0, 2]));
    // A section name is compared byte for byte.
    let cased = saved(&["s.scn"], &[(0, ""), (0, "A"), (0, "b")]);
    assert_eq!(s.words_by_name(&cased, &[0, 1, 2]), Some(vec![0, 0, 2]));
}

#[test]
fn a_hostile_list_of_entries_with_one_key_is_matched_in_one_pass() {
    let s = build(&goals(&["a"]), &[]);
    let n = 200_000;
    let words: Vec<u32> = (0..n).map(|i| i % 4).collect();
    let mut list = vec![(0u32, "a".to_string()); n as usize];
    list[0] = (0, String::new());
    let big = Goals {
        files: vec!["s.scn".into()],
        words: list,
        parked: Vec::new(),
    };
    assert_eq!(s.words_by_name(&big, &words), Some(vec![0, 1]));
}

/// Every shipped saved zoo of version 86 and later that holds a scenario: its words read by the
/// names of today's goals are the words of its block, exactly (mods 31 point 2).
#[test]
#[ignore = "needs the game: set ZT_DATA_DIR to the install folder"]
fn a_shipped_zoo_with_no_mod_resumes_with_exactly_the_words_of_its_block() {
    let dir = std::env::var_os("ZT_DATA_DIR").expect("ZT_DATA_DIR is not set");
    let vfs = Vfs::open(std::path::Path::new(&dir)).unwrap();
    let mut checked = 0;
    for member in vfs.list(Some("*.zoo")) {
        let Ok(zoo) = crate::zoo::Zoo::parse(&vfs.read(&member).unwrap()) else {
            continue;
        };
        let Some(file) = zoo.scenario_file().filter(|_| zoo.version >= 86) else {
            continue;
        };
        let Some(s) = Scenario::prepare(&vfs, &file) else {
            continue;
        };
        let (words, names) = (zoo.scenario_states(), s.goal_names());
        // A zoo saved with fewer goal files than the install has (the original's own maps were
        // made before the expansions) has no names to match, and goes by position.
        if names.words.len() != words.len() {
            eprintln!(
                "{member}: {} words, {} goals today",
                words.len(),
                names.words.len()
            );
            continue;
        }
        assert_eq!(s.words_by_name(&names, &words), Some(words), "{member}");
        checked += 1;
    }
    assert!(checked > 0, "no shipped zoo holds a scenario");
    eprintln!("{checked} zoos with a scenario whose words match by name");
}

/// A scenario with the goals `a` and, when `with`, the file `mod.scn` of the goals `n1` and `n2`.
fn with_mod(with: bool) -> Scenario {
    let extras = [("freeform/mod.scn", goals(&["n1", "n2"]))];
    let extras: Vec<(&str, &str)> = extras.iter().map(|(f, t)| (*f, t.as_str())).collect();
    build(&goals(&["a"]), if with { &extras } else { &[] })
}

#[test]
fn a_state_no_goal_takes_is_parked_until_the_goal_is_back() {
    // Saved with the mod: timer 0, a 1, n1 5 (a cash goal that paid), n2 0.
    let names = with_mod(true).goal_names();
    let words = [0, 1, 5, 0];
    // Without the mod: n1 is parked, n2 (state 0) is not, and the goals of today keep theirs.
    let mut off = with_mod(false);
    assert_eq!(off.words_parking(&names, &words), Some(vec![0, 1]));
    let parked = off.goal_names();
    assert_eq!(parked.files, ["s.scn", "freeform/mod.scn"]);
    assert_eq!(parked.parked, [(1, "n1".to_string(), 5)]);
    // A save and a load more with the mod still off: it stays, once.
    let mut again = with_mod(false);
    assert_eq!(again.words_parking(&parked, &[0, 1]), Some(vec![0, 1]));
    assert_eq!(again.goal_names().parked, parked.parked);
    // The mod is back: the goal takes its state again, and nothing is parked any more.
    let mut on = with_mod(true);
    assert_eq!(on.words_parking(&parked, &[0, 1]), Some(vec![0, 1, 5, 0]));
    assert!(on.goal_names().parked.is_empty());
    // The Original reads no parked list and parks nothing.
    let original = with_mod(true);
    assert_eq!(
        original.words_by_name(&parked, &[0, 1]),
        Some(vec![0, 1, 0, 0])
    );
    let original = with_mod(false);
    assert_eq!(original.words_by_name(&names, &words), Some(vec![0, 1]));
    assert!(original.goal_names().parked.is_empty());
}

#[test]
fn parked_states_follow_the_goals_of_one_section_name_in_turn_and_never_grow_by_a_save() {
    let names = Goals {
        files: vec!["s.scn".into(), "freeform/mod.scn".into()],
        words: vec![(0, String::new()), (0, "a".into())],
        // Two entries of one section: the first goal that comes takes the first state.
        parked: vec![(1, "n1".into(), 5), (1, "n1".into(), 6), (7, "x".into(), 9)],
    };
    let mut on = with_mod(true);
    assert_eq!(on.words_parking(&names, &[0, 1]), Some(vec![0, 1, 5, 0]));
    // The second entry and the one with a file that is not in the list wait on.
    let rest = on.goal_names().parked;
    assert_eq!(rest, [(1, "n1".to_string(), 6)]);
    // Nine saves and loads without the mod give the same parked states.
    let mut s = with_mod(false);
    let mut saved = names.clone();
    saved.parked = vec![(1, "n1".into(), 5), (1, "n1".into(), 6)];
    for _ in 0..9 {
        let mut next = with_mod(false);
        assert_eq!(next.words_parking(&saved, &[0, 1]), Some(vec![0, 1]));
        saved = next.goal_names();
        s = next;
    }
    assert_eq!(
        s.goal_names().parked,
        [(1, "n1".to_string(), 5), (1, "n1".to_string(), 6)]
    );
}
