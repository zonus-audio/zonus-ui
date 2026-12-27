//! The global UI scale: the whole interface larger or smaller, as the user sets it, and no widget's
//! concern. The platform keeps speaking its own logical pixels; the toolkit lays out in its own,
//! `ui_scale` times larger, and draws them at the platform's scale times the UI scale.

use std::time::Instant;

use zonus_ui::{
    Container, Modifiers, NativeChange, NativeHost, Point, PointerEvent, PointerKind, Rect, Size,
    Ui, taffy,
};

fn fixed(w: f32, h: f32) -> taffy::Style {
    taffy::Style {
        size: taffy::Size {
            width: taffy::Dimension::length(w),
            height: taffy::Dimension::length(h),
        },
        ..Default::default()
    }
}

#[test]
fn a_larger_ui_scale_lays_out_in_fewer_toolkit_pixels_and_draws_them_larger() {
    let now = Instant::now();
    let mut ui = Ui::new(now);
    // A 600 x 300 window on a 2x display.
    let win = ui.add_window(Container::new(), Size::new(600.0, 300.0), 2.0);
    let root = ui.root(win).unwrap();
    let host = ui
        .add_child_styled(root, NativeHost::new(), fixed(100.0, 50.0))
        .unwrap();
    ui.frame(win, now);
    ui.take_native_changes();
    assert_eq!(ui.ui_scale(), 1.0);

    ui.set_ui_scale(1.5);
    assert!(ui.needs_frame(win), "a new scale needs a frame");
    ui.frame(win, now);
    assert_eq!(ui.ui_scale(), 1.5);
    assert_eq!(ui.window_size(win), Some(Size::new(400.0, 200.0)));
    assert_eq!(
        ui.scale(win),
        Some(3.0),
        "drawn at the display's scale times the UI's"
    );
    assert_eq!(
        ui.rect(host).unwrap().size(),
        Size::new(100.0, 50.0),
        "a widget keeps its size in toolkit pixels"
    );
    // The platform hears of places in its own logical pixels.
    let placed: Vec<Rect> = ui
        .take_native_changes()
        .into_iter()
        .filter_map(|c| match c {
            NativeChange::Placed(p) => Some(p.rect),
            _ => None,
        })
        .collect();
    assert_eq!(placed, [Rect::new(0.0, 0.0, 150.0, 75.0)]);

    // A resize is in the platform's pixels too.
    ui.resize_window(win, Size::new(900.0, 450.0), 2.0);
    assert_eq!(ui.window_size(win), Some(Size::new(600.0, 300.0)));
    assert_eq!(ui.scale(win), Some(3.0));
}

#[test]
fn the_pointer_and_the_window_position_are_read_in_the_platforms_pixels() {
    let now = Instant::now();
    let mut ui = Ui::new(now);
    let win = ui.add_window(Container::new(), Size::new(600.0, 300.0), 1.0);
    ui.set_ui_scale(2.0);
    ui.frame(win, now);
    ui.set_window_position(win, Some(Point::new(100.0, 40.0)));
    assert_eq!(ui.window_position(win), Some(Point::new(50.0, 20.0)));
    ui.pointer_event(
        win,
        PointerEvent::new(
            PointerKind::Move,
            Point::new(300.0, 100.0),
            Modifiers::default(),
        ),
        now,
    );
    assert_eq!(ui.pointer_position(win), Some(Point::new(150.0, 50.0)));
}

#[test]
fn the_ui_scale_stays_within_reason() {
    let mut ui = Ui::new(Instant::now());
    ui.set_ui_scale(0.1);
    assert_eq!(ui.ui_scale(), 0.5);
    ui.set_ui_scale(9.0);
    assert_eq!(ui.ui_scale(), 3.0);
    ui.set_ui_scale(f32::NAN);
    assert_eq!(ui.ui_scale(), 3.0, "nonsense is ignored");
}
