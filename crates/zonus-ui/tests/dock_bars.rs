//! Bars in the dock (toolbars): a natural size measured from the content, all of a leaf's bars
//! shown side by side, a grip to drag instead of a header, no divider beside them, and a split of
//! bars sized as a bar.

use zonus_ui::accesskit::Role;
use zonus_ui::taffy::prelude::*;
use zonus_ui::{
    Action, Axis, Container, Dock, DockAction, DockNode, DropPlace, DropZone, PanelInfo, Point,
    PointerButton, Rect, Size, WidgetId,
};
use zonus_ui_testkit::{Harness, fixed, grow};

fn tabs(panels: &[&str]) -> DockNode {
    DockNode::Tabs {
        panels: panels.iter().map(|p| p.to_string()).collect(),
        active: 0,
    }
}

fn row() -> Style {
    Style {
        display: Display::Flex,
        flex_direction: FlexDirection::Row,
        ..Style::DEFAULT
    }
}

struct Fx {
    h: Harness,
    dock: WidgetId,
}

impl Fx {
    /// A 600x400 dock; bars `tb1` (200x28), `tb2` (150x28), `tb3` (90x22); content `a`, `b`.
    fn new(tree: DockNode) -> Self {
        let mut h = Harness::new(Size::new(600.0, 400.0));
        let dock = h.add_styled(Dock::new("main"), grow());
        for (id, w, ht) in [
            ("tb1", 200.0, 28.0),
            ("tb2", 150.0, 28.0),
            ("tb3", 90.0, 22.0),
        ] {
            let info = PanelInfo {
                bar: true,
                ..PanelInfo::new(id.to_uppercase())
            };
            let p =
                h.ui.add_dock_panel(dock, id, Container::new(), info)
                    .unwrap();
            h.ui.set_style(p, row());
            h.ui.add_child_styled(p, Container::new(), fixed(w, ht))
                .unwrap();
        }
        for id in ["a", "b"] {
            h.ui.add_dock_panel(dock, id, Container::new(), PanelInfo::new(id))
                .unwrap();
        }
        h.ui.set_dock_tree(dock, tree);
        h.frame();
        Self { h, dock }
    }

    fn rect(&self, panel: &str) -> Rect {
        let w = self.h.ui.dock_panel(panel).unwrap();
        self.h.ui.rect(w).unwrap()
    }

    fn dock_actions(&mut self) -> Vec<DockAction> {
        self.h
            .take_actions()
            .into_iter()
            .filter_map(|a: Action| a.take::<DockAction>().ok())
            .collect()
    }
}

/// Two toolbar rows on top (the second with two bars), then `a` over `b`.
fn column() -> DockNode {
    DockNode::Split {
        axis: Axis::Vertical,
        children: vec![
            tabs(&["tb1"]),
            tabs(&["tb2", "tb3"]),
            tabs(&["a"]),
            tabs(&["b"]),
        ],
        ratios: vec![0.06, 0.04, 0.6, 0.3],
    }
}

#[test]
fn a_bar_takes_its_natural_height_and_the_panes_share_the_rest() {
    let f = Fx::new(column());
    let (tb1, tb2, tb3, a, b) = (
        f.rect("tb1"),
        f.rect("tb2"),
        f.rect("tb3"),
        f.rect("a"),
        f.rect("b"),
    );
    assert_eq!(
        (tb1.y, tb1.h),
        (0.0, 28.0),
        "the first row is as tall as its bar: {tb1:?}"
    );
    assert_eq!(
        (tb2.y, tb2.h),
        (28.0, 28.0),
        "the second as tall as its tallest, flush under: {tb2:?}"
    );
    assert_eq!(tb3.h, 28.0);
    // The panes divide what is left, 2 : 1, with one divider between them and none by the bars.
    let header = 24.0;
    assert_eq!(
        a.y,
        56.0 + header,
        "a's content starts under the rows and its header: {a:?}"
    );
    let left = 400.0 - 56.0 - 6.0;
    let a_leaf = a.h + header;
    assert!(
        (a_leaf - left * 2.0 / 3.0).abs() <= 1.0,
        "a gets two thirds of {left}: {a_leaf}"
    );
    assert_eq!(b.bottom(), 400.0);
}

