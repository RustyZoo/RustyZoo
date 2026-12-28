//! The addition after the last section: the frame, the version section and what a damaged one does.

use super::*;
use crate::money::Money;
use crate::zoo::Zoo;

/// A small zoo as the writer would make it, with its cash.
fn zoo() -> (Zoo, Money) {
    Zoo::parse_money(&crate::zoo::tests::file(106, 8, 8, &[], &[])).unwrap()
}

fn saved(profile: Profile) -> Vec<u8> {
    let (zoo, money) = zoo();
    zoo.save(&money, profile, &Extra::default()).unwrap()
}

/// The writer's bytes alone.
fn plain() -> Vec<u8> {
    let (zoo, money) = zoo();
    zoo.write(&money).unwrap()
}

/// A section as the frame writes it, from any check word.
fn section(tag: &[u8; 4], content: &[u8], check: u64) -> Vec<u8> {
    let mut out = tag.to_vec();
    out.extend((content.len() as u32).to_le_bytes());
    out.extend(check.to_le_bytes());
    out.extend(content);
    out
}

fn sum(content: &[u8]) -> u64 {
    let mut h = Fnv::default();
    h.put(content);
    h.finish()
}

fn good(tag: &[u8; 4], content: &[u8]) -> Vec<u8> {
    section(tag, content, sum(content))
}

fn frame(layout: u32, sections: &[Vec<u8>]) -> Vec<u8> {
    let mut out = [&MARK[..], &layout.to_le_bytes()].concat();
    sections.iter().for_each(|s| out.extend(s));
    out
}

fn vers(profile: &str, switches: &[&str]) -> Vec<u8> {
    Vers {
        profile: profile.into(),
        switches: switches.iter().map(|s| s.to_string()).collect(),
    }
    .encode()
}

/// The addition of the file read back.
fn back(bytes: &[u8]) -> Addition {
    Zoo::addition(bytes).unwrap()
}

#[test]
fn a_save_of_each_profile_gives_back_its_name_and_switches() {
    let names: Vec<_> = SWITCHES.iter().map(|s| s.name.to_string()).collect();
    let faithful = back(&saved(Profile::Faithful));
    let v = faithful.vers.unwrap();
    assert_eq!((v.profile.as_str(), v.switches), ("faithful", Vec::new()));
    assert!(faithful.notes.is_empty());
    let enhanced = back(&saved(Profile::Enhanced));
    let v = enhanced.vers.unwrap();
    assert_eq!((v.profile.as_str(), v.switches), ("enhanced", names));
    assert!(enhanced.notes.is_empty());
}

#[test]
fn the_bytes_before_the_mark_are_those_of_the_writer() {
    let (base, file) = (plain(), saved(Profile::Enhanced));
    assert_eq!(&file[..base.len()], &base[..]);
    assert_eq!(&file[base.len()..base.len() + 8], b"RustyZoo");
    assert_eq!(file[base.len() + 8..base.len() + 12], 1u32.to_le_bytes());
    // The zoo is the same one with or without the addition.
    assert_eq!(Zoo::parse(&file).unwrap(), Zoo::parse(&base).unwrap());
}

#[test]
fn the_same_zoo_twice_gives_the_same_bytes() {
    for p in [Profile::Faithful, Profile::Enhanced] {
        assert_eq!(saved(p), saved(p));
    }
    assert_ne!(saved(Profile::Faithful), saved(Profile::Enhanced));
}

/// The zoos read from `bytes` and from the plain file are the same one, whatever follows.
fn loads_the_same(bytes: &[u8], what: &str) {
    let want = Zoo::parse_money(&plain()).unwrap();
    assert!(Zoo::parse_money(bytes).unwrap() == want, "{what}");
}

#[test]
fn a_file_cut_at_every_offset_of_the_addition_loads_the_same_zoo() {
    let file = saved(Profile::Enhanced);
    let start = plain().len();
    for cut in start..=file.len() {
        loads_the_same(&file[..cut], &format!("cut at {cut}"));
        let read = Zoo::addition(&file[..cut]).unwrap();
        // A whole file keeps its section; a file cut anywhere before its end does not.
        assert_eq!(read.vers.is_some(), cut == file.len(), "cut at {cut}");
    }
}

#[test]
fn a_file_with_each_byte_of_the_addition_changed_loads_the_same_zoo() {
    let file = saved(Profile::Enhanced);
    let want = Vers::of(Profile::Enhanced);
    for at in plain().len()..file.len() {
        for flip in [0xff, 0x01, 0x80] {
            let mut bytes = file.clone();
            bytes[at] ^= flip;
            loads_the_same(&bytes, &format!("byte {at} ^ {flip:#x}"));
            let read = Zoo::addition(&bytes).unwrap();
            // A change in the mark or the layout drops the whole addition; one in the section
            // drops it or leaves a content that still decodes and passes its check word.
            assert!(
                read.vers.is_none() || read.vers.as_ref() == Some(&want),
                "byte {at}"
            );
            assert!(read.vers.is_some() || !read.notes.is_empty(), "byte {at}");
        }
    }
}

#[test]
fn an_unknown_tag_is_skipped_and_the_next_section_read() {
    let tail = frame(
        1,
        &[
            good(b"ZZZZ", b"later"),
            good(b"VERS", &vers("enhanced", &["a"])),
        ],
    );
    let read = super::read(&tail);
    assert_eq!(read.vers.unwrap().switches, ["a"]);
    assert_eq!(read.notes.len(), 1);
    // The same through a whole file.
    let bytes = [plain(), tail].concat();
    assert_eq!(back(&bytes).vers.unwrap().profile, "enhanced");
    loads_the_same(&bytes, "unknown tag");
}

