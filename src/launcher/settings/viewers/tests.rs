use sdl3::mouse::MouseState;

use super::super::tests::User;
use super::super::{Set, Tab};
use super::*;
use crate::launcher::{focus, height, spots, tests_state};
use rustyzoo::stream::names::BLOCKLIST_FILE;
use rustyzoo::stream::twitch;

impl User {
    fn ini(&self) -> String {
        std::fs::read_to_string(self.0.join("zoo.ini")).unwrap()
    }

    fn words(&self) -> String {
        std::fs::read_to_string(self.0.join(BLOCKLIST_FILE)).unwrap()
    }

    /// The launcher on the Viewers tab of this folder.
    fn state(&self) -> State {
        let mut state = tests_state(true, [true, true]);
        let mut page = self.page();
        page.tab = Tab::Viewers;
        state.settings = Some(page);
        state
    }
}

fn page(state: &mut State) -> &mut Page {
    state.settings.as_mut().unwrap()
}

fn key(keycode: Keycode, keymod: Mod) -> Event {
    Event::KeyDown {
        timestamp: 0,
        window_id: 0,
        keycode: Some(keycode),
        scancode: None,
        keymod,
        repeat: false,
        which: 0,
        raw: 0,
    }
}

fn text(text: &str) -> Event {
    Event::TextInput {
        timestamp: 0,
        window_id: 0,
        text: text.into(),
    }
}

fn button(button: Button) -> Event {
    Event::GamepadButtonDown {
        timestamp: 0,
        which: 0u32.into(),
        button,
    }
}

fn down() -> Event {
    Event::MouseButtonDown {
        timestamp: 0,
        window_id: 0,
        which: 0,
        mouse_btn: MouseButton::Left,
        clicks: 1,
        x: 0.0,
        y: 0.0,
    }
}

/// What the loop of the launcher does with `event`, the pointer over `over`: whether the field
/// took it, and else what the page is asked.
fn feed(state: &mut State, user: &User, event: &Event, over: Option<Hit>) -> bool {
    let dir = Some(user.0.as_path());
    let paste = || Some("https://www.twitch.tv/Pasted_1/about\n".to_string());
    let taken = typed(state, Some(event), dir, |_, _, _| over, paste);
    if !taken {
        let places = spots(state, &state.asked(), state.extra());
        let now = std::time::Instant::now();
        let hit = focus::pad(state, Some(event), now, &places);
        if let Some(hit) = hit.or(over) {
            page(state).act(hit, dir, |_| panic!("no copy asked"));
        }
    }
    taken
}