#[test]
fn bars_of_one_leaf_sit_side_by_side_each_after_its_grip() {
    let mut f = Fx::new(column());
    let (tb2, tb3) = (f.rect("tb2"), f.rect("tb3"));
    let grip = 10.0;
    assert_eq!(
        (tb2.x, tb2.w),
        (grip, 150.0),
        "the first at its length after its grip: {tb2:?}"
    );
    assert_eq!(tb3.x, tb2.right() + grip, "the next after its own grip");
    assert_eq!(tb3.right(), 600.0, "the last takes what is left of the row");
    // Both are shown at once: a bar leaf is a row, not a tab group, and has no header.
    let access = f.h.access();
    assert_eq!(
        access.all(Role::TabList).len(),
        2,
        "headers for a and b only"
    );
    assert_eq!(access.all(Role::Splitter).len(), 3, "a grip per bar");
    assert!(access.find(Role::Splitter, Some("Move TB3")).is_some());
    // Drawn from the theme: no token missing.
    let grip = f.h.ui.children(f.dock).iter().copied().find(|&c| {
        f.h.ui
            .rect(c)
            .is_some_and(|r| r.w == grip && r.y == tb2.y && r.x == 0.0)
    });
    let grip = grip.expect("tb2's grip");
    for p in f.h.ui.display_list(grip).unwrap().items() {
        if let zonus_ui::Primitive::Rect {
            fill: zonus_ui::Paint::Solid(c),
            ..
        } = p
        {
            assert_ne!(*c, zonus_ui::Theme::MISSING);
        }
    }
}

#[test]
fn a_divider_moves_the_panes_and_leaves_the_bars_alone() {
    let mut f = Fx::new(column());
    let a = f.rect("a");
    let at = Point::new(300.0, a.bottom() + 3.0);
    f.h.drag(at, Point::new(300.0, at.y - 40.0), 4);
    let acts = f.dock_actions();
    let Some(DockAction::Resized { path, ratios, .. }) = acts.last() else {
        panic!("{acts:?}")
    };
    assert!(path.is_empty());
    assert_eq!(
        ratios[..2],
        [0.06, 0.04],
        "the bars' ratios untouched: {ratios:?}"
    );
    assert!(
        ratios[2] < 0.6 && ratios[3] > 0.3,
        "a shorter, b taller: {ratios:?}"
    );
    assert!(
        (ratios[2] + ratios[3] - 0.9).abs() < 1e-4,
        "the panes' share kept: {ratios:?}"
    );
    // Nothing to drag beside a bar: the line between the rows is not a divider.
    let tb1 = f.rect("tb1");
    f.h.drag(Point::new(300.0, tb1.bottom()), Point::new(300.0, 120.0), 4);
    assert!(
        !f.dock_actions()
            .iter()
            .any(|a| matches!(a, DockAction::Resized { .. }))
    );
}

#[test]
fn a_bar_is_moved_by_its_grip() {
    let mut f = Fx::new(column());
    let tb1 = f.rect("tb1");
    let b = f.rect("b");
    let grip = Point::new(tb1.x - 5.0, tb1.y + 14.0);
    let onto = Point::new(b.x + 60.0, b.y + b.h / 2.0); // in from the wall strip
    f.h.press(PointerButton::Primary, grip);
    for k in 1..=6 {
        let t = k as f32 / 6.0;
        f.h.move_to(Point::new(
            grip.x + (onto.x - grip.x) * t,
            grip.y + (onto.y - grip.y) * t,
        ));
    }
    f.h.release(PointerButton::Primary, onto);
    let acts = f.dock_actions();
    assert!(
        acts.contains(&DockAction::Drop {
            panel: "tb1".into(),
            dock: "main".into(),
            place: DropPlace::Leaf {
                path: vec![3],
                zone: DropZone::Left
            },
        }),
        "{acts:?}"
    );
    let _ = f.dock;
}

