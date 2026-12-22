use super::*;
use crate::fixtures::TempDir;

/// The filter without a blocklist of the player's.
fn plain(text: &str) -> Option<String> {
    fit(text, &TempDir::absent("names").0, &Cheats::default())
}

#[test]
fn a_name_keeps_what_the_game_can_show() {
    for (text, name) in [
        (" Ann\u{0}\nSmith ", Some("AnnSmith")),
        ("\u{1f981}Zoé\u{1f981}", Some("Zoé")),
        ("Leo Seventeen 17c", Some("Leo Seventeen 17c")),
        ("Leo \u{1f981}Seventeen 17c", Some("Leo Seventeen 17c")),
        ("Leo Eighteen chars", None),
        // No visible character: nothing, a space, a letter the game does not count, a script the
        // code page lacks, a character that is never drawn.
        ("", None),
        (" \u{a0}", None),
        ("é", None),
        ("\u{52d5}\u{7269}", None),
        ("\u{ad}", None),
    ] {
        assert_eq!(plain(text).as_deref(), name, "{text:?}");
    }
}

#[test]
fn a_cheat_text_is_no_name() {
    let mut cheats = Cheats::default();
    assert_eq!(plain("Zed Zed").as_deref(), Some("Zed Zed"));
    // Of a class and with a condition: the text alone decides.
    let cond = cheat::Cond::NameId(9);
    cheats.push_when(
        cheat::Subject::Exhibit,
        cond,
        "Zed Zed",
        cheat::Cheat::RatingBonus,
    );
    let dir = TempDir::absent("names-cheat");
    let fits = |text| fit(text, &dir.0, &cheats).is_some();
    assert!(!fits("Zed Zed") && !fits(" Zed\u{1f981} Zed "));
    assert!(fits("zed zed"));
}

#[test]
fn a_blocked_word_is_found_however_it_is_written() {
    let dir = TempDir::new("names-blocklist");
    let fits = |text| fit(text, &dir.0, &Cheats::default()).is_some();
    assert!(fits("Turnip"));
    dir.write(
        BLOCKLIST_FILE,
        "\u{feff}# not these\n\n  Turnip \r\n!?\nZoë\n".as_bytes(),
    );
    for bad in [
        "turnip",
        "xX_TURNIP_Xx",
        "T.u.r.n-1 p",
        "7ùrñ!p",
        "MyZoeName",
    ] {
        assert!(!fits(bad), "{bad}");
    }
    // A comment and a line without a letter block nothing.
    assert!(fits("Not these") && fits("Turni") && fits("Ann!?"));
    // A list in Windows-1252, and one that cannot be read, which lets nobody in.
    dir.write(BLOCKLIST_FILE, b"p\xe2t\xe9\n");
    assert!(!fits("Pate") && fits("Turnip"));
    std::fs::remove_file(dir.0.join(BLOCKLIST_FILE)).unwrap();
    std::fs::create_dir(dir.0.join(BLOCKLIST_FILE)).unwrap();
    assert!(!fits("Ann"));
}

#[test]
fn the_built_in_words_are_found_inside_a_name() {
    // One of them, written backwards.
    let word: String = "relt1H".chars().rev().collect();
    assert_eq!(plain(&word), None);
    assert_eq!(plain(&format!("x {word} 9")), None);
    assert!(plain(&word[1..]).is_some());
}

#[test]
fn the_accounts_of_bots_are_known_in_any_case() {
    assert!(is_bot("Nightbot") && is_bot("STREAMELEMENTS"));
    assert!(!is_bot("Nightbot2") && !is_bot(""));
}

#[test]
fn the_name_of_a_viewer_is_cut_after_the_whole_was_checked() {
    let dir = TempDir::new("names-viewer");
    dir.write(BLOCKLIST_FILE, b"turnip\n");
    let mut cheats = Cheats::default();
    let row = (cheat::Subject::Exhibit, cheat::Cond::NameId(9));
    cheats.push_when(row.0, row.1, "Seventeen of them", cheat::Cheat::RatingBonus);
    let cut = |text| fit_viewer(text, &dir.0, &cheats);
    for (text, name) in [
        ("Ann", Some("Ann")),
        ("Leo Seventeen 17c", Some("Leo Seventeen 17c")),
        ("Leo Eighteen chars", Some("Leo Eighteen char")),
        // No space is left at the end of it.
        ("Leo Fifteen chr. and more", Some("Leo Fifteen chr.")),
        // The word goes over the cut, or is all behind it.
        ("Fourteen chars Turnip", None),
        ("Leo Seventeen 17c Turnip", None),
        // What is left is the text of a cheat, a bot or nothing that shows.
        ("Seventeen of them", None),
        ("Seventeen of them!", None),
        ("Nightbot            x", None),
        ("nightbot", None),
        ("éééééééééééééééééAnn", None),
        ("", None),
    ] {
        assert_eq!(cut(text).as_deref(), name, "{text:?}");
    }
    // Any other name is still refused for its length.
    assert_eq!(fit("Leo Eighteen chars", &dir.0, &cheats), None);
}
