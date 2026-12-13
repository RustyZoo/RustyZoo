use super::*;

fn center(hit: Hit) -> (i32, i32) {
    let [l, t, r, b] = place(hit);
    ((l + r) / 2, (t + b) / 2)
}

fn click(form: &mut Form, target: Hit) -> Option<Hit> {
    let (x, y) = center(target);
    form.click(x, y)
}

fn no_save() -> Option<Vec<u8>> {
    panic!("the save must not be built");
}

#[test]
fn the_boxes_are_unticked_and_a_click_ticks_them() {
    let mut form = Form::new();
    assert!(!form.log && !form.save);
    assert_eq!(click(&mut form, Hit::Log), Some(Hit::Log));
    assert!(form.log && !form.save);
    click(&mut form, Hit::Save);
    assert!(form.save);
    click(&mut form, Hit::Log);
    assert!(!form.log);
}

#[test]
fn the_save_is_built_only_when_sent_with_the_box_ticked() {
    let mut form = Form::new();
    form.type_text("it broke");
    // Unticked: never built, however often the report is made.
    assert_eq!(form.report(no_save).unwrap().save, None);
    click(&mut form, Hit::Save);
    let mut built = 0;
    let report = form
        .report(|| {
            built += 1;
            Some(vec![1, 2, 3])
        })
        .unwrap();
    assert_eq!((built, report.save), (1, Some(vec![1, 2, 3])));
    // A report that is refused builds nothing.
    let mut empty = Form::new();
    click(&mut empty, Hit::Save);
    assert!(empty.report(no_save).is_err());
}

#[test]
fn a_save_that_is_missing_or_too_big_is_left_out() {
    let mut form = Form::new();
    form.type_text("it broke");
    click(&mut form, Hit::Save);
    assert_eq!(form.report(|| None).unwrap().save, None);
    assert!(!form.save_left_out);
    assert_eq!(
        form.report(|| Some(vec![0; SAVE_MAX + 1])).unwrap().save,
        None
    );
    assert!(form.save_left_out);
    let report = form.report(|| Some(vec![0; SAVE_MAX])).unwrap();
    assert_eq!(report.save.map(|s| s.len()), Some(SAVE_MAX));
    assert!(!form.save_left_out);
}

#[test]
fn a_quit_request_ends_the_form_and_goes_on_to_the_game() {
    let quit = Event::Quit { timestamp: 0 };
    let close = |window_id| Event::Window {
        timestamp: 0,
        window_id,
        win_event: WindowEvent::CloseRequested,
    };
    for busy in [false, true] {
        assert_eq!(ends(&quit, 5, busy), Some(true));
        // The game's window closing is a quit too; the form's own close is not.
        assert_eq!(ends(&close(1), 5, busy), Some(true));
        assert_eq!(
            ends(
                &Event::Unknown {
                    timestamp: 0,
                    type_: 0
                },
                5,
                busy
            ),
            None
        );
    }
    assert_eq!(ends(&close(5), 5, false), Some(false));
    assert_eq!(ends(&close(5), 5, true), None);
}

#[test]
fn what_happened_is_required_and_the_email_must_look_like_one() {
    let mut form = Form::new();
    assert_eq!(
        form.report(no_save).unwrap_err(),
        "Say what happened first."
    );
    form.type_text("  \n ");
    assert!(form.report(no_save).is_err());
    form.type_text("it broke");
    assert!(form.report(no_save).is_ok());
    click(&mut form, Hit::Email);
    form.type_text("nobody");
    assert!(form.report(no_save).is_err());
    form.type_text("@example.org");
    let report = form.report(no_save).unwrap();
    assert_eq!(
        (report.email.as_str(), report.log, report.save),
        ("nobody@example.org", None, None)
    );
}

#[test]
fn typing_goes_to_the_focused_field_with_a_limit_and_enter_breaks_a_line() {
    let mut form = Form::new();
    form.type_text("a");
    form.enter();
    form.type_text("b\u{7}é");
    assert_eq!(form.text, "a\nbé");
    form.tab();
    form.enter();
    form.type_text("x\ny");
    assert_eq!((form.email.as_str(), form.focus), ("xy", Field::Email));
    form.backspace();
    assert_eq!(form.email, "x");
    form.tab();
    form.backspace();
    assert_eq!(form.text, "a\nb");
    form.type_text(&"z".repeat(TEXT_MAX * 2));
    assert_eq!(form.text.chars().count(), TEXT_MAX);
    form.tab();
    form.type_text(&"z".repeat(EMAIL_MAX * 2));
    assert_eq!(form.email.chars().count(), EMAIL_MAX);
}

