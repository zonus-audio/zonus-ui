//! The docking widget: it renders a tree the app owns (splits with dividers, tab groups with a
//! header, a central leaf without one), keeps panel widgets alive across rebuilds and windows, and
//! reports what the user did as `DockAction`s for the app to apply: a tab chosen, a divider
//! dragged, a panel dropped on a zone or a wall (across windows too), closed or floated.

use std::time::Instant;

use zonus_ui::{
    Action, Axis, Container, Dock, DockAction, DockNode, DropPlace, DropZone, EventCtx, Modifiers,
    PanelInfo, Point, PointerButton, PointerEvent, PointerKind, Rect, Size, Ui, Widget, WidgetId,
    WindowKey, accesskit,
};

/// A panel's content: it fills what it is given.
struct Content;

impl Widget for Content {}

fn info(title: &str) -> PanelInfo {
    PanelInfo {
        title: title.into(),
        closable: true,
        central: false,
        bar: false,
    }
}

fn tabs(panels: &[&str], active: usize) -> DockNode {
    DockNode::Tabs {
        panels: panels.iter().map(|p| p.to_string()).collect(),
        active,
    }
}

/// The arrangement (central) on the left, 0.7; fx and routing tabbed on the right, 0.3.
fn tree() -> DockNode {
    DockNode::Split {
        axis: Axis::Horizontal,
        children: vec![tabs(&["arrangement"], 0), tabs(&["fx", "routing"], 0)],
        ratios: vec![0.7, 0.3],
    }
}

struct Fx {
    ui: Ui,
    win: WindowKey,
    dock: WidgetId,
    panels: Vec<(String, WidgetId)>,
}

fn fx() -> Fx {
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Container::new(), Size::new(606.0, 400.0), 1.0);
    let root = ui.root(win).unwrap();
    let dock = ui
        .add_child_styled(
            root,
            Dock::new("main"),
            zonus_ui::taffy::Style {
                flex_grow: 1.0,
                ..Default::default()
            },
        )
        .unwrap();
    let mut panels = Vec::new();
    for (id, central) in [
        ("arrangement", true),
        ("fx", false),
        ("routing", false),
        ("mixer", false),
    ] {
        let mut i = info(id);
        i.central = central;
        i.closable = !central;
        let w = ui.add_dock_panel(dock, id, Content, i).unwrap();
        panels.push((id.to_string(), w));
    }
    ui.set_dock_tree(dock, tree());
    ui.frame(win, Instant::now());
    Fx {
        ui,
        win,
        dock,
        panels,
    }
}

impl Fx {
    fn panel(&self, id: &str) -> WidgetId {
        self.panels.iter().find(|p| p.0 == id).unwrap().1
    }

    fn pointer(&mut self, win: WindowKey, kind: PointerKind, x: f32, y: f32) {
        self.ui.pointer_event(
            win,
            PointerEvent::new(kind, Point::new(x, y), Modifiers::default()),
            Instant::now(),
        );
        self.ui.frame(win, Instant::now());
    }

    fn actions(&mut self) -> Vec<DockAction> {
        self.ui
            .take_actions()
            .into_iter()
            .filter_map(|a: Action| a.take::<DockAction>().ok())
            .collect()
    }

    /// Where a panel's tab is, in window coordinates.
    fn tab(&mut self, panel: &str) -> Point {
        let r = self
            .ui
            .dock_tab_rect(self.dock, panel)
            .expect("a tab for it");
        Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0)
    }
}

#[test]
fn a_tree_lays_out_as_splits_and_tab_groups() {
    let fx = fx();
    // 606 wide less a 6 px divider: 420 and 180.
    let arrangement = fx.ui.rect(fx.panel("arrangement")).unwrap();
    assert_eq!(
        arrangement,
        Rect::new(0.0, 0.0, 420.0, 400.0),
        "the central leaf has no header"
    );
    let fxp = fx.ui.rect(fx.panel("fx")).unwrap();
    assert_eq!(
        fxp,
        Rect::new(426.0, 24.0, 180.0, 376.0),
        "a tab group's header takes 24 px"
    );
    assert!(
        fx.ui.dock_tab_rect(fx.dock, "routing").is_some(),
        "routing has a tab"
    );
    assert_eq!(
        fx.ui.hit_test(fx.win, Point::new(500.0, 200.0)),
        Some(fx.panel("fx")),
        "the active tab's panel is the one hit, not the one behind it"
    );
    assert!(
        fx.ui.dock_tab_rect(fx.dock, "arrangement").is_none(),
        "the central leaf has no tab"
    );
}

