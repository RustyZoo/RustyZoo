//! Archives written in streaming mode (flag bit 3, sizes of 0 in the local headers), as a Mac's
//! Finder writes them: the archives of mods are read, those of the game folder are refused.

use super::player_mods::{game, open};
use super::*;
use crate::fixtures::streaming_zip;

const OTHER: &str = "animals/other.ai";

fn members() -> [(&'static str, &'static str); 2] {
    [(TEST_AI, "stored member"), (OTHER, "a deflated member")]
}

const TEST_AI: &str = "animals/test.ai";

/// `zip` with the sizes at `field` (20: compressed, 24: uncompressed) of the central record of
/// the member `n` set to `value`.
fn lying(n: usize, field: usize, value: u32) -> Vec<u8> {
    let mut zip = streaming_zip(&members());
    let at = find_all(&zip, b"PK\x01\x02")[n] + field;
    zip[at..at + 4].copy_from_slice(&value.to_le_bytes());
    zip
}

#[test]
fn a_streaming_archive_of_a_mod_is_read_with_the_sizes_of_the_central_directory() {
    let (install, mods) = game("st-mod");
    mods.write("a.zip", &streaming_zip(&members()));
    let vfs = open(&install, &mods, "");
    assert!(vfs.warnings().is_empty(), "{:?}", vfs.warnings());
    assert_eq!(text(&vfs, TEST_AI), "stored member");
    assert_eq!(text(&vfs, OTHER), "a deflated member");
    assert_eq!(check_archive(&mods.0.join("a.zip")), Ok(()));
    assert!(is_streamed(&mods.0.join("a.zip")));
    mods.archive("b.zip", &members());
    assert!(!is_streamed(&mods.0.join("b.zip")));
}

#[test]
fn a_streaming_archive_inside_a_mod_folder_is_read() {
    let (install, mods) = game("st-folder");
    mods.write("Tubs/in.ztd", &streaming_zip(&members()));
    let vfs = open(&install, &mods, "");
    assert_eq!(text(&vfs, TEST_AI), "stored member");
    assert_eq!(text(&vfs, OTHER), "a deflated member");
}

#[test]
fn a_streaming_archive_of_the_game_folder_is_still_refused() {
    let (install, _) = game("st-game");
    install.write("dlupdate/zzz.ztd", &streaming_zip(&members()));
    let vfs = Vfs::open(&install.0).unwrap();
    for name in [TEST_AI, OTHER] {
        let why = vfs.read(name).unwrap_err().to_string();
        assert!(why.contains("its local header declares size 0"), "{why}");
        assert!(why.contains("streaming mode"), "{why}");
    }
}

#[test]
fn a_streaming_member_with_sizes_that_lie_is_damaged_and_skipped() {
    // The game holds `C` for the stored member: a damaged copy lets it show.
    for (what, zip, name) in [
        ("stored, size too big", lying(0, 24, 99), TEST_AI),
        ("stored, size too small", lying(0, 24, 3), TEST_AI),
        ("stored, packed size too big", lying(0, 20, 99), TEST_AI),
        ("deflated, size too big", lying(1, 24, 999), OTHER),
        ("deflated, size too small", lying(1, 24, 3), OTHER),
        ("deflated, packed size too big", lying(1, 20, 9999), OTHER),
        ("deflated, packed size too small", lying(1, 20, 4), OTHER),
        ("deflated, packed size 0", lying(1, 20, 0), OTHER),
        ("stored, size 0 is not indexed", lying(0, 24, 0), TEST_AI),
    ] {
        let (install, mods) = game("st-lie");
        install.archive("dlupdate/zzz.ztd", &[(OTHER, "D")]);
        mods.write("a.zip", &zip);
        let vfs = open(&install, &mods, "");
        let copy = if name == TEST_AI { "C" } else { "D" };
        assert_eq!(text(&vfs, name), copy, "{what}");
        // The other member is not touched.
        let fine = if name == TEST_AI { OTHER } else { TEST_AI };
        assert!(vfs.read(fine).is_ok(), "{what}");
    }
}

#[test]
fn a_streaming_member_that_no_other_copy_backs_says_why() {
    let (install, mods) = game("st-why");
    mods.write("a.zip", &lying(1, 24, 999));
    let why = open(&install, &mods, "").read(OTHER).unwrap_err();
    assert!(why.to_string().contains("shorter"), "{why}");
    mods.write("a.zip", &lying(1, 24, u32::MAX));
    let why = open(&install, &mods, "").read(OTHER).unwrap_err();
    assert!(why.to_string().contains("byte limit"), "{why}");
}

#[test]
fn a_streaming_archive_cut_short_is_left_out_with_a_warning() {
    let (install, mods) = game("st-cut");
    let zip = streaming_zip(&members());
    mods.write("a.zip", &zip[..zip.len() - 10]);
    let mut warnings = Vec::new();
    let list = crate::mods::list(&mods.0, &crate::mods::parse(""), &mut warnings);
    let vfs = Vfs::open_with(&install.0, &crate::mods::enabled(&list)).unwrap();
    assert!(vfs.mods().is_empty());
    assert!(vfs.warnings().iter().any(|w| w.contains("mod a.zip")));
    assert_eq!(text(&vfs, TEST_AI), "D");
}