#[test]
fn the_channel_is_kept_clean_when_its_field_is_left() {
    // What the file holds, what is typed in place of it, then the file and the field.
    for (ini, typed, file, shown, bad) in [
        ("", "A_Zoo1", "twitchChannel=a_zoo1\n", "a_zoo1", false),
        ("", "#a_zoo1", "twitchChannel=a_zoo1\n", "a_zoo1", false),
        (
            "twitchChannel=old\n",
            "https://www.twitch.tv/A_Zoo1/videos?x=y",
            "twitchChannel=a_zoo1\n",
            "a_zoo1",
            false,
        ),
        ("twitchChannel=old\n", "", "twitchChannel=\n", "", false),
        ("twitchChannel=old\n", "  ", "twitchChannel=\n", "", false),
        // Wrong: said, and the file keeps the last good one.
        (
            "twitchChannel=old\n",
            "a zoo",
            "twitchChannel=old\n",
            "a zoo",
            true,
        ),
        (
            "twitchChannel=old\n",
            "-1",
            "twitchChannel=old\n",
            "-1",
            true,
        ),
        ("twitchChannel=old\n", "0", "twitchChannel=old\n", "0", true),
        ("", "zoé", "", "zoé", true),
        // The same or nothing: nothing is written.
        ("", "", "", "", false),
        (
            "twitchChannel=old\n",
            "OLD",
            "twitchChannel=old\n",
            "old",
            false,
        ),
        (
            "twitchChannel=#Old\n",
            "#Old",
            "twitchChannel=#Old\n",
            "#Old",
            false,
        ),
    ] {
        for leave in 0..6 {
            let user = User::new("channel", &format!("padSpeed=137\n{ini}"));
            let mut state = user.state();
            page(&mut state).act(Hit::Field, Some(&user.0), |_| Ok(()));
            page(&mut state).channel.clear();
            assert!(feed(&mut state, &user, &text(typed), None));
            assert_eq!(page(&mut state).line().1, NOTE, "not while it is typed");
            match leave {
                0 => _ = feed(&mut state, &user, &key(Keycode::Return, Mod::NOMOD), None),
                1 => _ = feed(&mut state, &user, &key(Keycode::Escape, Mod::NOMOD), None),
                2 => _ = feed(&mut state, &user, &button(Button::East), None),
                3 => _ = feed(&mut state, &user, &Event::Quit { timestamp: 0 }, None),
                // The first click tells a wrong entry, the next one changes the tab or goes back.
                n => {
                    let over = [Hit::Tab(Tab::Game), Hit::Back][n - 4];
                    assert_eq!(feed(&mut state, &user, &down(), Some(over)), bad, "{typed}");
                    let tab = page(&mut state).tab;
                    assert_eq!(tab == Tab::Game, n == 4 && !bad, "{typed}");
                    page(&mut state).tab = Tab::Viewers;
                }
            }
            let page = page(&mut state);
            let file = format!("[RustyZoo]\npadSpeed=137\n{file}");
            assert_eq!(user.ini(), file, "{typed} {leave}");
            assert_eq!((page.channel.as_str(), page.typing), (shown, false));
            let said = page.line().0.get(false);
            assert_eq!(said == text::CHANNEL_BAD.get(false), bad, "{typed} {leave}");
            // The page opened again shows what the file holds.
            let kept = file.split_once("twitchChannel=").map_or("", |c| c.1.trim());
            assert_eq!(user.page().channel, kept);
        }
    }
}

#[test]
fn a_channel_set_by_hand_is_shown_and_0_is_none() {
    for (ini, shown, bad) in [
        ("", "", false),
        ("twitchChannel=\n", "", false),
        ("twitchChannel=0\n", "", false),
        ("twitchChannel=#My_Zoo\n", "#My_Zoo", false),
        ("twitchChannel=-1\n", "-1", true),
        ("twitchChannel=my zoo\n", "my zoo", true),
    ] {
        let user = User::new("channel-hand", ini);
        let mut page = user.page();
        page.tab = Tab::Viewers;
        assert_eq!(page.channel, shown);
        assert_eq!(page.line().1 == RED, bad, "{ini}");
        let before = user.ini();
        page.act(Hit::Field, Some(&user.0), |_| Ok(()));
        page.leave(Some(&user.0));
        assert_eq!(user.ini(), before, "looking writes nothing");
        // The game reads the same channel.
        assert_eq!(
            twitch::channel_name(shown).is_none() && !shown.is_empty(),
            bad
        );
    }
    // No folder: the page says that nothing is kept.
    let mut page = Page::open(None);
    page.typing = true;
    page.type_text("zoo");
    page.leave(None);
    assert_eq!(page.line().0.get(false), text::NOT_KEPT.get(false));
}

