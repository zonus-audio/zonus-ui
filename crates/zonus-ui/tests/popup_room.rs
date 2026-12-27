//! Popups beyond their window (the user, 2026-10-24: a menu taller than its small window was cut
//! at the window's edge, in a device window too). An adapter that can show popups on windows of
//! their own gives the `Ui` the room around the window (`Ui::set_popup_room`: the monitor's work
//! area, in the window's coordinates); popups are then placed, painted and hit within that room,
//! not the window. Without it they stay inside the window, as Wayland requires.

use zonus_ui::{
    EventCtx, Menu, MenuAction, MenuCommand, Placement, Point, PointerButton, PointerEvent,
    PointerKind, Rect, Size, Widget,
};
use zonus_ui_testkit::{Harness, fixed};

/// A presets button at the bottom of a small window: a press opens twelve presets below it.
struct Presets;

impl Widget for Presets {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if e.kind == PointerKind::Down(PointerButton::Primary) {
            let mut menu = Menu::new();
            for i in 0..12 {
                menu = menu.command(MenuCommand::new(i, format!("Preset {i}")));
            }
            let s = ctx.size();
            ctx.show_menu(menu, Rect::new(0.0, 0.0, s.w, s.h), Placement::Below);
            ctx.set_handled();
        }
    }
}

fn small(room: Option<Rect>) -> Harness {
    let mut h = Harness::new(Size::new(300.0, 200.0));
    if let Some(r) = room {
        h.ui.set_popup_room(h.window, Some(r));
    }
    let root = h.root();
    h.ui.set_style(
        root,
        zonus_ui::taffy::Style {
            padding: zonus_ui::taffy::Rect {
                left: zonus_ui::taffy::LengthPercentage::length(20.0),
                right: zonus_ui::taffy::LengthPercentage::length(0.0),
                top: zonus_ui::taffy::LengthPercentage::length(150.0),
                bottom: zonus_ui::taffy::LengthPercentage::length(0.0),
            },
            ..Default::default()
        },
    );
    h.add_styled(Presets, fixed(120.0, 28.0));
    h.click(Point::new(60.0, 160.0));
    assert_eq!(h.ui.popups(h.window).len(), 1, "the menu opened");
    h
}

#[test]
fn with_room_a_menu_opens_below_past_the_windows_edge_and_works_there() {
    let mut h = small(Some(Rect::new(-200.0, -100.0, 800.0, 700.0)));
    let menu = h.ui.popups(h.window)[0];
    let r = h.ui.rect(menu).unwrap();
    assert!(r.y >= 178.0, "below its button, not flipped above: {r:?}");
    assert!(r.bottom() > 200.0, "past the window's bottom: {r:?}");
    let clip = h.ui.paint_clip(menu).unwrap();
    assert!(
        clip.bottom() >= r.bottom(),
        "painted whole, not cut at the window: {clip:?}"
    );
    // An item beyond the window is hit and chosen (its pointer comes from the popup's window).
    let last = Point::new(r.x + 20.0, r.bottom() - 10.0);
    assert!(last.y > 200.0);
    h.move_to(last);
    h.click(last);
    assert_eq!(h.actions::<MenuAction>(), [MenuAction::Chosen(11)]);
}

#[test]
fn without_room_it_stays_inside_the_window() {
    let h = small(None);
    let r = h.ui.rect(h.ui.popups(h.window)[0]).unwrap();
    assert!(r.y >= 0.0 && r.bottom() <= 200.0, "inside: {r:?}");
}

#[test]
fn the_room_also_keeps_it_on_the_monitor() {
    // The window near the monitor's bottom: the menu flips above its button rather than leave it.
    let h = small(Some(Rect::new(-200.0, -500.0, 800.0, 730.0)));
    let r = h.ui.rect(h.ui.popups(h.window)[0]).unwrap();
    assert!(
        r.bottom() <= 230.0 && r.y >= -500.0,
        "inside the room: {r:?}"
    );
}