#[test]
fn choosing_a_tab_reports_it_and_the_new_tree_shows_the_same_panel_widget() {
    let mut fx = fx();
    let at = fx.tab("routing");
    fx.pointer(
        fx.win,
        PointerKind::Down(PointerButton::Primary),
        at.x,
        at.y,
    );
    fx.pointer(fx.win, PointerKind::Up(PointerButton::Primary), at.x, at.y);
    assert_eq!(
        fx.actions(),
        [DockAction::Activate {
            dock: "main".into(),
            path: vec![1],
            index: 1
        }]
    );
    let routing = fx.panel("routing");
    fx.ui.set_dock_tree(
        fx.dock,
        DockNode::Split {
            axis: Axis::Horizontal,
            children: vec![tabs(&["arrangement"], 0), tabs(&["fx", "routing"], 1)],
            ratios: vec![0.7, 0.3],
        },
    );
    fx.ui.frame(fx.win, Instant::now());
    assert!(
        fx.ui.contains(routing),
        "panels are moved, never made again"
    );
    assert_eq!(
        fx.ui.hit_test(fx.win, Point::new(500.0, 200.0)),
        Some(routing)
    );
}

#[test]
fn a_divider_s_cursor_goes_when_the_pointer_moves_on_into_a_panel() {
    let mut fx = fx();
    let w = fx.win;
    fx.pointer(w, PointerKind::Move, 423.0, 200.0);
    assert_eq!(fx.ui.cursor(w), zonus_ui::CursorIcon::ColResize);
    // Into the arrangement panel, whose content names no cursor of its own.
    fx.pointer(w, PointerKind::Move, 300.0, 200.0);
    assert_eq!(
        fx.ui.cursor(w),
        zonus_ui::CursorIcon::Default,
        "the dock's resize cursor does not stay on everything inside it"
    );
}

#[test]
fn dragging_a_divider_resizes_live_and_reports_once_on_release() {
    let mut fx = fx();
    let w = fx.win;
    fx.pointer(w, PointerKind::Move, 423.0, 200.0);
    assert_eq!(
        fx.ui.cursor(w),
        zonus_ui::CursorIcon::ColResize,
        "the divider says it moves"
    );
    fx.pointer(w, PointerKind::Down(PointerButton::Primary), 423.0, 200.0);
    fx.pointer(w, PointerKind::Move, 323.0, 200.0);
    assert_eq!(
        fx.ui.rect(fx.panel("arrangement")).unwrap().w,
        320.0,
        "live, before any action"
    );
    assert!(fx.actions().is_empty());
    fx.pointer(w, PointerKind::Move, 5.0, 200.0);
    let a = fx.ui.rect(fx.panel("arrangement")).unwrap().w;
    assert!(a >= 40.0, "a pane keeps a minimum: {a}");
    fx.pointer(w, PointerKind::Up(PointerButton::Primary), 5.0, 200.0);
    let actions = fx.actions();
    assert_eq!(actions.len(), 1, "{actions:?}");
    let DockAction::Resized { dock, path, ratios } = &actions[0] else {
        panic!("{actions:?}")
    };
    assert_eq!((dock.as_str(), path.as_slice()), ("main", &[][..]));
    assert!(
        (ratios.iter().sum::<f32>() - 1.0).abs() < 1e-4 && ratios[0] < 0.2,
        "{ratios:?}"
    );
}

#[test]
fn a_tab_dragged_onto_a_leaf_shows_its_zone_and_drops_there() {
    let mut fx = fx();
    let w = fx.win;
    let at = fx.tab("routing");
    fx.pointer(w, PointerKind::Down(PointerButton::Primary), at.x, at.y);
    // The arrangement leaf is 0..420 x 0..400: its left quarter is the left zone.
    fx.pointer(w, PointerKind::Move, 60.0, 200.0);
    assert_eq!(
        fx.ui.dock_overlay(fx.dock),
        Some(Rect::new(0.0, 0.0, 210.0, 400.0)),
        "the half it would take"
    );
    // The central leaf takes no tab: its middle is still an edge.
    fx.pointer(w, PointerKind::Move, 210.0, 190.0);
    assert_ne!(
        fx.ui.dock_overlay(fx.dock),
        Some(Rect::new(0.0, 0.0, 420.0, 400.0))
    );
    // Onto the fx leaf's middle: a tab there.
    fx.pointer(w, PointerKind::Move, 516.0, 200.0);
    assert_eq!(
        fx.ui.dock_overlay(fx.dock),
        Some(Rect::new(426.0, 0.0, 180.0, 400.0))
    );
    fx.pointer(w, PointerKind::Up(PointerButton::Primary), 516.0, 200.0);
    assert_eq!(
        fx.actions(),
        [DockAction::Drop {
            panel: "routing".into(),
            dock: "main".into(),
            place: DropPlace::Leaf {
                path: vec![1],
                zone: DropZone::Centre
            }
        }]
    );
    assert_eq!(
        fx.ui.dock_overlay(fx.dock),
        None,
        "the overlay went with the drag"
    );
}