#[test]
fn the_keys_type_and_do_nothing_else_while_a_field_is_typed_in() {
    let user = User::new("typing", "");
    let mut state = user.state();
    // Return on the focused field starts it.
    state.focus = Some(Hit::Field);
    assert!(!feed(
        &mut state,
        &user,
        &key(Keycode::Return, Mod::NOMOD),
        None
    ));
    assert!(page(&mut state).typing);
    let before = user.ini();
    for keycode in [
        Keycode::Up,
        Keycode::Down,
        Keycode::Left,
        Keycode::Right,
        Keycode::Space,
        Keycode::Tab,
        Keycode::V,
        Keycode::A,
    ] {
        assert!(feed(&mut state, &user, &key(keycode, Mod::NOMOD), None));
        assert_eq!(state.focus, Some(Hit::Field), "{keycode:?}");
    }
    assert_eq!(state.pointer.wait(std::time::Instant::now()), None);
    assert!(page(&mut state).typing && page(&mut state).channel.is_empty());
    for typed in ["ab", " ", "é\n"] {
        assert!(feed(&mut state, &user, &text(typed), None));
    }
    assert_eq!(page(&mut state).channel, "ab é");
    for _ in 0..9 {
        feed(
            &mut state,
            &user,
            &key(Keycode::Backspace, Mod::NOMOD),
            None,
        );
    }
    assert_eq!(page(&mut state).channel, "");
    assert_eq!(user.ini(), before, "nothing is kept while it is typed");
    // Ctrl or Cmd and V paste, and a huge text is cut.
    for keymod in [Mod::LCTRLMOD, Mod::RCTRLMOD, Mod::LGUIMOD, Mod::RGUIMOD] {
        page(&mut state).channel.clear();
        assert!(feed(&mut state, &user, &key(Keycode::V, keymod), None));
        let pasted = "https://www.twitch.tv/Pasted_1/about";
        assert_eq!(page(&mut state).channel, pasted);
    }
    page(&mut state).type_text(&"x".repeat(100_000));
    assert_eq!(page(&mut state).channel.len(), LIMIT);
    page(&mut state).channel = "#Zoo".into();
    // Return keeps it and gives the keys back to the focus.
    assert!(feed(
        &mut state,
        &user,
        &key(Keycode::Return, Mod::NOMOD),
        None
    ));
    assert!(!page(&mut state).typing);
    assert!(user.ini().ends_with("twitchChannel=zoo\n"));
    assert!(!feed(
        &mut state,
        &user,
        &key(Keycode::Down, Mod::NOMOD),
        None
    ));
    assert_ne!(state.focus, Some(Hit::Field));
    assert!(!feed(&mut state, &user, &text("x"), None));
    assert_eq!(page(&mut state).channel, "zoo");
}

#[test]
fn a_gamepad_and_a_click_enter_the_field_and_leave_it() {
    let user = User::new("field-pad", "");
    let mut state = user.state();
    state.focus = Some(Hit::Field);
    for leave in [Button::South, Button::East] {
        assert!(!feed(&mut state, &user, &button(Button::South), None));
        assert!(page(&mut state).typing);
        assert!(feed(&mut state, &user, &button(leave), None));
        assert!(!page(&mut state).typing);
        assert_eq!(state.focus, Some(Hit::Field), "the page stays");
    }
    // The D-pad and the stick leave it and move the focus; a stick at rest does nothing.
    let stick = |value| Event::GamepadAxisMotion {
        timestamp: 0,
        which: 0u32.into(),
        axis: Axis::LeftY,
        value,
    };
    for event in [button(Button::DPadDown), stick(i16::MAX), stick(i16::MIN)] {
        state.focus = Some(Hit::Field);
        page(&mut state).typing = true;
        feed(&mut state, &user, &stick(300), None);
        assert!(page(&mut state).typing);
        assert!(!feed(&mut state, &user, &event, None));
        assert!(!page(&mut state).typing);
        assert_ne!(state.focus, Some(Hit::Field));
    }
    // A click on the field, again, then on a button, which acts.
    for _ in 0..2 {
        feed(&mut state, &user, &down(), Some(Hit::Field));
        assert!(page(&mut state).typing);
    }
    // A move of the pointer is not one.
    let motion = Event::MouseMotion {
        timestamp: 0,
        window_id: 0,
        which: 0,
        mousestate: MouseState::from_sdl_state(0),
        x: 1.0,
        y: 1.0,
        xrel: 1.0,
        yrel: 1.0,
    };
    feed(&mut state, &user, &motion, None);
    assert!(page(&mut state).typing);
    feed(&mut state, &user, &text("zoo"), None);
    feed(
        &mut state,
        &user,
        &down(),
        Some(Hit::Step(Set::Guests, true)),
    );
    assert!(!page(&mut state).typing);
    let ini = user.ini();
    assert!(ini.contains("twitchChannel=zoo\n") && ini.contains("viewerGuests=100\n"));
}

