//! The problems the Mods page shows, on small mods and a small game that the tests write.

use std::cell::Cell;
use std::path::Path;
use std::time::{Duration, Instant};

use rustyzoo::Framebuffer;
use rustyzoo::modcheck::{Clash, Hint, Problem as Broken};
use rustyzoo::text::to_cp1252;

use super::super::tests::{Dirs, zip_of};
use super::super::{ModHit, text};
use super::*;
use crate::launcher::focus::{self, Dir};
use crate::launcher::{
    Fonts, Hit, State, W, height, paint, picture_size, spots, tests_state, trial,
};

/// A definition file with a picture, of a thing without a name number.
const PICTURED: &str = "[Animations]\nidle = food/a/idle.ani\n";
const LONG: &str = "Une extension aux animaux de la savane et de la forêt, édition complète revue";

fn write(at: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, bytes).unwrap();
}

/// A game folder in `dirs`, with nothing but its ini file.
fn game(dirs: &Dirs) -> PathBuf {
    let game = dirs.user().join("game");
    write(&game.join("zoo.ini"), b"[resource]\npath=.\n");
    game
}

/// A mod folder `name` with a food type of the definition `text`, whose picture is there.
fn food(dirs: &Dirs, name: &str, text: &str) {
    let at = dirs.mods().join(name);
    write(&at.join("food_a.cfg"), b"[food]\na = food/a.cfg\n");
    write(&at.join("food/a.cfg"), text.as_bytes());
    let ani = b"[animation]\ndir0=food\ndir1=a\nanimation=spr\n";
    write(&at.join("food/a/idle.ani"), ani);
    write(&at.join("food/a/spr"), b"sprite");
}