#[test]
fn a_tag_seen_before_is_skipped() {
    let tail = frame(
        1,
        &[
            good(b"VERS", &vers("faithful", &[])),
            good(b"VERS", &vers("enhanced", &[])),
        ],
    );
    let read = super::read(&tail);
    assert_eq!(read.vers.unwrap().profile, "faithful");
    assert!(read.notes.is_empty());
}

#[test]
fn a_foreign_tail_and_a_later_layout_are_ignored() {
    for tail in [
        b"x".to_vec(),
        b"RustyZo".to_vec(),
        b"rustyzoo\x01\0\0\0".to_vec(),
        vec![0xff; 1000],
        frame(2, &[good(b"VERS", &vers("enhanced", &[]))]),
        frame(0, &[good(b"VERS", &vers("enhanced", &[]))]),
        frame(u32::MAX, &[]),
        MARK.to_vec(),
        [&MARK[..], &[1, 0, 0]].concat(),
    ] {
        let read = super::read(&tail);
        assert_eq!(read.vers, None, "{tail:?}");
        assert_eq!(read.notes.len(), 1, "{tail:?}");
        let bytes = [plain(), tail.clone()].concat();
        loads_the_same(&bytes, &format!("{tail:?}"));
    }
}

#[test]
fn no_byte_after_the_zoo_is_no_addition_and_no_line() {
    assert_eq!(super::read(&[]), Addition::default());
    assert_eq!(back(&plain()), Addition::default());
    // A frame with no section is a frame: nothing to read, nothing to say.
    assert_eq!(super::read(&frame(1, &[])), Addition::default());
}

#[test]
fn a_section_that_fails_its_check_or_does_not_decode_is_dropped() {
    let content = vers("enhanced", &["a"]);
    let mut longer = content.clone();
    longer.push(0);
    let mut count = vers("enhanced", &[]);
    let at = count.len() - 4;
    count[at..].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut text = content.clone();
    text[4] = 0xff; // the profile is not UTF-8
    let mut long_text = content.clone();
    long_text[..4].copy_from_slice(&5000u32.to_le_bytes());
    for (what, section) in [
        ("check", section(b"VERS", &content, sum(&content) ^ 1)),
        ("trailing byte", good(b"VERS", &longer)),
        ("count", good(b"VERS", &count)),
        ("text", good(b"VERS", &text)),
        ("long text", good(b"VERS", &long_text)),
        ("empty", good(b"VERS", b"")),
    ] {
        let read = super::read(&frame(1, &[section, good(b"ZZZZ", b"")]));
        assert_eq!(read.vers, None, "{what}");
        assert_eq!(
            read.notes.len(),
            2,
            "{what}: the section and the unknown tag after it"
        );
    }
}

#[test]
fn a_length_past_the_end_stops_the_walk() {
    let mut cut = good(b"VERS", &vers("enhanced", &[]));
    cut[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    let read = super::read(&frame(1, &[cut]));
    assert_eq!((read.vers, read.notes.len()), (None, 1));
    // Fewer than a head left.
    let read = super::read(&frame(1, &[good(b"ZZZZ", b""), b"VERS".to_vec()]));
    assert_eq!(read.notes.len(), 2);
}

#[test]
fn a_file_over_the_size_the_reader_accepts_is_left_without_the_addition() {
    let vers = Vers::of(Profile::Enhanced);
    let big = vec![0; MAX_SIZE];
    assert_eq!(add(big.clone(), &vers, &Extra::default()), big);
    let room = MAX_SIZE - super::add(Vec::new(), &vers, &Extra::default()).len();
    let fits = vec![0; room];
    assert_eq!(add(fits, &vers, &Extra::default()).len(), MAX_SIZE);
    assert_eq!(add(vec![0; room + 1], &vers, &Extra::default()).len(), room + 1);
}

#[test]
fn a_version_section_over_its_bound_is_not_written() {
    let long = Vers {
        profile: "enhanced".into(),
        switches: vec!["x".repeat(8); 40_000],
    };
    assert!(long.encode().len() > MAX_SMALL);
    let file = add(vec![1, 2, 3], &long, &Extra::default());
    assert_eq!(file, [&[1, 2, 3][..], &frame(1, &[])].concat());
}

#[test]
fn a_big_file_of_tiny_sections_is_walked_in_a_fixed_number_of_steps_and_notes() {
    // Different tags, then one tag again and again: the walk stops at the same place.
    let tag = |n: u32| (n.to_le_bytes(), n);
    for distinct in [true, false] {
        let mut tail = frame(1, &[]);
        let count = (MAX_SIZE - tail.len()) / HEAD / 16;
        for n in 0..count as u32 {
            tail.extend(good(&tag(if distinct { n } else { 7 }).0, b""));
        }
        let read = super::read(&tail);
        assert_eq!(read.vers, None);
        assert!(read.notes.len() <= MAX_SECTIONS + 1, "{}", read.notes.len());
        assert!(read.notes.last().unwrap().contains("over 64 sections"));
    }
}

#[test]
fn a_vers_after_the_last_section_the_reader_walks_is_not_read() {
    let mut sections: Vec<_> = (0..MAX_SECTIONS as u32)
        .map(|n| good(&n.to_le_bytes(), b""))
        .collect();
    sections.push(good(b"VERS", &vers("enhanced", &[])));
    assert_eq!(super::read(&frame(1, &sections)).vers, None);
    sections.remove(0);
    assert!(super::read(&frame(1, &sections)).vers.is_some());
}