#[test]
fn an_on_screen_keyboard_is_asked_for_the_field_and_its_line() {
    let user = User::new("keyboard", "");
    for asks in [[false; 2], [true; 2]] {
        let mut state = user.state();
        state.asks = asks;
        assert_eq!(typed_at(&state), None);
        page(&mut state).typing = true;
        let [_, t, _, b] = typed_at(&state).unwrap();
        let help = Tab::Viewers.help(state.asked().len(), state.extra());
        assert!(t < help && help + 4 < b, "{asks:?}");
    }
}

#[test]
fn words_are_added_and_removed_in_the_file_at_once() {
    let user = User::new("words", "");
    let dir = Some(user.0.as_path());
    let mut state = user.state();
    page(&mut state).act(Hit::Words, dir, |_| Ok(()));
    let line = |state: &mut State| {
        let page = page(state);
        page.words_line(page.words.as_ref().unwrap()).0.get(false)
    };
    assert_eq!(line(&mut state), text::BLOCKED_NOTE.get(false));
    // Nothing to add: nothing is made.
    for none in ["", " ", "#", "!?"] {
        page(&mut state).words.as_mut().unwrap().typed = none.into();
        page(&mut state).act(Hit::Add, dir, |_| Ok(()));
        assert!(!user.0.join(BLOCKLIST_FILE).exists(), "{none:?}");
    }
    page(&mut state).words.as_mut().unwrap().typed.clear();
    std::fs::write(user.0.join(BLOCKLIST_FILE), "# mine\nTurnip\n\n").unwrap();
    // Typed, then Return: the field is empty again and the next word can be typed.
    feed(&mut state, &user, &down(), Some(Hit::Field));
    for word in ["Leek", " Zoé "] {
        feed(&mut state, &user, &text(word), None);
        assert!(feed(
            &mut state,
            &user,
            &key(Keycode::Return, Mod::NOMOD),
            None
        ));
        assert!(page(&mut state).typing);
    }
    assert_eq!(user.words(), "# mine\nTurnip\n\nLeek\nZoé\n");
    // Twice: said, the word stays in the field; the button Add does the same.
    feed(&mut state, &user, &text("TURN1P"), None);
    feed(&mut state, &user, &key(Keycode::Return, Mod::NOMOD), None);
    assert_eq!(line(&mut state), text::BLOCKED_TWICE.get(false));
    feed(&mut state, &user, &text("s"), None);
    assert_eq!(line(&mut state), text::BLOCKED_NOTE.get(false));
    feed(&mut state, &user, &down(), Some(Hit::Add));
    assert!(page(&mut state).typing, "Add keeps the field");
    assert_eq!(user.words(), "# mine\nTurnip\n\nLeek\nZoé\nTURN1Ps\n");
    // Return without a word leaves the field, and Remove takes the word of its row.
    feed(&mut state, &user, &key(Keycode::Return, Mod::NOMOD), None);
    assert!(!page(&mut state).typing);
    page(&mut state).act(Hit::Remove(1), dir, |_| Ok(()));
    assert_eq!(user.words(), "# mine\nTurnip\n\nZoé\nTURN1Ps\n");
    page(&mut state).act(Hit::Remove(usize::MAX), dir, |_| Ok(()));
    let list = page(&mut state).words.as_ref().unwrap().list.clone();
    assert_eq!(list.unwrap(), ["Turnip", "Zoé", "TURN1Ps"]);
    // Back goes to the tab, then to the launcher; the channel was never touched.
    assert!(page(&mut state).close_words() && !page(&mut state).close_words());
    assert_eq!(page(&mut state).tab, Tab::Viewers);
    assert_eq!(user.ini(), "[RustyZoo]\n");
}

