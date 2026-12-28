use std::io::Write;
use std::path::PathBuf;

use rustyzoo::profile::Profile;
use rustyzoo::userdir;

use super::*;
use crate::launcher::tests::drawn;
use crate::launcher::{
    PLACES, Shown, contrast, focus, height, hit, page_hit, picture_size, spots, tests_state, trial,
};

/// A folder for the mods, one for the settings and one for what is picked, removed on drop.
struct Dirs(PathBuf);

impl Dirs {
    fn new(name: &str) -> Dirs {
        let dir =
            std::env::temp_dir().join(format!("rustyzoo-modpage-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("user")).unwrap();
        std::fs::create_dir_all(dir.join("picked")).unwrap();
        Dirs(dir)
    }

    fn mods(&self) -> PathBuf {
        self.0.join("Mods")
    }

    fn user(&self) -> PathBuf {
        self.0.join("user")
    }

    /// A valid archive in the mods folder.
    fn archive(&self, name: &str) {
        std::fs::create_dir_all(self.mods()).unwrap();
        std::fs::write(self.mods().join(name), zip_of(&[("animals/a.ai", b"x")])).unwrap();
    }

    /// A file that is no archive in the mods folder.
    fn broken(&self, name: &str) {
        std::fs::create_dir_all(self.mods()).unwrap();
        std::fs::write(self.mods().join(name), b"just text").unwrap();
    }

    /// A file made to be picked.
    fn picked(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join("picked").join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn page(&self) -> Page {
        Page::open(Some(self.mods()), Some(self.user()))
    }

    /// What the game would read: the mods of the folder with the saved list.
    fn read(&self) -> Vec<(String, bool)> {
        let saved = mods::read(&self.user());
        let list = mods::list(&self.mods(), &saved, &mut Vec::new());
        list.into_iter().map(|m| (m.name, m.on)).collect()
    }
}

impl Drop for Dirs {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, content) in entries {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn names(page: &Page) -> Vec<(&str, bool)> {
    let lines = page.lines.iter();
    lines.map(|l| (l.m.name.as_str(), l.m.on)).collect()
}

/// A page with the mods `a.ztd`, `B.zip` and `c.ztd` and what the game reads from its list.
fn three(dirs: &Dirs) -> Page {
    for name in ["a.ztd", "B.zip", "c.ztd"] {
        dirs.archive(name);
    }
    dirs.page()
}

#[test]
fn what_the_page_writes_is_what_the_game_reads_back() {
    let dirs = Dirs::new("list");
    let mut page = three(&dirs);
    assert_eq!(
        names(&page),
        [("B.zip", true), ("a.ztd", true), ("c.ztd", true)]
    );
    // Off, then up, then down: each change is on disk at once, as the game reads it.
    page.change(ModHit::On(1));
    assert_eq!(
        dirs.read(),
        [
            ("B.zip".to_string(), true),
            ("a.ztd".into(), false),
            ("c.ztd".into(), true)
        ]
    );
    page.change(ModHit::Up(2));
    assert_eq!(
        names(&page),
        [("B.zip", true), ("c.ztd", true), ("a.ztd", false)]
    );
    assert_eq!(
        dirs.read().iter().map(|m| m.0.as_str()).collect::<Vec<_>>(),
        ["B.zip", "c.ztd", "a.ztd"]
    );
    page.change(ModHit::Down(0));
    assert_eq!(
        names(&page),
        [("c.ztd", true), ("B.zip", true), ("a.ztd", false)]
    );
    assert_eq!(
        dirs.read(),
        names(&page)
            .iter()
            .map(|(n, on)| (n.to_string(), *on))
            .collect::<Vec<_>>()
    );
    // Opened again, the page shows the same.
    assert_eq!(names(&dirs.page()), names(&page));
    // The first cannot go up and the last cannot go down; a row that is not there does nothing.
    let before = dirs.read();
    for hit in [
        ModHit::Up(0),
        ModHit::Down(2),
        ModHit::Up(usize::MAX),
        ModHit::Down(usize::MAX),
        ModHit::On(usize::MAX),
        ModHit::On(3),
        ModHit::Remove(usize::MAX),
        ModHit::Yes,
        ModHit::No,
    ] {
        page.change(hit);
    }
    assert_eq!(dirs.read(), before);
    assert!(page.ask.is_none());
    // A change that cannot be kept is said, and the page goes on.
    let mut lost = Page::open(Some(dirs.mods()), None);
    lost.change(ModHit::On(0));
    assert!(matches!(lost.said, Some((_, _, true, _))));
}

#[test]
fn the_list_is_read_again_in_the_order_of_the_saved_choice_with_the_gone_ones_kept() {
    let dirs = Dirs::new("gone");
    mods::write(&dirs.user(), &[]).unwrap();
    userdir::save(&dirs.user(), "RustyZoo", mods::KEY, "-gone.ztd|-c.ztd").unwrap();
    let page = three(&dirs);
    assert_eq!(
        names(&page),
        [("c.ztd", false), ("B.zip", true), ("a.ztd", true)]
    );
}

#[test]
fn a_file_added_is_copied_in_and_the_page_shows_it() {
    let dirs = Dirs::new("add");
    let mut page = dirs.page();
    assert!(page.lines.is_empty());
    let one = dirs.picked("Zebras.ztd", &zip_of(&[("a.ai", b"1")]));
    let wrapped = dirs.picked(
        "Big Pack.zip",
        &zip_of(&[("dlupdate/x.ztd", b"1"), ("lang0.dll", b"2")]),
    );
    let folder = dirs.0.join("picked").join("Tanks");
    std::fs::create_dir_all(folder.join("animals")).unwrap();
    std::fs::write(folder.join("animals").join("t.ai"), b"1").unwrap();
    for path in [&one, &wrapped, &folder] {
        page.dropped(path.to_str().unwrap());
    }
    // One per frame, and the page says what it is adding meanwhile.
    assert!(page.tick());
    assert_eq!(names(&page), [("Zebras.ztd", true)]);
    assert!(page.line(false, &Fonts::new().note).0.len() > 5);
    assert!(page.tick());
    assert!(!page.tick());
    assert_eq!(
        names(&page),
        [("Big Pack", true), ("Tanks", true), ("Zebras.ztd", true)]
    );
    assert!(dirs.mods().join("Big Pack").join("x.ztd").is_file());
    assert!(page.lines.iter().all(|l| l.problem.is_none()));
    // The originals are as they were.
    assert!(one.is_file() && wrapped.is_file() && folder.is_dir());
    // The page opened again lists the same.
    assert_eq!(names(&dirs.page()), names(&page));
}

#[test]
fn a_name_that_is_taken_is_asked_about_and_replaced_only_on_yes() {
    let dirs = Dirs::new("taken");
    dirs.archive("Zebras.ztd");
    let mut page = dirs.page();
    let new = dirs.picked("Zebras.ztd", &zip_of(&[("a.ai", b"new content")]));
    page.dropped(new.to_str().unwrap());
    // Another one waits behind the question.
    let other = dirs.picked("Lions.ztd", &zip_of(&[("a.ai", b"1")]));
    page.dropped(other.to_str().unwrap());
    assert!(!page.tick());
    assert!(matches!(&page.ask, Some(Ask::Replace(_, name)) if name == "Zebras.ztd"));
    assert!(!page.tick(), "nothing goes on while the question waits");
    assert_eq!(page.places(2, 0).len(), 3);
    let before = std::fs::read(dirs.mods().join("Zebras.ztd")).unwrap();
    // No: nothing changes, and the next file is added.
    page.change(ModHit::No);
    assert_eq!(
        std::fs::read(dirs.mods().join("Zebras.ztd")).unwrap(),
        before
    );
    assert!(!page.tick());
    assert_eq!(names(&page), [("Lions.ztd", true), ("Zebras.ztd", true)]);
    // Yes: replaced, and the file picked is as it was.
    page.dropped(new.to_str().unwrap());
    page.tick();
    page.change(ModHit::Yes);
    assert_eq!(
        std::fs::read(dirs.mods().join("Zebras.ztd")).unwrap(),
        std::fs::read(&new).unwrap()
    );
    assert!(new.is_file());
    assert!(matches!(page.said, Some((tr, _, false, _)) if *tr == text::MOD_REPLACED));
    // Back on the page cancels the question before it leaves the page.
    page.dropped(new.to_str().unwrap());
    page.tick();
    assert!(page.cancel() && !page.cancel());
}

#[test]
fn what_cannot_be_added_is_said_and_a_bad_archive_is_a_line_that_says_so() {
    let dirs = Dirs::new("bad");
    let mut page = dirs.page();
    let said = |page: &Page| page.said.as_ref().map(|s| (s.0 == &text::NOT_A_MOD, s.2));
    page.dropped(dirs.picked("notes.txt", b"x").to_str().unwrap());
    page.tick();
    assert_eq!(said(&page), Some((true, true)));
    let evil = dirs.picked(
        "Evil.zip",
        &zip_of(&[("a.ztd", b"1"), ("../evil.ztd", b"2")]),
    );
    page.dropped(evil.to_str().unwrap());
    page.tick();
    assert!(matches!(&page.said, Some((tr, _, true, _)) if **tr == text::MOD_UNSAFE));
    assert!(page.lines.is_empty());
    assert!(!dirs.0.join("evil.ztd").exists());
    // A missing file: a warning and a line, no panic.
    page.dropped(dirs.0.join("picked").join("gone.ztd").to_str().unwrap());
    page.tick();
    assert!(matches!(&page.said, Some((tr, _, true, _)) if **tr == text::MOD_NOT_ADDED));
    // A file that is no archive is refused with the words for a damaged one, and nothing is copied.
    page.dropped(dirs.picked("Old Lions.ztd", b"just text").to_str().unwrap());
    page.tick();
    assert!(matches!(&page.said, Some((tr, _, true, _)) if **tr == text::MOD_DAMAGED));
    assert!(!dirs.mods().join("Old Lions.ztd").exists());
    // One that is in the folder already stays listed, and its line says so.
    dirs.broken("Old Lions.ztd");
    dirs.archive("Good.ztd");
    page.reload();
    let problems: Vec<_> = page.lines.iter().map(|l| (l.name(), l.problem)).collect();
    assert_eq!(
        problems,
        [("Good", None), ("Old Lions", Some(Problem::NotZip))]
    );
    // No folder for the mods: said, and the queue is dropped.
    let mut none = Page::open(None, None);
    none.dropped("x.ztd");
    none.dropped("y.ztd");
    none.tick();
    assert!(
        none.queue.is_empty()
            && matches!(&none.said, Some((tr, _, true, _)) if **tr == text::NO_MODS_FOLDER)
    );
}

#[test]
fn a_mod_is_removed_after_a_question_and_only_from_the_mods_folder() {
    let dirs = Dirs::new("remove");
    let mut page = three(&dirs);
    let outside = dirs.picked("outside.ztd", b"keep");
    page.change(ModHit::On(0));
    page.change(ModHit::Remove(0));
    // Asked once, and nothing is deleted before the answer.
    assert!(matches!(&page.ask, Some(Ask::Remove(name, shown)) if name == "B.zip" && shown == "B"));
    assert!(dirs.mods().join("B.zip").is_file());
    page.change(ModHit::No);
    assert!(dirs.mods().join("B.zip").is_file() && page.ask.is_none());
    page.change(ModHit::Remove(0));
    page.change(ModHit::Yes);
    assert!(!dirs.mods().join("B.zip").exists());
    assert!(outside.is_file());
    assert_eq!(names(&page), [("a.ztd", true), ("c.ztd", true)]);
    // Its entry left the saved list too: a mod of the same name starts as a new one.
    assert!(mods::read(&dirs.user()).iter().all(|e| e.name != "B.zip"));
    assert!(matches!(&page.said, Some((tr, d, false, _)) if **tr == text::MOD_REMOVED && d == "B"));
    dirs.archive("B.zip");
    assert_eq!(
        names(&dirs.page()),
        [("a.ztd", true), ("c.ztd", true), ("B.zip", true)]
    );
}

#[test]
fn an_empty_page_and_a_long_page_have_places_that_do_not_overlap_and_are_all_reached() {
    let dirs = Dirs::new("long");
    let empty = dirs.page();
    assert_eq!(empty.places(2, 0).len(), 3, "Add, Open and Back");
    for i in 0..60 {
        dirs.archive(&format!("mod{i:02}.ztd"));
    }
    let mut page = dirs.page();
    for n in 0..=2 {
        for extra in [0, trial::ROW] {
            let places = page.places(n, extra);
            let rows = page.shown(n, extra);
            assert!(!rows.is_empty() && rows.len() < 60, "{n} {extra}");
            assert_eq!(places.len(), 3 + 4 * rows.len());
            let end = height(n, extra) - 50;
            for (i, &(hit, [l, t, r, b])) in places.iter().enumerate() {
                assert_eq!(page.hit((l + r) / 2, (t + b) / 2, n, extra), Some(hit));
                assert!(l >= 24 && r <= W - 24, "{hit:?} {n} {extra}");
                assert!(hit == Hit::Back || b < end, "{hit:?} {n} {extra}");
                for &(other, [ol, ot, or, ob]) in &places[i + 1..] {
                    assert!(r < ol || or < l || b < ot || ob < t, "{hit:?} {other:?}");
                }
            }
            for (x, y) in [(-1, -1), (i32::MAX, i32::MIN), (0, 0)] {
                assert_eq!(page.hit(x, y, n, extra), None);
            }
            // The D-pad reaches every place.
            let mut seen = vec![Hit::Back];
            let mut at = 0;
            while let Some(&from) = seen.get(at) {
                for dir in [
                    focus::Dir::Up,
                    focus::Dir::Down,
                    focus::Dir::Left,
                    focus::Dir::Right,
                ] {
                    let to = focus::step(&places, from, dir).unwrap_or(from);
                    if !seen.contains(&to) {
                        seen.push(to);
                    }
                }
                at += 1;
            }
            assert_eq!(seen.len(), places.len(), "{n} {extra}");
        }
    }
    // The wheel and the finger scroll, and stop at both ends.
    let (n, extra) = (2, 0);
    let rows = page.shown(n, extra).len();
    page.scroll(5, n, extra);
    assert_eq!(page.shown(n, extra), 5..5 + rows);
    page.scroll(i32::MAX, n, extra);
    assert_eq!(page.shown(n, extra), 60 - rows..60);
    page.scroll(i32::MIN, n, extra);
    assert_eq!(page.shown(n, extra), 0..rows);
    // A step of the focus past the last row shown scrolls by one row.
    let places = page.places(n, extra);
    let last = Hit::Mod(ModHit::Remove(rows - 1));
    assert_eq!(
        page.roll(last, focus::Dir::Down, &places),
        Some(Hit::Mod(ModHit::Remove(rows)))
    );
    assert_eq!(page.shown(n, extra), 1..rows + 1);
    let first = Hit::Mod(ModHit::On(1));
    let places = page.places(n, extra);
    assert_eq!(
        page.roll(first, focus::Dir::Up, &places),
        Some(Hit::Mod(ModHit::On(0)))
    );
    assert_eq!(page.shown(n, extra), 0..rows);
    // Not at the ends, and not for what is no row.
    assert_eq!(
        page.roll(first, focus::Dir::Down, &page.places(n, extra)),
        None
    );
    assert_eq!(page.roll(Hit::Back, focus::Dir::Down, &places), None);
    page.scroll(i32::MAX, n, extra);
    let places = page.places(n, extra);
    assert_eq!(
        page.roll(Hit::Mod(ModHit::Remove(59)), focus::Dir::Down, &places),
        None
    );
}

#[test]
fn a_page_is_drawn_with_its_rows_its_question_and_its_broken_mod() {
    let dirs = Dirs::new("draw");
    let mut fonts = Fonts::new();
    let mut state = tests_state(true, [true, true]);
    dirs.archive("a.ztd");
    dirs.page();
    for french in [false, true] {
        state.french = french;
        state.mods = Some(Page::open(None, None));
        let empty = drawn(&mut fonts, &state).pixels;
        state.mods = Some(dirs.page());
        let listed = drawn(&mut fonts, &state).pixels;
        dirs.broken("Old.ztd");
        state.mods = Some(dirs.page());
        let broken = drawn(&mut fonts, &state).pixels;
        std::fs::remove_file(dirs.mods().join("Old.ztd")).unwrap();
        let mut page = dirs.page();
        page.change(ModHit::Remove(0));
        state.mods = Some(page);
        let asked = drawn(&mut fonts, &state).pixels;
        assert!(
            empty != listed && listed != broken && listed != asked,
            "{french}"
        );
    }
    // Every place of the page can be focused and clicked from the launcher.
    state.mods = Some(dirs.page());
    let all = spots(&state, &state.asked(), state.extra());
    assert!(all.iter().any(|s| s.0 == Hit::Back) && !all.iter().any(|s| s.0 == Hit::Play));
    for (hit, [l, t, ..]) in all {
        assert_eq!(page_hit(&state, l + 1, t + 1, state.extra()), Some(hit));
    }
}

#[test]
fn the_mods_button_is_on_the_first_page_in_the_row_of_the_game_version() {
    for n in 0..=2 {
        for extra in [0, trial::ROW] {
            let shown = Shown::new((0..n).collect(), true, extra != 0, true);
            let [l, t, r, b] = place(Hit::Mods, n, extra);
            assert_eq!(
                hit((l + r) / 2, (t + b) / 2, &shown, extra),
                Some(Hit::Mods)
            );
            assert!(b < height(n, extra) - 50 && r < W - 20);
            // Level with the two choices of the game version, and over nothing that is shown.
            let [_, et, _, eb] = place(Hit::Edition(Profile::Faithful), n, extra);
            assert!(((t + b) / 2 - (et + eb) / 2).abs() <= 2);
            for &(other, _) in PLACES.iter().filter(|p| p.0 != Hit::Mods) {
                let [ol, ot, or, ob] = place(other, n, extra);
                let apart = r < ol || or < l || b < ot || ob < t;
                assert!(apart || !shown.shows(other, extra), "{other:?} {n} {extra}");
            }
            assert_eq!(hit(i32::MIN, i32::MAX, &shown, extra), None);
        }
    }
    assert!(crate::launcher::press::is_button(Hit::Mods));
    assert!(crate::launcher::press::is_button(Hit::Mod(ModHit::Remove(
        0
    ))));
    assert!(!crate::launcher::press::is_button(Hit::Mod(ModHit::On(0))));
    // It is drawn in both languages.
    let mut fonts = Fonts::new();
    let mut state = tests_state(true, [true, true]);
    for french in [false, true] {
        state.french = french;
        let at = place(Hit::Mods, 2, 0);
        let fb = drawn(&mut fonts, &state);
        assert!(crate::launcher::colours(&fb, at) > 4, "{french}");
    }
}

#[test]
fn the_address_of_the_folder_is_a_file_address_with_every_odd_byte_escaped() {
    assert_eq!(
        file_url(Path::new("/home/a b/Mods")),
        "file:///home/a%20b/Mods"
    );
    assert_eq!(
        file_url(Path::new("C:\\Users\\Zoë\\Mods")),
        "file:///C:/Users/Zo%C3%AB/Mods"
    );
    assert_eq!(file_url(Path::new("/a#b?c%d")), "file:///a%23b%3Fc%25d");
    assert_eq!(file_url(Path::new("")), "file:///");
}

#[test]
fn every_label_fits_in_both_languages_at_every_scale() {
    let h = height(2, 0);
    let long = "A mod with a very very long name that goes on and on and on and on forever.ztd";
    let page = Page::open(None, None);
    for pixels in [480, 600, 720, 960, 1200, 1440, 1920, 3840] {
        let (pw, ph) = picture_size(pixels, h);
        let fb = Framebuffer::new(pw, ph);
        let mut fonts = Fonts::new();
        let room = |launcher: i32| launcher * pw as i32 / W;
        for fr in [false, true] {
            let say = |tr: &Tr| to_cp1252(tr.get(fr));
            let back = place(Hit::Quit, 2, 0);
            for (tr, pixels_of) in [
                (&text::ADD_MOD, 136 - 8),
                (&text::OPEN_FOLDER, 136 - 8),
                (&text::REMOVE, REMOVE[1] - REMOVE[0] - 8),
                (&text::READ_ME, READ[1] - READ[0] - 8),
                (&text::REPLACE, 100 - 8),
                (&text::CANCEL, 100 - 8),
                (&text::BACK, back[2] - back[0] - 8),
                (
                    &text::MODS,
                    place(Hit::Mods, 2, 0)[2] - place(Hit::Mods, 2, 0)[0] - 8,
                ),
                (&text::MODS, W - 48),
            ] {
                let width = fonts.bold.at(&fb).width(&say(tr));
                assert!(width <= room(pixels_of), "{} {pixels}", tr.get(fr));
            }
            let note_room = room(W - 48);
            for tr in [
                &text::MODS_NOTE,
                &text::NOT_A_MOD,
                &text::MOD_NAME,
                &text::MOD_UNSAFE,
                &text::MOD_TOO_BIG,
                &text::MOD_NO_MOD,
                &text::MOD_DAMAGED,
                &text::NO_MODS_FOLDER,
                &text::FOLDER_NOT_OPENED,
                &text::NOT_KEPT,
            ] {
                let width = fonts.note.at(&fb).width(&say(tr));
                assert!(width <= note_room, "{} {pixels}", tr.get(fr));
            }
            // The notes under a question, centred in the list.
            for tr in [&text::ASK_REMOVE_NOTE, &text::ASK_REPLACE_NOTE] {
                let width = fonts.note.at(&fb).width(&say(tr));
                assert!(width <= room(W - 48 - 12), "{} {pixels}", tr.get(fr));
            }
            // Why a mod cannot be used keeps room for a name.
            for problem in [Problem::NotZip, Problem::Unreadable] {
                let width = fonts.note.at(&fb).width(&say(problem.words()));
                assert!(width <= room(120), "{} {pixels}", problem.words().get(fr));
            }
            // The lines at the bottom, right of the Back button.
            let width = fonts.body.at(&fb).width(&say(&text::SAVED_AT_ONCE));
            assert!(width <= room(W - 24 - 140), "{fr} {pixels}");
            let width = fonts.note.at(&fb).width(&say(&text::MODS_RESTART));
            assert!(width <= room(W - 24 - 140), "{fr} {pixels}");
            // The empty page, in the list, left of its end.
            for tr in [
                &text::MODS_EMPTY_1,
                &text::MODS_EMPTY_2,
                &text::MODS_EMPTY_IOS,
            ] {
                let width = fonts.body.at(&fb).width(&say(tr));
                assert!(width <= room(W - 48 - 16), "{} {pixels}", tr.get(fr));
            }
            // The lines that carry a name or a reason of the system, however long, cut by the
            // page itself.
            let mut said = Page::open(None, None);
            for tr in [
                &text::MOD_ADDING,
                &text::MOD_ADDED,
                &text::MOD_ADDED_1,
                &text::MOD_ADDED_N,
                &text::MOD_REPLACED,
                &text::MOD_REMOVED,
                &text::MOD_NOT_ADDED,
                &text::MOD_NOT_REMOVED,
            ] {
                said.said = Some((tr, long.repeat(2), true, 12345));
                let (line, _) = said.line(fr, &fonts.note);
                let width = fonts.note.at(&fb).width(&line);
                assert!(
                    width <= room(W - 48),
                    "{} {pixels} {width} {}",
                    tr.get(fr),
                    room(W - 48)
                );
            }
            let _ = &page;
            for tr in [&text::ASK_REMOVE, &text::ASK_REPLACE] {
                let room_of = W - 48 - 12;
                let line = fitted(&fonts.bold, |n| tr.fill(fr, &[n]), long, room_of);
                let width = fonts.bold.at(&fb).width(&line);
                assert!(width <= room(room_of), "{} {pixels}", tr.get(fr));
            }
            // A name in a row, up to the reason.
            for room_of in [NAME_RIGHT - LEFT - 26 - 130, NAME_RIGHT_READ - LEFT - 26] {
                let name = fit_end(&fonts.body, long, room_of);
                let width = fonts.body.at(&fb).width(&name);
                assert!(width <= room(room_of), "{pixels}");
            }
        }
    }
    for ink in [NOTE, LEAF[2], RED] {
        assert!(contrast(ink, FIELD) >= 4.5, "{ink:?}");
        assert!(contrast(ink, SAND[0]) >= 4.5, "{ink:?}");
    }
}

#[test]
fn the_rows_keep_their_distance_from_the_edge_of_the_list_when_scrolled_too() {
    let dirs = Dirs::new("edge");
    for i in 0..40 {
        dirs.archive(&format!("mod{i:02}.ztd"));
    }
    let mut page = dirs.page();
    for n in 0..=2 {
        for extra in [0, trial::ROW] {
            let [l, t, _, b] = area(n, extra);
            for top in [0, 7, usize::MAX] {
                page.top = top;
                let rows = page.shown(n, extra);
                assert!(!rows.is_empty() && rows.len() < 40, "{n} {extra}");
                for (hit, [hl, ht, _, hb]) in page.places(n, extra) {
                    if matches!(hit, Hit::Mod(ModHit::On(_))) {
                        assert!(hl >= l + 6, "{n} {extra}");
                        // Whole rows only, four pixels from the top and clear of the bottom.
                        assert!(ht >= t + 4 && hb <= b - 4, "{ht} {hb} {n} {extra}");
                    }
                }
            }
        }
    }
}

#[test]
fn on_ios_there_is_no_folder_to_open_and_the_empty_page_speaks_of_a_tap() {
    let dirs = Dirs::new("ios");
    let (ios, other) = (dirs.page().on_ios(true), dirs.page().on_ios(false));
    let opens = |page: &Page| {
        page.places(2, 0)
            .iter()
            .any(|p| p.0 == Hit::Mod(ModHit::Open))
    };
    assert!(!opens(&ios) && opens(&other));
    assert!(
        !ios.places(2, 0)
            .iter()
            .any(|p| p.0 == Hit::Mod(ModHit::Open))
    );
    assert!(ios.empty_how() == &text::MODS_EMPTY_IOS && other.empty_how() == &text::MODS_EMPTY_2);
    let mut fonts = Fonts::new();
    let mut state = tests_state(true, [true, true]);
    state.mods = Some(dirs.page().on_ios(true));
    let a = drawn(&mut fonts, &state).pixels;
    state.mods = Some(dirs.page().on_ios(false));
    assert_ne!(drawn(&mut fonts, &state).pixels, a);
    // Over a running game the page says when the changes count.
    state.mods = Some(dirs.page().reopened(true));
    assert_ne!(drawn(&mut fonts, &state).pixels, a);
}

/// The line under the title, as text.
fn line_of(page: &Page, french: bool) -> String {
    let fonts = Fonts::new();
    page.line(french, &fonts.note)
        .0
        .iter()
        .map(|&b| char::from(b))
        .collect()
}

#[test]
fn the_options_of_a_zip_are_added_off_before_the_mod_and_the_page_says_so() {
    let dirs = Dirs::new("options");
    let mut page = dirs.page();
    dirs.archive("Old.ztd");
    page.reload();
    let pack = dirs.picked(
        "Volume III.zip",
        &zip_of(&[
            ("a.ztd", b"1"),
            ("FRex/1.ztd", b"2"),
            ("FRex/2.ztd", b"3"),
            ("FRex/3.ztd", b"4"),
        ]),
    );
    page.dropped(pack.to_str().unwrap());
    page.tick();
    let want = [
        ("Old.ztd", true),
        ("Volume III, FRex 1.ztd", false),
        ("Volume III, FRex 2.ztd", false),
        ("Volume III, FRex 3.ztd", false),
        ("Volume III", true),
    ];
    assert_eq!(names(&page), want);
    // Kept at once: the game reads the same, and the page opened again too.
    let read: Vec<(String, bool)> = want.iter().map(|(n, on)| (n.to_string(), *on)).collect();
    assert_eq!(dirs.read(), read);
    assert_eq!(names(&dirs.page()), want);
    assert!(
        matches!(&page.said, Some((tr, name, false, 3)) if **tr == text::MOD_ADDED_N && name == "Volume III")
    );
    let said = |page: &Page, fr| line_of(page, fr);
    assert_eq!(
        said(&page, false),
        "Added Volume III. 3 options were added too, turned off."
    );
    assert_eq!(
        said(&page, true),
        "Volume III ajouté. 3 options ont aussi été ajoutées, désactivées."
    );
    // One option: the singular, in both languages.
    let one = dirs.picked("Pair.zip", &zip_of(&[("a.ztd", b"1"), ("x/b.ztd", b"2")]));
    page.dropped(one.to_str().unwrap());
    page.tick();
    assert!(matches!(&page.said, Some((tr, _, false, 1)) if **tr == text::MOD_ADDED_1));
    assert_eq!(
        said(&page, false),
        "Added Pair. 1 option was added too, turned off."
    );
    assert_eq!(
        said(&page, true),
        "Pair ajouté. 1 option a aussi été ajoutée, désactivée."
    );
    // Removing the mod leaves its options.
    let at = page.lines.iter().position(|l| l.m.name == "Pair").unwrap();
    page.change(ModHit::Remove(at));
    page.change(ModHit::Yes);
    assert!(page.lines.iter().any(|l| l.m.name == "Pair, x b.ztd"));
    assert!(dirs.mods().join("Pair, x b.ztd").is_file());
}

#[test]
fn a_file_with_no_mod_and_a_damaged_zip_are_said_and_add_nothing() {
    let dirs = Dirs::new("nomod");
    let mut page = dirs.page();
    let zoo = dirs.picked("Zoo.zip", &zip_of(&[("My Zoo.zoo", b"z")]));
    let bad = dirs.picked("Bad.zip", b"PK nothing");
    for (path, tr) in [(&zoo, &text::MOD_NO_MOD), (&bad, &text::MOD_DAMAGED)] {
        page.dropped(path.to_str().unwrap());
        page.tick();
        assert!(matches!(&page.said, Some((t, _, true, _)) if **t == *tr));
    }
    assert!(page.lines.is_empty());
    let line = |page: &Page, fr| line_of(page, fr);
    assert_eq!(line(&page, false), "Not added: this ZIP file is damaged.");
    page.said = Some((&text::MOD_NO_MOD, String::new(), true, 0));
    assert_eq!(
        line(&page, false),
        "Not added: there is no mod in this file."
    );
    assert_eq!(
        line(&page, true),
        "Non ajouté : ce fichier ne contient pas de mod."
    );
}

#[test]
fn a_mod_with_a_text_has_a_read_me_button_in_the_room_before_the_arrows_but_not_on_ios() {
    let dirs = Dirs::new("readme");
    dirs.archive("a.ztd");
    let folder = dirs.mods().join("Zebras");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("readme.txt"), b"hi").unwrap();
    std::fs::create_dir_all(dirs.mods().join("Lions")).unwrap();
    let page = dirs.page();
    assert_eq!(
        names(&page).iter().map(|n| n.0).collect::<Vec<_>>(),
        ["Lions", "Zebras", "a.ztd"]
    );
    let places = page.places(2, 0);
    let reads: Vec<_> = places
        .iter()
        .filter(|p| matches!(p.0, Hit::Mod(ModHit::Read(_))))
        .collect();
    assert_eq!(reads.len(), 1);
    assert_eq!(reads[0].0, Hit::Mod(ModHit::Read(1)));
    let on = |i| {
        places
            .iter()
            .find(|p| p.0 == Hit::Mod(ModHit::On(i)))
            .unwrap()
            .1
    };
    let [rl, _, rr, _] = reads[0].1;
    // The name of that line ends before the button, which ends before the arrows; the other lines
    // keep their width.
    assert!(on(1)[2] < rl && rr < UP[0]);
    assert_eq!((on(0)[2], on(2)[2]), (NAME_RIGHT, NAME_RIGHT));
    // A click on the button lands on it, and on the name still on the name.
    assert_eq!(
        page.hit(rl + 1, reads[0].1[1] + 1, 2, 0),
        Some(Hit::Mod(ModHit::Read(1)))
    );
    assert_eq!(
        page.hit(on(1)[2], on(1)[1] + 1, 2, 0),
        Some(Hit::Mod(ModHit::On(1)))
    );
    // No button on iOS, and the name keeps its room.
    let ios = dirs.page().on_ios(true);
    assert!(
        !ios.places(2, 0)
            .iter()
            .any(|p| matches!(p.0, Hit::Mod(ModHit::Read(_))))
    );
    assert_eq!(
        ios.places(2, 0)
            .iter()
            .find(|p| p.0 == Hit::Mod(ModHit::On(1)))
            .unwrap()
            .1[2],
        NAME_RIGHT
    );
    // It is drawn, and in both languages.
    let mut fonts = Fonts::new();
    let mut state = tests_state(true, [true, true]);
    state.mods = Some(dirs.page());
    let with = drawn(&mut fonts, &state).pixels;
    state.mods = Some(dirs.page().on_ios(true));
    assert_ne!(drawn(&mut fonts, &state).pixels, with);
    // A button that does nothing wrong: a row that is gone opens nothing.
    let mut page = dirs.page();
    page.open_readme(99);
}

#[test]
fn the_list_shows_three_rows_at_the_smallest_size_and_a_wheel_step_skips_none() {
    let dirs = Dirs::new("wheel");
    for i in 0..5 {
        dirs.archive(&format!("mod{i}.ztd"));
    }
    let mut state = tests_state(true, [true, true]);
    state.mods = Some(dirs.page());
    let fonts = Fonts::new();
    for n in 0..=2 {
        for extra in [0, trial::ROW] {
            let rows = rows_in(n, extra);
            assert!(rows >= 3, "{n} {extra}");
            let step = state.wheel_step((n, extra));
            assert_eq!(step as usize, rows.min(3), "{n} {extra}");
            // Wheel down to the end: every row of the list is shown once at least.
            let mut seen = vec![false; 5];
            for _ in 0..6 {
                let page = state.mods.as_ref().unwrap();
                page.shown(n, extra).for_each(|i| seen[i] = true);
                state.scroll(step, &fonts, (n, extra));
            }
            assert!(seen.iter().all(|&s| s), "{n} {extra} {seen:?}");
            state.scroll(i32::MIN, &fonts, (n, extra));
        }
    }
    // The other boxes keep their speed.
    state.mods = None;
    assert_eq!(state.wheel_step((2, 0)), 3);
}

#[test]
fn a_long_name_keeps_its_beginning_and_ends_with_dots() {
    let fonts = Fonts::new();
    let long = "Une tres longue ligne pour voir si le nom tient dans la place";
    let room = 150;
    let name = fit_end(&fonts.body, long, room);
    let text = String::from_utf8(name.clone()).unwrap();
    assert!(
        text.starts_with("Une tres") && text.ends_with("..."),
        "{text}"
    );
    assert!(fonts.body.width(&name) <= room);
    assert_eq!(fit_end(&fonts.body, "short", room), b"short");
    // No room: nothing, not a panic.
    assert!(fit_end(&fonts.body, long, 0).len() <= 3);
    assert!(fit_end(&fonts.body, long, i32::MIN).len() <= 3);
    // A text that goes on with dots after the name does not show six.
    let line = fitted(&fonts.note, |n| format!("Adding {n}..."), long, 200);
    let line = String::from_utf8(line).unwrap();
    assert!(line.ends_with("...") && !line.ends_with("...."), "{line}");
    assert!(fitted(&fonts.note, |n| format!("Adding {n}..."), "ab", 200).ends_with(b"ab..."));
    let said = fitted(&fonts.bold, |n| format!("Remove {n}?"), long, 200);
    let said = String::from_utf8(said).unwrap();
    assert!(
        said.starts_with("Remove Une") && said.ends_with("...?"),
        "{said}"
    );
}

#[test]
fn a_name_the_system_gives_apart_is_shown_and_named_composed_and_still_removed() {
    let dirs = Dirs::new("nfc");
    // A mod that is on disk apart ("e" and its accent), an archive picked apart, and a ZIP file
    // with an option, apart too.
    dirs.archive("Pre\u{301}s.ztd");
    let mut page = dirs.page();
    let picked = dirs.picked("tre\u{301}s.ztd", &zip_of(&[("a.ai", b"1")]));
    let pack = dirs.picked(
        "Ve\u{301}ge\u{301}.zip",
        &zip_of(&[("a.ztd", b"1"), ("x/b.ztd", b"2")]),
    );
    for path in [&picked, &pack] {
        page.dropped(path.to_str().unwrap());
        page.tick();
    }
    let shown: Vec<&str> = page.lines.iter().map(|l| l.name()).collect();
    assert_eq!(
        shown,
        [
            "Pr\u{e9}s",
            "V\u{e9}g\u{e9}, x b",
            "V\u{e9}g\u{e9}",
            "tr\u{e9}s"
        ]
    );
    let line = line_of(&page, false);
    assert!(line.contains("V\u{e9}g\u{e9}"), "{line}");
    // The option's file is named from the composed name.
    assert!(dirs.mods().join("V\u{e9}g\u{e9}, x b.ztd").is_file());
    // The one on disk, apart, is asked about and removed as it is on disk.
    page.change(ModHit::Remove(0));
    assert!(matches!(&page.ask, Some(Ask::Remove(_, shown)) if shown == "Pr\u{e9}s"));
    let ask = fitted(
        &Fonts::new().bold,
        |n| text::ASK_REMOVE.fill(false, &[n]),
        "Pr\u{e9}s",
        400,
    );
    assert_eq!(ask, to_cp1252("Remove Pr\u{e9}s?"));
    page.change(ModHit::Yes);
    assert!(!dirs.mods().join("Pre\u{301}s.ztd").exists());
    assert!(page.lines.iter().all(|l| l.name() != "Pr\u{e9}s"));
    // The same name picked again is the one already there, apart or composed, and is asked about.
    page.dropped(picked.to_str().unwrap());
    page.tick();
    assert!(matches!(&page.ask, Some(Ask::Replace(_, name)) if name == "tr\u{e9}s.ztd"));
}
