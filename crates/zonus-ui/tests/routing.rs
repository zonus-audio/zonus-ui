//! Pointer routing: phases, handling, capture, hover, multi-clicks, the cursor and actions.

use crate::common::*;
use zonus_ui::{CursorIcon, Phase, PointerButton};

#[test]
fn a_press_goes_down_through_the_ancestors_and_back_up() {
    let mut s = scene();
    s.ui.pointer_event(s.win, down(30.0, 25.0), s.clock.at(10));
    let got = take(&s.log);
    let want = [
        "root enter",
        "left enter",
        "button enter",
        "root down Capture at 30,25 clicks 1",
        "left down Capture at 30,25 clicks 1",
        "button down Target at 10,5 clicks 1",
        "left down Bubble at 30,25 clicks 1",
        "root down Bubble at 30,25 clicks 1",
    ];
    assert_eq!(got, want, "route of a press on the button");
}

#[test]
fn handling_in_the_capture_phase_stops_the_route() {
    let mut s = scene_with(|b| b, |l| l.handle_in(Phase::Capture));
    let handled = s.ui.pointer_event(s.win, down(30.0, 25.0), s.clock.at(10));
    let got: Vec<_> = take(&s.log)
        .into_iter()
        .filter(|l| l.contains("down"))
        .collect();
    assert!(handled, "the event reports handled");
    assert_eq!(
        got,
        [
            "root down Capture at 30,25 clicks 1",
            "left down Capture at 30,25 clicks 1"
        ]
    );
}

#[test]
fn handling_at_the_target_skips_the_bubble_phase() {
    let mut s = scene_with(|b| b.handle_in(Phase::Target), |l| l);
    s.ui.pointer_event(s.win, down(30.0, 25.0), s.clock.at(10));
    let bubbles: Vec<_> = take(&s.log)
        .into_iter()
        .filter(|l| l.contains("Bubble"))
        .collect();
    assert_eq!(
        bubbles,
        Vec::<String>::new(),
        "no bubble after a handled target"
    );
}

#[test]
fn a_captured_drag_follows_the_widget_outside_its_bounds_and_ends_on_release() {
    let mut s = scene_with(|b| b.capturing().logging_moves(), |l| l);
    s.ui.pointer_event(s.win, down(30.0, 25.0), s.clock.at(10));
    assert_eq!(
        s.ui.captured(s.win),
        Some(s.button),
        "capture after the press"
    );
    take(&s.log);

    // Far outside the button, over "right".
    s.ui.pointer_event(s.win, moved(300.0, 200.0), s.clock.at(20));
    s.ui.pointer_event(s.win, up(300.0, 200.0), s.clock.at(30));
    let got = take(&s.log);
    let want = [
        // Leaving the captured widget unhovers its path; nothing under the pointer is hovered.
        "button leave",
        "left leave",
        "root leave",
        "button move Target at 280,180 clicks 0",
        "button up Target at 280,180 clicks 1",
        // The capture ends, and the hover goes to what is under the pointer.
        "root enter",
        "right enter",
    ];
    assert_eq!(got, want, "captured drag outside, then release");
    assert_eq!(s.ui.captured(s.win), None, "no capture after the release");
}

#[test]
fn the_wheel_follows_the_pointer_even_during_a_capture() {
    let mut s = scene_with(|b| b.capturing(), |l| l);
    s.ui.pointer_event(s.win, down(30.0, 25.0), s.clock.at(10));
    s.ui.pointer_event(s.win, wheel(300.0, 100.0), s.clock.at(20));
    let wheels: Vec<_> = take(&s.log)
        .into_iter()
        .filter(|l| l.contains("wheel"))
        .collect();
    assert_eq!(
        wheels,
        [
            "root wheel Capture at 300,100 clicks 0",
            "right wheel Target at 100,100 clicks 0",
            "root wheel Bubble at 300,100 clicks 0"
        ]
    );
    assert_eq!(
        s.ui.captured(s.win),
        Some(s.button),
        "the wheel does not end the capture"
    );
}

#[test]
fn cancelling_a_gesture_tells_the_captured_widget() {
    let mut s = scene_with(|b| b.capturing(), |l| l);
    s.ui.pointer_event(s.win, down(30.0, 25.0), s.clock.at(10));
    take(&s.log);
    s.ui.pointer_cancel(s.win, s.clock.at(20));
    assert_eq!(take(&s.log), ["button capture-lost"]);
    assert_eq!(s.ui.captured(s.win), None);
}

#[test]
fn hover_enters_outermost_first_and_leaves_deepest_first() {
    let mut s = scene();
    s.ui.pointer_event(s.win, moved(30.0, 25.0), s.clock.at(10));
    assert_eq!(take(&s.log), ["root enter", "left enter", "button enter"]);
    s.ui.pointer_event(s.win, moved(300.0, 25.0), s.clock.at(20));
    assert_eq!(take(&s.log), ["button leave", "left leave", "right enter"]);
    assert!(
        s.ui.is_hovered(s.root) && s.ui.is_hovered(s.right),
        "root and right hovered"
    );
    assert!(
        !s.ui.is_hovered(s.left) && !s.ui.is_hovered(s.button),
        "left and button not hovered"
    );
    s.ui.pointer_left(s.win, s.clock.at(30));
    assert_eq!(take(&s.log), ["right leave", "root leave"]);
}

