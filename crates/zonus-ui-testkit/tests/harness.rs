//! The harness itself: its clock is virtual, its clicks are single unless asked for a double, and
//! the input it simulates reaches widgets as the platform's would.

use std::time::Duration;

use zonus_ui::{
    Button, ButtonAction, FieldAction, NamedKey, Point, Size, TextField, Toggle, ToggleAction,
};
use zonus_ui_testkit::{Harness, fixed};

fn button() -> (Harness, zonus_ui::WidgetId) {
    Harness::single(
        Button::new("Go").with_tooltip("Goes"),
        Size::new(300.0, 200.0),
        fixed(100.0, 30.0),
    )
}

#[test]
fn two_clicks_in_a_row_are_two_single_clicks() {
    let (mut h, _) = button();
    h.click(Point::new(50.0, 15.0));
    h.click(Point::new(50.0, 15.0));
    assert_eq!(
        h.actions::<ButtonAction>(),
        [
            ButtonAction::Pressed { clicks: 1 },
            ButtonAction::Pressed { clicks: 1 }
        ]
    );
}

#[test]
fn a_double_click_is_one() {
    let (mut h, _) = button();
    h.double_click(Point::new(50.0, 15.0));
    let clicks: Vec<u8> = h
        .actions::<ButtonAction>()
        .into_iter()
        .filter_map(|a| match a {
            ButtonAction::Pressed { clicks } => Some(clicks),
            _ => None,
        })
        .collect();
    assert_eq!(clicks.last(), Some(&2), "{clicks:?}");
}

#[test]
fn time_moves_only_when_the_test_moves_it() {
    let (mut h, _) = button();
    h.move_to(Point::new(50.0, 15.0));
    let before = h.elapsed();
    assert!(h.ui.tooltip(h.window).is_none(), "no tooltip yet");
    h.advance(Duration::from_millis(300));
    assert!(
        h.ui.tooltip(h.window).is_none(),
        "the pointer has not rested long enough"
    );
    h.advance(Duration::from_millis(400));
    assert!(
        h.ui.tooltip(h.window).is_some(),
        "the tooltip shows after its delay"
    );
    assert!(h.elapsed() - before >= Duration::from_millis(700));
    assert!(
        h.elapsed() < Duration::from_millis(720),
        "{:?}",
        h.elapsed()
    );
}

#[test]
fn keys_text_and_shortcuts_reach_the_focused_widget() {
    let (mut h, field) = Harness::single(
        TextField::new(""),
        Size::new(300.0, 200.0),
        fixed(200.0, 28.0),
    );
    h.focus(field);
    h.type_text("Čaj s medom");
    h.shortcut("Cmd+A");
    h.type_text("x");
    h.key(NamedKey::Enter);
    let committed: Vec<String> = h
        .actions::<FieldAction>()
        .into_iter()
        .filter_map(|a| match a {
            FieldAction::Committed { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(committed, ["x"], "Cmd+A chose all, x replaced it");
}

#[test]
fn actions_carry_the_widget_that_reported_them() {
    let (mut h, a) = Harness::single(
        Toggle::new("A", false),
        Size::new(300.0, 200.0),
        fixed(120.0, 24.0),
    );
    let b = h.add_styled(Toggle::new("B", false), fixed(120.0, 24.0));
    let rb = h.ui.rect(b).unwrap();
    h.click(Point::new(rb.x + 10.0, rb.y + 10.0));
    assert_eq!(
        h.actions_from::<ToggleAction>(),
        [(b, ToggleAction::Changed(true))]
    );
    assert_ne!(a, b);
}
