use super::*;
use std::collections::HashMap;

struct Table(HashMap<u32, &'static str>);

impl Strings for Table {
    fn string(&self, id: u32) -> &str {
        self.0.get(&id).copied().unwrap_or("")
    }
}

fn table(entries: &[(u32, &'static str)]) -> Table {
    Table(entries.iter().copied().collect())
}

/// A table with the dollar sign, the shipped date patterns and a few other strings.
fn game() -> Table {
    table(&[
        (22100, "$"),
        (22012, "MMM',' 'Era' y"),
        (22013, "ddd',' MMM d"),
        (22014, "MMM d', Era' y"),
        (1030, "Day is %s"),
        (154, "Remove %s?\nPrice: "),
        (5504, "Sample Name"),
        (7, "%1s has %2d legs, %1s!"),
    ])
}

use Arg::{Int, Text};

fn x(template: &str, args: &[Arg]) -> String {
    expand(&game(), template, args)
}

#[test]
fn each_placeholder_kind() {
    assert_eq!(x("a %s b", &[Text("lion")]), "a lion b");
    assert_eq!(x("%d animals", &[Int(1234567)]), "1234567 animals");
    assert_eq!(x("%d", &[Int(-5)]), "-5");
    assert_eq!(x("cost %m", &[Int(74878)]), "cost $74,878");
    assert_eq!(x("%m", &[Int(-1234)]), "($1,234)");
    assert_eq!(x("%r", &[Int(5504)]), "Sample Name");
    assert_eq!(
        x("%s", &[Int(12)]),
        "12",
        "%s writes the digits of an integer"
    );
}

#[test]
fn plain_values_are_taken_in_order() {
    assert_eq!(x("%s %d %s", &[Text("a"), Int(2), Text("c")]), "a 2 c");
    assert_eq!(
        build(&game(), 154, &[Text("the lion")]),
        "Remove the lion?\nPrice: "
    );
    assert_eq!(
        build(&game(), 1030, &[Text("Mon, Jan 1")]),
        "Day is Mon, Jan 1"
    );
}

#[test]
fn positions_take_their_values_first_in_digit_order() {
    // The values: position 1, position 2, then the plain placeholder.
    assert_eq!(
        x("%2s %1s %s", &[Text("one"), Text("two"), Text("tail")]),
        "two one tail"
    );
    // A position can be used twice.
    assert_eq!(
        build(&game(), 7, &[Text("Leo"), Int(4)]),
        "Leo has 4 legs, Leo!"
    );
    // Position digits that are used are ranked, whatever their numbers: 3 is the second value.
    assert_eq!(x("%3s%1s", &[Text("a"), Text("b")]), "ba");
    // The same value read as two kinds.
    assert_eq!(x("%1d / %1m", &[Int(1500)]), "1500 / $1,500");
}

#[test]
fn percent_signs_and_other_odd_templates() {
    assert_eq!(x("100%%", &[]), "100%");
    assert_eq!(
        x("50% off", &[]),
        "50 off",
        "a percent before a space gives the space"
    );
    assert_eq!(x("done%", &[]), "done", "a trailing percent is dropped");
    assert_eq!(x("%", &[]), "");
    assert_eq!(
        x("%1z %5", &[]),
        "1z 5",
        "an unknown kind gives the characters"
    );
    assert_eq!(x("%0s", &[Text("a")]), "0s");
    assert_eq!(x("é %s ü", &[Text("ñ")]), "é ñ ü");
    // Too few values, or the wrong kind, write nothing.
    assert_eq!(x("<%s|%d|%m|%r>", &[]), "<|||>");
    assert_eq!(x("<%d|%m|%r>", &[Text("a"), Text("b"), Text("c")]), "<||>");
    assert_eq!(x("%r|%r", &[Int(-1), Int(1 << 40)]), "|");
    assert_eq!(x("%9s", &[]), "");
}

#[test]
fn integers_with_and_without_grouping() {
    for (n, grouped, plain) in [
        (0, "0", "0"),
        (999, "999", "999"),
        (1000, "1,000", "1000"),
        (1234567, "1,234,567", "1234567"),
        (-5, "-5", "-5"),
        (-1000, "-1,000", "-1000"),
        (-123456, "-123,456", "-123456"),
        (
            i64::MIN,
            "-9,223,372,036,854,775,808",
            "-9223372036854775808",
        ),
        (i64::MAX, "9,223,372,036,854,775,807", "9223372036854775807"),
    ] {
        assert_eq!(integer(n, true), grouped);
        assert_eq!(integer(n, false), plain);
    }
}

#[test]
fn the_three_money_forms() {
    let g = game();
    // Whole units, grouped.
    assert_eq!(money(&g, 74878, true), "$74,878");
    assert_eq!(money(&g, 0, true), "$0");
    assert_eq!(money(&g, -1234, true), "($1,234)");
    // Whole units, not grouped (the cost at the pointer).
    assert_eq!(money(&g, 74878, false), "$74878");
    assert_eq!(money(&g, -1234, false), "($1234)");
    // With cents.
    assert_eq!(money_cents(&g, 12.5, true), "$12.50");
    assert_eq!(money_cents(&g, 0.0, true), "$0.00");
    assert_eq!(money_cents(&g, 1234567.891, true), "$1,234,567.89");
    assert_eq!(money_cents(&g, -1234.5, true), "($1,234.50)");
    assert_eq!(money_cents(&g, 0.004, true), "$0.00");
    // Ties round up, not to even; 17 digits decide, so 1.005 (1.0049999999999999) stays below.
    assert_eq!(money_cents(&g, 1.125, true), "$1.13");
    assert_eq!(money_cents(&g, 0.125, true), "$0.13");
    assert_eq!(money_cents(&g, 2.5, true), "$2.50");
    assert_eq!(money_cents(&g, 1.005, true), "$1.00");
    assert_eq!(
        money_cents(&g, 0.995, true),
        "$1.00",
        "17 digits show 0.99500000000000000"
    );
    assert_eq!(money_cents(&g, 0.999, true), "$1.00");
    assert_eq!(money_cents(&g, 999.996, true), "$1,000.00");
    assert_eq!(money_cents(&g, 0.005, true), "$0.01");
    assert_eq!(money_cents(&g, -1.125, true), "($1.13)");
    assert_eq!(money_cents(&g, 5e-324, true), "$0.00");
    assert_eq!(money_cents(&g, -0.004, true), "$0.00");
    assert_eq!(money_cents(&g, f64::NAN, true), "$0.00");
    assert_eq!(money_cents(&g, 1234567.891, false), "$1234567.89");
    assert_eq!(money_cents(&g, -1234.5, false), "($1234.50)");
    assert_eq!(money_cents(&g, f64::NEG_INFINITY, true), "$0.00");
    assert!(money_cents(&g, 1e30, true).starts_with("$1,000,000,000,000,000"));
    assert_eq!(money(&g, i64::MIN, true), "($9,223,372,036,854,775,808)");
}

#[test]
fn the_symbol_comes_from_the_string_table() {
    // Empty, a single space and absent all give the dollar sign.
    for t in [table(&[]), table(&[(22100, "")]), table(&[(22100, " ")])] {
        assert_eq!(money(&t, 5, true), "$5");
    }
    let euro = table(&[(22100, "€")]);
    assert_eq!(money(&euro, -5, true), "(€5)");
    assert_eq!(money_cents(&euro, 5.0, true), "€5.00");
    assert_eq!(expand(&euro, "%m", &[Int(1000)]), "€1,000");
}

#[test]
fn amounts_are_cut_toward_zero_to_whole_units() {
    for (amount, whole) in [
        (74878.4, 74878),
        (57.6, 57),
        (-57.6, -57),
        (-1.99, -1),
        (-0.4, 0),
        (0.99, 0),
        (1234.99, 1234),
        (99.99, 99),
        (0.5, 0),
        (1.5, 1),
        (-2.5, -2),
        (-1234.0, -1234),
        (f64::NAN, 0),
        (1e300, i64::MAX),
        (-1e300, i64::MIN),
    ] {
        assert_eq!(whole_units(amount), whole, "{amount}");
    }
}

#[test]
fn whole_unit_money_texts_cut_the_cents_and_a_negative_cut_to_zero_has_no_parentheses() {
    let us = |amount: f64| money(&game(), whole_units(amount), true);
    assert_eq!(us(57.6), "$57");
    assert_eq!(us(-57.6), "($57)");
    assert_eq!(us(-1.99), "($1)");
    assert_eq!(us(-0.4), "$0");
    assert_eq!(us(0.99), "$0");
    assert_eq!(us(1234.99), "$1,234");
    assert_eq!(money(&game(), whole_units(99.99), false), "$99");
}

fn day(year: u32, month: u32, day: u32, weekday: u32) -> Date {
    Date {
        year,
        month,
        day,
        weekday,
        hour: 0,
        minute: 0,
        second: 0,
        millisecond: 0,
    }
}

#[test]
fn the_three_shipped_date_patterns() {
    let g = game();
    let first = day(2001, 1, 1, 0);
    assert_eq!(date(g.string(22012), &first), "Jan, Era 1");
    assert_eq!(date(g.string(22013), &first), "Mon, Jan 1");
    assert_eq!(date(g.string(22014), &first), "Jan 1, Era 1");
    let later = day(2010, 12, 25, 5);
    assert_eq!(date(g.string(22012), &later), "Dec, Era 10");
    assert_eq!(date(g.string(22013), &later), "Sat, Dec 25");
    assert_eq!(date(g.string(22014), &later), "Dec 25, Era 10");
}

#[test]
fn the_game_year_is_whole_in_the_fixed_build_only() {
    let g = game();
    let year = |y, whole| game_date(g.string(22012), &day(y, 1, 1, 0), whole);
    for (calendar, faithful, fixed) in [
        (2001, "1", "1"),
        (2099, "99", "99"),
        (2100, "0", "100"),
        (2101, "1", "101"),
        (2000, "0", "0"),
        (1999, "99", "0"),
        (u32::MAX, "95", "4294965295"),
    ] {
        assert_eq!(year(calendar, false), format!("Jan, Era {faithful}"));
        assert_eq!(year(calendar, true), format!("Jan, Era {fixed}"));
    }
}

#[test]
fn the_year_shows_its_last_two_digits() {
    let g = game();
    let year = |y| date(g.string(22012), &day(y, 1, 1, 0));
    assert_eq!(year(2009), "Jan, Era 9");
    assert_eq!(year(2099), "Jan, Era 99");
    // The original's wrap: year 100 is shown as 0, year 101 as 1.
    assert_eq!(year(2100), "Jan, Era 0");
    assert_eq!(year(2101), "Jan, Era 1");
    assert_eq!(year(2000), "Jan, Era 0");
    assert_eq!(year(u32::MAX), format!("Jan, Era {}", u32::MAX % 100));
}

#[test]
fn date_pattern_letters() {
    let d = day(2004, 2, 3, 1);
    for (pattern, text) in [
        ("d", "3"),
        ("dd", "03"),
        ("ddd", "Tue"),
        ("dddd", "Tuesday"),
        ("M", "2"),
        ("MM", "02"),
        ("MMM", "Feb"),
        ("MMMM", "February"),
        ("y", "4"),
        ("yy", "04"),
        ("yyyy", "2004"),
        ("d/M/yy", "3/2/04"),
        ("'d' d", "d 3"),
        ("'it''s' d", "it's 3"),
        ("a''b", "a'b"),
        ("'open", "open"),
        ("", ""),
        ("[ ] é", "[ ] é"),
    ] {
        assert_eq!(date(pattern, &d), text, "{pattern:?}");
    }
    // A date outside the calendar's range has no names and does not panic.
    let odd = day(2001, 0, 40, 9);
    assert_eq!(date("ddd MMM MMMM dddd", &odd), "   ");
    assert_eq!(date("MMM", &day(2001, 13, 1, 0)), "");
}

#[test]
fn the_names_of_every_month_and_weekday() {
    let months = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec";
    let got: Vec<String> = (1..=12).map(|m| date("MMM", &day(2001, m, 1, 0))).collect();
    assert_eq!(got.join(" "), months);
    let days: Vec<String> = (0..7).map(|w| date("ddd", &day(2001, 1, 1, w))).collect();
    assert_eq!(days.join(" "), "Mon Tue Wed Thu Fri Sat Sun");
}

#[test]
fn english_dates_set_to_1_forces_the_english_names() {
    assert_eq!(Names::of_user(Some("1".as_ref())), Names::english());
    // Any other value, or none, leaves the regional settings (English where the system has none).
    let system = locale::names("").unwrap_or_else(Names::english);
    for value in [
        None,
        Some(""),
        Some("0"),
        Some("-1"),
        Some("99999999999999999999"),
        Some("yes"),
    ] {
        assert_eq!(
            Names::of_user(value.map(|v| v.as_ref())),
            system,
            "{value:?}"
        );
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_locale_gives_its_own_names() {
    // The C locale has the English names, and its week is put to start on Monday.
    assert_eq!(locale::names("C"), Some(Names::english()));
    assert_eq!(locale::names("no_such_locale"), None);
    let Some(french) = locale::names("fr_FR.UTF-8") else {
        eprintln!("skipped: the fr_FR.UTF-8 locale is not installed");
        return;
    };
    // macOS writes the weekdays with a capital, glibc does not.
    assert_eq!(french.months[0].to_lowercase(), "janvier");
    assert_eq!(french.weekdays[0].to_lowercase(), "lundi");
    assert_eq!(french.weekdays[6].to_lowercase(), "dimanche");
    assert_ne!(french.short_months[1], "Feb");
}

#[test]
fn a_cflocale_identifier_gives_a_libc_locale_name() {
    let name = |id| locale::region_locale_name(id);
    assert_eq!(name("fr_CH").as_deref(), Some("fr_CH.UTF-8"));
    assert_eq!(
        name("en_US@calendar=gregorian").as_deref(),
        Some("en_US.UTF-8")
    );
    assert_eq!(name("zh-Hans_CN").as_deref(), Some("zh_CN.UTF-8"));
    assert_eq!(name("de-DE").as_deref(), Some("de_DE.UTF-8"));
    // No region, no language or garbage: none, so the names are English.
    for id in ["", "fr", "_CH", "fr_", "FR_ch", "fr_CHE", "@x", "\u{e9}_FR"] {
        assert_eq!(name(id), None, "{id:?}");
    }
}

#[test]
fn graph_months_come_from_the_string_table() {
    let t = table(&[(22101, "Jan"), (22102, "Feb."), (22112, "Dez")]);
    assert_eq!(graph_month(&t, 1), "Jan");
    assert_eq!(graph_month(&t, 2), "Feb.");
    assert_eq!(graph_month(&t, 12), "Dez");
    // An empty string falls back to the abbreviation of the dates (English in a test build).
    assert_eq!(graph_month(&t, 3), "Mar");
    assert_eq!(graph_month(&table(&[]), 9), "Sep");
    // Months that do not exist have no name.
    assert_eq!(graph_month(&t, 0), "");
    assert_eq!(graph_month(&t, 13), "");
    assert_eq!(graph_month(&t, u32::MAX), "");
}

/// The game's own strings give the formats of the specification.
#[test]
#[ignore = "needs the game: set ZT_DATA_DIR to the install folder"]
fn the_installed_strings_format_as_the_game_does() {
    let dir = std::env::var_os("ZT_DATA_DIR").expect("ZT_DATA_DIR is not set");
    let tables = StringTables::open(std::path::Path::new(&dir)).unwrap();
    assert_eq!(money(&tables, 74878, true), "$74,878");
    let language = crate::pe::installed_language(&dir);
    if language != 1033 {
        // The month and weekday names come from the regional settings (English in a test build),
        // so the patterns of the other languages give the same names; only the text around them
        // differs (and the day may come first outside French).
        let first = day(2001, 1, 1, 0);
        let has = |text: &str, name: &str| match language {
            1036 => text.starts_with(name),
            _ => text.contains(name),
        };
        // Chinese writes the months and the days as numbers.
        let chinese = matches!(language, 0x804 | 0x404);
        for id in [22012, 22014] {
            let text = date(tables.string(id), &first);
            assert!(chinese || has(&text, "Jan"), "{text}");
            assert!(chinese || text.ends_with('1'), "{text}");
            assert!(text.contains('1'), "{text}");
        }
        let weekday = date(tables.string(22013), &first);
        assert!(chinese || has(&weekday, "Mon"), "{weekday}");
        assert!(!graph_month(&tables, 12).is_empty());
        assert!(build(&tables, 1030, &[Text("X")]).contains('X'));
        return;
    }
    // The shapes of the installed patterns, without quoting them.
    let first = day(2001, 1, 1, 0);
    let long = date(tables.string(22012), &first);
    assert!(long.starts_with("Jan") && long.ends_with(" 1"), "{long}");
    assert!(date(tables.string(22013), &first).starts_with("Mon"));
    let full = date(tables.string(22014), &first);
    assert!(full.starts_with("Jan 1") && full.ends_with(" 1"), "{full}");
    assert_eq!(graph_month(&tables, 12), "Dec");
    assert!(build(&tables, 1030, &[Text("X")]).contains('X'));
}

const NB: &str = "\u{a0}";

/// A French profile: "1 234,5", "12,50 $", "-12,50 $".
fn french() -> Profile {
    let marks = Marks::new(",", " ", 3);
    Profile::from_c(marks.clone(), marks, (0, 1), (0, 1, 1))
}

#[test]
fn a_french_profile_writes_its_own_marks_and_money_forms() {
    let p = french();
    let g = game();
    assert_eq!(p.number.group, NB, "a space separator is a no-break space");
    assert_eq!(
        integer_in(&p.number, 1234567, true),
        format!("1{NB}234{NB}567")
    );
    assert_eq!(integer_in(&p.number, -5, true), "-5");
    assert_eq!(integer_in(&p.number, 1234567, false), "1234567");
    assert_eq!(money_in(&p, &g, 74878, true), format!("74{NB}878{NB}$"));
    assert_eq!(money_in(&p, &g, 74878, false), format!("74878{NB}$"));
    assert_eq!(money_in(&p, &g, -74878, true), format!("-74{NB}878{NB}$"));
    assert_eq!(money_cents_in(&p, &g, 12.5, true), format!("12,50{NB}$"));
    assert_eq!(
        money_cents_in(&p, &g, -1234.5, true),
        format!("-1{NB}234,50{NB}$")
    );
    assert_eq!(money_cents_in(&p, &g, -0.001, true), format!("0,00{NB}$"));
    // The cents of a number that is not one are 0.
    assert_eq!(money_cents_in(&p, &g, f64::NAN, true), format!("0,00{NB}$"));
    assert_eq!(
        money_in(&p, &g, i64::MIN, true),
        "-9 223 372 036 854 775 808 $".replace(' ', NB)
    );
}

#[test]
fn the_us_profile_is_the_default_forms() {
    let p = Profile::us();
    assert_eq!(integer_in(&p.number, 1234567, true), "1,234,567");
    assert_eq!(money_in(&p, &game(), -1234, true), "($1,234)");
    assert_eq!(money_cents_in(&p, &game(), 12.5, true), "$12.50");
    // The C library's US form: the sign before the symbol.
    let marks = Marks::new(".", ",", 3);
    let host = Profile::from_c(marks.clone(), marks, (1, 0), (1, 0, 1));
    assert_eq!(money_in(&host, &game(), -1234, true), "-$1,234");
}

#[test]
fn a_group_size_of_0_means_no_grouping_and_other_sizes_work() {
    let m = |size| Marks::new(".", ",", size);
    assert_eq!(m(0).group("1234567"), "1234567");
    assert_eq!(m(2).group("1234567"), "1,23,45,67");
    assert_eq!(m(3).group(""), "");
    assert_eq!(m(3).group("12"), "12");
    assert_eq!(m(usize::MAX).group("1234567"), "1234567");
    assert_eq!(Marks::new(".", "", 3).group("1234"), "1234");
}

#[test]
fn unspecified_c_values_keep_the_us_forms() {
    let m = Marks::new(".", ",", 3);
    for bad in [127, -1, 3, 255, i32::MAX, i32::MIN] {
        let p = Profile::from_c(m.clone(), m.clone(), (bad, bad), (bad, bad, bad));
        assert_eq!(p, Profile::us(), "{bad}");
    }
    // A sign position out of range with a valid precedence is unspecified too.
    let p = Profile::from_c(m.clone(), m.clone(), (1, 0), (1, 0, 5));
    assert_eq!(money_in(&p, &game(), -3, true), "($3)");
}

#[test]
fn the_sixteen_windows_negative_forms() {
    let want = [
        "($1.1)", "-$1.1", "$-1.1", "$1.1-", "(1.1$)", "-1.1$", "1.1-$", "1.1$-", "-1.1 $",
        "-$ 1.1", "1.1 $-", "$ 1.1-", "$ -1.1", "1.1- $", "($ 1.1)", "(1.1 $)",
    ];
    for (code, want) in want.iter().enumerate() {
        let p = Profile::from_windows(Marks::new(".", ",", 3), Marks::new(".", ",", 3), 0, code);
        assert_eq!(p.amount("$", "1.1", true), want.replace(' ', NB), "{code}");
    }
    let positive = ["$1.1", "1.1$", "$ 1.1", "1.1 $"];
    for (code, want) in positive.iter().enumerate() {
        let p = Profile::from_windows(Marks::new(".", ",", 3), Marks::new(".", ",", 3), code, 0);
        assert_eq!(p.amount("$", "1.1", false), want.replace(' ', NB), "{code}");
    }
    // A code out of range is the US form.
    let p = Profile::from_windows(
        Marks::new(".", ",", 3),
        Marks::new(".", ",", 3),
        99,
        usize::MAX,
    );
    assert_eq!(p, Profile::us());
}

#[test]
fn english_dates_set_to_1_forces_the_us_forms() {
    assert_eq!(Profile::of_user(Some("1".as_ref())), Profile::us());
    // Any other value, or none, leaves the regional settings (US where the system has none).
    let system = locale::profile("")
        .map(Profile::in_code_page)
        .unwrap_or_else(Profile::us);
    for value in [
        None,
        Some(""),
        Some("0"),
        Some("-1"),
        Some("99999999999999999999"),
    ] {
        assert_eq!(
            Profile::of_user(value.map(|v| v.as_ref())),
            system,
            "{value:?}"
        );
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_locale_gives_its_own_marks_and_forms() {
    // The C locale specifies nothing: the US forms.
    assert_eq!(locale::profile("C"), Some(Profile::us()));
    assert_eq!(locale::profile("no_such_locale"), None);
    let Some(french) = locale::profile("fr_FR.UTF-8") else {
        eprintln!("skipped: the fr_FR.UTF-8 locale is not installed");
        return;
    };
    assert_eq!(french.number.decimal, ",");
    assert_eq!(
        french.number.group, NB,
        "glibc's narrow no-break space becomes U+00A0"
    );
    assert_eq!(french.number.size, 3);
    assert_eq!(
        money_cents_in(&french, &game(), 1234.5, true),
        format!("1{NB}234,50{NB}$")
    );
}

/// `localeconv` fills one buffer shared by every thread: parallel readers must not see each other's locale.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn locales_read_in_parallel_do_not_mix() {
    let Some(french) = locale::profile("fr_FR.UTF-8") else {
        return;
    };
    std::thread::scope(|s| {
        for t in 0..8 {
            let french = &french;
            s.spawn(move || {
                for _ in 0..2000 {
                    let (name, want) = if t % 2 == 0 {
                        ("fr_FR.UTF-8", french)
                    } else {
                        ("C", &Profile::us())
                    };
                    assert_eq!(&locale::profile(name).unwrap(), want, "{name}");
                }
            });
        }
    });
}

#[test]
fn a_mark_the_code_page_lacks_gives_the_us_marks() {
    // Arabic: the decimal mark U+066B and the group separator U+066C are not in Windows-1252.
    let arabic = Marks::new("\u{66b}", "\u{66c}", 3);
    let p = Profile::from_c(arabic.clone(), arabic, (1, 0), (1, 0, 1)).in_code_page();
    assert_eq!(p.number, Marks::new(".", ",", 3));
    assert_eq!(p.money, Marks::new(".", ",", 3));
    assert_eq!(p.amount("$", "1,234", true), "-$1,234");
    // One lacking character is enough: a group separator alone gives the US marks too.
    let half = Marks::new(".", "\u{66c}", 3);
    assert_eq!(
        Profile::from_c(half.clone(), half, (0, 1), (0, 1, 1))
            .in_code_page()
            .number,
        Marks::new(".", ",", 3)
    );
    // The French marks, the no-break space included, are kept.
    let french = Marks::new(",", " ", 3);
    let p = Profile::from_c(french.clone(), french.clone(), (0, 1), (0, 1, 1)).in_code_page();
    assert_eq!(p.number, french);
    assert_eq!(p.money, french);
}
