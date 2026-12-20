use super::*;
use crate::launcher::{
    H, ROW as QUESTION_ROW, Shown, State, colours, finish, height, hit as main_hit, paint,
    picture_size,
};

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

const STUB_TEXT: &str = "License text appears here.\n\nSecond paragraph.";

/// A download that puts a file in `dir/download` and counts 5 bytes, unless `dir/fail` exists.
fn stub_fetch(i: usize, dir: &Path, progress: &AtomicU64) -> Result<PathBuf, String> {
    if dir.join("fail").exists() {
        return Err("no network".into());
    }
    progress.store(5, Ordering::Relaxed);
    let file = dir.join("download").join(format!("{}.exe", TRIALS[i].name));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"stub").unwrap();
    Ok(file)
}

/// A license of stub text; its extraction makes a folder that holds a game ini.
fn stub_eula(i: usize, dir: &Path, installer: &Path) -> Read {
    assert!(installer.is_file());
    let target = dir.join(TRIALS[i].name);
    let make: Accept = Box::new(move || {
        std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        std::fs::write(target.join("zoo.ini"), b"[resource]\npath=.\n").unwrap();
        Ok(target)
    });
    Ok((STUB_TEXT.into(), make))
}

const STUBS: Steps = Steps {
    fetch: stub_fetch,
    eula: stub_eula,
};