#[test]
fn a_sent_report_or_one_on_its_way_takes_no_more_input() {
    for status in [Status::Sending, Status::Sent("id".into())] {
        let mut form = Form::new();
        form.type_text("a");
        form.status = status.clone();
        form.type_text("b");
        form.backspace();
        click(&mut form, Hit::Log);
        assert_eq!(form.text, "a");
        assert_eq!(form.log, !form.busy());
        assert_eq!(form.status, status);
    }
}

#[test]
fn the_log_is_taken_only_when_ticked() {
    crash::log(format_args!("form test line"));
    let mut form = Form::new();
    form.type_text("it broke");
    assert_eq!(form.report(no_save).unwrap().log, None);
    click(&mut form, Hit::Log);
    let log = form.report(no_save).unwrap().log.unwrap();
    assert!(log.iter().any(|l| l == "form test line"), "{log:?}");
}

#[test]
fn the_places_do_not_overlap_and_a_click_outside_hits_nothing() {
    for (i, (a, [l, t, r, b])) in PLACES.iter().enumerate() {
        assert!(*r < W && *b < H && l < r && t < b, "{a:?}");
        for (c, other) in &PLACES[i + 1..] {
            let apart = r < &other[0] || other[2] < *l || b < &other[1] || other[3] < *t;
            assert!(apart, "{a:?} and {c:?}");
        }
        assert_eq!(hit((l + r) / 2, (t + b) / 2), Some(*a));
    }
    assert_eq!(hit(0, 0), None);
    assert_eq!(hit(-5, 9999), None);
}

#[test]
fn the_text_wraps_at_spaces_then_anywhere() {
    let font = Font::request("Arial", "9");
    let one = wrap(&font, "hello world", 1000);
    assert_eq!(one, ["hello world"]);
    let two = wrap(&font, "hello\n\nworld", 1000);
    assert_eq!(two, ["hello", "", "world"]);
    let words = font.width(b"hello ") + 1;
    assert_eq!(wrap(&font, "hello world", words), ["hello ", "world"]);
    let long = wrap(&font, &"m".repeat(60), 100);
    assert!(long.len() > 1 && long.iter().all(|l| font.width(l.as_bytes()) <= 100));
    assert_eq!(long.concat(), "m".repeat(60));
    assert_eq!(wrap(&font, "", 100), [""]);
}

// macOS requires SDL video on the main thread; test threads abort there.
#[cfg(not(target_os = "macos"))]
#[test]
fn the_form_window_is_a_child_of_the_game_window() {
    use sdl3::sys::video::SDL_GetWindowParent;
    // One SDL at a time: the tests run in parallel threads.
    let _one = crate::window::pad::tests::SDL
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    // Never a real display (the override beats a driver the environment names).
    assert!(sdl3::hint::set_with_priority(
        "SDL_VIDEO_DRIVER",
        "dummy",
        &sdl3::hint::Hint::Override
    ));
    let video = sdl3::init().unwrap().video().unwrap();
    let game = video.window("game", 64, 48).build().unwrap();
    let form = modal::child(&video, &game, "Report a bug", (80, 60)).unwrap();
    // SAFETY: both windows are open.
    assert_eq!(unsafe { SDL_GetWindowParent(form.raw()) }, game.raw());
    // The dummy driver cannot make a window modal (the flag is kept for real displays): the
    // parent, which the window system turns into the owner, is what shows here.
    assert_eq!(form.size(), (80, 60));
    // The game window is not a child of anything.
    assert!(unsafe { SDL_GetWindowParent(game.raw()) }.is_null());
}

#[test]
fn the_form_warns_that_the_text_may_be_public_in_a_line_that_fits() {
    let notice = NOTES.last().unwrap();
    assert!(notice.contains("public GitHub issue") && notice.contains("personal data"));
    let font = Font::request("Arial", "8");
    for line in NOTES {
        assert!(font.width(line.as_bytes()) <= W - 48, "{line}");
    }
}

#[test]
fn the_form_text_is_smoothed_at_every_display_scale_and_readable() {
    use crate::launcher::{colours, contrast};
    let mut fonts = Fonts::new();
    // The labels of the boxes (12 ppem), the four notes and the link (11 ppem): the sizes drawn
    // without smoothing at the scales 1.25 and 1.5.
    for pixels in [480, 600, 720, 960] {
        let (pw, ph) = picture_size(pixels, H);
        let mut fb = Framebuffer::new(pw, ph);
        paint(&mut fb, &mut fonts, &Form::new());
        for rect in [
            [48, 232, 400, 248],
            [24, 276, 470, 322],
            [24, 324, 300, 338],
        ] {
            assert!(colours(&fb, rect) > 4, "{pixels} {rect:?}");
        }
    }
    assert!(contrast(NOTE, SAND[0]) >= 7.0 && contrast(LINK, SAND[0]) >= 4.5);
}
