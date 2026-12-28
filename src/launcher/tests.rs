use super::*;
use rustyzoo::text::Font;
use sdl3::mouse::MouseButton;

/// A folder below the system's temporary folder, removed on drop.
struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Temp {
        let dir = std::env::temp_dir().join(format!("rustyzoo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn install(tree: &Temp) -> PathBuf {
    let dir = tree.0.join("game");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("zoo.ini"), b"[resource]\npath=.\n").unwrap();
    dir
}

#[test]
fn the_launcher_shows_without_a_folder_or_an_answer() {
    let dir = Path::new("game");
    let both = [true, true];
    assert!(!needed(Some(dir), [Some(true), Some(false)], both));
    assert!(!needed(Some(dir), [Some(false), Some(false)], both));
    assert!(needed(None, [Some(true), Some(true)], both));
    assert!(needed(Some(dir), [None, Some(true)], both));
    assert!(needed(Some(dir), [Some(true), None], both));
    assert!(needed(None, [None, None], both));
}

#[test]
fn a_pick_that_failed_is_said_and_a_closed_picker_changes_nothing() {
    let tree = Temp::new("launcher-pick");
    let mut state = State::new(None, [None, None], [true, true]);
    state.french = false;
    state.pick_done(Ok(None));
    assert!(state.folder.is_none() && state.trials.note.is_none());
    state.pick_done(Err("the folder holds no zoo.ini".into()));
    assert!(state.folder.is_none());
    let note = state.trials.note.clone().unwrap();
    assert!(
        note.contains("not imported") && note.contains("no zoo.ini"),
        "{note}"
    );
    state.french = true;
    state.pick_done(Err("x".into()));
    assert!(state.trials.note.as_deref().unwrap().contains("importé"));
    let game = install(&tree);
    state.pick_done(Ok(Some(game.clone())));
    assert_eq!(state.folder, Some(game));
}

#[test]
fn a_question_not_asked_neither_shows_nor_waits() {
    let dir = Path::new("game");
    let none = [None, None];
    assert!(!needed(Some(dir), none, [false, false]));
    assert!(needed(None, none, [false, false]));
    assert!(!needed(Some(dir), [Some(true), None], [true, false]));
    assert!(needed(Some(dir), [None, Some(true)], [true, false]));
    assert!(needed(Some(dir), [Some(true), None], [false, true]));
    let tree = Temp::new("launcher-asks");
    let game = install(&tree);
    let mut state = State::new(Some(game), none, [false, true]);
    assert_eq!(*state.asked(), [1]);
    assert!(!state.playable());
    state.answers[1] = Some(false);
    assert!(state.playable());
    let state = State::new(state.folder, none, [false, false]);
    assert!(state.asked().is_empty() && state.playable());
    // No empty gap: the rest moves up, the first slot holds the one question.
    assert_eq!(height(2, 0), H + PROFILE_ROW);
    assert_eq!(height(1, 0), H + PROFILE_ROW - ROW);
    assert_eq!(height(0, 0), H + PROFILE_ROW - 2 * ROW);
    assert_eq!(place(Hit::Play, 1, 0)[3], place(Hit::Play, 2, 0)[3] - ROW);
    assert_eq!(
        hit(30, 188 + PROFILE_ROW, &Shown::of([1]), 0),
        Some(Hit::Answer(1, true))
    );
    assert_eq!(hit(30, 230 + PROFILE_ROW, &Shown::of([1]), 0), None);
    assert_eq!(hit(30, 150, &Shown::of([]), 0), None);
    assert_eq!(
        hit(W - 50, 276 + PROFILE_ROW - 2 * ROW, &Shown::of([]), 0),
        None
    );
    assert_eq!(
        hit(50, 310 + PROFILE_ROW - 2 * ROW, &Shown::of([]), 0),
        Some(Hit::Quit)
    );
}

#[test]
fn a_trial_folder_is_said_to_be_a_trial() {
    let tree = Temp::new("launcher-trial");
    let game = install(&tree);
    let mut state = State::new(Some(game.clone()), [None, None], [true, true]);
    state.french = false;
    assert_eq!(status(&state), "Zoo Tycoon found (English)");
    std::fs::write(game.join("zoodemo.exe"), b"x").unwrap();
    state.set_folder(Some(game.clone()));
    state.french = false;
    assert!(
        status(&state).starts_with("Free trial"),
        "{}",
        status(&state)
    );
    assert!(status(&state).contains("full game"));
    state.french = true;
    assert!(status(&state).starts_with("Démo gratuite"));
    // A trial is still a game to play: only the words change.
    assert!(state.language.is_some());
    // A folder that is not an install, or none, is never said to be a trial.
    state.set_folder(Some(tree.0.join("missing")));
    assert!(!status(&state).contains("trial") && !status(&state).contains("Démo"));
    state.set_folder(None);
    assert!(!status(&state).contains("trial") && !status(&state).contains("Démo"));
}

#[test]
fn play_needs_a_folder_that_opens_and_both_answers() {
    let tree = Temp::new("launcher-play");
    let game = install(&tree);
    let mut state = State::new(None, [None, None], [true, true]);
    assert!(!state.playable());
    state.answers = [Some(true), Some(false)];
    assert!(!state.playable());
    state.set_folder(Some(tree.0.join("missing")));
    assert!(!state.playable());
    // The system language decides without a game folder: the words are checked in both.
    state.french = false;
    assert_eq!(status(&state), "No Zoo Tycoon install in this folder");
    state.french = true;
    assert_eq!(
        status(&state),
        "Aucune installation de Zoo Tycoon dans ce dossier"
    );
    state.set_folder(Some(game.clone()));
    assert!(state.playable());
    assert_eq!(status(&state), "Zoo Tycoon found (English)");
    state.answers[1] = None;
    assert!(!state.playable());
    let state = State::new(Some(game), [Some(false), Some(false)], [true, true]);
    assert!(state.playable());
}

#[test]
fn play_keeps_the_folder_and_the_answers() {
    let tree = Temp::new("launcher-save");
    let game = install(&tree);
    let user = tree.0.join("user");
    assert_eq!(answers(Some(&user)), [None, None]);
    assert_eq!(answers(None), [None, None]);
    State::new(Some(game.clone()), [Some(true), Some(false)], [true, true])
        .save(&user)
        .unwrap();
    assert_eq!(answers(Some(&user)), [Some(true), Some(false)]);
    let ini = std::fs::read_to_string(user.join("zoo.ini")).unwrap();
    assert!(
        ini.contains("startStats=1") && ini.contains("crashReports=0"),
        "{ini}"
    );
    assert!(ini.contains(&format!("data={}", game.display())), "{ini}");
    // An unanswered question keeps the answer already there.
    State::new(None, [None, Some(true)], [true, true])
        .save(&user)
        .unwrap();
    assert_eq!(answers(Some(&user)), [Some(true), Some(true)]);
    // A question not asked is never written.
    let other = tree.0.join("other");
    State::new(None, [Some(true), Some(true)], [false, true])
        .save(&other)
        .unwrap();
    assert_eq!(answers(Some(&other)), [None, Some(true)]);
}

#[test]
fn clicks_land_on_their_places() {
    assert_eq!(hit(400, 97, &Shown::of([0, 1]), 0), Some(Hit::Browse));
    assert_eq!(
        hit(30, 188 + PROFILE_ROW, &Shown::of([0, 1]), 0),
        Some(Hit::Answer(0, true))
    );
    assert_eq!(
        hit(100, 252 + PROFILE_ROW, &Shown::of([0, 1]), 0),
        Some(Hit::Answer(1, false))
    );
    assert_eq!(
        hit(50, 310 + PROFILE_ROW, &Shown::of([0, 1]), 0),
        Some(Hit::Quit)
    );
    assert_eq!(
        hit(W - 30, 329 + PROFILE_ROW, &Shown::of([0, 1]), 0),
        Some(Hit::Play)
    );
    assert_eq!(
        hit(W - 50, 276 + PROFILE_ROW, &Shown::of([0, 1]), 0),
        Some(Hit::Privacy)
    );
    assert_eq!(hit(200, 200, &Shown::of([0, 1]), 0), None);
    assert_eq!(hit(-1, -1, &Shown::of([0, 1]), 0), None);
    assert_eq!(hit(i32::MAX, i32::MIN, &Shown::of([0, 1]), 0), None);
}

#[test]
fn the_update_page_has_three_choices_and_the_box() {
    for n in 0..=2 {
        let at = |hit| {
            let [l, t, r, b] = update_places(n, 0)
                .into_iter()
                .find(|p| p.0 == hit)
                .unwrap()
                .1;
            ((l + r) / 2, (t + b) / 2)
        };
        for hit in [Hit::Skip, Hit::Later, Hit::Install, Hit::Updates] {
            let (x, y) = at(hit);
            assert_eq!(update_hit(x, y, n, 0), Some(hit), "{hit:?} with {n}");
        }
        assert_eq!(update_hit(i32::MAX, i32::MIN, n, 0), None);
        assert_eq!(update_hit(-1, -1, n, 0), None);
        // The buttons keep the place of Quit and Play, and do not overlap.
        assert_eq!(update_places(n, 0)[2].1, place(Hit::Play, n, 0));
        assert!(update_places(n, 0)[0].1[2] < update_places(n, 0)[1].1[0]);
        assert!(update_places(n, 0)[1].1[2] < update_places(n, 0)[2].1[0]);
        assert!(update_places(n, 0)[3].1[3] < place(Hit::Quit, n, 0)[1]);
    }
    // On the launcher the box sits between Quit and Play, and moves up with them.
    assert_eq!(
        hit(200, 323 + PROFILE_ROW, &Shown::of([0, 1]), 0),
        Some(Hit::Updates)
    );
    assert_eq!(
        hit(200, 323 + PROFILE_ROW - ROW, &Shown::of([1]), 0),
        Some(Hit::Updates)
    );
    assert_eq!(
        hit(200, 323 + PROFILE_ROW - 2 * ROW, &Shown::of([]), 0),
        Some(Hit::Updates)
    );
    assert_eq!(
        hit(200, 305 + PROFILE_ROW - 2 * ROW, &Shown::of([]), 0),
        Some(Hit::Show)
    );
}

#[test]
fn the_update_page_and_the_box_are_drawn() {
    let tree = Temp::new("launcher-update");
    let mut state = State::new(
        Some(install(&tree)),
        [Some(true), Some(true)],
        [false, false],
    );
    let mut fonts = Fonts::new();
    let mut draw = |state: &State| {
        let mut fb = Framebuffer::new(W as u32, height(0, 0) as u32);
        paint(&mut fb, &mut fonts, state);
        fb.pixels
    };
    let plain = draw(&state);
    state.updates = Some(true);
    let boxed = draw(&state);
    assert_ne!(plain, boxed);
    state.updates = Some(false);
    assert_ne!(boxed, draw(&state));
    state.offer = Some(update::Offer {
        version: "9.9.9".into(),
        url: "https://example.org/a".into(),
        sha256: [0; 32],
        changelog: Vec::new(),
        page: None,
    });
    let page = draw(&state);
    // An install that cannot update itself: another hint and button.
    state.offer.as_mut().unwrap().page = Some("https://example.org/p".into());
    assert_ne!(page, draw(&state));
    state.offer.as_mut().unwrap().page = None;
    state.note = Some("Not updated: x. Nothing was changed.".into());
    assert_ne!(page, draw(&state));
    state.busy = true;
    assert_ne!(page, draw(&state));
}

#[test]
fn languages_are_named_and_long_folders_cut_at_the_start() {
    assert_eq!(language_name(1036, false), "French");
    assert_eq!(language_name(2057, false), "English");
    assert_eq!(language_name(0, false), "language 0");
    assert_eq!(language_name(1036, true), "français");
    assert_eq!(language_name(0, true), "langue 0");
    let font = Font::request("Arial", "9");
    assert_eq!(fit(&font, "C:\\Zoo", 330), b"C:\\Zoo");
    let long = format!("{}\\Zoo Tycoon", "x".repeat(500));
    let short = fit(&font, &long, 330);
    assert!(short.starts_with(b"...") && short.ends_with(b"\\Zoo Tycoon"));
    assert!(font.width(&short) <= 330);
    assert!(fit(&font, "abc", 0).is_empty());
}

#[test]
fn the_picture_follows_the_window_density() {
    use draw::px;
    let tree = Temp::new("launcher-density");
    let state = State::new(
        Some(install(&tree)),
        [Some(true), Some(false)],
        [true, true],
    );
    let h = height(2, 0);
    let mut fonts = Fonts::new();
    // A window of W * SCALE points at densities 1, 1.5 and 2.
    for (pixels, ppem) in [(960, 24), (1440, 36), (1920, 48)] {
        let (pw, ph) = picture_size(pixels, h);
        assert_eq!((pw, ph), (pixels, h as u32 * pixels / W as u32));
        let mut fb = Framebuffer::new(pw, ph);
        paint(&mut fb, &mut fonts, &state);
        // The layout keeps its sizes; the text is drawn at the picture's.
        assert_eq!(fonts.body.ppem(), 12);
        assert_eq!(fonts.body.at(&fb).ppem(), ppem);
        // A place is drawn where a click maps back to it.
        let at = |x, y| {
            let i = (px(&fb, y) as usize * pw as usize + px(&fb, x) as usize) * 4;
            <[u8; 3]>::try_from(&fb.pixels[i..i + 3]).unwrap()
        };
        let [l, t, ..] = place(Hit::Play, 2, 0);
        assert_eq!(at(l + 3, t + 3), LEAF[0]);
        let back = (
            px(&fb, l + 3) * W / pw as i32,
            px(&fb, t + 3) * W / pw as i32,
        );
        assert_eq!(hit(back.0, back.1, &Shown::of([0, 1]), 0), Some(Hit::Play));
        let [x, top, ..] = place(Hit::Answer(0, true), 2, 0);
        assert_eq!(at(x + 6, top + 6), LEAF[2]);
    }
    // No size yet, a window narrower than the drawing, a huge one.
    assert_eq!(picture_size(0, h), (W as u32, h as u32));
    assert_eq!(picture_size(100, h), (W as u32, h as u32));
    assert_eq!(picture_size(u32::MAX, h), (W as u32 * 8, h as u32 * 8));
    assert_eq!(picture_size(960, -5), (960, 2));
}

/// The pixel at the middle of the dot of a radio button.
fn dot(fb: &Framebuffer, question: usize, yes: bool, n: usize) -> [u8; 3] {
    let [x, top, ..] = place(Hit::Answer(question, yes), n, 0);
    let at = ((top + 6) * W + x + 6) as usize * 4;
    fb.pixels[at..at + 3].try_into().unwrap()
}

#[test]
fn a_reopened_launcher_shows_every_answer_already_set() {
    let tree = Temp::new("launcher-reopen-layout");
    let game = install(&tree);
    let user = tree.0.join("user");
    State::new(Some(game.clone()), [Some(true), Some(false)], [true, true])
        .save(&user)
        .unwrap();
    // What a start reads back from the kept settings.
    let mut state = State::new(Some(game), answers(Some(&user)), [true, true]);
    state.updates = Some(false);
    assert!(state.playable());
    assert_eq!(status(&state), "Zoo Tycoon found (English)");
    let mut fb = Framebuffer::new(W as u32, height(2, 0) as u32);
    paint(&mut fb, &mut Fonts::new(), &state);
    let (on, off) = (LEAF[2], FIELD);
    assert_eq!(dot(&fb, 0, true, 2), on);
    assert_eq!(dot(&fb, 0, false, 2), off);
    assert_eq!(dot(&fb, 1, true, 2), off);
    assert_eq!(dot(&fb, 1, false, 2), on);
    let mut other = Framebuffer::new(W as u32, height(2, 0) as u32);
    state.updates = Some(true);
    paint(&mut other, &mut Fonts::new(), &state);
    assert_ne!(fb.pixels, other.pixels);
}

#[test]
fn play_in_a_reopened_launcher_keeps_the_changes() {
    let tree = Temp::new("launcher-reopen-save");
    let game = install(&tree);
    let user = tree.0.join("user");
    let both = [true, true];
    State::new(Some(game.clone()), [Some(true), Some(true)], both)
        .save(&user)
        .unwrap();
    let mut state = State::new(Some(game.clone()), answers(Some(&user)), both);
    state.answers = [Some(false), Some(true)];
    state.updates = Some(false);
    let args = finish(Ok(true), true, state, Some(&user));
    assert_eq!(
        args,
        Some(vec!["--data".into(), game.clone().into_os_string()])
    );
    assert_eq!(answers(Some(&user)), [Some(false), Some(true)]);
    assert!(!update::enabled(Some(&user)));
    // The box back on is kept too.
    let mut state = State::new(Some(game), answers(Some(&user)), both);
    state.updates = Some(true);
    finish(Ok(true), true, state, Some(&user)).unwrap();
    assert!(update::enabled(Some(&user)));
}

#[test]
fn closing_a_reopened_launcher_without_play_changes_nothing() {
    let tree = Temp::new("launcher-reopen-quit");
    let game = install(&tree);
    let user = tree.0.join("user");
    let both = [true, true];
    State::new(Some(game.clone()), [Some(true), Some(true)], both)
        .save(&user)
        .unwrap();
    let before = std::fs::read_to_string(user.join("zoo.ini")).unwrap();
    let mut state = State::new(Some(tree.0.clone()), [Some(false), Some(false)], both);
    state.updates = Some(false);
    assert_eq!(finish(Ok(false), true, state, Some(&user)), None);
    assert_eq!(
        std::fs::read_to_string(user.join("zoo.ini")).unwrap(),
        before
    );
    assert_eq!(answers(Some(&user)), [Some(true), Some(true)]);
}

#[test]
fn the_text_is_smoothed_at_every_display_scale_and_readable() {
    let tree = Temp::new("launcher-smooth");
    let state = State::new(Some(install(&tree)), [None, None], [true, true]);
    let mut fonts = Fonts::new();
    // The note under the first question: 11 ppem, 14 and 17 in the band drawn without smoothing.
    let note = [24, 163 + PROFILE_ROW, 300, 174 + PROFILE_ROW];
    for pixels in [480, 600, 720, 960] {
        let (pw, ph) = picture_size(pixels, height(2, 0));
        let mut fb = Framebuffer::new(pw, ph);
        paint(&mut fb, &mut fonts, &state);
        assert!(colours(&fb, note) > 4, "{pixels}");
    }
    for ground in [SAND[0], SAND[1], FIELD] {
        for (name, ink) in [("note", NOTE), ("link", LINK), ("red", RED), ("ink", INK)] {
            assert!(contrast(ink, ground) >= 4.5, "{name} on {ground:?}");
        }
    }
    assert!(contrast(NOTE, SAND[0]) >= 7.0);
}

#[test]
fn the_launcher_shows_at_every_start_unless_switched_off() {
    // (setup, env, box, needed) -> shown
    assert!(wanted(false, false, true, false));
    assert!(wanted(false, false, true, true));
    assert!(!wanted(false, false, false, false));
    assert!(wanted(false, false, false, true));
    // ZT_DATA_DIR: not shown, whatever the box and the need.
    assert!(!wanted(false, true, true, true));
    assert!(!wanted(false, true, false, false));
    // `--setup` and Shift: always, even with ZT_DATA_DIR.
    assert!(wanted(true, true, false, false));
    assert!(wanted(true, false, false, false));
}

#[test]
fn the_show_box_is_kept_in_the_settings() {
    let tree = Temp::new("launcher-show-box");
    let user = tree.0.join("user");
    assert!(shown_at_start(None) && shown_at_start(Some(&user)));
    let mut state = State::new(None, [None, None], [false, false]);
    assert!(state.at_start);
    // Untouched: the box is not written (only the version choice is, see below).
    state.save(&user).unwrap();
    let ini = std::fs::read_to_string(user.join("zoo.ini")).unwrap();
    assert!(!ini.contains("showLauncher"), "{ini}");
    state.at_start = false;
    state.save(&user).unwrap();
    assert!(!shown_at_start(Some(&user)));
    let ini = std::fs::read_to_string(user.join("zoo.ini")).unwrap();
    assert!(ini.contains("showLauncher=0"), "{ini}");
    state.at_start = true;
    state.save(&user).unwrap();
    assert!(shown_at_start(Some(&user)));
    // The box is drawn: ticked and cleared differ.
    let mut state = State::new(Some(install(&tree)), [None, None], [false, false]);
    let mut fonts = Fonts::new();
    let mut draw = |on: bool| {
        state.at_start = on;
        let mut fb = Framebuffer::new(W as u32, height(0, 0) as u32);
        paint(&mut fb, &mut fonts, &state);
        fb.pixels
    };
    assert_ne!(draw(true), draw(false));
}

/// The ini text of the settings folder.
fn ini(user: &Path) -> String {
    std::fs::read_to_string(user.join("zoo.ini")).unwrap_or_default()
}

#[test]
fn the_version_choice_is_preselected_from_the_setting() {
    let tree = Temp::new("launcher-edition-preselect");
    let user = tree.0.join("user");
    let (f, e) = (Profile::Faithful, Profile::Enhanced);
    // Missing: Original.
    assert_eq!(kept_profile(None), f);
    assert_eq!(kept_profile(Some(&user)), f);
    for (text, want) in [
        ("enhanced", e),
        ("faithful", f),
        ("fast", f),
        ("", f),
        ("0", f),
    ] {
        userdir::save(&user, profile::SECTION, profile::KEY, text).unwrap();
        assert_eq!(kept_profile(Some(&user)), want, "{text:?}");
    }
    // The chosen radio button is the one drawn on.
    let game = install(&tree);
    let dot = |p: Profile, shown: Profile| {
        let mut state = State::new(Some(game.clone()), [None, None], [false, false]);
        state.profile = shown;
        let mut fb = Framebuffer::new(W as u32, height(0, 0) as u32);
        paint(&mut fb, &mut Fonts::new(), &state);
        let [x, top, ..] = place(Hit::Edition(p), 0, 0);
        let at = ((top + 6) * W + x + 6) as usize * 4;
        <[u8; 3]>::try_from(&fb.pixels[at..at + 3]).unwrap()
    };
    assert_eq!((dot(f, f), dot(e, f)), (LEAF[2], FIELD));
    assert_eq!((dot(f, e), dot(e, e)), (FIELD, LEAF[2]));
    assert_eq!(hit(150, 154, &Shown::of([0, 1]), 0), Some(Hit::Edition(f)));
    assert_eq!(hit(260, 154, &Shown::of([]), 0), Some(Hit::Edition(e)));
    assert_eq!(
        hit(260, 154 + trial::ROW, &Shown::of([1]), trial::ROW),
        Some(Hit::Edition(e))
    );
}

#[test]
fn play_keeps_the_version_and_quit_does_not() {
    let tree = Temp::new("launcher-edition-save");
    let game = install(&tree);
    let user = tree.0.join("user");
    let none = [false, false];
    for (chosen, text) in [
        (Profile::Enhanced, "profile=enhanced"),
        (Profile::Faithful, "profile=faithful"),
    ] {
        let mut state = State::new(Some(game.clone()), [None, None], none);
        state.profile = chosen;
        // Quit changes nothing.
        let before = ini(&user);
        assert_eq!(finish(Ok(false), true, state, Some(&user)), None);
        assert_eq!(ini(&user), before);
        let mut state = State::new(Some(game.clone()), [None, None], none);
        state.profile = chosen;
        finish(Ok(true), true, state, Some(&user)).unwrap();
        assert!(ini(&user).contains(text), "{}", ini(&user));
        // The next start preselects it, and a run without a flag takes it; the flag still wins.
        let kept = kept_profile(Some(&user));
        assert_eq!(kept, chosen);
        let setting = userdir::setting(&user, profile::SECTION, profile::KEY);
        assert_eq!(profile::resolve(None, setting.as_deref()), chosen);
        let other = if chosen == Profile::Faithful {
            Profile::Enhanced
        } else {
            Profile::Faithful
        };
        assert_eq!(profile::resolve(Some(other), setting.as_deref()), other);
    }
}

#[test]
fn the_changelog_button_is_in_the_header_and_its_page_has_a_way_back() {
    for n in 0..=2 {
        let [l, t, r, b] = place(Hit::Changelog, n, 0);
        let (x, y) = ((l + r) / 2, (t + b) / 2);
        let asked = Shown::new((0..n).collect(), true, true, true);
        assert_eq!(hit(x, y, &asked, 0), Some(Hit::Changelog), "{n}");
        // Above the panel, so it never covers another place.
        assert!(b < 58);
        for (other, _) in PLACES.iter().filter(|p| p.0 != Hit::Changelog) {
            let [ol, ot, or, ob] = place(*other, n, 0);
            assert!(r < ol || or < l || b < ot || ob < t, "{other:?}");
        }
        let [bl, bt, ..] = place(Hit::Quit, n, 0);
        assert_eq!(log_hit(bl + 1, bt + 1, n, 0), Some(Hit::Back));
        assert_eq!(log_hit(x, y, n, 0), None);
        assert_eq!(log_hit(i32::MIN, i32::MAX, n, 0), None);
    }
}

#[test]
fn the_report_button_is_in_the_header_when_the_build_sends_reports() {
    let mut fonts = Fonts::new();
    let mut state = State::new(None, [Some(true); 2], [false; 2]);
    for n in 0..=2 {
        let [l, t, r, b] = place(Hit::Report, n, 0);
        let (x, y) = ((l + r) / 2, (t + b) / 2);
        // In the header, beside the changelog button and over nothing else.
        assert!(b < 58 && r < place(Hit::Changelog, n, 0)[0]);
        for (other, _) in PLACES.iter().filter(|p| p.0 != Hit::Report) {
            let [ol, ot, or, ob] = place(*other, n, 0);
            assert!(r < ol || or < l || b < ot || ob < t, "{other:?}");
        }
        let shown = |report| Shown::new((0..n).collect(), true, true, report);
        assert_eq!(hit(x, y, &shown(true), 0), Some(Hit::Report), "{n}");
        assert!(press::is_button(Hit::Report));
        assert_eq!(hit(x, y, &shown(false), 0), None, "{n}");
        assert_eq!(hit(i32::MIN, i32::MAX, &shown(true), 0), None);
    }
    // It is drawn only with the switch, in both languages, with the words of the game's button.
    assert_eq!(text::FORM_TITLE.get(false), rustyzoo::bugreport::BUTTON.0);
    assert_eq!(text::FORM_TITLE.get(true), rustyzoo::bugreport::BUTTON.1);
    for french in [false, true] {
        state.french = french;
        state.report = false;
        let without = drawn(&mut fonts, &state).pixels;
        state.report = true;
        assert_ne!(drawn(&mut fonts, &state).pixels, without, "{french}");
    }
}

#[test]
fn the_changelog_and_update_pages_are_drawn_with_the_notes() {
    let tree = Temp::new("launcher-changelog");
    let mut state = State::new(
        Some(install(&tree)),
        [Some(true), Some(true)],
        [false, false],
    );
    let mut fonts = Fonts::new();
    let mut draw = |state: &State| {
        let mut fb = Framebuffer::new(W as u32, height(0, 0) as u32);
        paint(&mut fb, &mut fonts, state);
        fb.pixels
    };
    let main = draw(&state);
    let entries = changelog::embedded();
    let page = |french| {
        let area = notes::log_area(0, 0);
        notes::Page::new(&entries, french, area[2] - area[0] - 14, fonts_width)
    };
    state.log = Some(page(false));
    let english = draw(&state);
    assert_ne!(main, english);
    state.log = Some(page(true));
    assert_ne!(english, draw(&state));
    state.log = None;
    state.offer = Some(update::Offer {
        version: "9.9.9".into(),
        url: "https://example.org/a".into(),
        sha256: [0; 32],
        changelog: Vec::new(),
        page: None,
    });
    let bare = draw(&state);
    state.notes = Some(page(false));
    assert_ne!(bare, draw(&state));
}

/// A width in pixels that is only a length, for the layout of a page.
fn fonts_width(text: &[u8]) -> i32 {
    text.len() as i32 * 5
}

#[test]
fn the_notes_are_in_french_when_the_game_is() {
    let tree = Temp::new("launcher-language");
    let state = State::new(Some(install(&tree)), [None, None], [false, false]);
    // The test install is English whatever the system says.
    assert_eq!(state.language, Some(1033));
    assert!(!state.french);
}

/// The launcher drawn at its own size.
pub(super) fn drawn(fonts: &mut Fonts, state: &State) -> Framebuffer {
    let (n, extra) = (state.asked().len(), state.extra());
    let mut fb = Framebuffer::new(W as u32, height(n, extra) as u32);
    paint(&mut fb, fonts, state);
    fb
}

#[test]
fn a_button_is_drawn_lit_under_the_pointer_and_inset_when_pressed() {
    let mut fonts = Fonts::new();
    let at = [40, 20, 140, 46];
    let mut shot = |look| {
        let mut fb = Framebuffer::new(W as u32, 80);
        button(&mut fb, &mut fonts.bold, at, b"Quit", SAND, INK, look);
        fb
    };
    let pixel = |fb: &Framebuffer, x: i32, y: i32| {
        let i = (y as usize * fb.width as usize + x as usize) * 4;
        fb.pixels[i..i + 3].to_vec()
    };
    let (rest, hover, pressed) = (shot(Look::Rest), shot(Look::Hover), shot(Look::Pressed));
    assert_ne!(rest.pixels, hover.pixels);
    assert_ne!(rest.pixels, pressed.pixels);
    assert_ne!(hover.pixels, pressed.pixels);
    // The face: lighter lit, darker pressed.
    let sum = |fb: &Framebuffer| pixel(fb, 90, 25).iter().map(|&v| u32::from(v)).sum::<u32>();
    assert!(sum(&hover) > sum(&rest) && sum(&rest) > sum(&pressed));
    // The bevel: light on the top left at rest, turned inward when pressed.
    assert_eq!(pixel(&rest, 41, 21), SAND[1]);
    assert_eq!(pixel(&pressed, 41, 21), SAND[2]);
    assert_eq!(pixel(&pressed, 139, 45), SAND[1]);
    // The text moves one pixel down and right.
    let ink_at = |fb: &Framebuffer| {
        (0..80)
            .flat_map(|y| (0..W).map(move |x| (x, y)))
            .filter(|&(x, y)| (42..138).contains(&x) && (22..44).contains(&y))
            .find(|&(x, y)| {
                pixel(fb, x, y)
                    .iter()
                    .zip(INK)
                    .all(|(&a, b)| a.abs_diff(b) < 40)
            })
    };
    let (r, p) = (ink_at(&rest).unwrap(), ink_at(&pressed).unwrap());
    assert!(p.0 > r.0 && p.1 > r.1, "{r:?} {p:?}");
    // Every button of the launcher goes through it: the main page and the others differ pressed.
    let tree = Temp::new("launcher-pressed");
    let mut state = State::new(
        Some(install(&tree)),
        [Some(true), Some(true)],
        [false, false],
    );
    let plain = drawn(&mut fonts, &state).pixels;
    let t0 = std::time::Instant::now();
    for hit in [Hit::Changelog, Hit::Browse, Hit::Quit, Hit::Play] {
        state.pointer = press::Pointer::default();
        state.pointer.press(hit, t0);
        assert_ne!(plain, drawn(&mut fonts, &state).pixels, "{hit:?}");
    }
    // A box is not a button: pointing at it changes nothing.
    state.pointer = press::Pointer::default();
    state.pointer.moved(Some(Hit::Show));
    assert_eq!(plain, drawn(&mut fonts, &state).pixels);
}

#[test]
fn a_button_that_cannot_be_used_does_not_react() {
    let tree = Temp::new("launcher-disabled");
    let mut fonts = Fonts::new();
    // No answer to the questions asked: Play is grey and stays so under the pointer.
    let mut state = State::new(Some(install(&tree)), [None, None], [true, true]);
    let grey = drawn(&mut fonts, &state).pixels;
    state.pointer.press(Hit::Play, std::time::Instant::now());
    assert_eq!(grey, drawn(&mut fonts, &state).pixels);
}

/// The width of `text` in `face` and the room `room` leaves it.
fn fits(face: &draw::Face, text: &str, room: i32) -> bool {
    face.width(&to_cp1252(text)) <= room
}

#[test]
fn the_french_words_fit_their_buttons_and_lines() {
    let fonts = Fonts::new();
    let tr = |t: &text::Tr| [t.get(false), t.get(true)];
    let button_of = |hit| {
        let [l, _, r, _] = place(hit, 0, 0);
        r - l
    };
    // A label needs a margin of 8 pixels in its button.
    let main = [
        (&text::CHANGELOG, Hit::Changelog),
        (&text::SETTINGS, Hit::Settings),
        (&text::FORM_TITLE, Hit::Report),
        (&text::MODS, Hit::Mods),
        (&text::BROWSE, Hit::Browse),
        (&text::QUIT, Hit::Quit),
        (&text::CANCEL, Hit::Quit),
    ];
    for (t, hit) in main {
        for s in tr(t) {
            assert!(fits(&fonts.bold, s, button_of(hit) - 8), "{s}");
        }
    }
    for s in tr(&text::PLAY)
        .into_iter()
        .chain(tr(&text::RESTART))
        .chain(tr(&text::INSTALL))
        .chain(tr(&text::ACCEPT))
    {
        assert!(fits(&fonts.play, s, button_of(Hit::Play) - 8), "{s}");
    }
    for (t, hit) in [(&text::SKIP, Hit::Skip), (&text::LATER, Hit::Later)] {
        let [l, _, r, _] = update_places(0, 0)
            .into_iter()
            .find(|p| p.0 == hit)
            .unwrap()
            .1;
        for s in tr(t) {
            assert!(fits(&fonts.bold, s, r - l - 8), "{s}");
        }
    }
    for s in tr(&text::BACK).into_iter().chain(tr(&text::DECLINE)) {
        assert!(fits(&fonts.bold, s, button_of(Hit::Quit) - 8), "{s}");
    }
    for french in [false, true] {
        for hit in [Hit::Trial(0), Hit::Trial(1)] {
            let (n, _) = (0, 0);
            let room = place(hit, n, trial::ROW);
            for label in [text::GET_TRIAL, text::USE_TRIAL] {
                for name in trial::NAMES {
                    let s = label.fill(french, &[name]);
                    assert!(fits(&fonts.bold, &s, room[2] - room[0] - 8), "{s}");
                }
            }
        }
    }
    // The labels of the boxes stay inside the place that takes the click.
    for (t, hit) in [
        (&text::UPDATES, Hit::Updates),
        (&text::SHOW, Hit::Show),
        (&text::STREAMER, Hit::Streamer),
    ] {
        for s in tr(t) {
            assert!(fits(&fonts.body, s, button_of(hit) - 20), "{s}");
        }
    }
    let [l, _, r, _] = update_places(0, 0)[3].1;
    for s in tr(&text::UPDATES) {
        assert!(fits(&fonts.body, s, r - l - 20), "{s}");
    }
    for french in [false, true] {
        let hidden = streamer::hidden(french);
        assert!(fits(&fonts.body, hidden, 330), "{hidden}");
    }
    // One line between the margins of the panel.
    let line = W - 48;
    for t in [
        &text::ENHANCED_NOTE,
        &text::STATS_NOTE,
        &text::CRASH_NOTE,
        &text::UPDATE_HINT,
        &text::TRIAL_NOTE,
    ] {
        for s in tr(t) {
            assert!(fits(&fonts.note, s, line), "{s}");
        }
    }
    for t in [
        &text::STATS_Q,
        &text::CRASH_Q,
        &text::INSTALLING,
        &text::NOT_AN_INSTALL,
        &text::NOT_FOUND,
    ] {
        for s in tr(t) {
            assert!(fits(&fonts.bold, s, line), "{s}");
        }
    }
    for french in [false, true] {
        let title = text::UPDATE_TITLE.fill(french, &["2026.12.1201", "2026.12.1201"]);
        assert!(fits(&fonts.bold, &title, line), "{title}");
        let title = text::LICENSE_TITLE.fill(french, &["Marine Mania"]);
        assert!(fits(&fonts.bold, &title, W - 200), "{title}");
        let found = text::FOUND.fill(french, &[&language_name(0x16, french)]);
        assert!(fits(&fonts.body, &found, W - 66), "{found}");
        let trial = text::TRIAL_FOUND.get(french);
        assert!(fits(&fonts.body, trial, W - 66), "{trial}");
    }
}

#[test]
fn the_launcher_is_drawn_in_french_when_the_game_is() {
    let tree = Temp::new("launcher-french");
    let mut fonts = Fonts::new();
    let mut state = State::new(Some(install(&tree)), [None, None], [true, true]);
    state.updates = Some(true);
    state.french = false;
    let english = drawn(&mut fonts, &state).pixels;
    state.french = true;
    assert_ne!(english, drawn(&mut fonts, &state).pixels);
    // The update, Changelog and license pages too.
    let offer = update::Offer {
        version: "9.9.9".into(),
        url: "https://example.org/a".into(),
        sha256: [0; 32],
        changelog: Vec::new(),
        page: None,
    };
    for french in [false, true] {
        state.french = french;
        state.offer = Some(offer.clone());
        let page = drawn(&mut fonts, &state).pixels;
        state.offer = None;
        state.log = Some(notes::Page::new(&[], french, 100, fonts_width));
        let log = drawn(&mut fonts, &state).pixels;
        state.log = None;
        assert_ne!(page, log);
        state.french = !french;
        state.offer = Some(offer.clone());
        assert_ne!(page, drawn(&mut fonts, &state).pixels);
        state.offer = None;
    }
}

// macOS requires SDL video on the main thread; test threads abort there.
#[cfg(not(target_os = "macos"))]
#[test]
fn a_click_behind_a_stream_of_mouse_moves_is_handled_in_the_same_frame() {
    use sdl3::event::Event;
    // The frame takes every queued event, a virtual gamepad's too: the pad tests are not run beside it.
    let _one = crate::window::pad::tests::SDL
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    // Never a real display (the override beats a driver the environment names).
    assert!(sdl3::hint::set_with_priority(
        "SDL_VIDEO_DRIVER",
        "dummy",
        &sdl3::hint::Hint::Override
    ));
    let sdl = sdl3::init().unwrap();
    let _video = sdl.video().unwrap();
    let mut pump = sdl.event_pump().unwrap();
    let events = sdl.event().unwrap();
    // A fast mouse sends far more moves than frames are drawn, and the click is queued last.
    let mouse = |x| Event::MouseMotion {
        timestamp: 0,
        window_id: 0,
        which: 0,
        mousestate: sdl3::mouse::MouseState::from_sdl_state(0),
        x,
        y: 1.0,
        xrel: 1.0,
        yrel: 0.0,
    };
    for x in 0..200 {
        events.push_event(mouse(x as f32)).unwrap();
    }
    events
        .push_event(Event::MouseButtonDown {
            timestamp: 0,
            window_id: 0,
            which: 0,
            mouse_btn: sdl3::mouse::MouseButton::Left,
            clicks: 1,
            x: 1.0,
            y: 1.0,
        })
        .unwrap();
    // Other tests may queue window events too: the click is among what one frame returns.
    let frame = next_events(&mut pump, 1);
    assert!(
        frame
            .iter()
            .any(|e| matches!(e, Some(Event::MouseButtonDown { .. })))
    );
}

#[test]
fn a_place_not_shown_is_neither_clicked_nor_focused() {
    for (updates, playable, asks) in [
        (None, true, [false, false]),
        (Some(true), true, [false, false]),
        (None, false, [true, true]),
        (Some(false), false, [true, false]),
    ] {
        let mut state = tests_state(playable, asks);
        state.updates = updates;
        let (asked, extra) = (state.asked(), state.extra());
        let spots = spots(&state, &asked, extra);
        for &(h, _) in PLACES.iter() {
            let [l, t, r, b] = place(h, asked.len(), extra);
            let at = hit((l + r) / 2, (t + b) / 2, &asked, extra);
            // Where a place is hidden, nothing of it is clicked or focused.
            if !asked.shows(h, extra) && !matches!(h, Hit::Answer(..)) {
                assert!(at != Some(h) && spots.iter().all(|s| s.0 != h), "{h:?}");
            }
        }
        assert_eq!(asked.shows(Hit::Updates, extra), updates.is_some());
        assert_eq!(asked.shows(Hit::Trial(0), extra), !playable);
    }
}

#[test]
fn quit_is_not_on_the_page_of_an_ios_app() {
    let [l, t, ..] = place(Hit::Quit, 0, 0);
    let state = tests_state(true, [false; 2]);
    let (desktop, ios) = (Shown::of([]), Shown::of([]).on_ios());
    assert_eq!(hit(l + 5, t + 5, &desktop, 0), Some(Hit::Quit));
    assert_eq!(hit(l + 5, t + 5, &ios, 0), None);
    assert!(spots(&state, &desktop, 0).iter().any(|p| p.0 == Hit::Quit));
    assert!(spots(&state, &ios, 0).iter().all(|p| p.0 != Hit::Quit));
    // Play is still there, and so are the pages that use the place of Quit for their Back.
    assert!(spots(&state, &ios, 0).iter().any(|p| p.0 == Hit::Play));
    assert_eq!(log_hit(l + 5, t + 5, 0, 0), Some(Hit::Back));
}

#[test]
fn an_ios_app_shows_its_folder_as_one_short_line() {
    let long = Path::new(
        "/private/var/mobile/Containers/Data/Application/0D1F2A3B/Library/Application Support/RustyZoo/Game",
    );
    for french in [false, true] {
        let line = folder_line(Some(long), french, true);
        assert!(!line.contains('/') && !line.is_empty());
        assert!(fonts_fit(&line));
        assert_eq!(folder_line(None, french, true), "");
    }
    assert_eq!(
        folder_line(Some(long), false, false),
        long.display().to_string()
    );
    assert_eq!(folder_line(None, false, false), "");
}

/// Whether `s` fits the folder field in one line.
fn fonts_fit(s: &str) -> bool {
    fits(&Fonts::new().body, s, 330)
}

#[test]
fn a_pencil_tap_is_one_click_and_the_touch_made_for_it_is_none() {
    // SDL turns a pen tap into one mouse click and one touch (the pen's own touch device, which
    // it never turns into a mouse click); the launcher reads the mouse and not the fingers.
    const PEN_MOUSE: u32 = u32::MAX - 1; // SDL_PEN_MOUSEID
    const PEN_TOUCH: u64 = u64::MAX - 1; // SDL_PEN_TOUCHID
    let target = |_: &State, _: f32, _: f32| Some(Hit::Browse);
    let finger = |down: bool| {
        let (touch_id, finger_id, timestamp) = (PEN_TOUCH, 1, 0);
        let (x, y, dx, dy, pressure, window_id) = (5.0, 5.0, 0.0, 0.0, 1.0, 1);
        if down {
            Event::FingerDown {
                timestamp,
                touch_id,
                finger_id,
                x,
                y,
                dx,
                dy,
                pressure,
                window_id,
            }
        } else {
            Event::FingerUp {
                timestamp,
                touch_id,
                finger_id,
                x,
                y,
                dx,
                dy,
                pressure,
                window_id,
            }
        }
    };
    let button = |down: bool| {
        let (timestamp, window_id, which) = (0, 1, PEN_MOUSE);
        let (mouse_btn, clicks, x, y) = (MouseButton::Left, 1, 5.0, 5.0);
        if down {
            Event::MouseButtonDown {
                timestamp,
                window_id,
                which,
                mouse_btn,
                clicks,
                x,
                y,
            }
        } else {
            Event::MouseButtonUp {
                timestamp,
                window_id,
                which,
                mouse_btn,
                clicks,
                x,
                y,
            }
        }
    };
    let mut state = tests_state(true, [false; 2]);
    let start = Instant::now();
    let later = start + press::HOLD * 3;
    for e in [finger(true), finger(false)] {
        assert_eq!(mouse(&mut state, Some(&e), start, target), None);
    }
    assert_eq!(state.pointer.take_due(later), None);
    let mut clicks = Vec::new();
    for e in [button(true), button(false)] {
        clicks.extend(mouse(&mut state, Some(&e), start, target));
        clicks.extend(state.pointer.take_due(later));
    }
    assert_eq!(clicks, [Hit::Browse]);
}

#[test]
fn a_finger_drag_scrolls_and_its_release_is_no_click() {
    use super::touch::TOUCH_MOUSE;
    let mut state = tests_state(true, [false; 2]);
    let now = Instant::now();
    let at = |_: f32, y: f32| y as i32;
    let (timestamp, window_id, which) = (0, 1, TOUCH_MOUSE);
    let down = Event::MouseButtonDown {
        timestamp,
        window_id,
        which,
        mouse_btn: MouseButton::Left,
        clicks: 1,
        x: 5.0,
        y: 100.0,
    };
    let up = Event::MouseButtonUp {
        timestamp,
        window_id,
        which,
        mouse_btn: MouseButton::Left,
        clicks: 1,
        x: 5.0,
        y: 100.0,
    };
    let motion = |y: f32, which| Event::MouseMotion {
        timestamp,
        window_id,
        which,
        mousestate: sdl3::mouse::MouseState::from_sdl_state(0),
        x: 5.0,
        y,
        xrel: 0.0,
        yrel: 0.0,
    };
    // A tap: no rows, and the release goes on as a click.
    assert_eq!(finger(&mut state, Some(&down), at, 10, now), (0, false));
    assert_eq!(finger(&mut state, Some(&up), at, 10, now), (0, false));
    // A drag up of two rows and a half: two rows down; the release is swallowed.
    finger(&mut state, Some(&down), at, 10, now);
    assert_eq!(
        finger(&mut state, Some(&motion(75.0, which)), at, 10, now),
        (2, false)
    );
    assert_eq!(finger(&mut state, Some(&up), at, 10, now), (0, true));
    // The mouse itself never scrolls this way.
    finger(&mut state, Some(&down), at, 10, now);
    assert_eq!(
        finger(&mut state, Some(&motion(0.0, 0)), at, 10, now),
        (0, false)
    );
    assert_eq!(finger(&mut state, None, at, 10, now), (0, false));
}

#[test]
fn a_trial_folder_gets_a_warning_disc_not_the_check() {
    let tree = Temp::new("launcher-trial-disc");
    let game = install(&tree);
    let mut state = State::new(Some(game.clone()), [Some(true); 2], [false; 2]);
    let dot = |state: &State| {
        let mut fb = Framebuffer::new(W as u32, height(0, 0) as u32);
        paint(&mut fb, &mut Fonts::new(), state);
        <[u8; 3]>::try_from(&fb.pixels[(116 * W as usize + 30) * 4..][..3]).unwrap()
    };
    assert_eq!(dot(&state), LEAF[0]);
    std::fs::write(game.join("zoodemo.exe"), b"x").unwrap();
    state.set_folder(Some(game));
    assert_eq!(dot(&state), AMBER[0]);
    state.set_folder(None);
    assert_eq!(dot(&state), RED);
}

#[test]
fn the_settings_page_of_a_game_has_cancel_the_trial_buttons_and_restart() {
    let extra = trial::ROW;
    let with_game = || Shown::new(vec![0, 1], true, false, true);
    // A folder that opens: no trial buttons, and no Quit on iOS.
    let plain = with_game();
    let [l, t, ..] = place(Hit::Trial(0), 2, extra);
    assert!(!plain.shows(Hit::Trial(0), extra));
    assert_eq!(hit(l + 5, t + 5, &plain, extra), None);
    assert!(!with_game().on_ios().shows(Hit::Quit, extra));
    // Opened from the game, both are there, and the click and the focus land on them.
    let back = with_game().on_ios().with_back(true);
    assert!(back.shows(Hit::Trial(0), extra) && back.shows(Hit::Quit, extra));
    assert_eq!(hit(l + 5, t + 5, &back, extra), Some(Hit::Trial(0)));
    let mut state = tests_state(true, [true; 2]);
    state.back = true;
    state.row = true;
    assert!(state.asked().shows(Hit::Trial(1), state.extra()));
    assert!(state.asked().shows(Hit::Quit, state.extra()));
    let spots = spots(&state, &state.asked(), state.extra());
    assert!(spots.iter().any(|p| p.0 == Hit::Trial(0)) && spots.iter().any(|p| p.0 == Hit::Quit));
    // The page says Cancel and Restart where the start says Quit and Play, in both languages.
    let mut fonts = Fonts::new();
    for french in [false, true] {
        state.french = french;
        state.back = false;
        let start = drawn(&mut fonts, &state).pixels;
        state.back = true;
        assert_ne!(start, drawn(&mut fonts, &state).pixels);
    }
    for t in [&text::CANCEL, &text::RESTART] {
        assert_ne!(t.get(false), t.get(true));
    }
}

#[test]
fn the_game_asks_for_the_launcher_once() {
    assert!(!super::take_reopen());
    super::reopen();
    assert!(super::take_reopen());
    assert!(!super::take_reopen(), "once");
}

#[test]
fn the_streamer_box_is_kept_with_the_other_choices_and_off_by_default() {
    let tree = Temp::new("launcher-streamer-keep");
    let user = tree.0.join("user");
    std::fs::create_dir_all(&user).unwrap();
    let mut state = State::new(Some(install(&tree)), [Some(true); 2], [true, true]);
    assert!(!state.streamer && !streamer::enabled(Some(&user)));
    state.save(&user).unwrap();
    assert!(
        userdir::setting(&user, "RustyZoo", streamer::KEY).is_none(),
        "a start that never touched the box leaves it unwritten"
    );
    state.streamer = true;
    state.save(&user).unwrap();
    assert!(streamer::enabled(Some(&user)));
    state.streamer = false;
    state.save(&user).unwrap();
    assert!(!streamer::enabled(Some(&user)));
    assert_eq!(
        userdir::setting(&user, "RustyZoo", streamer::KEY).as_deref(),
        Some("0")
    );
}

#[test]
fn a_click_on_the_streamer_box_lands_on_it_and_no_other_place_covers_it() {
    for n in 0..=2 {
        let shown = Shown::new((0..n).collect(), true, false, true);
        let [l, t, r, b] = place(Hit::Streamer, n, 0);
        for (x, y) in [(l, t), (r, b), (l + 5, (t + b) / 2)] {
            assert_eq!(hit(x, y, &shown, 0), Some(Hit::Streamer), "{n}");
        }
        for &(other, _) in PLACES.iter().filter(|p| p.0 != Hit::Streamer) {
            let [ol, ot, or, ob] = place(other, n, 0);
            assert!(or < l || ol > r || ob < t || ot > b, "{other:?} overlaps");
        }
    }
}

#[test]
fn in_streamer_mode_the_launcher_draws_no_folder_and_no_path() {
    let (one, two) = (
        Temp::new("launcher-hide-one"),
        Temp::new("launcher-hide-two"),
    );
    let (a, b) = (install(&one), install(&two));
    let mut fonts = Fonts::new();
    let save = std::env::temp_dir().join("me").join("x.zoo");
    let mut shot = |game: &Path, on: bool| {
        let mut state = State::new(Some(game.to_path_buf()), [Some(true); 2], [true, true]);
        state.streamer = on;
        state.trials.note = Some(format!("failed: {}/zoo.ini", game.display()));
        let hidden = (
            state.folder_text(),
            state
                .shown(&format!("cannot open {}: gone", save.display()))
                .into_owned(),
        );
        (drawn(&mut fonts, &state).pixels, hidden)
    };
    // Off: the folders are drawn, so the pictures differ and the path is as it is.
    let (pa, (fa, na)) = shot(&a, false);
    let (pb, _) = shot(&b, false);
    assert_ne!(pa, pb);
    assert_eq!(fa, a.display().to_string());
    assert!(na.contains(&save.display().to_string()), "{na}");
    // On: nothing tells one folder from the other, in both languages.
    let (pa, (fa, na)) = shot(&a, true);
    let (pb, _) = shot(&b, true);
    assert_eq!(pa, pb);
    assert_eq!(fa, streamer::hidden(false));
    assert!(!na.contains("x.zoo") && na.contains("gone"), "{na}");
    let mut fr = State::new(Some(a), [Some(true); 2], [true, true]);
    fr.streamer = true;
    fr.french = true;
    assert_eq!(fr.folder_text(), streamer::hidden(true));
    // No folder at all stays an empty field.
    let mut none = State::new(None, [Some(true); 2], [true, true]);
    none.streamer = true;
    assert_eq!(none.folder_text(), "");
}

#[test]
fn a_box_of_the_list_acts_when_a_finger_is_lifted_without_a_swipe_and_a_mouse_acts_at_once() {
    use super::touch::TOUCH_MOUSE;
    let dir = std::env::temp_dir().join(format!("rustyzoo-tap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("Mods")).unwrap();
    for i in 0..6 {
        std::fs::write(dir.join("Mods").join(format!("m{i}.ztd")), b"x").unwrap();
    }
    let page = || modpage::Page::open(Some(dir.join("Mods")), Some(dir.join("none")));
    let now = Instant::now();
    let first = tests_state(true, [false; 2]);
    let extra = first.extra();
    let places = page().places(0, extra);
    let [l, t, r, b] = (places.iter())
        .find(|p| p.0 == Hit::Mod(modpage::ModHit::On(1)))
        .unwrap()
        .1;
    // The box and the name of the second row.
    let (box_x, name_x, y) = ((l + 6) as f32, (r - 20) as f32, ((t + b) / 2) as f32);
    let off = [true, false, true, true, true, true];
    for (which, x, swipe, want) in [
        // A tap on the box and on the name: acts when the finger is lifted.
        (TOUCH_MOUSE, box_x, false, off),
        (TOUCH_MOUSE, name_x, false, off),
        // A swipe from the box or from the name only scrolls.
        (TOUCH_MOUSE, box_x, true, [true; 6]),
        (TOUCH_MOUSE, name_x, true, [true; 6]),
        // The mouse acts when its button goes down, as before.
        (0, box_x, false, off),
    ] {
        // Each case starts from a list that was never changed.
        let _ = std::fs::remove_dir_all(dir.join("none"));
        let mut state = tests_state(true, [false; 2]);
        state.mods = Some(page());
        let at = |_: f32, y: f32| y as i32;
        let button = |down: bool, y: f32| {
            let (timestamp, window_id, mouse_btn, clicks) = (0, 1, MouseButton::Left, 1);
            if down {
                Event::MouseButtonDown {
                    timestamp,
                    window_id,
                    which,
                    mouse_btn,
                    clicks,
                    x,
                    y,
                }
            } else {
                Event::MouseButtonUp {
                    timestamp,
                    window_id,
                    which,
                    mouse_btn,
                    clicks,
                    x,
                    y,
                }
            }
        };
        let motion = |y: f32| Event::MouseMotion {
            timestamp: 0,
            window_id: 1,
            which,
            mousestate: sdl3::mouse::MouseState::from_sdl_state(0),
            x,
            y,
            xrel: 0.0,
            yrel: 0.0,
        };
        let end = if swipe { y - 60.0 } else { y };
        let mut events = vec![button(true, y)];
        events.extend(swipe.then(|| motion(end)));
        events.push(button(false, end));
        for e in events {
            // The same steps as the loop of the launcher.
            let (_, dragged) = touch::finger(&mut state, Some(&e), at, 22, now);
            let e = if dragged { None } else { Some(e) };
            let target = |s: &State, x: f32, y: f32| page_hit(s, x as i32, y as i32, extra);
            let clicked = press::mouse(&mut state, e.as_ref(), now, target);
            if let Some(Hit::Mod(hit)) = clicked {
                state.mods.as_mut().unwrap().change(hit);
            }
        }
        let got = state.mods.as_ref().unwrap().ticked();
        assert_eq!(got, want, "{which} {x} {swipe}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