/// Waits for the answer to the check asked last.
fn settle(page: &mut Page) {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        page.tick();
        let inner = page.checker.lock();
        if !inner.busy && inner.answer.is_none() {
            return;
        }
        drop(inner);
        assert!(Instant::now() < end, "no answer");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Each row's name and problems.
fn told(page: &Page) -> Vec<(&str, Vec<Problem>)> {
    let own = |i| page.problems(i).into_iter().cloned().collect();
    let lines = page.lines.iter().enumerate();
    lines.map(|(i, l)| (l.name(), own(i))).collect()
}

/// A page whose mods are found to have `found`.
fn found(dirs: &Dirs, found: &[(&str, Problem)]) -> Page {
    let mut page = dirs.page();
    let found = found.iter().map(|(n, p)| (n.to_string(), p.clone()));
    page.found = Arc::new(found.collect());
    page
}

#[test]
fn only_what_a_player_can_act_on_is_said() {
    let (a, b) = ("A.ztd".to_string(), "B".to_string());
    let broken = |problem| Finding::Broken {
        name: a.clone(),
        file: "food/a.cfg".into(),
        problem,
    };
    let (who, first) = (String::from("food/food/a"), String::from("x"));
    let missing = |all| Broken::MissingPictures {
        count: 2,
        first: first.clone(),
        all,
    };
    let unknown = Broken::UnknownOperations {
        count: 1,
        first: first.clone(),
    };
    let both = || vec![b.clone(), a.clone()];
    let one = |finding| {
        of_report(&Report {
            findings: vec![finding],
            ..Report::default()
        })
    };
    let idle = |why| Finding::IdlePatch {
        name: a.clone(),
        why,
        files: Vec::new(),
    };
    // The small faults of mods that work: nothing.
    let (count, first) = (1, first.clone());
    for finding in [
        broken(missing(false)),
        broken(Broken::NoIcon { who: who.clone() }),
        broken(unknown),
        broken(Broken::MissingSets {
            count,
            first: first.clone(),
        }),
        broken(Broken::LongPaths { count, first }),
        Finding::SameId {
            mods: both(),
            types: Vec::new(),
        },
        Finding::SameType {
            mods: vec![a.clone()],
            types: Vec::new(),
        },
        Finding::GoalOrder {
            name: a.clone(),
            file: String::new(),
            scenarios: 1,
        },
        broken(Broken::Hint(Hint::NoUserName)),
        Finding::NewKeys {
            name: a.clone(),
            keys: Vec::new(),
        },
        Finding::TextEnding {
            name: a.clone(),
            files: Vec::new(),
        },
        idle(Idle::NoSection),
        idle(Idle::Kind),
    ] {
        assert_eq!(one(finding), []);
    }
    let own = |problem| vec![(a.clone(), problem)];
    assert_eq!(one(broken(missing(true))), own(Problem::Unseen));
    let bare = broken(Broken::NoAnimation { who });
    assert_eq!(one(bare), own(Problem::Unseen));
    let (name, ids, why) = (a.clone(), vec![7001], String::new());
    assert_eq!(one(Finding::NoName { name, ids }), own(Problem::NoName));
    let (name, files) = (a.clone(), Vec::new());
    let damaged = Finding::Damaged { name, files, why };
    assert_eq!(one(damaged), own(Problem::Part));
    let empty = Finding::Empty { name: a.clone() };
    assert_eq!(one(empty), own(Problem::Empty));
    assert_eq!(one(idle(Idle::NoFile)), own(Problem::NoTarget));
    let (mods, keys) = (both(), Vec::new());
    let clash = own(Problem::Clash(b.clone()));
    assert_eq!(one(Finding::SameKey { mods, keys }), clash);
    // A clash is said once for the mod that loses, whatever the kinds of files.
    let same = |mods, clash| Finding::SameFile {
        mods,
        clash,
        files: Vec::new(),
    };
    let findings = [Clash::Registry, Clash::Definition, Clash::Other];
    let findings = findings.map(|clash| same(both(), clash)).into();
    let mods = Vec::new();
    let found = of_report(&Report { mods, findings });
    assert_eq!(found, own(Problem::Clash(b.clone())));
    // An option wins over its mod, as it should; another mod does not.
    let pack = |option: &str| same(vec![option.into(), "Pack".into()], Clash::Other);
    assert_eq!(one(pack("Pack, Big 1.ztd")), []);
    assert_eq!(one(pack("Pack 2")).len(), 1);
}

#[test]
fn a_clash_is_marked_on_the_mod_that_loses_and_follows_the_list() {
    let dirs = Dirs::new("clash");
    let game = game(&dirs);
    food(&dirs, "A", PICTURED);
    food(&dirs, "B", &format!("{PICTURED}; B\n"));
    dirs.broken("Old.ztd");
    write(&dirs.mods().join("Void/readme.txt"), b"hello");
    let checker = Checker::default();
    let mut page = dirs.page().checked(Some(game), &checker);
    settle(&mut page);
    let clash = |winner: &str| vec![Problem::Clash(winner.into())];
    let rest = [
        ("Old", vec![Problem::NotZip]),
        ("Void", vec![Problem::Empty]),
    ];
    let want = |first: [(&'static str, Vec<Problem>); 2]| [first.to_vec(), rest.to_vec()].concat();
    assert_eq!(told(&page), want([("A", vec![]), ("B", clash("A"))]));
    // Moved: what was found no longer holds and is not said, then the other one is marked.
    page.change(ModHit::Down(0));
    assert_eq!(told(&page), want([("B", vec![]), ("A", vec![])]));
    settle(&mut page);
    assert_eq!(told(&page), want([("B", vec![]), ("A", clash("B"))]));
    // The winner off: no clash, at once and after the check. A damaged mod says so on or off.
    page.change(ModHit::On(0));
    assert_eq!(told(&page), want([("B", vec![]), ("A", vec![])]));
    page.change(ModHit::On(2));
    settle(&mut page);
    assert_eq!(told(&page), want([("B", vec![]), ("A", vec![])]));
    // A page without a game still tests the archives.
    let bare = dirs.page().checked(None, &checker);
    assert_eq!(bare.problems(2), [&Problem::NotZip]);
    assert!(bare.problems(usize::MAX).is_empty());
}

#[test]
fn a_result_is_kept_until_the_list_or_a_file_changes() {
    let dirs = Dirs::new("kept");
    food(&dirs, "A", PICTURED);
    dirs.archive("b.ztd");
    let (install, runs) = (game(&dirs), Cell::new(0));
    let checker = Checker::default();
    let check = |on: Vec<Mod>| {
        let install = install.clone();
        checker.lock().next = Some(Job { install, on });
        checker.work(|_| {
            runs.set(runs.get() + 1);
            vec![(runs.get().to_string(), Problem::Empty)]
        });
        assert_eq!(checker.answer().unwrap()[0].0, runs.get().to_string());
        assert!(checker.answer().is_none(), "told once");
        runs.get()
    };
    let list = || mods_of(&dirs.page());
    assert_eq!((check(list()), check(list())), (1, 1));
    // Another order, one less, then a file inside a folder that is longer, and one that is new.
    let turned: Vec<Mod> = list().into_iter().rev().collect();
    assert_eq!(check(turned), 2);
    assert_eq!(check(list()[..1].to_vec()), 3);
    assert_eq!(check(list()), 4);
    write(
        &dirs.mods().join("A/food/a.cfg"),
        b"[Animations]\n; longer than it was before\n",
    );
    assert_eq!((check(list()), check(list())), (5, 5));
    write(&dirs.mods().join("A/food/new.cfg"), b"x");
    assert_eq!(check(list()), 6);
    // A mod that is gone meanwhile is no panic.
    let before = list();
    std::fs::remove_dir_all(dirs.mods()).unwrap();
    assert_eq!(check(before), 7);
}

fn mods_of(page: &Page) -> Vec<Mod> {
    page.lines.iter().map(|l| l.m.clone()).collect()
}

#[test]
fn a_check_asked_while_one_runs_waits_and_gives_the_only_answer() {
    let dirs = Dirs::new("again");
    let install = game(&dirs);
    let checker = Checker::default();
    let job = |install: &Path| Job {
        install: install.to_path_buf(),
        on: Vec::new(),
    };
    checker.lock().next = Some(job(&install));
    checker.lock().busy = true;
    let runs = Cell::new(0);
    checker.work(|_| {
        runs.set(runs.get() + 1);
        if runs.get() == 1 {
            // Two more, of which the first is never looked at.
            checker.ask(job(Path::new("/nowhere")));
            checker.ask(job(Path::new("/other")));
        }
        // The first answer, about a list that is gone, is not given.
        assert!(checker.lock().answer.is_none());
        vec![(runs.get().to_string(), Problem::Empty)]
    });
    assert_eq!(runs.get(), 2);
    assert_eq!(checker.answer().unwrap()[0].0, "2");
    assert!(!checker.lock().busy);
    // A folder that is no game: a warning, and nothing found.
    let on = vec![Mod {
        name: "x.ztd".into(),
        path: "/nowhere/x.ztd".into(),
        folder: false,
        on: true,
    }];
    let install = PathBuf::from("/nowhere");
    assert_eq!(run(&Job { install, on }), []);
}

#[test]
fn the_mark_has_its_place_and_is_reached_by_every_input() {
    let dirs = Dirs::new("mark");
    for i in 0..12 {
        dirs.archive(&format!("mod{i:02}.ztd"));
    }
    let noted = dirs.mods().join("zebras");
    write(&noted.join("readme.txt"), b"hi");
    let odd = |i: usize| (format!("mod{i:02}.ztd"), Problem::NoName);
    let odd: Vec<_> = [0, 2, 3, 8].map(odd).into();
    let mut all: Vec<_> = odd.iter().map(|(n, p)| (n.as_str(), p.clone())).collect();
    all.push(("zebras", Problem::Empty));
    let mut page = found(&dirs, &all);
    for (n, extra) in [(0, 0), (0, trial::ROW), (1, 0), (2, trial::ROW)] {
        for top in [0, usize::MAX] {
            page.top = top;
            let places = page.places(n, extra);
            let marks = places
                .iter()
                .filter(|p| matches!(p.0, Hit::Mod(ModHit::Why(_))));
            assert!(marks.count() > 0);
            for (i, &(hit, [l, t, r, b])) in places.iter().enumerate() {
                assert_eq!(page.hit((l + r) / 2, (t + b) / 2, n, extra), Some(hit));
                for &(other, [ol, ot, or, ob]) in &places[i + 1..] {
                    assert!(r < ol || or < l || b < ot || ob < t, "{hit:?} {other:?}");
                }
            }
            // The D-pad reaches every place.
            let mut seen = vec![Hit::Back];
            let mut at = 0;
            while let Some(&from) = seen.get(at) {
                for dir in [Dir::Up, Dir::Down, Dir::Left, Dir::Right] {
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
    // Down from the mark of the last row shown: to the mark of the next row, or else its box. In
    // the middle of the list nothing scrolls, though the next row has no mark.
    page.top = 0;
    let (n, extra) = (0, 0);
    let mark = |i| Hit::Mod(ModHit::Why(i));
    let places = page.places(n, extra);
    assert_eq!(page.shown(n, extra), 0..3);
    assert_eq!(page.roll(mark(0), Dir::Down, &places), None);
    assert_eq!(page.roll(mark(2), Dir::Down, &places), Some(mark(3)));
    let places = page.places(n, extra);
    let on = Some(Hit::Mod(ModHit::On(4)));
    assert_eq!(page.roll(mark(3), Dir::Down, &places), on);
    // It opens the page of the mod, with Back alone; Back closes it, then the list.
    assert!(crate::launcher::press::is_button(mark(0)));
    page.change(ModHit::Why(1));
    assert!(page.why.is_none(), "nothing is wrong with it");
    page.change(ModHit::Why(usize::MAX));
    assert!(page.why.is_none());
    page.change(ModHit::Why(12));
    assert_eq!(page.places(n, extra).len(), 1);
    assert!(page.cancel() && !page.cancel());
}

/// Whether what is under the pointer or the focus is said in the line under the title.
#[test]
fn the_line_says_what_is_wrong_with_the_row_pointed_at() {
    let dirs = Dirs::new("line");
    for name in ["a.ztd", "b.ztd", "c.ztd"] {
        dirs.archive(name);
    }
    let clash = Problem::Clash("a.ztd".into());
    let mut page = found(&dirs, &[("b.ztd", clash), ("b.ztd", Problem::NoName)]);
    let fonts = Fonts::new();
    let line = |page: &Page, over| {
        let (line, _) = page.line(false, &fonts.note, over);
        String::from_utf8(line).unwrap()
    };
    let help = text::MODS_NOTE.get(false);
    for over in [None, Some(0), Some(2), Some(usize::MAX)] {
        assert_eq!(line(&page, over), help);
    }
    let said = text::MOD_CLASH.fill(false, &["a"]);
    assert_eq!(line(&page, Some(1)), said);
    // Good news gives way to it, what went wrong does not.
    page.say(&text::MOD_ADDED, "x", false);
    assert_eq!(line(&page, Some(1)), said);
    page.say(&text::NOT_KEPT, "", true);
    assert_eq!(line(&page, Some(1)), text::NOT_KEPT.get(false));
    page.said = None;
    // The pointer and the focus of the launcher both choose the row.
    let mut state = tests_state(true, [true, true]);
    state.mods = Some(page);
    let mut fonts = Fonts::new();
    let mut shot = |state: &State| crate::launcher::tests::drawn(&mut fonts, state).pixels;
    let rest = shot(&state);
    state.pointer.moved(Some(Hit::Mod(ModHit::On(1))));
    let hovered = shot(&state);
    assert_ne!(rest, hovered);
    state.pointer.left();
    state.focus = Some(Hit::Mod(ModHit::On(1)));
    let focused = shot(&state);
    assert!(focused != rest && focused != hovered);
}

/// Every problem there is.
fn every() -> [Problem; 8] {
    [
        Problem::NotZip,
        Problem::Unreadable,
        Problem::Empty,
        Problem::Part,
        Problem::Clash(format!("{LONG}.ztd")),
        Problem::NoName,
        Problem::Unseen,
        Problem::NoTarget,
    ]
}

#[test]
fn every_text_fits_at_every_scale_and_the_page_of_a_mod_scrolls_to_its_end() {
    let dirs = Dirs::new("fits");
    dirs.archive(&format!("{LONG}.ztd"));
    dirs.archive("b.ztd");
    for pixels in [480, 600, 720, 960, 1200, 1440, 1920, 3840] {
        let (pw, ph) = picture_size(pixels, height(2, 0));
        let fb = Framebuffer::new(pw, ph);
        let mut fonts = Fonts::new();
        let room = |launcher: i32| launcher * pw as i32 / W;
        for fr in [false, true] {
            for problem in every() {
                let page = found(&dirs, &[("b.ztd", problem.clone())]);
                let i = page.lines.iter().position(|l| l.m.name == "b.ztd").unwrap();
                assert_eq!(i, 1, "the winner of a clash is above");
                let (line, _) = page.line(fr, &fonts.note, Some(i));
                let width = fonts.note.at(&fb).width(&line);
                assert!(width <= room(W - 48), "{problem:?} {fr} {pixels}");
                // Only the name of a mod is ever cut: it keeps its beginning, and the sentence
                // around it is whole.
                let (start, end) = match problem.words()[0].get(fr).split_once("{}") {
                    Some((start, end)) => (format!("{start}Une ext"), end),
                    None => (String::new(), problem.words()[0].get(fr)),
                };
                assert!(line.starts_with(&to_cp1252(&start)), "{problem:?} {fr}");
                assert!(line.ends_with(&to_cp1252(end)), "{problem:?} {fr}");
            }
            let mut page = found(&dirs, &every().map(|p| ("b.ztd", p)));
            let last = page.lines.len() - 1;
            page.lines.sort_by_key(|l| l.m.name == "b.ztd");
            page.change(ModHit::Why(last));
            page.wrap(fr, &fonts.body, (0, 0));
            let why = page.why.as_ref().unwrap();
            let area = super::super::why::area(0, 0);
            for line in why.lines() {
                let width = fonts.body.at(&fb).width(&line);
                assert!(width <= room(area[2] - area[0] - 14), "{fr} {pixels}");
            }
        }
    }
    // More lines than the smallest window shows: the wheel and the arrows reach the last one.
    let mut fonts = Fonts::new();
    let mut state = tests_state(true, [false, false]);
    let mut page = found(&dirs, &every().map(|p| ("b.ztd", p)));
    page.lines.sort_by_key(|l| l.m.name == "b.ztd");
    page.change(ModHit::Why(1));
    state.mods = Some(page);
    state.prepare(&fonts.body, (0, 0));
    let mut shot = |state: &State| crate::launcher::tests::drawn(&mut fonts, state).pixels;
    let start = shot(&state);
    state.scroll(i32::MAX, &Fonts::new(), (0, 0));
    let end = shot(&state);
    assert_ne!(start, end);
    let places = spots(&state, &state.asked(), 0);
    let page = state.mods.as_mut().unwrap();
    let back = Some(Hit::Back);
    assert_eq!(page.roll(Hit::Back, Dir::Up, &places), back);
    assert_eq!(page.roll(Hit::Back, Dir::Left, &places), back);
    let up = shot(&state);
    assert!(up != end && up != start);
    state.scroll(i32::MIN, &Fonts::new(), (0, 0));
    assert_eq!(shot(&state), start);
}

/// Draws `state` in a window `pixels` wide into the file `at`.
fn picture(state: &mut State, pixels: u32, at: &Path) {
    let mut fonts = Fonts::new();
    let (n, extra) = (state.asked().len(), state.extra());
    state.prepare(&fonts.body, (n, extra));
    let (w, h) = picture_size(pixels, height(n, extra));
    let mut fb = Framebuffer::new(w, h);
    paint(&mut fb, &mut fonts, state);
    let file = std::fs::File::create(at).unwrap();
    rustyzoo::sprite::write_png(&fb, file).unwrap();
}

/// The pictures of the page in both languages, into the folder `MODS_PICTURES_OUT`, with mods
/// made here and checked with the game of `ZT_DATA_DIR`.
#[test]
#[ignore = "writes pictures: set ZT_DATA_DIR and MODS_PICTURES_OUT"]
fn the_pictures_of_the_page() {
    let (Some(install), Some(out)) = (
        std::env::var_os("ZT_DATA_DIR").map(PathBuf::from),
        std::env::var_os("MODS_PICTURES_OUT").map(PathBuf::from),
    ) else {
        return eprintln!("skipped: no MODS_PICTURES_OUT folder to write into");
    };
    std::fs::create_dir_all(&out).unwrap();
    let good = zip_of(&[("animals/a.ai", b"[x]\n")]);
    let archive = |dirs: &Dirs, name: &str| write(&dirs.mods().join(name), &good);
    let (none, damaged) = (Dirs::new("pic-none"), Dirs::new("pic-bad"));
    let (clash, many) = (Dirs::new("pic-clash"), Dirs::new("pic-many"));
    for dirs in [&none, &damaged] {
        for name in ["Savanna birds.ztd", "Stone paths.ztd", "Wooden huts.ztd"] {
            archive(dirs, name);
        }
    }
    damaged.broken("Old lions.ztd");
    food(&clash, "Better picnic food", PICTURED);
    food(&clash, "Snack pack", &format!("{PICTURED}; other\n"));
    archive(&clash, "Stone paths.ztd");
    for i in 1..9 {
        archive(&many, &format!("{LONG} {i}.ztd"));
    }
    let shop = "Une boutique de friandises avec un nom qui n'en finit pas";
    food(&many, shop, &format!("{PICTURED}; other\n"));
    let other = "Une autre boutique de friandises au nom tout aussi long";
    food(&many, other, PICTURED);
    // A thing without a name and without a picture.
    let (shop, bare) = (
        many.mods().join(shop),
        "[Characteristics/Integers]\ncNameID = 18990\n",
    );
    write(&shop.join("food_b.cfg"), b"[food]\nb = food/b.cfg\n");
    write(&shop.join("food/b.cfg"), bare.as_bytes());
    write(&shop.join("readme.txt"), b"hi");
    let nothing = "Un dossier vide au nom plutôt long, lui aussi, pour voir";
    write(&many.mods().join(nothing).join("notes.txt"), b"hi");
    many.broken(&format!("{LONG} 0.ztd"));
    // (picture, mods, the row pointed at, whether its page is open, the questions asked, width)
    let shots = [
        ("1-no-problem", &none, None::<&str>, false, true, 960),
        ("2-damaged", &damaged, None, false, true, 960),
        (
            "2-damaged-pointed",
            &damaged,
            Some("Old lions"),
            false,
            true,
            960,
        ),
        (
            "2-damaged-page",
            &damaged,
            Some("Old lions"),
            true,
            true,
            960,
        ),
        (
            "3-clash-pointed",
            &clash,
            Some("Snack pack"),
            false,
            true,
            960,
        ),
        ("3-clash-page", &clash, Some("Snack pack"), true, true, 960),
        (
            "4-many-pointed",
            &many,
            Some("Une boutique"),
            false,
            true,
            960,
        ),
        ("4-many-page", &many, Some("Une boutique"), true, true, 960),
        (
            "5-narrow-pointed",
            &many,
            Some("Une boutique"),
            false,
            false,
            480,
        ),
    ];
    for (french, language) in [(false, "en"), (true, "fr")] {
        for (name, dirs, row, open, asks, pixels) in shots {
            let mut state = tests_state(true, [asks; 2]);
            state.french = french;
            let mut page = dirs.page().checked(Some(install.clone()), &state.checker);
            settle(&mut page);
            let at = row.map(|r| page.lines.iter().position(|l| l.name().starts_with(r)));
            let at = at.flatten();
            assert_eq!(at.is_some(), row.is_some(), "{name}");
            page.top = at.unwrap_or(0).saturating_sub(2);
            if open {
                page.change(ModHit::Why(at.unwrap()));
                assert!(page.why.is_some(), "{name}");
            }
            state.mods = Some(page);
            state.pointer.moved(at.map(|i| Hit::Mod(ModHit::On(i))));
            picture(
                &mut state,
                pixels,
                &out.join(format!("{name}-{language}.png")),
            );
            if name.starts_with("5") {
                let page = state.mods.as_mut().unwrap();
                page.change(ModHit::Why(at.unwrap()));
                let page = out.join(format!("5-narrow-page-{language}.png"));
                picture(&mut state, pixels, &page);
            }
        }
    }
}
