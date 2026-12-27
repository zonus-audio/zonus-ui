//! The catalogue's value controls on one drag gesture, after the C++ app's `ParamGesture`: a drag
//! changes the live value and commits once on release, with a touch around it for automation
//! writes; double-click resets; Shift is fine; a wheel commits once when it stops; keys commit each
//! press; the app's value waits while the user drags. Then each control's own geometry: the slider
//! and fader follow the pointer, the knob turns by distance, its read-out takes a typed value.

use std::time::Duration;

use zonus_ui::{
    Knob, Modifiers, NamedKey, Point, PointerButton, Size, Slider, ValueAction, ValueRange, Widget,
    WidgetId, accesskit,
};
use zonus_ui_testkit::{Harness, fixed};

fn fx(widget: impl Widget, w: f32, h: f32) -> (Harness, WidgetId) {
    Harness::single(widget, Size::new(400.0, 400.0), fixed(w, h))
}

fn drag(h: &mut Harness, from: (f32, f32), to: (f32, f32), m: Modifiers) {
    h.hold(m);
    h.drag(Point::new(from.0, from.1), Point::new(to.0, to.1), 2);
    h.release_modifiers();
}

fn key(h: &mut Harness, k: NamedKey, m: Modifiers) {
    h.hold(m);
    h.key(k);
    h.release_modifiers();
}

fn committed(h: &mut Harness) -> Vec<f64> {
    h.actions::<ValueAction>()
        .into_iter()
        .filter_map(|a| match a {
            ValueAction::Committed(v) => Some(v),
            _ => None,
        })
        .collect()
}

fn shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..Modifiers::default()
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn a_range_maps_values_to_travel_with_a_skew_from_its_mid_point() {
    let lin = ValueRange::new(0.0, 10.0, 5.0);
    assert!(close(lin.to_proportion(2.5), 0.25) && close(lin.from_proportion(0.25), 2.5));
    let skew = ValueRange::new(0.0, 1.0, 1.0).with_mid(0.1);
    assert!(
        close(skew.to_proportion(0.1), 0.5),
        "the mid point is half way: {}",
        skew.to_proportion(0.1)
    );
    assert!(
        close(skew.from_proportion(skew.to_proportion(0.37)), 0.37),
        "and back"
    );
    assert!(
        close(skew.to_proportion(-1.0), 0.0) && close(skew.to_proportion(2.0), 1.0),
        "clamped"
    );
}

#[test]
fn a_knob_drag_changes_live_and_commits_once_with_a_touch_around_it() {
    let (mut h, id) = fx(
        Knob::new("Gain", ValueRange::new(0.0, 1.0, 0.5), 0.5),
        64.0,
        96.0,
    );
    // Up 50 px of the 200 a whole turn takes: a quarter more.
    drag(&mut h, (32.0, 40.0), (32.0, -10.0), Modifiers::default());
    let a = h.actions::<ValueAction>();
    assert_eq!(a.first(), Some(&ValueAction::Touch(true)), "{a:?}");
    let n = a.len();
    assert!(
        matches!(a[n - 2], ValueAction::Touch(false))
            && matches!(a[n - 1], ValueAction::Committed(_)),
        "touch ends before the commit: {a:?}"
    );
    assert!(
        a[1..n - 2]
            .iter()
            .all(|x| matches!(x, ValueAction::Changed(_)))
            && n > 3,
        "live values between: {a:?}"
    );
    let ValueAction::Committed(v) = a[n - 1] else {
        unreachable!()
    };
    assert!(close(v, 0.75), "{v}");
    assert!(close(h.ui.widget::<Knob>(id).unwrap().value(), 0.75));
    // With Shift, ten times finer. (Each drag starts elsewhere: a press where the last one was,
    // this soon, is a double click.)
    drag(&mut h, (20.0, 60.0), (20.0, 10.0), shift());
    assert!(close(committed(&mut h)[0], 0.775));
    // Far past the end: held at the maximum.
    drag(&mut h, (44.0, 30.0), (44.0, -1000.0), Modifiers::default());
    assert!(close(committed(&mut h)[0], 1.0));
}

#[test]
fn a_double_click_resets_to_the_default() {
    let (mut h, _) = fx(
        Knob::new("Gain", ValueRange::new(0.0, 1.0, 0.5), 0.9),
        64.0,
        96.0,
    );
    h.double_click(Point::new(32.0, 30.0));
    assert_eq!(
        committed(&mut h),
        [0.5],
        "a click alone changes nothing; the double click resets"
    );
}

