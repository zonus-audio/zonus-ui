//! A floating dock (`Dock::floating`): the dock of a frameless window of its own, whose tab
//! headers are the window's only chrome. Their background moves the window
//! (`Ui::take_window_moves`), a pin keeps the window above the others (`DockAction::Pin`, shown
//! lit from `Ui::set_dock_pinned`), and the float button docks the panel back.

use zonus_ui::{
    Dock, DockAction, DockButton, DockNode, Label, PanelInfo, Point, Size, WidgetId,
    accesskit::{Role, Toggled},
    taffy,
};
use zonus_ui_testkit::Harness;

fn tabs(panels: &[&str]) -> DockNode {
    DockNode::Tabs {
        panels: panels.iter().map(|p| p.to_string()).collect(),
        active: 0,
    }
}

fn mid(r: zonus_ui::Rect) -> Point {
    Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0)
}

fn dock(floating: bool) -> (Harness, WidgetId) {
    let mut h = Harness::new(Size::new(400.0, 300.0));
    let grow = taffy::Style {
        flex_grow: 1.0,
        ..Default::default()
    };
    let d = if floating {
        Dock::new("float-1").floating()
    } else {
        Dock::new("main")
    };
    let d = h.add_styled(d, grow);
    for id in ["fx", "mixer"] {
        h.ui.add_dock_panel(d, id, Label::new(id), PanelInfo::new(id))
            .unwrap();
    }
    h.ui.set_dock_tree(d, tabs(&["fx", "mixer"]));
    h.frame();
    (h, d)
}

#[test]
fn a_floating_dock_s_header_has_a_pin_and_docks_its_panel_back() {
    let (mut h, d) = dock(true);
    let pin = h
        .access()
        .find(Role::Button, Some("Pin fx"))
        .map(|n| n.node.toggled());
    assert_eq!(pin, Some(Some(Toggled::False)), "a pin, not lit");
    assert!(
        h.access().find(Role::Button, Some("Dock fx")).is_some(),
        "the float button docks back: {}",
        h.access().outline()
    );
    let at = h.ui.dock_button_rect(d, "fx", DockButton::Pin).unwrap();
    h.click(mid(at));
    assert_eq!(
        h.actions::<DockAction>(),
        [DockAction::Pin {
            dock: "float-1".into(),
            on: true
        }]
    );
    // The app pinned the window: the pin is lit, and pressed again it asks to unpin.
    h.ui.set_dock_pinned(d, true);
    h.frame();
    let pin = h
        .access()
        .find(Role::Button, Some("Pin fx"))
        .map(|n| n.node.toggled());
    assert_eq!(pin, Some(Some(Toggled::True)), "lit while pinned");
    h.click(mid(at));
    assert_eq!(
        h.actions::<DockAction>(),
        [DockAction::Pin {
            dock: "float-1".into(),
            on: false
        }]
    );
    let back = h.ui.dock_button_rect(d, "fx", DockButton::Float).unwrap();
    h.click(mid(back));
    assert_eq!(
        h.actions::<DockAction>(),
        [DockAction::Float { panel: "fx".into() }],
        "the app takes it back to its dock"
    );
}

#[test]
fn a_docked_header_has_no_pin_and_floats() {
    let (mut h, d) = dock(false);
    assert!(h.ui.dock_button_rect(d, "fx", DockButton::Pin).is_none());
    assert!(h.access().find(Role::Button, Some("Float fx")).is_some());
}

#[test]
fn the_header_s_background_moves_a_floating_window_and_a_tab_does_not() {
    let (mut h, d) = dock(true);
    let tab = h.ui.dock_tab_rect(d, "mixer").unwrap();
    // Past the last tab, short of the buttons: the header's own background.
    let empty = Point::new(tab.right() + 20.0, mid(tab).y);
    h.press(zonus_ui::PointerButton::Primary, empty);
    assert_eq!(h.ui.take_window_moves(), [h.window], "the window is moved");
    h.release(zonus_ui::PointerButton::Primary, empty);
    h.press(zonus_ui::PointerButton::Primary, mid(tab));
    assert!(
        h.ui.take_window_moves().is_empty(),
        "a tab is dragged, not the window"
    );
    h.release(zonus_ui::PointerButton::Primary, mid(tab));
    assert!(
        h.actions::<DockAction>()
            .iter()
            .all(|a| !matches!(a, DockAction::Pin { .. }))
    );
}