#[test]
fn near_the_docks_edge_a_drop_goes_to_the_wall() {
    let mut fx = fx();
    let w = fx.win;
    let at = fx.tab("fx");
    fx.pointer(w, PointerKind::Down(PointerButton::Primary), at.x, at.y);
    fx.pointer(w, PointerKind::Move, 200.0, 390.0);
    assert_eq!(
        fx.ui.dock_overlay(fx.dock),
        Some(Rect::new(0.0, 288.0, 606.0, 112.0)),
        "the bottom strip"
    );
    fx.pointer(w, PointerKind::Up(PointerButton::Primary), 200.0, 390.0);
    assert_eq!(
        fx.actions(),
        [DockAction::Drop {
            panel: "fx".into(),
            dock: "main".into(),
            place: DropPlace::Wall(DropZone::Bottom)
        }]
    );
}

#[test]
fn escape_cancels_a_tab_drag() {
    let mut fx = fx();
    let w = fx.win;
    let at = fx.tab("fx");
    fx.pointer(w, PointerKind::Down(PointerButton::Primary), at.x, at.y);
    fx.pointer(w, PointerKind::Move, 60.0, 200.0);
    fx.ui.key_event(
        w,
        zonus_ui::KeyEvent::press(
            zonus_ui::Key::Named(zonus_ui::NamedKey::Escape),
            Modifiers::default(),
        ),
        Instant::now(),
    );
    fx.ui.frame(w, Instant::now());
    assert_eq!(fx.ui.dock_overlay(fx.dock), None);
    assert!(fx.actions().is_empty());
}

#[test]
fn the_headers_buttons_close_and_float() {
    let mut fx = fx();
    let close = fx
        .ui
        .dock_button_rect(fx.dock, "fx", zonus_ui::DockButton::Close)
        .expect("fx is closable");
    let float = fx
        .ui
        .dock_button_rect(fx.dock, "fx", zonus_ui::DockButton::Float)
        .expect("and can float");
    for r in [close, float] {
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        fx.pointer(fx.win, PointerKind::Down(PointerButton::Primary), x, y);
        fx.pointer(fx.win, PointerKind::Up(PointerButton::Primary), x, y);
    }
    assert_eq!(
        fx.actions(),
        [
            DockAction::Close { panel: "fx".into() },
            DockAction::Float { panel: "fx".into() }
        ]
    );
}

#[test]
fn a_tab_dropped_in_another_windows_dock_says_so() {
    let mut fx = fx();
    let second = fx
        .ui
        .add_window(Container::new(), Size::new(300.0, 200.0), 1.0);
    let root = fx.ui.root(second).unwrap();
    let float = fx
        .ui
        .add_child_styled(
            root,
            Dock::new("float-1"),
            zonus_ui::taffy::Style {
                flex_grow: 1.0,
                ..Default::default()
            },
        )
        .unwrap();
    fx.ui.set_dock_tree(float, tabs(&["mixer"], 0));
    fx.ui.frame(second, Instant::now());
    assert_eq!(
        fx.ui.window_of(fx.panel("mixer")),
        Some(second),
        "the panel moved into the other window"
    );
    let at = fx.tab("fx");
    fx.pointer(
        fx.win,
        PointerKind::Down(PointerButton::Primary),
        at.x,
        at.y,
    );
    fx.pointer(fx.win, PointerKind::Move, at.x + 10.0, at.y);
    // The move arrives from the second window, over its leaf's middle.
    fx.pointer(second, PointerKind::Move, 150.0, 110.0);
    fx.pointer(
        second,
        PointerKind::Up(PointerButton::Primary),
        150.0,
        110.0,
    );
    assert_eq!(
        fx.actions(),
        [DockAction::Drop {
            panel: "fx".into(),
            dock: "float-1".into(),
            place: DropPlace::Leaf {
                path: vec![],
                zone: DropZone::Centre
            }
        }]
    );
}

#[test]
fn closing_a_window_keeps_its_panels_alive() {
    let mut fx = fx();
    let second = fx
        .ui
        .add_window(Container::new(), Size::new(300.0, 200.0), 1.0);
    let root = fx.ui.root(second).unwrap();
    let float = fx.ui.add_child(root, Dock::new("float-1")).unwrap();
    fx.ui.set_dock_tree(float, tabs(&["mixer"], 0));
    fx.ui.frame(second, Instant::now());
    let mixer = fx.panel("mixer");
    fx.ui.remove_window(second);
    assert!(
        fx.ui.contains(mixer),
        "a panel outlives the window it was in"
    );
    assert_eq!(
        fx.ui.window_of(mixer),
        Some(fx.win),
        "and waits in the first dock's window"
    );
    fx.ui.set_dock_tree(
        fx.dock,
        DockNode::Split {
            axis: Axis::Vertical,
            children: vec![tree(), tabs(&["mixer"], 0)],
            ratios: vec![0.7, 0.3],
        },
    );
    fx.ui.frame(fx.win, Instant::now());
    assert!(
        fx.ui.rect(mixer).is_some_and(|r| r.h > 50.0),
        "and comes back when docked"
    );
}