#[test]
fn the_apps_value_waits_while_the_user_drags() {
    let (mut h, id) = fx(
        Knob::new("Gain", ValueRange::new(0.0, 1.0, 0.5), 0.5),
        64.0,
        96.0,
    );
    h.press(PointerButton::Primary, Point::new(32.0, 40.0));
    h.move_to(Point::new(32.0, 20.0));
    h.ui.with_widget::<Knob, _>(id, |k, ctx| k.set_value(ctx, 0.0));
    assert!(
        close(h.ui.widget::<Knob>(id).unwrap().value(), 0.6),
        "the hand wins while it holds"
    );
    h.release(PointerButton::Primary, Point::new(32.0, 20.0));
    h.actions::<ValueAction>();
    h.ui.with_widget::<Knob, _>(id, |k, ctx| k.set_value(ctx, 0.0));
    assert!(close(h.ui.widget::<Knob>(id).unwrap().value(), 0.0));
    assert!(
        h.actions::<ValueAction>().is_empty(),
        "and the app's value is not news to it"
    );
}

#[test]
fn a_wheel_commits_once_when_it_stops_and_keys_commit_each_press() {
    let (mut h, id) = fx(
        Knob::new("Gain", ValueRange::new(0.0, 1.0, 0.5), 0.5),
        64.0,
        96.0,
    );
    for i in 0..3 {
        if i > 0 {
            h.advance(Duration::from_millis(50));
        }
        h.wheel(Point::new(32.0, 30.0), 0.0, 1.0);
    }
    let live = h.actions::<ValueAction>();
    assert!(
        live.iter().all(|a| matches!(a, ValueAction::Changed(_))) && live.len() == 3,
        "{live:?}"
    );
    h.advance(Duration::from_millis(2000));
    let c = committed(&mut h);
    assert_eq!(c.len(), 1, "one commit for the turn of the wheel");
    assert!(close(c[0], 0.53), "three notches of 1 %: {}", c[0]);

    h.focus(id);
    key(&mut h, NamedKey::ArrowUp, Modifiers::default());
    key(&mut h, NamedKey::ArrowUp, shift());
    key(&mut h, NamedKey::End, Modifiers::default());
    key(&mut h, NamedKey::PageDown, Modifiers::default());
    let c = committed(&mut h);
    assert_eq!(c.len(), 4);
    assert!(
        close(c[0], 0.54) && close(c[1], 0.541) && close(c[2], 1.0) && close(c[3], 0.9),
        "{c:?}"
    );
}

#[test]
fn a_slider_follows_the_pointer_and_a_fader_goes_up() {
    let (mut h, _) = fx(
        Slider::horizontal("Pan", ValueRange::new(-1.0, 1.0, 0.0), 0.0),
        200.0,
        24.0,
    );
    // The thumb is at the middle; drag it 50 px right on a 200 px track (less the thumb).
    drag(&mut h, (100.0, 12.0), (150.0, 12.0), Modifiers::default());
    let v = committed(&mut h)[0];
    assert!(v > 0.45 && v < 0.6, "about half of the right half: {v}");
    let (mut h, _) = self::fx(
        Slider::vertical("Volume", ValueRange::new(0.0, 1.0, 0.8), 0.5),
        24.0,
        200.0,
    );
    drag(&mut h, (12.0, 100.0), (12.0, 50.0), Modifiers::default());
    assert!(committed(&mut h)[0] > 0.7, "up is louder");
}

#[test]
fn assistive_technologies_read_and_step_the_value() {
    let (mut h, id) = fx(
        Knob::new("Gain", ValueRange::new(0.0, 1.0, 0.5), 0.25),
        64.0,
        96.0,
    );
    let n = h.access().of(id).unwrap().node;
    assert_eq!(n.role(), accesskit::Role::Slider);
    assert_eq!(n.label(), Some("Gain"));
    assert_eq!(
        (
            n.numeric_value(),
            n.min_numeric_value(),
            n.max_numeric_value()
        ),
        (Some(0.25), Some(0.0), Some(1.0))
    );
    for action in [
        accesskit::Action::Increment,
        accesskit::Action::Decrement,
        accesskit::Action::Decrement,
    ] {
        h.access_action_to(id.access_id(), action, None);
    }
    let c = committed(&mut h);
    assert!(close(c[0], 0.26) && close(c[2], 0.24), "{c:?}");
}