#[test]
fn a_split_of_bars_is_a_bar() {
    // Two bar leaves side by side make one row: as tall as the taller, each at its length.
    let tree = DockNode::Split {
        axis: Axis::Vertical,
        children: vec![
            DockNode::Split {
                axis: Axis::Horizontal,
                children: vec![tabs(&["tb1"]), tabs(&["tb3"])],
                ratios: vec![0.5, 0.5],
            },
            tabs(&["a"]),
        ],
        ratios: vec![0.1, 0.9],
    };
    let f = Fx::new(tree);
    let (tb1, tb3, a) = (f.rect("tb1"), f.rect("tb3"), f.rect("a"));
    assert_eq!(
        (tb1.h, tb3.h),
        (28.0, 28.0),
        "the row is as tall as its tallest bar"
    );
    assert_eq!((tb1.x, tb1.w), (10.0, 200.0));
    assert_eq!(
        (tb3.x, tb3.right()),
        (220.0, 600.0),
        "the last bar takes the rest of the row"
    );
    assert_eq!(a.y, 28.0 + 24.0, "the pane right under the row");
}

/// A bar beside a pane runs down it (C++ `ToolbarStrip::isVertical`, read off the shape): as wide
/// as its thickness and as tall as the row, its grip across its top, the bars of one leaf stacked
/// down it, each at its length after its grip and the last taking the rest. The pane takes what
/// is left, with no divider beside the bar.
#[test]
fn a_bar_beside_a_pane_stands_up() {
    let tree = DockNode::Split {
        axis: Axis::Horizontal,
        children: vec![tabs(&["tb2", "tb3"]), tabs(&["a"])],
        ratios: vec![0.1, 0.9],
    };
    let f = Fx::new(tree);
    let (tb2, tb3, a) = (f.rect("tb2"), f.rect("tb3"), f.rect("a"));
    let grip = 10.0;
    assert_eq!(
        (tb2.x, tb2.y, tb2.w, tb2.h),
        (0.0, grip, 28.0, 150.0),
        "as wide as the thicker bar, its length down after its grip: {tb2:?}"
    );
    assert_eq!(
        (tb3.x, tb3.y, tb3.w, tb3.bottom()),
        (0.0, tb2.bottom() + grip, 28.0, 400.0),
        "the next under its own grip, to the bottom: {tb3:?}"
    );
    assert_eq!(a.x, 28.0, "the pane right beside it: {a:?}");
    assert_eq!(a.right(), 600.0);
    // The grips lie across the bars' tops.
    let grips: Vec<Rect> = (f.h.ui.children(f.dock).iter())
        .filter_map(|&c| f.h.ui.rect(c))
        .filter(|r| r.h == grip && r.w == 28.0 && r.x == 0.0)
        .collect();
    assert_eq!(grips.len(), 2, "a grip across each bar's top: {grips:?}");
}

/// The app asks the tree which bars stand, to lay their content out as a column: the bar leaves of
/// a row beside a pane, never a row of nothing but bars or a bar over a pane.
#[test]
fn the_tree_says_which_bars_stand() {
    let is_bar = |p: &str| p.starts_with("tb");
    let beside = DockNode::Split {
        axis: Axis::Vertical,
        children: vec![
            tabs(&["tb1"]),
            DockNode::Split {
                axis: Axis::Horizontal,
                children: vec![tabs(&["tb2", "tb3"]), tabs(&["a"])],
                ratios: vec![0.1, 0.9],
            },
        ],
        ratios: vec![0.1, 0.9],
    };
    assert_eq!(beside.standing_bars(&is_bar), ["tb2", "tb3"]);
    assert!(
        column().standing_bars(&is_bar).is_empty(),
        "rows over the panes"
    );
    let row_of_bars = DockNode::Split {
        axis: Axis::Horizontal,
        children: vec![tabs(&["tb1"]), tabs(&["tb3"])],
        ratios: vec![0.5, 0.5],
    };
    assert!(
        row_of_bars.standing_bars(&is_bar).is_empty(),
        "a row of bars stays a row"
    );
}
