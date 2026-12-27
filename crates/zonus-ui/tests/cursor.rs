//! The pointer's cursor: a widget's own, and one an app sets in answer to an action.

use std::time::Instant;

use zonus_ui::{Container, CursorIcon, Modifiers, Point, PointerEvent, PointerKind, Size, Ui};

#[test]
fn a_cursor_set_after_the_hover_shows_without_another_event_or_frame() {
    let now = Instant::now();
    let mut ui = Ui::new(now);
    let win = ui.add_window(Container::new(), Size::new(100.0, 50.0), 1.0);
    let root = ui.root(win).unwrap();
    ui.frame(win, now);
    ui.pointer_event(
        win,
        PointerEvent::new(
            PointerKind::Move,
            Point::new(50.0, 25.0),
            Modifiers::default(),
        ),
        now,
    );
    assert_eq!(ui.cursor(win), CursorIcon::Default);
    // As an app does: the hover's action read, the cursor set on the widget under the pointer.
    ui.with_widget::<Container, _>(root, |_, ctx| ctx.set_cursor(Some(CursorIcon::Grab)));
    assert_eq!(
        ui.cursor(win),
        CursorIcon::Grab,
        "the window's cursor follows at once, not at the next move"
    );
    ui.with_widget::<Container, _>(root, |_, ctx| ctx.set_cursor(None));
    assert_eq!(ui.cursor(win), CursorIcon::Default, "and back");
    assert!(!ui.needs_frame(win), "no frame is needed for it");
}
