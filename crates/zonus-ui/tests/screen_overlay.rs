//! The screen overlay (lane J's send cable, dragged between views and windows): the app shows a
//! painter, from a widget or from the `Ui`, updates it while the drag moves and hides it at the
//! end; the platform adapter reads the changes and paints the painter in a `ScreenLayer` per
//! monitor, the painter's screen coordinates moved to the layer's own. `Ui::to_screen` gives a
//! widget's point in those coordinates.

use zonus_ui::{
    Colour, EventCtx, OverlayChange, PaintCtx, Point, PointerButton, PointerEvent, PointerKind,
    Primitive, ScreenPaint, Size, Widget,
};
use zonus_ui_testkit::{Harness, fixed};

/// A cable from one screen point to another.
struct Cable {
    from: Point,
    to: Point,
}

impl ScreenPaint for Cable {
    fn paint(&mut self, ctx: &mut PaintCtx) {
        ctx.line(self.from, self.to, 2.0, Colour::rgb(0xff8800));
    }
}

/// Paints nothing.
struct Nothing;

impl ScreenPaint for Nothing {
    fn paint(&mut self, _: &mut PaintCtx) {}
}

/// Shows the cable on a press, from where the press was, in screen coordinates.
struct Pad;

impl Widget for Pad {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if e.kind == PointerKind::Down(PointerButton::Primary) {
            let at = ctx
                .to_screen(ctx.local(e.pos))
                .expect("the window's place is known");
            ctx.show_screen_overlay(Cable { from: at, to: at });
            ctx.set_handled();
        }
    }
}

fn line(h: &Harness, layer: zonus_ui::WidgetId) -> (Point, Point) {
    h.ui.display_list(layer)
        .unwrap()
        .items()
        .iter()
        .find_map(|p| match p {
            Primitive::Line { from, to, .. } => Some((*from, *to)),
            _ => None,
        })
        .expect("the cable is painted")
}

#[test]
fn a_widget_shows_the_overlay_the_app_updates_it_and_hides_it() {
    let mut h = Harness::new(Size::new(300.0, 200.0));
    h.ui.set_window_position(h.window, Some(Point::new(1000.0, 500.0)));
    h.add_styled(Pad, fixed(300.0, 200.0));
    assert!(!h.ui.screen_overlay_shown());
    h.click(Point::new(20.0, 30.0));
    assert!(h.ui.screen_overlay_shown());
    assert_eq!(h.ui.take_screen_overlay_change(), Some(OverlayChange::Show));
    assert_eq!(h.ui.take_screen_overlay_change(), None, "taken once");

    // The layer of a monitor whose top left is at (900, 400) on the screen.
    let key =
        h.ui.add_screen_layer(Point::new(900.0, 400.0), Size::new(800.0, 600.0), 2.0)
            .expect("shown");
    assert!(h.ui.is_screen_layer(key) && !h.ui.is_screen_layer(h.window));
    h.frame();
    let layer = h.ui.root(key).unwrap();
    assert_eq!(
        line(&h, layer),
        (Point::new(120.0, 130.0), Point::new(120.0, 130.0)),
        "the press at (1020, 530) on the screen, (120, 130) on this monitor"
    );

    let moved = h.ui.with_screen_overlay(|c: &mut Cable| {
        c.to = Point::new(1300.0, 700.0);
    });
    assert_eq!(moved, Some(()));
    assert_eq!(
        h.ui.take_screen_overlay_change(),
        None,
        "a change of the painter repaints the layers; the adapter has nothing to do"
    );
    h.frame();
    assert_eq!(line(&h, layer).1, Point::new(400.0, 300.0));
    assert_eq!(
        h.ui.with_screen_overlay(|_: &mut Nothing| ()),
        None,
        "another painter type"
    );

    h.ui.hide_screen_overlay();
    assert!(!h.ui.screen_overlay_shown());
    assert_eq!(h.ui.take_screen_overlay_change(), Some(OverlayChange::Hide));
    assert!(
        h.ui.add_screen_layer(Point::ZERO, Size::new(10.0, 10.0), 1.0)
            .is_none()
    );
    assert_eq!(h.ui.with_screen_overlay(|_: &mut Cable| ()), None);
}

#[test]
fn shown_then_moved_before_the_adapter_looks_is_one_show() {
    let mut h = Harness::new(Size::new(100.0, 100.0));
    h.ui.show_screen_overlay(Cable {
        from: Point::ZERO,
        to: Point::ZERO,
    });
    h.ui.with_screen_overlay(|c: &mut Cable| c.to = Point::new(5.0, 5.0));
    assert_eq!(h.ui.take_screen_overlay_change(), Some(OverlayChange::Show));
    h.ui.hide_screen_overlay();
    h.ui.show_screen_overlay(Cable {
        from: Point::ZERO,
        to: Point::ZERO,
    });
    assert_eq!(
        h.ui.take_screen_overlay_change(),
        Some(OverlayChange::Show),
        "hidden and shown again: the newest wins"
    );
}

#[test]
fn a_widgets_point_on_the_screen_is_its_windows_place_plus_its_own() {
    let mut h = Harness::new(Size::new(300.0, 200.0));
    let w = h.add_styled(Pad, fixed(100.0, 50.0));
    assert_eq!(
        h.ui.to_screen(w, Point::new(1.0, 2.0)),
        None,
        "place unknown"
    );
    h.ui.set_window_position(h.window, Some(Point::new(-437.0, -1440.0)));
    let r = h.ui.rect(w).unwrap();
    assert_eq!(
        h.ui.to_screen(w, Point::new(1.0, 2.0)),
        Some(Point::new(-437.0 + r.x + 1.0, -1440.0 + r.y + 2.0))
    );
}

#[test]
fn a_layer_kept_after_a_hide_paints_the_next_drags_painter() {
    // The adapter keeps its overlay windows between drags: showing them is then cheap.
    let mut h = Harness::new(Size::new(100.0, 100.0));
    h.ui.show_screen_overlay(Cable {
        from: Point::ZERO,
        to: Point::new(1.0, 1.0),
    });
    let key =
        h.ui.add_screen_layer(Point::ZERO, Size::new(500.0, 500.0), 1.0)
            .unwrap();
    h.frame();
    let layer = h.ui.root(key).unwrap();
    h.ui.hide_screen_overlay();
    h.frame();
    assert!(
        h.ui.display_list(layer).unwrap().items().is_empty(),
        "hidden: nothing"
    );
    h.ui.show_screen_overlay(Cable {
        from: Point::new(10.0, 10.0),
        to: Point::new(90.0, 40.0),
    });
    h.frame();
    assert_eq!(
        line(&h, layer),
        (Point::new(10.0, 10.0), Point::new(90.0, 40.0))
    );
}
