//! Native child views: a `NativeHost` marks where a native view (a plug-in or device editor) goes,
//! and the toolkit reports where that is, what of it can be seen and in which window, whenever it
//! changes, for the platform adapter to move the native view. Nothing is reported while nothing
//! changes.

use std::time::Instant;

use zonus_ui::{
    Container, Dock, DockNode, Modifiers, NativeChange, NativeHost, NativePlace, PanelInfo, Point,
    PointerEvent, PointerKind, Rect, ScrollDelta, ScrollPhase, ScrollView, Size, Ui, WindowKey,
    taffy,
};

fn fixed(w: f32, h: f32) -> taffy::Style {
    taffy::Style {
        size: taffy::Size {
            width: taffy::Dimension::length(w),
            height: taffy::Dimension::length(h),
        },
        flex_shrink: 0.0,
        ..Default::default()
    }
}

fn placed(changes: &[NativeChange]) -> Vec<NativePlace> {
    changes
        .iter()
        .filter_map(|c| match c {
            NativeChange::Placed(p) => Some(*p),
            NativeChange::Removed(_) => None,
        })
        .collect()
}

#[test]
fn a_hosts_place_is_reported_once_and_again_when_it_moves() {
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Container::new(), Size::new(400.0, 300.0), 1.0);
    let root = ui.root(win).unwrap();
    let spacer = ui
        .add_child_styled(root, Container::new(), fixed(100.0, 50.0))
        .unwrap();
    let host = ui
        .add_child_styled(root, NativeHost::new(), fixed(200.0, 120.0))
        .unwrap();
    ui.frame(win, Instant::now());
    let first = placed(&ui.take_native_changes());
    assert_eq!(
        first,
        [NativePlace {
            host,
            window: win,
            rect: Rect::new(100.0, 0.0, 200.0, 120.0),
            visible: Rect::new(100.0, 0.0, 200.0, 120.0)
        }]
    );
    ui.frame(win, Instant::now());
    assert!(
        ui.take_native_changes().is_empty(),
        "nothing moved, nothing to say"
    );
    ui.set_style(spacer, fixed(150.0, 50.0));
    ui.frame(win, Instant::now());
    let moved = placed(&ui.take_native_changes());
    assert_eq!(moved.len(), 1);
    assert_eq!(
        moved[0].rect,
        Rect::new(150.0, 0.0, 200.0, 120.0),
        "it followed its place"
    );
}

#[test]
fn a_host_scrolled_partly_out_of_view_reports_what_can_be_seen() {
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Container::new(), Size::new(200.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    let grow = taffy::Style {
        flex_grow: 1.0,
        ..Default::default()
    };
    let view = ui.add_child_styled(root, ScrollView::new(), grow).unwrap();
    let content = ui.add_child(view, Container::new()).unwrap();
    ui.set_style(
        content,
        taffy::Style {
            size: taffy::Size {
                width: taffy::Dimension::length(150.0),
                height: taffy::Dimension::length(400.0),
            },
            ..Default::default()
        },
    );
    let host = ui
        .add_child_styled(content, NativeHost::new(), fixed(150.0, 80.0))
        .unwrap();
    ui.frame(win, Instant::now());
    ui.take_native_changes();
    let kind = PointerKind::Wheel {
        delta: ScrollDelta::Pixels(0.0, -50.0),
        phase: ScrollPhase::Moved,
    };
    ui.pointer_event(
        win,
        PointerEvent::new(kind, Point::new(50.0, 50.0), Modifiers::default()),
        Instant::now(),
    );
    ui.frame(win, Instant::now());
    let p = placed(&ui.take_native_changes());
    assert_eq!(p.len(), 1);
    assert_eq!(p[0].host, host);
    assert_eq!(
        p[0].rect,
        Rect::new(0.0, -50.0, 150.0, 80.0),
        "where it would be"
    );
    assert_eq!(
        p[0].visible,
        Rect::new(0.0, 0.0, 150.0, 30.0),
        "and the part the scroll view shows"
    );
}

#[test]
fn a_host_behind_another_tab_is_hidden_and_follows_its_panel_into_another_window() {
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Container::new(), Size::new(400.0, 300.0), 1.0);
    let root = ui.root(win).unwrap();
    let grow = taffy::Style {
        flex_grow: 1.0,
        ..Default::default()
    };
    let dock = ui
        .add_child_styled(root, Dock::new("main"), grow.clone())
        .unwrap();
    let info = |t: &str| PanelInfo {
        title: t.into(),
        closable: true,
        central: false,
        bar: false,
    };
    let host = ui
        .add_dock_panel(dock, "editor", NativeHost::new(), info("Editor"))
        .unwrap();
    ui.add_dock_panel(dock, "notes", Container::new(), info("Notes"))
        .unwrap();
    let tabs = |active| DockNode::Tabs {
        panels: vec!["editor".into(), "notes".into()],
        active,
    };
    ui.set_dock_tree(dock, tabs(0));
    ui.frame(win, Instant::now());
    let shown = placed(&ui.take_native_changes());
    assert_eq!(
        shown[0].visible,
        Rect::new(0.0, 24.0, 400.0, 276.0),
        "below the tab header"
    );
    ui.set_dock_tree(dock, tabs(1));
    ui.frame(win, Instant::now());
    let hidden = placed(&ui.take_native_changes());
    assert!(
        hidden.len() == 1 && hidden[0].visible.is_empty(),
        "behind another tab it is hidden: {hidden:?}"
    );

    let second = ui.add_window(Container::new(), Size::new(300.0, 200.0), 1.0);
    let r2 = ui.root(second).unwrap();
    let other = ui.add_child_styled(r2, Dock::new("float-1"), grow).unwrap();
    ui.set_dock_tree(
        dock,
        DockNode::Tabs {
            panels: vec!["notes".into()],
            active: 0,
        },
    );
    ui.set_dock_tree(
        other,
        DockNode::Tabs {
            panels: vec!["editor".into()],
            active: 0,
        },
    );
    ui.frame(win, Instant::now());
    ui.frame(second, Instant::now());
    let moved = placed(&ui.take_native_changes());
    let last = moved.last().expect("reported");
    assert_eq!(
        (last.host, last.window),
        (host, second),
        "the native view follows into the other window"
    );
    assert_eq!(last.visible, Rect::new(0.0, 24.0, 300.0, 176.0));
}

#[test]
fn a_removed_host_says_so() {
    let mut ui = Ui::new(Instant::now());
    let win: WindowKey = ui.add_window(Container::new(), Size::new(200.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    let host = ui
        .add_child_styled(root, NativeHost::new(), fixed(50.0, 50.0))
        .unwrap();
    ui.frame(win, Instant::now());
    ui.take_native_changes();
    ui.remove(host);
    ui.frame(win, Instant::now());
    assert_eq!(ui.take_native_changes(), [NativeChange::Removed(host)]);
}