#[test]
fn a_list_that_cannot_be_read_is_said_and_left_alone() {
    let user = User::new("words-unreadable", "");
    let dir = Some(user.0.as_path());
    let file = user.0.join(BLOCKLIST_FILE);
    let mut page = user.page();
    page.act(Hit::Words, dir, |_| Ok(()));
    page.words.as_mut().unwrap().typed = "Leek".into();
    // It goes bad while the page is open.
    std::fs::create_dir(&file).unwrap();
    page.act(Hit::Add, dir, |_| Ok(()));
    let line = |page: &Page| page.words_line(page.words.as_ref().unwrap()).0.get(false);
    assert_eq!(line(&page), text::BLOCKED_UNREADABLE.get(false));
    assert!(file.is_dir());
    for page in [&mut user.page(), &mut Page::open(None)] {
        page.act(Hit::Words, dir.filter(|_| page.kept.is_empty()), |_| Ok(()));
        assert_eq!(line(page), text::BLOCKED_UNREADABLE.get(false));
        let places = page.places(2, 0);
        assert!(places.iter().all(|p| p.0 == Hit::Back), "{places:?}");
    }
}

/// A page of `count` blocked words, not in a file.
fn listed(count: usize) -> Page {
    let mut page = Page::open(None);
    page.tab = Tab::Viewers;
    page.words = Some(Words {
        typed: String::new(),
        list: Some((0..count).map(|i| format!("word {i}")).collect()),
        top: 0,
    });
    page
}

fn removes(page: &Page, n: usize, extra: i32) -> Vec<usize> {
    let places = page.places(n, extra).into_iter();
    let rows = places.filter_map(|p| match p.0 {
        Hit::Remove(i) => Some(i),
        _ => None,
    });
    rows.collect()
}

#[test]
fn a_long_list_scrolls_and_the_focus_reaches_each_word() {
    for (n, extra) in [(0, 0), (1, 0), (2, 0), (2, crate::launcher::trial::ROW)] {
        for count in [0, 1, 3, 40] {
            let mut page = listed(count);
            let rows = removes(&page, n, extra).len();
            assert!(rows == count.min(rows) && (count < 3 || rows >= 3));
            for (i, &(hit, [l, t, r, b])) in page.places(n, extra).iter().enumerate() {
                assert_eq!(page.hit((l + r) / 2, (t + b) / 2, n, extra), Some(hit));
                assert!(hit == Hit::Back || b + 1 < height(n, extra) - 52, "{hit:?}");
                for &(other, [ol, ot, or, ob]) in &page.places(n, extra)[i + 1..] {
                    assert!(r < ol || or < l || b < ot || ob < t, "{hit:?} {other:?}");
                }
            }
            for (by, first) in [
                (i32::MIN, 0),
                (1, 1.min(count - rows)),
                (i32::MAX, count - rows),
                (3, count - rows),
                (i32::MIN, 0),
            ] {
                page.scroll(by, n, extra);
                let want: Vec<_> = (first..first + rows).collect();
                assert_eq!(removes(&page, n, extra), want, "{by}");
            }
            // Down from Add through every word to Back, then up from the last one.
            let go = |page: &mut Page, at, dir| {
                let places = page.places(n, extra);
                let to = page.roll(at, dir, &places);
                to.or_else(|| focus::step(&places, at, dir)).unwrap()
            };
            let mut at = Hit::Add;
            for i in 0..count {
                at = go(&mut page, at, Dir::Down);
                assert_eq!(at, Hit::Remove(i));
            }
            assert_eq!(go(&mut page, at, Dir::Down), Hit::Back);
            for i in (1..count).rev() {
                let to = go(&mut page, Hit::Remove(i), Dir::Up);
                assert_eq!(to, Hit::Remove(i - 1));
            }
        }
    }
}
