use super::*;

fn center(hit: Hit) -> (i32, i32) {
    let [l, t, r, b] = place(hit);
    ((l + r) / 2, (t + b) / 2)
}

fn click(form: &mut Form, target: Hit) -> Option<Hit> {
    let (x, y) = center(target);
    form.click(x, y)
}

#[test]
fn the_boxes_are_unticked_and_a_click_ticks_them() {
    let mut form = Form::new(Some(vec![1, 2, 3]));
    assert!(!form.log && !form.save);
    assert_eq!(click(&mut form, Hit::Log), Some(Hit::Log));
    assert!(form.log && !form.save);
    click(&mut form, Hit::Save);
    assert!(form.save);
    click(&mut form, Hit::Log);
    assert!(!form.log);
}

#[test]
fn a_save_that_is_missing_or_too_big_cannot_be_ticked() {
    for saved in [None, Some(vec![0; SAVE_MAX + 1])] {
        let mut form = Form::new(saved);
        form.type_text("it broke");
        click(&mut form, Hit::Save);
        assert!(!form.save);
        form.save = true;
        assert_eq!(form.report().unwrap().save, None);
    }
    let mut form = Form::new(Some(vec![0; SAVE_MAX]));
    click(&mut form, Hit::Save);
    form.type_text("it broke");
    assert_eq!(form.report().unwrap().save.map(|s| s.len()), Some(SAVE_MAX));
}

#[test]
fn what_happened_is_required_and_the_email_must_look_like_one() {
    let mut form = Form::new(None);
    assert_eq!(form.report().unwrap_err(), "Say what happened first.");
    form.type_text("  \n ");
    assert!(form.report().is_err());
    form.type_text("it broke");
    assert!(form.report().is_ok());
    click(&mut form, Hit::Email);
    form.type_text("nobody");
    assert!(form.report().is_err());
    form.type_text("@example.org");
    let report = form.report().unwrap();
    assert_eq!(
        (report.email.as_str(), report.log, report.save),
        ("nobody@example.org", None, None)
    );
}

#[test]
fn typing_goes_to_the_focused_field_with_a_limit_and_enter_breaks_a_line() {
    let mut form = Form::new(None);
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
        let mut form = Form::new(None);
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
    let mut form = Form::new(None);
    form.type_text("it broke");
    assert_eq!(form.report().unwrap().log, None);
    click(&mut form, Hit::Log);
    let log = form.report().unwrap().log.unwrap();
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