#[test]
fn assistive_technologies_see_the_tabs_and_only_the_shown_panels() {
    let mut fx = fx();
    let full = fx.ui.access_update(fx.win, true).unwrap();
    let tab_list = full
        .nodes
        .iter()
        .find(|(_, n)| n.role() == accesskit::Role::TabList)
        .expect("a tab list");
    let tabs: Vec<_> = tab_list
        .1
        .children()
        .iter()
        .filter_map(|c| full.nodes.iter().find(|(id, _)| id == c))
        .collect();
    assert_eq!(tabs.len(), 2);
    assert_eq!(tabs[0].1.role(), accesskit::Role::Tab);
    assert_eq!(tabs[0].1.label(), Some("fx"));
    assert_eq!(tabs[0].1.is_selected(), Some(true));
    assert_eq!(tabs[1].1.is_selected(), Some(false));
    // A panel behind another tab, and a closed one (mixer, in no tree), wait on the dock's shelf:
    // out of the access tree with all they hold, as a tab page behind another is (lane G's test
    // found a closed panel's text field ahead of the one it meant).
    for panel in ["routing", "mixer"] {
        let id = fx.panel(panel).access_id();
        assert!(
            !full
                .nodes
                .iter()
                .any(|(n, node)| *n == id || node.children().contains(&id)),
            "{panel} is out of the access tree"
        );
    }
    let fx_panel = fx.panel("fx").access_id();
    assert!(
        full.nodes.iter().any(|(n, _)| *n == fx_panel),
        "the shown one is in it"
    );
    // Shown again, it comes back in the next incremental update, as the platforms get it.
    fx.ui.set_dock_tree(
        fx.dock,
        DockNode::Split {
            axis: Axis::Horizontal,
            children: vec![
                self::tabs(&["arrangement"], 0),
                self::tabs(&["fx", "routing"], 1),
            ],
            ratios: vec![0.7, 0.3],
        },
    );
    fx.ui.frame(fx.win, Instant::now());
    let update = fx.ui.access_update(fx.win, false).unwrap();
    let routing = fx.panel("routing").access_id();
    assert!(
        update.nodes.iter().any(|(n, _)| *n == routing)
            && update
                .nodes
                .iter()
                .any(|(_, node)| node.children().contains(&routing)),
        "routing and its new parent go out again"
    );
}

#[test]
fn a_panel_widget_can_still_talk_to_the_app() {
    struct Talker;
    impl Widget for Talker {
        fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
            if matches!(e.kind, PointerKind::Down(_)) {
                ctx.submit(42_u32);
            }
        }
    }
    let mut fx = fx();
    let t = fx
        .ui
        .add_dock_panel(fx.dock, "talker", Talker, info("Talker"))
        .unwrap();
    fx.ui.set_dock_tree(
        fx.dock,
        DockNode::Split {
            axis: Axis::Horizontal,
            children: vec![tabs(&["arrangement"], 0), tabs(&["talker"], 0)],
            ratios: vec![0.5, 0.5],
        },
    );
    fx.ui.frame(fx.win, Instant::now());
    let r = fx.ui.rect(t).unwrap();
    fx.pointer(
        fx.win,
        PointerKind::Down(PointerButton::Primary),
        r.x + 10.0,
        r.y + 10.0,
    );
    let got: Vec<u32> = fx
        .ui
        .take_actions()
        .into_iter()
        .filter_map(|a| a.take::<u32>().ok())
        .collect();
    assert_eq!(got, [42]);
}

#[test]
fn panels_lost_with_the_only_dock_can_be_registered_again() {
    // Closing the window of the only dock frees its panels (there is nowhere to keep them). The
    // registry must forget them too, or a new dock could not register them again.
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Container::new(), Size::new(300.0, 200.0), 1.0);
    let root = ui.root(win).unwrap();
    let dock = ui.add_child(root, Dock::new("only")).unwrap();
    let first = ui
        .add_dock_panel(dock, "notes", Content, info("Notes"))
        .unwrap();
    ui.remove_window(win);
    assert!(!ui.contains(first));
    assert_eq!(ui.dock_panel("notes"), None, "the registry forgot it");
    let win = ui.add_window(Container::new(), Size::new(300.0, 200.0), 1.0);
    let root = ui.root(win).unwrap();
    let dock = ui.add_child(root, Dock::new("only")).unwrap();
    assert!(
        ui.add_dock_panel(dock, "notes", Content, info("Notes"))
            .is_some(),
        "and takes it again"
    );
}