#[test]
fn a_knobs_read_out_takes_a_typed_value() {
    let (mut h, id) = fx(
        Knob::new("Gain", ValueRange::new(0.0, 1.0, 0.5), 0.5),
        64.0,
        96.0,
    );
    // The read-out is the top row, in its well above the knob; a click there opens a field.
    let r = h.ui.rect(id).unwrap();
    let at = (r.x + r.w / 2.0, r.y + 8.0);
    h.click(Point::new(at.0, at.1));
    h.type_text("0.25");
    // Select-all on open, so the typing replaced the old text.
    key(&mut h, NamedKey::Enter, Modifiers::default());
    let c = committed(&mut h);
    assert_eq!(c.len(), 1, "{c:?}");
    assert!(close(c[0], 0.25), "{c:?}");
    assert!(close(h.ui.widget::<Knob>(id).unwrap().value(), 0.25));
}

/// A disabled knob's read-out takes nothing either (the person, 2026-11-15: a greyed knob's value
/// could still be clicked open and typed into). Neither a click nor Enter opens a field, typing
/// changes nothing, the read-out takes no focus and draws greyed; a field open when the knob is
/// switched off closes unread. On again, it types.
#[test]
fn a_disabled_knobs_read_out_cannot_be_typed_into() {
    let (mut h, id) = fx(
        Knob::new("Gain", ValueRange::new(0.0, 1.0, 0.5), 0.5),
        64.0,
        96.0,
    );
    let r = h.ui.rect(id).unwrap();
    let at = Point::new(r.x + r.w / 2.0, r.y + 8.0);
    let read_out = |h: &Harness| {
        h.ui.children(id)
            .iter()
            .copied()
            .find(|c| h.ui.widget::<zonus_ui::NumberEntry>(*c).is_some())
            .expect("a read-out")
    };
    let field_open = |h: &Harness| !h.ui.children(read_out(h)).is_empty();

    h.ui.with_widget::<Knob, _>(id, |k, ctx| k.set_enabled(ctx, false));
    h.frame();
    let entry = read_out(&h);
    let entry_enabled =
        h.ui.widget::<zonus_ui::NumberEntry>(entry)
            .unwrap()
            .is_enabled();
    h.click(at);
    let opened_by_click = field_open(&h);
    h.type_text("0.25");
    key(&mut h, NamedKey::Enter, Modifiers::default());
    h.ui.focus(entry);
    key(&mut h, NamedKey::Enter, Modifiers::default());
    let opened_by_enter = field_open(&h);
    let focused = h.ui.focused(h.window);
    println!(
        "off: read-out enabled {entry_enabled}, click opened {opened_by_click}, Enter opened {opened_by_enter}, focus {focused:?}, actions {}",
        h.actions::<ValueAction>().len()
    );
    assert!(!entry_enabled && !opened_by_click && !opened_by_enter);
    assert_ne!(focused, Some(entry), "takes no focus");
    assert!(h.actions::<ValueAction>().is_empty(), "nothing typed in");
    assert!(close(h.ui.widget::<Knob>(id).unwrap().value(), 0.5));

    // On: a click opens the field; switched off while typing, it closes and nothing lands.
    h.ui.with_widget::<Knob, _>(id, |k, ctx| k.set_enabled(ctx, true));
    h.frame();
    h.click(at);
    let opened = field_open(&h);
    h.type_text("0.75");
    h.ui.with_widget::<Knob, _>(id, |k, ctx| k.set_enabled(ctx, false));
    h.frame();
    let still_open = field_open(&h);
    key(&mut h, NamedKey::Enter, Modifiers::default());
    println!("on: click opened {opened}; switched off mid-typing, still open {still_open}");
    assert!(opened && !still_open);
    assert!(h.actions::<ValueAction>().is_empty());
    assert!(close(h.ui.widget::<Knob>(id).unwrap().value(), 0.5));

    // On again, it types as before.
    h.ui.with_widget::<Knob, _>(id, |k, ctx| k.set_enabled(ctx, true));
    h.frame();
    h.click(at);
    h.type_text("0.25");
    key(&mut h, NamedKey::Enter, Modifiers::default());
    let c = committed(&mut h);
    println!("on again: committed {c:?}");
    assert!(c.len() == 1 && close(c[0], 0.25), "{c:?}");
}