#[test]
fn presses_close_in_time_and_place_count_as_one_multi_click() {
    let mut s = scene();
    let mut counts = Vec::new();
    // (time ms, x): a double, then a triple, then too late, then too far.
    for (ms, x) in [
        (0, 30.0),
        (100, 31.0),
        (200, 30.0),
        (900, 30.0),
        (950, 40.0),
    ] {
        s.ui.pointer_event(s.win, down(x, 25.0), s.clock.at(ms));
        s.ui.pointer_event(s.win, up(x, 25.0), s.clock.at(ms + 10));
        let clicked: Vec<_> =
            s.ui.take_actions()
                .into_iter()
                .filter_map(|a| a.take::<Clicked>().ok())
                .collect();
        counts.extend(clicked.into_iter().map(|c| c.count));
    }
    assert_eq!(
        counts,
        [1, 2, 3, 1, 1],
        "click counts at 0, 100, 200, 900 ms and 10 px away at 950 ms"
    );
}

#[test]
fn a_different_button_starts_a_new_click_count() {
    let mut s = scene();
    s.ui.pointer_event(s.win, down(30.0, 25.0), s.clock.at(0));
    s.ui.pointer_event(s.win, up(30.0, 25.0), s.clock.at(10));
    s.ui.pointer_event(
        s.win,
        down_with(PointerButton::Secondary, 30.0, 25.0),
        s.clock.at(50),
    );
    s.ui.pointer_event(
        s.win,
        up_with(PointerButton::Secondary, 30.0, 25.0),
        s.clock.at(60),
    );
    let counts: Vec<_> =
        s.ui.take_actions()
            .into_iter()
            .filter_map(|a| a.take::<Clicked>().ok())
            .map(|c| c.count)
            .collect();
    assert_eq!(counts, [1, 1]);
}

#[test]
fn actions_carry_their_source_and_type() {
    let mut s = scene();
    s.ui.pointer_event(s.win, down(30.0, 25.0), s.clock.at(0));
    s.ui.pointer_event(s.win, up(30.0, 25.0), s.clock.at(10));
    let actions = s.ui.take_actions();
    assert_eq!(actions.len(), 1, "one action: {actions:?}");
    assert_eq!(actions[0].source, s.button);
    assert_eq!(actions[0].get::<Clicked>(), Some(&Clicked { count: 1 }));
    assert_eq!(
        actions[0].get::<u32>(),
        None,
        "a wrong type does not downcast"
    );
    assert!(s.ui.take_actions().is_empty(), "taken once");
}

#[test]
fn the_cursor_is_the_nearest_one_set_and_stays_with_a_capture() {
    let mut s = scene_with(
        |b| b.cursor(CursorIcon::Grab).capturing(),
        |l| l.cursor(CursorIcon::Crosshair),
    );
    // `Probe` sets its cursor when it gets a pointer event as the target.
    s.ui.pointer_event(s.win, moved(150.0, 200.0), s.clock.at(0));
    assert_eq!(s.ui.cursor(s.win), CursorIcon::Crosshair, "over left");
    s.ui.pointer_event(s.win, moved(30.0, 25.0), s.clock.at(10));
    assert_eq!(s.ui.cursor(s.win), CursorIcon::Grab, "over the button");
    s.ui.pointer_event(s.win, down(30.0, 25.0), s.clock.at(20));
    s.ui.pointer_event(s.win, moved(300.0, 25.0), s.clock.at(30));
    assert_eq!(
        s.ui.cursor(s.win),
        CursorIcon::Grab,
        "dragging over right keeps the captured widget's cursor"
    );
    s.ui.pointer_event(s.win, up(300.0, 25.0), s.clock.at(40));
    assert_eq!(
        s.ui.cursor(s.win),
        CursorIcon::Default,
        "over right, which sets none"
    );
}

#[test]
fn hit_testing_prefers_the_topmost_child() {
    let s = scene();
    assert_eq!(
        s.ui.hit_test(s.win, zonus_ui::Point::new(30.0, 25.0)),
        Some(s.button)
    );
    assert_eq!(
        s.ui.hit_test(s.win, zonus_ui::Point::new(199.0, 25.0)),
        Some(s.left)
    );
    assert_eq!(
        s.ui.hit_test(s.win, zonus_ui::Point::new(200.0, 25.0)),
        Some(s.right),
        "the right edge is the neighbour's"
    );
    assert_eq!(
        s.ui.hit_test(s.win, zonus_ui::Point::new(400.0, 25.0)),
        None,
        "outside the window"
    );
}
