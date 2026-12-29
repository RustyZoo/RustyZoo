use super::*;

fn tiles(grounds: &[u8]) -> Vec<Tile> {
    let tile = |terrain| Tile {
        elevation: 0,
        shape: 0,
        terrain,
        edges: 0,
    };
    grounds.iter().map(|&g| tile(g)).collect()
}

#[test]
fn a_class_is_a_kind_in_any_letter_case_and_what_is_not_listed_is_other() {
    let kinds = [
        ("animals", Kind::Animals),
        ("Building", Kind::Buildings),
        ("objects", Kind::Scenery),
        ("fences", Kind::Fences),
        ("tankwall", Kind::Fences),
        ("paths", Kind::Paths),
        ("GUESTS", Kind::Guests),
        ("keeper", Kind::Staff),
        ("maint", Kind::Staff),
        ("tour", Kind::Staff),
        ("helicopter", Kind::Staff),
        ("food", Kind::Other),
        ("filter", Kind::Other),
        ("", Kind::Other),
    ];
    for (class, kind) in kinds {
        assert_eq!(Kind::of(class), kind, "{class}");
    }
}

#[test]
fn records_count_by_kind_and_by_their_three_names() {
    let mut m = Missing::default();
    assert!(m.is_empty() && m.line("a.zoo").is_none() && m.lines().is_empty());
    for _ in 0..3 {
        m.add("animals", "lion", "male");
    }
    m.add("animals", "lion", "female");
    m.add("building", "hut", "");
    m.add("food", "cake", "x");
    assert_eq!(m.count(Kind::Animals), 4);
    assert_eq!((m.count(Kind::Buildings), m.count(Kind::Other)), (1, 1));
    assert_eq!((m.count(Kind::Fences), m.total()), (0, 6));
    assert_eq!(
        m.line("a.zoo").unwrap(),
        "rustyzoo: a.zoo: 6 missing (animals 4, buildings 1, other 1)"
    );
    assert_eq!(
        m.lines(),
        [
            "  animals animals / lion / female: 1",
            "  animals animals / lion / male: 3",
            "  buildings building / hut / : 1",
            "  other food / cake / x: 1",
        ]
    );
}

#[test]
fn a_name_with_a_control_character_is_one_line() {
    let mut m = Missing::default();
    m.add("objects", "a\nb", "\u{7}");
    assert_eq!(m.lines(), ["  scenery objects / a?b / ?: 1"]);
}

#[test]
fn only_the_first_hundred_types_are_named() {
    let mut m = Missing::default();
    for i in 0..105 {
        m.add("objects", &format!("t{i:03}"), "");
    }
    let lines = m.lines();
    assert_eq!(lines.len(), 101);
    assert_eq!(lines[100], "  and 5 more types");
    assert_eq!(m.total(), 105);
}

#[test]
fn ground_numbers_no_type_has_count_their_tiles() {
    let mut m = Missing::default();
    m.add_ground(&tiles(&[0, 1, 7, 7, 200, 2]), |g| g < 3);
    assert_eq!((m.ground_tiles(), m.total()), (3, 3));
    assert_eq!(m.lines(), ["  ground 7: 2 tiles", "  ground 200: 1 tiles"]);
    assert!(
        m.line("a.zoo")
            .unwrap()
            .ends_with("3 missing (ground tiles 3)")
    );
    let mut all = Missing::default();
    all.add_ground(&tiles(&[0, 1, 2]), |g| g < 3);
    assert!(all.is_empty());
}

#[test]
fn counts_stop_at_the_largest_number() {
    let mut m = Missing::default();
    m.types.insert(
        (Kind::Animals, ["a".into(), "b".into(), "c".into()]),
        u32::MAX,
    );
    m.types
        .insert((Kind::Animals, ["a".into(), "b".into(), "d".into()]), 5);
    m.ground.insert(1, u32::MAX);
    assert_eq!((m.count(Kind::Animals), m.total()), (u32::MAX, u32::MAX));
}

#[test]
fn every_missing_mod_is_one_log_line_up_to_a_hundred_and_control_characters_are_left_out() {
    let names = |n: usize| (0..n).map(|i| format!("Mod {i}")).collect::<Vec<_>>();
    assert!(Missing::mod_lines(&[]).is_empty());
    assert_eq!(
        Missing::mod_lines(&["A\u{7}\nB".to_string()]),
        ["rustyzoo:  mod A??B"]
    );
    assert_eq!(Missing::mod_lines(&names(100)).len(), 100);
    let many = Missing::mod_lines(&names(1_000_000));
    assert_eq!(many.len(), 101);
    assert_eq!(many[100], "rustyzoo:  and 999900 more mods");
}