/// Waits for the background step to end and gives the folder it made, if any.
fn settle(flow: &mut Flow) -> Option<PathBuf> {
    let mut got = None;
    for _ in 0..5000 {
        got = flow.poll().or(got);
        if flow.working.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    got
}

fn flow(tree: &Temp) -> Flow {
    Flow::new(STUBS, Some(tree.0.join("trials")))
}

#[test]
fn a_click_downloads_then_shows_the_license_and_only_accept_extracts() {
    let tree = Temp::new("trial-accept");
    let mut flow = flow(&tree);
    assert_eq!(flow.label(0), "Get the Zoo Tycoon trial (limited)");
    assert_eq!(flow.label(1), "Get the Marine Mania trial (limited)");
    assert_eq!(flow.click(0), None);
    assert_eq!(flow.working, Some((0, false)));
    assert_eq!(settle(&mut flow), None);
    assert_eq!(flow.progress.load(Ordering::Relaxed), 5);
    let license = flow.license.as_ref().expect("the license shows");
    assert_eq!(license.trial, 0);
    // Downloaded and verified, but nothing is extracted before Accept.
    assert!(tree.0.join("trials/download/base-trial.exe").is_file());
    assert!(!tree.0.join("trials/base-trial").exists());
    flow.accept();
    assert_eq!(flow.working, Some((0, true)));
    let folder = settle(&mut flow).expect("the folder");
    assert_eq!(folder, tree.0.join("trials/base-trial"));
    assert!(flow.license.is_none() && flow.note.is_none());
    assert_eq!(flow.label(0), "Use the Zoo Tycoon trial");

    // The launcher takes the folder: Play works and the choice is kept as for a chosen folder.
    let mut state = State::new(None, [None, None], [false, false]);
    assert!(!state.playable());
    state.set_folder(Some(folder.clone()));
    assert!(state.playable());
    let user = tree.0.join("user");
    let args = finish(Ok(true), true, state, Some(&user)).unwrap();
    assert_eq!(args, ["--data".into(), folder.clone().into_os_string()]);
    let kept = std::fs::read_to_string(user.join("zoo.ini")).unwrap();
    assert!(
        kept.contains(&format!("data={}", folder.display())),
        "{kept}"
    );
}

#[test]
fn decline_extracts_nothing_and_the_choice_can_be_made_again() {
    let tree = Temp::new("trial-decline");
    let mut flow = flow(&tree);
    flow.click(1);
    settle(&mut flow);
    assert!(flow.license.is_some());
    flow.decline();
    assert!(flow.license.is_none() && flow.working.is_none());
    assert_eq!(settle(&mut flow), None);
    assert!(!tree.0.join("trials/expansion-trial").exists());
    assert!(!tree.0.join("trials/base-trial").exists());
    // Accept with no license does nothing.
    flow.accept();
    assert!(flow.working.is_none());
    assert_eq!(flow.label(1), "Get the Marine Mania trial (limited)");
    flow.click(0);
    settle(&mut flow);
    assert_eq!(flow.license.as_ref().map(|l| l.trial), Some(0));
}

#[test]
fn an_error_is_a_note_and_the_buttons_work_again() {
    let tree = Temp::new("trial-error");
    std::fs::create_dir_all(tree.0.join("trials")).unwrap();
    std::fs::write(tree.0.join("trials/fail"), b"").unwrap();
    let mut flow = flow(&tree);
    flow.click(0);
    assert_eq!(settle(&mut flow), None);
    assert_eq!(flow.note.as_deref(), Some("no network"));
    assert!(flow.license.is_none() && flow.working.is_none());
    std::fs::remove_file(tree.0.join("trials/fail")).unwrap();
    flow.click(0);
    assert!(flow.note.is_none(), "a new try clears the note");
    settle(&mut flow);
    assert!(flow.license.is_some());
    // Nothing to put the trial in: a note, no thread.
    let mut none = Flow::new(STUBS, None);
    assert_eq!(none.click(0), None);
    assert!(none.note.is_some() && none.working.is_none());
}

#[test]
fn a_trial_already_extracted_is_used_not_downloaded() {
    let tree = Temp::new("trial-have");
    let trials = tree.0.join("trials");
    std::fs::create_dir_all(trials.join("expansion-trial")).unwrap();
    std::fs::write(
        trials.join("expansion-trial/zoo.ini"),
        b"[resource]\npath=.\n",
    )
    .unwrap();
    // A folder the engine cannot open is not used.
    std::fs::create_dir_all(trials.join("base-trial")).unwrap();
    let mut flow = Flow::new(STUBS, Some(trials.clone()));
    assert_eq!(flow.label(0), "Get the Zoo Tycoon trial (limited)");
    assert_eq!(flow.label(1), "Use the Marine Mania trial");
    assert_eq!(flow.click(1), Some(trials.join("expansion-trial")));
    assert!(flow.working.is_none() && !trials.join("download").exists());
}

#[test]
fn nothing_starts_while_a_step_runs_or_the_license_waits() {
    let tree = Temp::new("trial-busy");
    let mut flow = flow(&tree);
    flow.click(0);
    assert_eq!(flow.click(1), None);
    assert_eq!(flow.working, Some((0, false)));
    settle(&mut flow);
    assert_eq!(flow.click(1), None);
    assert!(flow.working.is_none());
    assert_eq!(flow.license.as_ref().map(|l| l.trial), Some(0));
    // A number that is no trial is no click.
    flow.decline();
    for i in [2, usize::MAX] {
        assert_eq!(flow.click(i), None);
        assert!(flow.working.is_none());
    }
}

#[test]
fn a_step_that_panics_ends_in_a_note() {
    fn boom(_: usize, _: &Path, _: &AtomicU64) -> Result<PathBuf, String> {
        panic!("boom")
    }
    let tree = Temp::new("trial-panic");
    let mut flow = Flow::new(
        Steps {
            fetch: boom,
            ..STUBS
        },
        Some(tree.0.clone()),
    );
    flow.click(0);
    settle(&mut flow);
    assert!(flow.note.is_some() && flow.working.is_none());
}

#[test]
fn the_license_wraps_to_the_page_and_scrolls_inside_it() {
    let text = "one two three four five six seven eight\n\nabcdefghijklmnopqrstuvwxyz";
    let narrow = |t: &[u8]| t.len() as i32 * 6;
    let lines = wrap(text, 60, narrow);
    assert!(lines.len() > 4 && lines.contains(&Vec::new()));
    assert!(lines.iter().all(|l| narrow(l) <= 60), "{lines:?}");
    assert_eq!(lines[0], b"one two");
    let letters: Vec<u8> = lines[lines.len() - 3..].concat();
    assert_eq!(letters, b"abcdefghijklmnopqrstuvwxyz".as_slice());
    assert!(wrap("", 60, narrow).is_empty());
    assert_eq!(wrap("x", 0, narrow), [b"x".to_vec()]);

    let tree = Temp::new("trial-scroll");
    let mut flow = flow(&tree);
    flow.click(0);
    settle(&mut flow);
    flow.wrap(30, |t| t.len() as i32 * 6);
    let total = flow.license.as_ref().unwrap().lines.len();
    assert!(total >= 4);
    let top = |f: &Flow| f.license.as_ref().unwrap().top;
    flow.scroll(1, 2);
    assert_eq!(top(&flow), 1);
    flow.scroll(-100, 2);
    assert_eq!(top(&flow), 0);
    flow.scroll(i32::MAX, 2);
    assert_eq!(top(&flow), total - 2);
    flow.scroll(i32::MIN, 2);
    assert_eq!(top(&flow), 0);
    // A page taller than the text, or no room at all: no scrolling past the end.
    flow.scroll(5, 1000);
    assert_eq!(top(&flow), 0);
    flow.scroll(5, 0);
    assert_eq!(top(&flow), total.min(5));
}

#[test]
fn the_trial_row_makes_room_and_its_buttons_and_the_license_buttons_are_hit() {
    for n in 0..=2usize {
        let asked = Shown::new((0..n).collect(), true, true, true);
        let mid = |h| {
            let [l, t, r, b] = place(h, n, ROW);
            ((l + r) / 2, (t + b) / 2)
        };
        for (i, h) in [(0, Hit::Trial(0)), (1, Hit::Trial(1))] {
            let (x, y) = mid(h);
            assert_eq!(main_hit(x, y, &asked, ROW), Some(Hit::Trial(i)));
            // Without the row the buttons are not there.
            assert_ne!(main_hit(x, y, &asked, 0), Some(Hit::Trial(i)));
        }
        let bottom = height(n, ROW);
        assert_eq!(bottom, height(n, 0) + ROW);
        // The row sits above the first question and the window keeps its buttons inside.
        let row = place(Hit::Trial(0), n, ROW)[3];
        if n > 0 {
            assert!(row < place(Hit::Answer(0, true), n, ROW)[1]);
        }
        assert!(place(Hit::Play, n, ROW)[3] < bottom);
        assert!(place(Hit::Quit, n, ROW)[1] > bottom - 50 - 1);
        assert_eq!(place(Hit::Play, n, ROW)[1] - place(Hit::Play, n, 0)[1], ROW);
        // The license page: Decline where Quit is, Accept where Play is.
        for (h, at) in [(Hit::Decline, Hit::Quit), (Hit::Accept, Hit::Play)] {
            let [l, t, r, b] = place(at, n, ROW);
            assert_eq!(hit((l + r) / 2, (t + b) / 2, n, ROW), Some(h));
        }
        assert_eq!(hit(i32::MAX, i32::MIN, n, ROW), None);
        assert_eq!(hit(-1, -1, n, ROW), None);
        let [_, t, _, b] = area(n, ROW);
        assert!(b > t + 40 && b < place(Hit::Quit, n, ROW)[1]);
    }
    assert_eq!(H + super::super::PROFILE_ROW, height(2, 0));
    assert_eq!(QUESTION_ROW, 64);
}

#[test]
fn the_row_the_bar_and_the_license_page_are_drawn() {
    let tree = Temp::new("trial-draw");
    let mut state = State::new(None, [None, None], [false, false]);
    assert!(state.row && state.extra() == ROW);
    state.trials = flow(&tree);
    let mut fonts = Fonts::new();
    let mut draw = |state: &State| {
        let mut fb = Framebuffer::new(W as u32, height(0, ROW) as u32);
        paint(&mut fb, &mut fonts, state);
        fb.pixels
    };
    let plain = draw(&state);
    state.trials.working = Some((0, false));
    let started = draw(&state);
    assert_ne!(plain, started);
    state
        .trials
        .progress
        .store(TRIALS[0].size / 2, Ordering::Relaxed);
    let half = draw(&state);
    assert_ne!(started, half);
    state.trials.progress.store(u64::MAX, Ordering::Relaxed);
    assert_ne!(half, draw(&state));
    state.trials.working = Some((0, true));
    assert_ne!(half, draw(&state));
    state.trials.working = None;
    state.trials.note = Some("no network".into());
    assert_ne!(plain, draw(&state));
    state.trials.note = None;
    state.trials.click(0);
    settle(&mut state.trials);
    state.trials.wrap(300, |t| t.len() as i32 * 6);
    let page = draw(&state);
    assert_ne!(plain, page);
    state.trials.scroll(1, 1);
    assert_ne!(page, draw(&state));
    // A usable folder takes the row away.
    state.trials.decline();
    let game = tree.0.join("game");
    std::fs::create_dir_all(&game).unwrap();
    std::fs::write(game.join("zoo.ini"), b"[resource]\npath=.\n").unwrap();
    state.set_folder(Some(game));
    assert_ne!(plain, draw(&state));
}

#[test]
fn dropping_the_flow_mid_download_leaves_no_part_file() {
    fn stalled(i: usize, dir: &Path, _: &AtomicU64) -> Result<PathBuf, String> {
        let folder = dir.join("download");
        std::fs::create_dir_all(&folder).unwrap();
        let part = folder.join(format!("{}.1.part", TRIALS[i].name));
        std::fs::write(&part, b"half").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let _ = std::fs::remove_file(&part);
        Err("stalled".into())
    }
    let tree = Temp::new("review-close");
    let trials = tree.0.join("trials");
    let mut flow = Flow::new(
        Steps {
            fetch: stalled,
            ..STUBS
        },
        Some(trials.clone()),
    );
    flow.click(0);
    for _ in 0..500 {
        if trials.join("download/base-trial.1.part").exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let at = std::time::Instant::now();
    drop(flow);
    assert!(
        at.elapsed().as_millis() < 1000,
        "closing waits for the download"
    );
    let left: Vec<_> = std::fs::read_dir(trials.join("download"))
        .map(|d| d.flatten().map(|e| e.file_name()).collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "left behind: {left:?}");
}

#[test]
fn the_license_page_is_smoothed_at_every_display_scale() {
    let tree = Temp::new("trial-smooth");
    let mut state = State::new(None, [None, None], [false, false]);
    state.trials = flow(&tree);
    state.trials.click(0);
    settle(&mut state.trials);
    let mut fonts = Fonts::new();
    let h = height(0, ROW);
    for pixels in [480, 600, 720, 960] {
        let (pw, ph) = picture_size(pixels, h);
        let mut fb = Framebuffer::new(pw, ph);
        paint(&mut fb, &mut fonts, &state);
        // The hint at the top right: regular text at 11 ppem, 14 and 17 included.
        assert!(colours(&fb, [300, 66, 455, 82]) > 4, "{pixels}");
    }
}

#[test]
fn a_license_never_shows_a_control_character_or_a_box() {
    // Tabs, a bell, a form feed and a C1 control around a trademark and a registered sign.
    let text = "\tAB\u{ae}\tis\u{2122} \u{7}x\u{c}y\u{85}z\u{2014}\n\n\u{b7}\tbullet\r\n";
    let lines = wrap(text, 300, |t| t.len() as i32 * 6);
    assert_eq!(lines[0], b"AB\xae is\x99 xyz\x97");
    assert_eq!(lines[2], b"\xb7 bullet");
    for byte in lines.concat() {
        assert!(
            byte >= 0x20 && byte != 0x7f && !(0x80..0xa0).contains(&byte)
                || byte == 0x99
                || byte == 0x97,
            "{byte:#x}"
        );
    }
}

#[test]
fn the_buttons_and_notes_of_the_flow_follow_the_language() {
    let tree = Temp::new("trial-french");
    let mut none = Flow::new(STUBS, None);
    assert_eq!(none.click(0), None);
    assert_eq!(
        none.note.as_deref(),
        Some("The system has no user folder for the trial.")
    );
    none.french = true;
    assert_eq!(none.label(1), "Obtenir la démo Marine Mania (limitée)");
    assert_eq!(none.click(0), None);
    assert!(
        none.note
            .as_deref()
            .is_some_and(|n| n.starts_with("Le système"))
    );
    let mut kept = flow(&tree);
    kept.french = true;
    assert_eq!(kept.label(0), "Obtenir la démo Zoo Tycoon (limitée)");
}

#[test]
fn the_french_trial_buttons_are_drawn_with_their_accents() {
    let mut state = State::new(None, [None, None], [false, false]);
    state.trials.french = true;
    let mut fonts = Fonts::new();
    let mut fb = Framebuffer::new(W as u32, height(0, ROW) as u32);
    paint(&mut fb, &mut fonts, &state);
    let mut direct = Framebuffer::new(W as u32, height(0, ROW) as u32);
    paint(&mut direct, &mut fonts, &state);
    // The same button drawn from the Windows-1252 bytes of the label gives the same picture.
    let at = place(Hit::Trial(0), 0, ROW);
    let label = to_cp1252(&state.trials.label(0));
    button(
        &mut direct,
        &mut fonts.bold,
        at,
        &label,
        SAND,
        INK,
        Look::Rest,
    );
    assert_eq!(fb.pixels, direct.pixels);
    assert!(label.contains(&0xe9));
}
