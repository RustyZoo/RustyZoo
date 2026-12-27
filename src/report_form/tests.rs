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
    let mut form = Form::new(false);
    assert!(!form.log && !form.save);
    assert_eq!(click(&mut form, Hit::Log), Some(Hit::Log));
    assert!(form.log && !form.save);
    click(&mut form, Hit::Save);
    assert!(form.save);
    click(&mut form, Hit::Log);
    assert!(!form.log);
}

#[test]
fn a_box_with_nothing_to_attach_is_not_offered_nor_clickable() {
    let mut form = Form::new(false);
    form.has_save = false;
    assert_eq!(click(&mut form, Hit::Save), None);
    assert!(!form.save);
    assert_eq!(click(&mut form, Hit::Log), Some(Hit::Log));
    form.has_log = false;
    assert_eq!(click(&mut form, Hit::Log), None);
    // Still drawn without the boxes.
    let (mut fb, mut fonts) = (Framebuffer::new(W as u32, H as u32), Fonts::new());
    paint(&mut fb, &mut fonts, &form);
}

#[test]
fn the_save_is_built_only_when_sent_with_the_box_ticked() {
    let mut form = Form::new(false);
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
    let mut empty = Form::new(false);
    click(&mut empty, Hit::Save);
    assert!(empty.report(no_save).is_err());
}

#[test]
fn a_save_that_is_missing_or_too_big_is_left_out() {
    let mut form = Form::new(false);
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
    let mut form = Form::new(false);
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
    let mut form = Form::new(false);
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
        let mut form = Form::new(false);
        form.type_text("a");
        form.status = status.clone();
        form.type_text("b");
        form.backspace();
        click(&mut form, Hit::Log);
        assert_eq!(form.text, "a");
        assert!(!form.log);
        assert_eq!(form.status, status);
    }
}

#[test]
fn the_log_is_taken_only_when_ticked() {
    crash::log(format_args!("form test line"));
    let mut form = Form::new(false);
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
    let font = Font::request("Arial", "8");
    for french in [false, true] {
        let notice = NOTES.map(|n| n.get(french)).join(" ");
        let words = if french {
            [
                "public sur GitHub",
                "pas de donnée personnelle",
                "jamais publié",
            ]
        } else {
            ["public GitHub issue", "personal data", "never published"]
        };
        assert!(words.iter().all(|w| notice.contains(w)), "{notice}");
        for line in NOTES {
            let line = line.get(french);
            assert!(
                font.width(&to_cp1252(line)) <= W - 48,
                "{line} {}",
                font.width(&to_cp1252(line))
            );
        }
    }
}

#[test]
fn a_report_that_went_out_is_thanked_and_ok_closes_the_form() {
    let mut form = Form::new(false);
    let mut sent = 0;
    // Nothing to send while the form is empty: the fix is shown, the form stays editable.
    assert!(form.send(no_save).is_none());
    assert_eq!(form.status, Status::Fix("Say what happened first."));
    form.type_text("it broke");
    assert!(form.send(no_save).is_some());
    assert!(form.busy() && !form.done());
    // Sending: a second Send sends nothing, and the form takes no input.
    assert!(
        form.send(|| {
            sent += 1;
            None
        })
        .is_none()
    );
    form.type_text("more");
    assert_eq!((sent, form.text.as_str()), (0, "it broke"));
    form.arrived(Ok("abc123".into()));
    assert!(form.done() && !form.busy());
    assert_eq!(form.status, Status::Sent("abc123".into()));
    // The dialog is shown: the buttons under it do nothing, only OK is hit.
    for under in [Hit::Cancel, Hit::Send, Hit::Log, Hit::Privacy] {
        assert_eq!(click(&mut form, under), None);
    }
    assert!(!form.log && form.send(no_save).is_none());
    let (x, y) = center(Hit::Ok);
    assert_eq!(form.press(x, y), Some(Hit::Ok));
    assert_eq!(form.look(Hit::Ok), Look::Pressed);
    // Released away from OK: nothing closes.
    assert_eq!(form.release(0, 0), None);
    form.press(x, y);
    assert_eq!(form.release(x, y), Some(Hit::Ok));
}

