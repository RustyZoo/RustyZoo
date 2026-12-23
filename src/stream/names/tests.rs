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

#[test]
fn a_word_is_added_and_removed_and_the_rest_of_the_file_stays() {
    let dir = TempDir::absent("names-edit");
    let file = || std::fs::read(dir.0.join(BLOCKLIST_FILE)).unwrap();
    let words = || entries(&dir.0).unwrap();
    // The folder and the file are made by the first word.
    assert!(words().is_empty());
    remove(&dir.0, "Turnip").unwrap();
    assert!(!dir.0.exists());
    assert!(add(&dir.0, "Turnip").unwrap());
    assert_eq!(file(), b"Turnip\n");
    // By hand: a mark at the start, comments, empty lines, one that blocks nothing, no last end.
    let hand = "\u{feff}# mine\r\n\r\n  Turnip \r\n!?\r\nZo\u{eb}\r\nTurnip\r\n# end";
    dir.write(BLOCKLIST_FILE, hand.as_bytes());
    assert_eq!(words(), ["Turnip", "Zo\u{eb}", "Turnip"]);
    assert!(add(&dir.0, "Leek").unwrap());
    let added = format!("{hand}\r\nLeek\r\n");
    assert_eq!(file(), added.as_bytes());
    // The first of two that are the same, then one that is not there.
    remove(&dir.0, "Turnip").unwrap();
    let left = added.replacen("  Turnip \r\n", "", 1);
    assert_eq!(file(), left.as_bytes());
    for none in ["leek", "# mine", "", "!?"] {
        remove(&dir.0, none).unwrap();
        assert_eq!(file(), left.as_bytes(), "{none}");
    }
    // The same word in another spelling is not added, as the filter would find it already.
    for twice in ["turnip", "TURN1P", "t.u.r.n.i.p", "zoe", "Leek"] {
        assert!(!add(&dir.0, twice).unwrap(), "{twice}");
        assert_eq!(file(), left.as_bytes());
    }
    assert!(add(&dir.0, "Turnips").unwrap());
    // A list in Windows-1252 keeps its letters.
    dir.write(BLOCKLIST_FILE, b"# \xe9t\xe9\np\xe2t\xe9\n");
    assert!(add(&dir.0, "Leek").unwrap());
    assert_eq!(file(), "# \u{e9}t\u{e9}\np\u{e2}t\u{e9}\nLeek\n".as_bytes());
    // One that cannot be read is left alone.
    std::fs::remove_file(dir.0.join(BLOCKLIST_FILE)).unwrap();
    std::fs::create_dir(dir.0.join(BLOCKLIST_FILE)).unwrap();
    assert!(entries(&dir.0).is_err());
    assert!(add(&dir.0, "Leek").is_err() && remove(&dir.0, "Leek").is_err());
    assert!(dir.0.join(BLOCKLIST_FILE).is_dir());
}

#[test]
fn a_typed_word_becomes_a_line_that_blocks_it() {
    for (typed, line) in [
        (" Turnip ", Some("Turnip")),
        ("two words", Some("two words")),
        // Not a comment, and one line whatever is pasted.
        ("# #Turnip", Some("Turnip")),
        ("Tur\r\nnip", Some("Turnip")),
        ("Turnip\u{1f955}", Some("Turnip")),
        ("", None),
        ("  ", None),
        ("#", None),
        ("!?", None),
        ("\u{52d5}\u{7269}", None),
    ] {
        assert_eq!(entry(typed).as_deref(), line, "{typed:?}");
    }
}