/// A slider's double click goes back to its range's default too, one `Committed` (lane G: C++
/// `ParamGesture`'s reset, the Inspector's gain to unity, pan to the middle).
#[test]
fn a_sliders_double_click_resets_to_its_default() {
    let (mut h, id) = fx(
        Slider::horizontal("Pan", ValueRange::new(-1.0, 1.0, 0.0), 0.6),
        200.0,
        24.0,
    );
    h.double_click(Point::new(150.0, 12.0));
    assert_eq!(committed(&mut h), [0.0], "one commit, at the default");
    assert_eq!(h.ui.widget::<Slider>(id).unwrap().value(), 0.0);
}

/// The large knob's detent: a drag near the default catches on it and the knob says it is home; a
/// little further it lets go. A compact knob catches too (v0.58.0), unless `without_detent`.
#[test]
fn a_knob_drag_catches_on_the_default_large_or_compact() {
    let (mut h, id) = fx(
        Knob::new("Gain", ValueRange::new(0.0, 1.0, 0.5), 0.2),
        64.0,
        96.0,
    );
    assert!(!h.ui.widget::<Knob>(id).unwrap().at_default());
    // Up 58 px of 200: 0.49, within 2 % of the default.
    drag(&mut h, (32.0, 60.0), (32.0, 2.0), Modifiers::default());
    let caught = committed(&mut h);
    let knob = h.ui.widget::<Knob>(id).unwrap();
    println!(
        "dragged to 0.49: committed {caught:?}, at the default {}",
        knob.at_default()
    );
    assert_eq!(caught, [0.5], "caught on the default");
    assert!(knob.at_default());
    // On up 8 px more from there: 0.54, outside the catch.
    drag(&mut h, (20.0, 60.0), (20.0, 52.0), Modifiers::default());
    let free = committed(&mut h);
    println!("then 8 px further: {free:?}");
    assert!(close(free[0], 0.54), "{free:?}");
    assert!(!h.ui.widget::<Knob>(id).unwrap().at_default());

    let compact = |knob: Knob| {
        let (mut h, _) = fx(knob.travel(200.0), 64.0, 64.0);
        drag(&mut h, (32.0, 50.0), (32.0, -8.0), Modifiers::default());
        committed(&mut h)
    };
    let range = ValueRange::new(0.0, 1.0, 0.5);
    let caught = compact(Knob::compact(range, 0.2));
    println!("a compact knob dragged to 0.49: {caught:?}");
    assert_eq!(caught, [0.5], "caught on the default");
    let free = compact(Knob::compact(range, 0.2).without_detent());
    println!("without a detent: {free:?}");
    assert!(close(free[0], 0.49), "not caught: {free:?}");
}

#[test]
fn a_knob_off_takes_no_gesture_and_its_read_out_can_say_something_else() {
    let (mut h, id) = fx(
        Knob::new("Rate", ValueRange::new(0.0, 1.0, 0.5), 0.5).with_read_out(),
        64.0,
        96.0,
    );
    h.ui.with_widget::<Knob, _>(id, |k, ctx| k.set_enabled(ctx, false));
    drag(&mut h, (32.0, 40.0), (32.0, -10.0), Modifiers::default());
    assert!(
        h.actions::<ValueAction>().is_empty(),
        "off: the drag does nothing"
    );
    assert!(close(h.ui.widget::<Knob>(id).unwrap().value(), 0.5));
    assert!(!h.ui.widget::<Knob>(id).unwrap().is_enabled());

    // A read-out that knows more than the value: a synced rate's period.
    let period = 125.0;
    h.ui.with_widget::<Knob, _>(id, move |k, ctx| {
        k.set_format(ctx, move |_| format!("{period} ms"))
    });
    let shown = h.ui.widget::<Knob>(id).unwrap().shown();
    let entry =
        h.ui.children(id)
            .iter()
            .find_map(|c| h.ui.widget::<zonus_ui::NumberEntry>(*c).map(|n| n.shown()));
    println!("knob {shown:?}, its read-out {entry:?}");
    assert_eq!(shown, "125 ms");
    assert_eq!(entry.as_deref(), Some("125 ms"), "the read-out follows");

    h.ui.with_widget::<Knob, _>(id, |k, ctx| k.set_enabled(ctx, true));
    drag(&mut h, (20.0, 60.0), (20.0, 10.0), Modifiers::default());
    assert!(!committed(&mut h).is_empty(), "on again: the drag edits");
}