#[test]
fn a_report_that_failed_keeps_the_form_open_to_try_again() {
    let mut form = Form::new(false);
    form.type_text("it broke");
    assert!(form.send(no_save).is_some());
    form.arrived(Err("no network.".into()));
    assert!(!form.done() && !form.busy());
    assert_eq!(form.status, Status::Failed("no network.".into()));
    // Everything works as before, and Send tries again.
    let (x, y) = center(Hit::Send);
    assert_eq!(form.press(x, y), Some(Hit::Send));
    assert_eq!(form.release(x, y), Some(Hit::Send));
    assert!(form.send(no_save).is_some());
    assert!(form.busy());
    // Typing a correction clears the error.
    form.arrived(Err("again".into()));
    form.type_text(" a lot");
    assert_eq!(form.status, Status::Editing);
}

#[test]
fn the_buttons_are_lit_under_the_pointer_and_pressed_when_held() {
    let mut form = Form::new(false);
    let (x, y) = center(Hit::Send);
    assert_eq!(form.look(Hit::Send), Look::Rest);
    form.moved(Some((x, y)));
    assert_eq!(
        (form.look(Hit::Send), form.look(Hit::Cancel)),
        (Look::Hover, Look::Rest)
    );
    assert_eq!(form.press(x, y), Some(Hit::Send));
    assert_eq!(form.look(Hit::Send), Look::Pressed);
    // Dragged off the button: at rest, and releasing there does nothing.
    form.moved(Some(center(Hit::Cancel)));
    assert_eq!(
        (form.look(Hit::Send), form.look(Hit::Cancel)),
        (Look::Rest, Look::Rest)
    );
    let (cx, cy) = center(Hit::Cancel);
    assert_eq!(form.release(cx, cy), None);
    form.moved(None);
    assert_eq!(form.look(Hit::Send), Look::Rest);
    // A box is not held down.
    let (lx, ly) = center(Hit::Log);
    assert_eq!(form.press(lx, ly), Some(Hit::Log));
    assert_eq!(form.release(lx, ly), None);
}

#[test]
fn the_form_is_drawn_in_both_languages_with_the_dialog_over_it() {
    let mut fonts = Fonts::new();
    let shot = |fonts: &mut Fonts, french, sent: Option<bool>| {
        let mut form = Form::new(french);
        form.type_text("x");
        if let Some(left_out) = sent {
            form.save_left_out = left_out;
            form.arrived(Ok("0123456789abcdef".into()));
        }
        let mut fb = Framebuffer::new(W as u32, H as u32);
        paint(&mut fb, fonts, &form);
        fb.pixels
    };
    let [en, fr] = [false, true].map(|f| shot(&mut fonts, f, None));
    let [en_sent, fr_sent] = [false, true].map(|f| shot(&mut fonts, f, Some(false)));
    let left_out = shot(&mut fonts, false, Some(true));
    for (a, b) in [
        (&en, &fr),
        (&en, &en_sent),
        (&en_sent, &fr_sent),
        (&en_sent, &left_out),
    ] {
        assert_ne!(a, b);
    }
}

#[test]
fn the_french_form_points_to_the_french_privacy_page() {
    assert_eq!(policy_url(false), crash::POLICY);
    assert_eq!(policy_url(true), crash::POLICY_FR);
    assert_ne!(crash::POLICY_FR, crash::POLICY);
}

#[test]
fn every_word_of_the_form_is_in_both_languages() {
    use crate::launcher::text::ALL;
    for name in [
        "FORM_TITLE",
        "FORM_WHAT",
        "FORM_EMAIL",
        "FORM_LOG",
        "FORM_SAVE",
        "FORM_NOTE_1",
        "FORM_NOTE_2",
        "FORM_NOTE_3",
        "FORM_NOTE_4",
        "FORM_PRIVACY",
        "FORM_SAY",
        "FORM_BAD_EMAIL",
        "FORM_SENDING",
        "FORM_NOT_SENT",
        "FORM_SEND",
        "FORM_CANCEL",
        "SENT_TITLE",
        "SENT_BODY",
        "SENT_ID",
        "SENT_NO_SAVE",
        "OK_BUTTON",
    ] {
        assert!(ALL.iter().any(|(n, _)| *n == name), "{name}");
    }
    // The checks of the form speak the form's language.
    let (en, fr) = (Form::new(false), Form::new(true));
    assert_ne!(text::FORM_SAY.get(en.french), text::FORM_SAY.get(fr.french));
    assert_eq!(
        bugreport::french(Path::new("/nonexistent")),
        rustyzoo::changelog::french(None, rustyzoo::changelog::system_locale().as_deref())
    );
}

