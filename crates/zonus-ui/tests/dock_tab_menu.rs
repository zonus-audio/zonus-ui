//! A secondary click on a dock tab (v0.65.0) reports `DockAction::TabMenu` with the panel and the
//! click's position, so the app can show its tab menu; it does not select the tab. The left click
//! is unchanged. A floating dock's tabs do the same.

use zonus_ui::{
    Dock, DockAction, DockNode, Label, PanelInfo, Point, Size, WidgetId, accesskit::Role, taffy,
};
use zonus_ui_testkit::Harness;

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
    h.ui.set_dock_tree(
        d,
        DockNode::Tabs {
            panels: vec!["fx".into(), "mixer".into()],
            active: 0,
        },
    );
    h.frame();
    (h, d)
}

fn mid(r: zonus_ui::Rect) -> Point {
    Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0)
}

fn secondary_on_inactive_tab(floating: bool) {
    let (mut h, d) = dock(floating);
    let at = mid(h.ui.dock_tab_rect(d, "mixer").unwrap());
    h.right_click(at);
    let got = h.actions::<DockAction>();
    println!("floating {floating}: click at {at:?}, reported {got:?}");
    assert_eq!(
        got,
        [DockAction::TabMenu {
            panel: "mixer".into(),
            at
        }],
        "the menu is asked for, the selection is not"
    );
    let selected = h.access().find(Role::Tab, Some("mixer")).unwrap();
    assert_eq!(
        selected.node.is_selected(),
        Some(false),
        "mixer stays unselected"
    );
}

#[test]
fn a_secondary_click_on_a_tab_asks_for_its_menu_and_does_not_select_it() {
    secondary_on_inactive_tab(false);
}

#[test]
fn a_floating_docks_tab_asks_for_its_menu_too() {
    secondary_on_inactive_tab(true);
}

#[test]
fn the_left_click_still_selects_and_reports_no_menu() {
    let (mut h, d) = dock(false);
    h.click(mid(h.ui.dock_tab_rect(d, "mixer").unwrap()));
    let got = h.actions::<DockAction>();
    println!("left click reported {got:?}");
    assert_eq!(
        got,
        [DockAction::Activate {
            dock: "main".into(),
            path: vec![],
            index: 1
        }]
    );
}
