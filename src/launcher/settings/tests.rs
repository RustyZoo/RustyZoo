use std::path::PathBuf;

use super::*;
use crate::launcher::{contrast, focus, page_hit, picture_size, spots, tests_state};
use rustyzoo::stream;

const SETS: [Set; 17] = [
    Set::Autosave,
    Set::Size,
    Set::Speed,
    Set::Invert,
    Set::Bots,
    Set::Guests,
    Set::Wait,
    Set::Approval,
    Set::VoteLength,
    Set::VoteWait,
    Set::VoteAuto,
    Set::VoteDonation,
    Set::VoteGuests,
    Set::VoteExpense,
    Set::VoteName,
    Set::VoteExhibit,
    Set::Smooth,
];

/// A settings folder with `ini` under `[RustyZoo]`, removed on drop.
pub(super) struct User(pub(super) PathBuf);

impl User {
    pub(super) fn new(name: &str, ini: &str) -> User {
        let name = format!("rustyzoo-settings-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("zoo.ini"), format!("[RustyZoo]\n{ini}")).unwrap();
        User(dir)
    }

    pub(super) fn page(&self) -> Page {
        Page::open(Some(&self.0))
    }

    fn setting(&self, set: Set) -> Option<String> {
        userdir::setting(&self.0, profile::SECTION, set.key())
    }

    fn click(&self, page: &mut Page, hit: Hit) {
        page.act(hit, Some(&self.0), |_| panic!("no copy asked"));
    }
}

impl Drop for User {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn shown(page: &Page) -> [String; 17] {
    SETS.map(|set| page.shown(set, false))
}

#[test]
fn the_page_shows_what_the_game_reads_from_the_file() {
    let page = |ini: &str| User::new("read", ini).page();
    let defaults = [
        "Every month",
        "Automatic",
        "100%",
        "0",
        "0",
        "50",
        "5 min",
        "0",
        "1 min",
        "10 min",
        "0",
        "1",
        "1",
        "0",
        "1",
        "1",
        "Traditional",
    ];
    assert_eq!(shown(&page("")), defaults);
    assert_eq!(shown(&Page::open(None)), defaults);
    // Set by hand, off the steps: shown as it is.
    let hand = page(
        "autosaveMonths=7\nuiScale=1.75\npadSpeed=137\npadInvertY=1\nstreamApi=8123\n\
         viewerGuests=33\nviewerCooldown=95\nviewerApproval=2\nvoteSeconds=75\nvoteWait=7200\n\
         voteAuto=1\nvoteDonation=0\nvoteGuests=2\nvoteExpense=1\n\
         voteName=0\nvoteExhibit=2\nsmoothScroll=2\n",
    );
    let want = [
        "Every 7 months",
        "×1.75",
        "137%",
        "1",
        "1",
        "33",
        "95 s",
        "1",
        "75 s",
        "120 min",
        "1",
        "0",
        "1",
        "1",
        "0",
        "1",
        "Smooth",
    ];
    assert_eq!(shown(&hand), want);
    assert_eq!(hand.port, 8123);
    // 0, negative, huge and not a number: as the game takes them.
    let zero = page(
        "autosaveMonths=0\nuiScale=1\npadSpeed=0\npadInvertY=0\nstreamApi=0\nviewerGuests=0\n\
         viewerCooldown=0\nviewerApproval=0\nvoteSeconds=0\nvoteWait=0\nvoteAuto=0\n\
         voteDonation=0\nvoteGuests=0\nvoteExpense=0\nvoteName=0\nvoteExhibit=0\nsmoothScroll=0\n",
    );
    let want = [
        "Off",
        "Small",
        "10%",
        "0",
        "0",
        "None",
        "None",
        "0",
        "10 s",
        "1 min",
        "0",
        "0",
        "0",
        "0",
        "0",
        "0",
        "Traditional",
    ];
    assert_eq!(shown(&zero), want);
    let below = page(
        "autosaveMonths=-3\nuiScale=-1\npadSpeed=-5\nstreamApi=-1\nviewerGuests=-1\n\
         viewerCooldown=-1\nviewerApproval=-1\nvoteSeconds=-1\nvoteWait=-1\nvoteAuto=-1\n\
         voteDonation=-1\nvoteGuests=-1\nvoteExpense=-1\nvoteName=-1\nvoteExhibit=-1\n",
    );
    let want = [
        "Off",
        "Automatic",
        "10%",
        "0",
        "0",
        "50",
        "5 min",
        "0",
        "1 min",
        "10 min",
        "0",
        "1",
        "1",
        "0",
        "1",
        "1",
        "Traditional",
    ];
    assert_eq!(shown(&below), want);
    let huge = page(
        "autosaveMonths=2000000000\nuiScale=max\npadSpeed=2000000000\nstreamApi=70000\n\
         viewerGuests=4294967295\nviewerCooldown=99999999999\nviewerApproval=4294967295\nvoteSeconds=4294967295\n\
         voteWait=4294967295\nvoteAuto=4294967295\nvoteDonation=99999999999\n\
         voteGuests=99999999999\nvoteExpense=99999999999\nvoteName=99999999999\n\
         voteExhibit=4294967295\n",
    );
    let want = [
        "Every 2000000000 months",
        "Large",
        "1000%",
        "0",
        "0",
        "4294967295",
        "5 min",
        "1",
        "10 min",
        "1440 min",
        "1",
        "1",
        "1",
        "0",
        "1",
        "1",
        "Traditional",
    ];
    assert_eq!(shown(&huge), want);
    assert_eq!(huge.port, PORT, "a port that is none is not kept");
    let bad = page(
        "autosaveMonths=x\nuiScale=x\npadSpeed=x\nstreamApi=x\nviewerGuests=x\n\
         voteSeconds=x\nvoteWait=x\nvoteAuto=x\nvoteDonation=x\nvoteGuests=x\nvoteExpense=x\nvoteName=x\n\
         voteExhibit=x\nsmoothScroll=x\n",
    );
    assert_eq!(shown(&bad), defaults);
}

#[test]
fn a_change_is_kept_at_once_and_nothing_else_is_written() {
    // In the order the file is written in.
    let ini = "autosaveMonths=7\npadSpeed=137\nuiScale=1.75\nviewerGuests=33\n";
    let user = User::new("write", ini);
    let mut page = user.page();
    let file = || std::fs::read_to_string(user.0.join("zoo.ini")).unwrap();
    let before = file();
    for tab in [Tab::Pad, Tab::Viewers, Tab::Votes, Tab::Obs, Tab::Game] {
        user.click(&mut page, Hit::Tab(tab));
    }
    assert_eq!(file(), before, "looking writes nothing");
    // From a value set by hand to the step after it, or before it.
    user.click(&mut page, Hit::Step(Set::Autosave, true));
    assert_eq!(user.setting(Set::Autosave).as_deref(), Some("12"));
    assert_eq!(file(), before.replace("=7", "=12"), "one line changed");
    for (set, up, want) in [
        (Set::Autosave, false, "6"),
        (Set::Size, false, "1"),
        (Set::Size, true, "auto"),
        (Set::Size, true, "max"),
        (Set::Size, true, "max"),
        (Set::Speed, false, "125"),
        (Set::Guests, true, "50"),
        (Set::Wait, false, "120"),
        (Set::VoteLength, true, "90"),
        (Set::VoteWait, false, "300"),
        (Set::Smooth, true, "1"),
        (Set::Smooth, true, "1"),
        (Set::Smooth, false, "0"),
    ] {
        user.click(&mut page, Hit::Step(set, up));
        assert_eq!(user.setting(set).as_deref(), Some(want), "{set:?}");
    }
    for (set, want) in [
        (Set::Invert, "1"),
        (Set::Invert, "0"),
        (Set::Approval, "1"),
        (Set::VoteAuto, "1"),
        (Set::VoteDonation, "0"),
        (Set::VoteGuests, "0"),
        (Set::VoteExpense, "1"),
        (Set::VoteName, "0"),
        (Set::VoteExhibit, "0"),
    ] {
        user.click(&mut page, Hit::Flip(set));
        assert_eq!(user.setting(set).as_deref(), Some(want), "{set:?}");
    }
    assert!(page.said.is_none());
    // The page opened again shows the same.
    assert_eq!(shown(&user.page()), shown(&page));
    // At each end the button does nothing, not even a write.
    for set in SETS.into_iter().filter(|s| !s.steps().is_empty()) {
        for up in [false, true] {
            while page.next(set, up).is_some() {
                user.click(&mut page, Hit::Step(set, up));
            }
            let end = file();
            user.click(&mut page, Hit::Step(set, up));
            assert_eq!(file(), end, "{set:?}");
        }
    }
    // No folder: the page says that nothing is kept.
    page.act(Hit::Flip(Set::Invert), None, |_| Ok(()));
    assert!(matches!(page.said, Some((_, true))));
}

#[test]
fn the_box_of_the_bots_writes_a_port_and_keeps_one_set_by_hand() {
    for (ini, port) in [("", PORT.to_string()), ("streamApi=8123\n", "8123".into())] {
        let user = User::new("port", ini);
        let mut page = user.page();
        if ini.is_empty() {
            user.click(&mut page, Hit::Flip(Set::Bots));
        }
        assert_eq!(page.port.to_string(), port);
        user.click(&mut page, Hit::Flip(Set::Bots));
        assert_eq!(user.setting(Set::Bots).as_deref(), Some("0"));
        user.click(&mut page, Hit::Flip(Set::Bots));
        assert_eq!(user.setting(Set::Bots), Some(port));
    }
}

/// A port that is held by the listener, and the same port freed.
fn held_port() -> (std::net::TcpListener, u16) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    (listener, port)
}

#[test]
fn a_port_that_cannot_be_opened_is_said_on_the_tab_of_the_bots() {
    let (held, port) = held_port();
    let user = User::new("busy", &format!("streamApi={port}\n"));
    let mut page = user.page();
    // Not asked on the first tab, nor drawn there.
    assert!(!page.blocked);
    user.click(&mut page, Hit::Tab(Tab::Obs));
    assert!(page.blocked);
    assert!(*page.line().0 == text::PORT_BUSY);
    assert_eq!(page.line().1, RED);
    // Drawn in red under the buttons, with the port, in both languages.
    let mut state = tests_state(true, [true, true]);
    let mut shot = |user: &User, fr: bool| {
        let mut page = user.page();
        user.click(&mut page, Hit::Tab(Tab::Obs));
        state.french = fr;
        state.settings = Some(page);
        crate::launcher::tests::drawn(&mut Fonts::new(), &state).pixels
    };
    let busy = [shot(&user, false), shot(&user, true)];
    assert_ne!(busy[0], busy[1]);
    // The box off: nothing to say. On again: asked again.
    user.click(&mut page, Hit::Flip(Set::Bots));
    assert!(!page.blocked);
    assert!(*page.line().0 == text::ALLOW_FIRST);
    user.click(&mut page, Hit::Flip(Set::Bots));
    assert!(page.blocked);
    // Another tab says nothing; the port is free when the tab comes back.
    user.click(&mut page, Hit::Tab(Tab::Game));
    assert!(!page.blocked);
    drop(held);
    user.click(&mut page, Hit::Tab(Tab::Obs));
    assert!(!page.blocked);
    assert!(page.line().0 == Tab::Obs.sets().1);
    assert_ne!(shot(&user, false), busy[0]);
    // A port held by a server of the game is as busy as one held by another program.
    let again = User::new("busy-game", &format!("streamApi={port}\n"));
    let mut page = again.page();
    let listener = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap();
    again.click(&mut page, Hit::Tab(Tab::Obs));
    assert!(page.blocked);
    drop(listener);
}

#[test]
fn the_address_and_the_key_are_copied_from_the_files_of_the_game_and_not_drawn() {
    let user = User::new("copy", "streamApi=8123\n");
    let mut page = user.page();
    user.click(&mut page, Hit::Tab(Tab::Obs));
    let copy = |page: &mut Page, what| {
        let mut text = String::new();
        page.act(Hit::Copy(what), Some(&user.0), |t| {
            text = t.into();
            Ok(())
        });
        text
    };
    // Made when they are missing, then the same.
    assert!(!user.0.join(stream::TOKEN_FILE).exists());
    let (url, key) = (
        copy(&mut page, Copied::Overlay),
        copy(&mut page, Copied::Key),
    );
    let read = |file| std::fs::read_to_string(user.0.join(file)).unwrap();
    assert_eq!(read(stream::OVERLAY_FILE).trim(), url);
    assert_eq!(read(stream::TOKEN_FILE).trim(), key);
    assert!(
        url.starts_with("http://127.0.0.1:8123/overlay?key="),
        "{url}"
    );
    assert_eq!(copy(&mut page, Copied::Overlay), url);
    assert_eq!(copy(&mut page, Copied::Key), key);
    assert!(matches!(page.said, Some((_, false))));
    // The page is the same whatever the key is.
    let mut state = tests_state(true, [true, true]);
    let mut shot = |page: Page| {
        state.settings = Some(page);
        crate::launcher::tests::drawn(&mut Fonts::new(), &state).pixels
    };
    let first = shot(page);
    let other = User::new("copy-other", "streamApi=8123\n");
    let mut page = other.page();
    other.click(&mut page, Hit::Tab(Tab::Obs));
    page.act(Hit::Copy(Copied::Key), Some(&other.0), |t| {
        assert_ne!(t, key);
        Ok(())
    });
    assert!(first == shot(page));
    // A clipboard or a folder that fails is said.
    let mut page = user.page();
    page.act(Hit::Copy(Copied::Key), Some(&user.0), |_| Err("no".into()));
    assert!(matches!(page.said, Some((_, true))));
    page.said = None;
    page.act(Hit::Copy(Copied::Key), None, |_| Ok(()));
    assert!(matches!(page.said, Some((_, true))));
}

/// Every page the launcher can show: each tab, the bots allowed or not, in each window height.
fn each_page(mut check: impl FnMut(&Page, usize, i32)) {
    let mut page = Page::open(None);
    for &tab in Tab::all(false) {
        for bots in [0, 1] {
            (page.tab, page.values[Set::Bots as usize]) = (tab, bots);
            for n in 0..=2 {
                for extra in [0, crate::launcher::trial::ROW] {
                    check(&page, n, extra);
                }
            }
        }
    }
}

#[test]
fn a_click_and_the_focus_reach_every_place_of_the_page() {
    each_page(|page, n, extra| {
        let places = page.places(n, extra);
        for (i, &(hit, [l, t, r, b])) in places.iter().enumerate() {
            assert_eq!(page.hit((l + r) / 2, (t + b) / 2, n, extra), Some(hit));
            assert!(l >= 24 && r <= W - 24 && b < height(n, extra), "{hit:?}");
            for &(other, [ol, ot, or, ob]) in &places[i + 1..] {
                assert!(r < ol || or < l || b < ot || ob < t, "{hit:?} {other:?}");
            }
        }
        for (x, y) in [(-1, -1), (i32::MAX, i32::MIN), (0, 0)] {
            assert_eq!(page.hit(x, y, n, extra), None);
        }
        // A step of the D-pad at a time, every place is found from the way back.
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
        assert_eq!(seen.len(), places.len());
        // The address and the key only once the bots are allowed.
        let copies = places.iter().filter(|p| matches!(p.0, Hit::Copy(_)));
        let on = page.tab == Tab::Obs && page.value(Set::Bots) != 0;
        assert_eq!(copies.count(), if on { 2 } else { 0 });
    });
}

#[test]
fn an_ios_app_has_the_viewers_and_the_votes_tabs_but_not_the_one_of_the_bots() {
    let page = Page::open(None);
    let tabs = |ios| {
        let places = page.places_of(Tab::all(ios), 2, 0).into_iter();
        let tabs = places.filter_map(|p| match p.0 {
            Hit::Tab(tab) => Some(tab),
            _ => None,
        });
        tabs.collect::<Vec<_>>()
    };
    let ios = [Tab::Game, Tab::Pad, Tab::Viewers, Tab::Votes];
    assert_eq!(tabs(false), [&ios[..], &[Tab::Obs]].concat());
    assert_eq!(tabs(true), ios);
}

#[test]
fn every_label_fits_in_both_languages_at_every_scale() {
    let h = height(2, 0);
    for pixels in [480, 600, 720, 960, 1200, 1440, 1920, 3840] {
        let (pw, ph) = picture_size(pixels, h);
        let fb = Framebuffer::new(pw, ph);
        let mut fonts = Fonts::new();
        // The width of the font drawn, in the pixels of the picture.
        let room = |launcher: i32| launcher * pw as i32 / W;
        for fr in [false, true] {
            let say = |tr: &Tr| to_cp1252(tr.get(fr));
            let mut page = Page::open(None);
            for &tab in Tab::all(false) {
                let width = fonts.bold.at(&fb).width(&say(tab.label()));
                assert!(width <= room(tab.width() - 8), "{tab:?} {fr} {pixels}");
                for (i, &set) in tab.sets().0.iter().enumerate() {
                    let (left, end) = match (set.steps().is_empty(), tab.cell(i)) {
                        (true, (_, left, right)) => (left + 20, right),
                        (false, _) => (24, LESS),
                    };
                    let width = fonts.body.at(&fb).width(&say(set.label()));
                    assert!(width <= room(end - left - 6), "{set:?} {fr} {pixels}");
                    // Every step, and a long value set by hand.
                    page.scale = UiScale::Fixed(12.75);
                    let hand = if set == Set::Size { CUSTOM } else { 119 };
                    for &value in set.steps().iter().chain([&hand]) {
                        page.values[set as usize] = value;
                        let value = to_cp1252(&page.shown(set, fr));
                        let width = fonts.body.at(&fb).width(&value);
                        let field = W - 48 - (LESS + 24);
                        assert!(width <= room(field - 6), "{set:?} {fr} {pixels}");
                    }
                }
            }
            for tr in [&text::COPY_OVERLAY, &text::COPY_KEY] {
                let width = fonts.bold.at(&fb).width(&say(tr));
                assert!(width <= room(212 - 8), "{fr} {pixels}");
            }
            for tr in [
                &text::ENHANCED_ONLY,
                &text::NOT_ENHANCED,
                &text::AUTOSAVE_NOTE,
                &text::PAD_NOTE,
                &text::OVERLAY_NOTE,
                &text::CHANNEL_NOTE,
                &text::CHANNEL_BAD,
                &text::VOTE_NOTE,
                &text::VOTE_CHAT,
                &text::VOTE_NEEDS,
                &text::BLOCKED_NOTE,
                &text::BLOCKED_TWICE,
                &text::BLOCKED_UNREADABLE,
                &text::ALLOW_FIRST,
                &text::COPIED,
                &text::COPY_FAILED,
                &text::NOT_KEPT,
            ] {
                let width = fonts.note.at(&fb).width(&say(tr));
                assert!(width <= room(W - 48), "{} {pixels}", tr.get(fr));
            }
            // The longest port.
            let busy = to_cp1252(&text::PORT_BUSY.fill(fr, &["65535"]));
            let width = fonts.note.at(&fb).width(&busy);
            assert!(width <= room(W - 48), "{fr} {pixels}");
            let width = fonts.body.at(&fb).width(&say(&text::SAVED_AT_ONCE));
            assert!(width <= room(W - 24 - 140), "{fr} {pixels}");
            // The label, and how many pixels it has: up to the first tab, a field or a button.
            let tabs = page.places(2, 0)[0].1[0];
            for (tr, pixels_of) in [
                (&text::SETTINGS, tabs - 24 - 6),
                (&text::BLOCKED, W - 48),
                (&text::EDIT, 86 - 8),
                (&text::ADD, 82 - 8),
                (&text::REMOVE, 68 - 8),
            ] {
                let width = fonts.bold.at(&fb).width(&say(tr));
                assert!(width <= room(pixels_of), "{} {pixels}", tr.get(fr));
            }
            for (tr, pixels_of) in [
                (&text::CHANNEL, FIELD_LEFT - 24 - 6),
                (&text::BLOCKED, W - 110 - 24 - 6),
                (&text::BLOCKED_NONE, W - 48 - 12),
            ] {
                let width = fonts.body.at(&fb).width(&say(tr));
                assert!(width <= room(pixels_of), "{} {pixels}", tr.get(fr));
            }
        }
    }
    for ink in [NOTE, AMBER[1], LEAF[2], RED] {
        assert!(contrast(ink, SAND[0]) >= 4.5, "{ink:?}");
    }
    // The last row and the line of help stay on the panel, in the lowest window too, and the line
    // touches nothing.
    each_page(|page, n, extra| {
        let (end, help) = (height(n, extra) - 50, page.tab.help(n, extra));
        let last = page.second_line().map_or(help, |_| help + LINE);
        assert!(last + 8 <= end, "{:?} {n} {extra}", page.tab);
        for (hit, [_, t, _, b]) in page.places(n, extra) {
            let at = format!("{hit:?} {n} {extra}");
            assert!(hit == Hit::Back || b + 3 <= end, "{at}");
            assert!(b + 1 < help - 5 || last + 5 < t - 1, "{at}");
        }
    });
}

#[test]
fn the_page_opens_over_the_main_one_and_goes_back() {
    let mut state = tests_state(true, [true, true]);
    let spots_of = |state: &State| spots(state, &state.asked(), state.extra());
    let main = spots_of(&state);
    let has = |spots: &focus::Spots, hit| spots.iter().any(|s| s.0 == hit);
    assert!(has(&main, Hit::Settings) && has(&main, Hit::Streamer));
    state.settings = Some(Page::open(None));
    let page = spots_of(&state);
    assert!(has(&page, Hit::Back) && !has(&page, Hit::Play));
    // A click lands on the page shown, not on the one under it.
    for (hit, [l, t, ..]) in page {
        assert_eq!(page_hit(&state, l + 1, t + 1, state.extra()), Some(hit));
    }
}