#[test]
fn a_docked_header_s_background_moves_nothing() {
    let (mut h, d) = dock(false);
    let tab = h.ui.dock_tab_rect(d, "mixer").unwrap();
    h.press(
        zonus_ui::PointerButton::Primary,
        Point::new(tab.right() + 20.0, mid(tab).y),
    );
    assert!(h.ui.take_window_moves().is_empty());
}

fn split(axis: zonus_ui::Axis, children: Vec<DockNode>) -> DockNode {
    let n = children.len();
    DockNode::Split {
        axis,
        children,
        ratios: vec![1.0 / n as f32; n],
    }
}

#[test]
fn a_floating_dock_s_minimum_is_its_header_buttons_and_a_short_tab() {
    let (mut h, d) = dock(true);
    let min = h.ui.dock_min_size(d).unwrap();
    // A 48 px tab, then pin, float and close, 24 px each; the header's 24 px high.
    assert_eq!(min, Size::new(48.0 + 3.0 * 24.0, 24.0), "{min:?}");
    // At that size every button is on the window and the tab keeps its room before them.
    h.ui.resize_window(h.window, min, 1.0);
    h.frame();
    let tab = h.ui.dock_tab_rect(d, "fx").unwrap();
    let mut left = min.w;
    for b in [DockButton::Pin, DockButton::Float, DockButton::Close] {
        let r = h.ui.dock_button_rect(d, "fx", b).unwrap();
        assert!(
            r.x >= 0.0 && r.right() <= min.w + 0.01 && r.bottom() <= min.h + 0.01,
            "{b:?} at {r:?} in {min:?}"
        );
        left = left.min(r.x);
    }
    assert!(
        left - tab.x >= 48.0 - 0.01,
        "the tab's room {} before the buttons at {left}",
        left - tab.x
    );
}

#[test]
fn a_docked_header_s_minimum_has_no_pin() {
    let (h, d) = dock(false);
    assert_eq!(
        h.ui.dock_min_size(d),
        Some(Size::new(48.0 + 2.0 * 24.0, 24.0))
    );
}

#[test]
fn a_split_dock_s_minimum_adds_its_leaves_along_the_split_and_a_divider_between() {
    let (mut h, d) = dock(true);
    h.ui.set_dock_tree(
        d,
        split(
            zonus_ui::Axis::Horizontal,
            vec![tabs(&["fx"]), tabs(&["mixer"])],
        ),
    );
    assert_eq!(
        h.ui.dock_min_size(d),
        Some(Size::new(120.0 + 6.0 + 120.0, 24.0))
    );
    h.ui.set_dock_tree(
        d,
        split(
            zonus_ui::Axis::Vertical,
            vec![tabs(&["fx"]), tabs(&["mixer"])],
        ),
    );
    assert_eq!(
        h.ui.dock_min_size(d),
        Some(Size::new(120.0, 24.0 + 6.0 + 24.0))
    );
    h.frame();
}

#[test]
fn a_panel_that_cannot_close_takes_no_close_button_in_the_minimum() {
    let mut h = Harness::new(Size::new(400.0, 300.0));
    let d = h.add_styled(Dock::new("float-2").floating(), taffy::Style::default());
    let mut info = PanelInfo::new("browser");
    info.closable = false;
    h.ui.add_dock_panel(d, "browser", Label::new("browser"), info)
        .unwrap();
    h.ui.set_dock_tree(d, tabs(&["browser"]));
    assert_eq!(
        h.ui.dock_min_size(d),
        Some(Size::new(48.0 + 2.0 * 24.0, 24.0))
    );
}
