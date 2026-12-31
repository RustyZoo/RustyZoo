//! The box of a failed save: the cause in the enhanced profile, the game's own message otherwise.

use std::fs;
use std::io::{Error, ErrorKind};
use std::path::Path;

use super::super::missing::tests::question_box;
use super::super::start_tests::{click, started, with_menu};
use super::*;
use crate::profile::Profile;

const INI: &str = "[user]\nlastfile=saved.zoo\n";
/// What the game's own message is in these tests.
const OWN: &str = "text-11645";

/// The causes with their texts: the kinds that name each.
fn causes() -> [(&'static [ErrorKind], (&'static str, &'static str)); 4] {
    [
        (&[ErrorKind::StorageFull, ErrorKind::QuotaExceeded], FULL),
        (&[ErrorKind::NotFound], NO_FOLDER),
        (
            &[ErrorKind::PermissionDenied, ErrorKind::ReadOnlyFilesystem],
            DENIED,
        ),
        (
            &[ErrorKind::InvalidFilename, ErrorKind::InvalidInput],
            BAD_NAME,
        ),
    ]
}

/// The game of the French install when `french`, in `profile`.
fn with_language(name: &str, french: bool, profile: Profile, body: impl FnOnce(&mut App)) {
    with_menu(name, INI, |app, _| {
        if french {
            let library = crate::pe::tests::library(&[(22015, "1036")], &[]);
            fs::write(app.renderer.vfs().root().join("lang0.dll"), library).unwrap();
        }
        app.profile(profile);
        body(app);
    });
}

#[test]
fn the_enhanced_box_names_each_cause_in_the_language_of_the_game() {
    for french in [false, true] {
        with_language("why-causes", french, Profile::Enhanced, |app| {
            for (kinds, words) in causes() {
                for &kind in kinds {
                    let text = app.failed_text(&Failed::Io(Error::from(kind)));
                    assert_eq!(text, if french { words.1 } else { words.0 }, "{kind:?}");
                }
            }
        });
    }
}

#[test]
fn any_other_cause_and_a_step_before_the_write_keep_the_game_message() {
    let others = [
        ErrorKind::Other,
        ErrorKind::TimedOut,
        ErrorKind::AlreadyExists,
        ErrorKind::IsADirectory,
        ErrorKind::NotADirectory,
        ErrorKind::Interrupted,
    ];
    with_language("why-others", false, Profile::Enhanced, |app| {
        for kind in others {
            assert_eq!(app.failed_text(&Failed::Io(Error::from(kind))), OWN);
        }
        let step = Failed::Text("a step before".into());
        assert_eq!(app.failed_text(&step), OWN);
    });
}

#[test]
fn the_original_profile_keeps_the_game_message_for_every_cause() {
    for french in [false, true] {
        with_language("why-original", french, Profile::Faithful, |app| {
            for kind in causes().iter().flat_map(|c| c.0) {
                assert_eq!(app.failed_text(&Failed::Io(Error::from(*kind))), OWN);
            }
        });
    }
}

#[test]
fn the_failure_keeps_its_full_cause_for_the_log() {
    let io = Failed::Io(Error::new(ErrorKind::StorageFull, "no space left"));
    assert_eq!(io.to_string(), "no space left");
    assert_eq!(Failed::from("a step".to_string()).to_string(), "a step");
}

/// A save of the running game into `dir` as `name`, in the enhanced profile: what the box said.
fn saved_as(app: &mut App, dir: &Path, name: &str) -> Vec<String> {
    started(app);
    app.menu_events.clear();
    app.write_named(dir, &dir.join(name), None);
    app.menu_events.clone()
}

#[test]
fn a_real_refusal_of_the_system_shows_its_cause() {
    with_language("why-real", false, Profile::Enhanced, |app| {
        let dir = app.renderer.vfs().root().join("out");
        fs::create_dir_all(&dir).unwrap();
        // A name no file system takes, which the dialog's own limit lets through.
        let long = format!("{}.zoo", "n".repeat(300));
        let said = saved_as(app, &dir, &long);
        assert_eq!(said, [format!("message {}", BAD_NAME.0)]);
    });
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_written_to_shows_its_cause() {
    use std::os::unix::fs::PermissionsExt;
    with_language("why-denied", false, Profile::Enhanced, |app| {
        let dir = app.renderer.vfs().root().join("out");
        fs::create_dir_all(&dir).unwrap();
        // A user who ignores the modes is not refused.
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
        let refused = fs::File::create(dir.join("probe")).is_err();
        let said = saved_as(app, &dir, "a.zoo");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        if refused {
            assert_eq!(said, [format!("message {}", DENIED.0)]);
        }
    });
}

#[test]
fn a_failed_save_in_the_original_profile_shows_the_game_message() {
    with_language("why-real-original", false, Profile::Faithful, |app| {
        let dir = app.renderer.vfs().root().join("out");
        fs::create_dir_all(&dir).unwrap();
        let long = format!("{}.zoo", "n".repeat(300));
        assert_eq!(saved_as(app, &dir, &long), [format!("message {OWN}")]);
    });
}

/// The boxes of the four causes show whole in the question box of the game, in English and in
/// French, at 800 by 600 and at every larger size of the game. Checked on the install of
/// `ZT_DATA_DIR` and on the one of `ZT_DATA_DIR_FR` when it is set.
#[test]
#[ignore = "needs the game: set ZT_DATA_DIR to the install folder"]
fn the_four_texts_fit_the_box_at_every_size_of_the_game() {
    use crate::text::to_cp1252;
    let dirs = ["ZT_DATA_DIR", "ZT_DATA_DIR_FR"].map(std::env::var_os);
    assert!(dirs[0].is_some(), "ZT_DATA_DIR is not set");
    let sizes = [
        (800, 600),
        (1024, 768),
        (1280, 800),
        (1920, 1080),
        (2560, 1440),
    ];
    for dir in dirs.iter().flatten() {
        let mut ui = question_box(dir);
        for (w, h) in sizes {
            ui.resize(w, h);
            for (en, fr) in super::ALL {
                for text in [en, fr] {
                    let what = format!("{w}x{h}: {text}");
                    assert!(ui.ask(super::super::QUESTION, &to_cp1252(text), Buttons::OK));
                    assert!(
                        ui.text_fits(super::super::QUESTION + 6, &to_cp1252(text)),
                        "{what}"
                    );
                    assert_eq!(
                        ui.text_scrolls(super::super::QUESTION + 6),
                        Some(false),
                        "{what}"
                    );
                }
            }
        }
    }
}

/// One sheet of the four boxes on the game screen of the install `dir` (800 by 600), as the
/// enhanced profile shows them for the four kinds of error, written to `out/sheet-<lang>.png`.
fn sheet(dir: &std::ffi::OsStr, out: &Path, lang: &str) {
    use crate::render::MapRenderer;
    let vfs = crate::vfs::Vfs::open(Path::new(dir)).unwrap();
    let cat = crate::entity::Catalogue::load(&vfs).unwrap();
    let (zoo, money) = Zoo::parse_money_in(&vfs.read("maps/lg_lake.zoo").unwrap(), &cat).unwrap();
    let timers = crate::timing::Timers::new(66, 16, 200);
    let settings = crate::camera::Settings::default();
    let mut app = App::new(
        MapRenderer::new(&vfs, &cat),
        zoo.clone(),
        settings,
        timers,
        (800, 600),
    )
    .unwrap();
    app.profile(Profile::Enhanced);
    app.set_interface(question_box(dir));
    app.start_run(zoo, money, None, false);
    // Each box is a crop of 400 by 200 enlarged twice, on a sheet of two by two.
    let (x0, y0, w, h, k) = (200usize, 200usize, 400usize, 200usize, 2usize);
    let mut sheet = crate::Framebuffer::new((2 * w * k) as u32, (2 * h * k) as u32);
    let mut now = 0;
    for (n, (kinds, _)) in causes().iter().enumerate() {
        let text = app.failed_text(&Failed::Io(Error::from(kinds[0])));
        app.say(&text);
        let mut frame = None;
        for _ in 0..4 {
            now += 66;
            frame = app.pass(now, &[]).map(|f| f.pixels.clone()).or(frame);
        }
        let pixels = frame.expect("a picture");
        let (cx, cy) = ((n % 2) * w * k, (n / 2) * h * k);
        for y in 0..h * k {
            for x in 0..w * k {
                let from = ((y0 + y / k) * 800 + x0 + x / k) * 4;
                let to = ((cy + y) * 2 * w * k + cx + x) * 4;
                sheet.pixels[to..to + 4].copy_from_slice(&pixels[from..from + 4]);
            }
        }
        app.pass(now + 66, &click(400, 380));
    }
    let file = fs::File::create(out.join(format!("sheet-{lang}.png"))).unwrap();
    crate::sprite::write_png(&sheet, std::io::BufWriter::new(file)).unwrap();
}

/// The two sheets of the boxes, English from `ZT_DATA_DIR`, French from `ZT_DATA_DIR_FR`, into
/// `SAVE_WHY_OUT`.
#[test]
#[ignore = "needs the game and writes pictures: set ZT_DATA_DIR, ZT_DATA_DIR_FR and SAVE_WHY_OUT"]
fn the_sheets_of_the_four_boxes() {
    let env = |name| std::env::var_os(name);
    let (Some(en), Some(fr), Some(out)) = (
        env("ZT_DATA_DIR"),
        env("ZT_DATA_DIR_FR"),
        env("SAVE_WHY_OUT"),
    ) else {
        return eprintln!("skipped: no folder to write into");
    };
    let out = Path::new(&out);
    fs::create_dir_all(out).unwrap();
    sheet(&en, out, "en");
    sheet(&fr, out, "fr");
}