#[test]
fn the_form_text_is_smoothed_at_every_display_scale_and_readable() {
    use crate::launcher::{colours, contrast};
    let mut fonts = Fonts::new();
    // The labels of the boxes (12 ppem), the four notes and the link (11 ppem): the sizes drawn
    // without smoothing at the scales 1.25 and 1.5.
    for pixels in [480, 600, 720, 960] {
        let (pw, ph) = crate::launcher::picture_size(pixels, H);
        let mut fb = Framebuffer::new(pw, ph);
        paint(&mut fb, &mut fonts, &Form::new(false));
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

fn key(scancode: Scancode, window_id: u32) -> Event {
    Event::KeyDown {
        timestamp: 0,
        window_id,
        keycode: None,
        scancode: Some(scancode),
        keymod: sdl3::keyboard::Mod::NOMOD,
        repeat: false,
        which: 0,
        raw: 0,
    }
}

#[test]
fn an_event_that_ends_the_form_or_types_into_it_is_told_apart() {
    let mut form = Form::new(false);
    let mut save = None;
    let mut react = |form: &mut Form, event| {
        react(
            event,
            form,
            (&|| None, 7, &|x, y| (x as i32, y as i32)),
            &mut save,
        )
    };
    // A key of another window is not the form's.
    assert!(matches!(
        react(&mut form, key(Scancode::Escape, 8)),
        Reaction::Go
    ));
    assert!(matches!(
        react(&mut form, key(Scancode::Escape, 7)),
        Reaction::End(false)
    ));
    let text = Event::TextInput {
        timestamp: 0,
        window_id: 7,
        text: "hi".into(),
    };
    assert!(matches!(react(&mut form, text), Reaction::Go));
    assert_eq!(form.text, "hi");
    let close = Event::Quit { timestamp: 0 };
    assert!(matches!(react(&mut form, close), Reaction::End(true)));
    // Sending needs the text, and then gives the report.
    let (x, y) = center(Hit::Send);
    let mouse = |up: bool| {
        let (window_id, mouse_btn, x, y) = (7, MouseButton::Left, x as f32, y as f32);
        match up {
            true => Event::MouseButtonUp {
                timestamp: 0,
                window_id,
                which: 0,
                mouse_btn,
                clicks: 1,
                x,
                y,
            },
            false => Event::MouseButtonDown {
                timestamp: 0,
                window_id,
                which: 0,
                mouse_btn,
                clicks: 1,
                x,
                y,
            },
        }
    };
    assert!(matches!(react(&mut form, mouse(false)), Reaction::Go));
    assert!(matches!(react(&mut form, mouse(true)), Reaction::Send(_)));
}

#[test]
fn a_trial_form_has_a_note_of_two_lines_above_a_lower_text_field() {
    let mut fonts = Fonts::new();
    for french in [false, true] {
        let words = text::FORM_TRIAL.get(french);
        let lines = wrap(&fonts.note, words, W - 48);
        assert!(lines.len() <= 2, "{words}: {lines:?}");
        let mut form = Form::new(french);
        let full = (form.text_area(), picture(&mut fonts, &form));
        assert_eq!(full.0, place(Hit::Text));
        form.trial = true;
        let area = form.text_area();
        assert_eq!(area[1], place(Hit::Text)[1] + TRIAL_ROOM);
        assert!(area[1] < area[3] - 40);
        // The note is in the room above the field, and a click there hits nothing.
        assert_ne!(picture(&mut fonts, &form), full.1);
        assert_eq!(form.target(100, area[1] - 1), None);
        assert_eq!(form.target(100, area[1]), Some(Hit::Text));
    }
}

/// The form drawn, as bytes.
fn picture(fonts: &mut Fonts, form: &Form) -> Vec<u8> {
    let mut fb = Framebuffer::new(W as u32, H as u32);
    paint(&mut fb, fonts, form);
    fb.pixels
}
