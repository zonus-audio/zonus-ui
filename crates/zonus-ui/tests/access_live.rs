//! What an assistive technology holds stays consistent: every incremental AccessKit update is
//! applied, as the platform adapters apply it, to a tree built from the first full update
//! (`Harness::live_access`). An update the platform would reject panics here as it panicked the
//! gallery on macOS (2026-10-20): a node with no parent in the tree.

use std::time::Duration;

use zonus_ui::{
    Button, Combo, DRAG_DISTANCE, DragData, DragPreview, DropEffect, EventCtx, MeasureCtx,
    NamedKey, PaintCtx, Point, PointerButton, PointerEvent, PointerKind, Size, TextField, Widget,
    accesskit::Role, taffy,
};
use zonus_ui_testkit::{Harness, fixed};

#[derive(Debug, Clone, PartialEq)]
struct Clip;

/// Starts a drag with a preview once the pointer has moved far enough.
struct Source(Option<Point>);

impl Widget for Source {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        match e.kind {
            PointerKind::Down(PointerButton::Primary) => {
                self.0 = Some(e.pos);
                ctx.capture_pointer();
                ctx.set_handled();
            }
            PointerKind::Move => {
                if let Some(d) = self.0
                    && d.distance(e.pos) >= DRAG_DISTANCE
                {
                    self.0 = None;
                    ctx.start_drag(
                        DragData::new(Clip).allow(&[DropEffect::Move]),
                        Some(DragPreview::new(Ghost)),
                    );
                }
            }
            _ => {}
        }
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        ctx.fill(ctx.bounds(), zonus_ui::Colour::BLACK);
    }

    fn accessibility_role(&self) -> Role {
        Role::Button
    }
}

struct Ghost;

impl Widget for Ghost {
    fn measure(
        &mut self,
        _: &mut MeasureCtx,
        _: taffy::Size<Option<f32>>,
        _: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        Size::new(30.0, 10.0)
    }

    fn accessibility_role(&self) -> Role {
        Role::Image
    }
}

fn live(size: Size) -> Harness {
    let mut h = Harness::new(size);
    h.live_access();
    h
}

#[test]
fn a_tooltip_comes_and_goes() {
    let mut h = live(Size::new(300.0, 200.0));
    h.add_styled(Button::new("Go").with_tooltip("Goes"), fixed(100.0, 30.0));
    h.move_to(Point::new(50.0, 15.0));
    h.advance(Duration::from_secs(1));
    assert!(h.ui.tooltip(h.window).is_some());
    h.move_to(Point::new(250.0, 150.0));
    h.advance(Duration::from_secs(1));
}

#[test]
fn a_combo_opens_its_list_and_closes_it() {
    let mut h = live(Size::new(300.0, 300.0));
    let combo = h.add_styled(Combo::new(&["A", "B", "C"], 0), fixed(120.0, 28.0));
    h.click(Point::new(60.0, 14.0));
    assert!(!h.ui.popups(h.window).is_empty());
    h.key(NamedKey::ArrowDown);
    h.key(NamedKey::Enter);
    assert!(h.ui.popups(h.window).is_empty());
    h.focus(combo);
    h.key(NamedKey::Escape);
}

#[test]
fn the_focused_widget_removed() {
    let mut h = live(Size::new(300.0, 200.0));
    let field = h.add_styled(TextField::new("x"), fixed(120.0, 28.0));
    h.focus(field);
    h.type_text("ab");
    h.ui.remove(field);
    h.frame();
}

#[test]
fn a_drag_with_its_preview_goes_into_another_window_and_back() {
    let mut h = live(Size::new(300.0, 200.0));
    h.add_styled(Source(None), fixed(60.0, 30.0));
    let second = h.add_window(zonus_ui::Container::new(), Size::new(300.0, 200.0), 1.0);
    h.ui.set_window_position(h.window, Some(Point::new(0.0, 0.0)));
    h.ui.set_window_position(second, Some(Point::new(400.0, 0.0)));
    h.frame();
    h.move_to(Point::new(20.0, 15.0));
    h.press(PointerButton::Primary, Point::new(20.0, 15.0));
    for x in [30.0, 60.0, 200.0, 450.0, 500.0, 200.0, 40.0, 450.0] {
        h.move_to(Point::new(x, 50.0));
    }
    h.release(PointerButton::Primary, Point::new(450.0, 50.0));
    h.frame();
}

fn tabs(panels: &[&str]) -> zonus_ui::DockNode {
    zonus_ui::DockNode::Tabs {
        panels: panels.iter().map(|p| p.to_string()).collect(),
        active: 0,
    }
}

#[test]
fn dock_panels_move_between_windows_and_wait_when_one_closes() {
    use zonus_ui::{Container, Dock, Label, PanelInfo};
    let mut h = live(Size::new(600.0, 400.0));
    let grow = taffy::Style {
        flex_grow: 1.0,
        ..Default::default()
    };
    let main = h.add_styled(Dock::new("main"), grow.clone());
    for id in ["notes", "mixer", "fx"] {
        h.ui.add_dock_panel(main, id, Label::new(id), PanelInfo::new(id))
            .unwrap();
    }
    h.ui.set_dock_tree(main, tabs(&["notes", "mixer", "fx"]));
    h.frame();
    let second = h.add_window(Container::new(), Size::new(300.0, 200.0), 1.0);
    let root = h.ui.root(second).unwrap();
    let float = h.add_child(root, Dock::new("float"), grow);
    // Into the other window, back, and the other window closed with a panel in it.
    h.ui.set_dock_tree(float, tabs(&["mixer"]));
    h.ui.set_dock_tree(main, tabs(&["notes", "fx"]));
    h.frame();
    h.ui.set_dock_tree(float, tabs(&["fx", "mixer"]));
    h.ui.set_dock_tree(main, tabs(&["notes"]));
    h.frame();
    h.ui.set_dock_tree(main, tabs(&["notes", "fx"]));
    h.ui.set_dock_tree(float, tabs(&["mixer"]));
    h.frame();
    h.ui.remove_window(second);
    h.frame();
    h.ui.set_dock_tree(main, tabs(&["notes", "fx", "mixer"]));
    h.frame();
    assert_eq!(h.access().all(Role::Tab).len(), 3);
}

#[test]
fn a_widget_moved_by_layout_tells_assistive_technologies_where_it_is_now() {
    use zonus_ui::taffy::{Display, FlexDirection};
    use zonus_ui::{Container, Label};
    // Not live: this test reads the incremental update itself.
    let mut h = Harness::new(Size::new(400.0, 100.0));
    let row = h.add_styled(
        Container::new(),
        taffy::Style {
            display: Display::Flex,
            flex_direction: FlexDirection::Row,
            ..Default::default()
        },
    );
    let first = h.add_child(row, Label::new("first"), fixed(100.0, 20.0));
    let second = h.add_child(row, Button::new("second"), fixed(80.0, 20.0));
    let _ = h.access();
    // The first widget grows: the second moves, and nothing else about it changes.
    h.ui.set_style(first, fixed(160.0, 20.0));
    h.frame();
    let update = h.ui.access_update(h.window, false);
    let sent: Vec<_> = update
        .map(|u| {
            u.nodes
                .into_iter()
                .map(|(id, n)| (id, n.bounds()))
                .collect()
        })
        .unwrap_or_default();
    let moved = sent.iter().find(|(id, _)| *id == second.access_id());
    assert!(
        moved.is_some_and(|(_, b)| b.is_some_and(|b| (b.x0 - 160.0).abs() < 0.5)),
        "the moved button is sent again at x 160: sent {sent:?}"
    );
}

#[test]
fn a_widget_moved_with_its_parent_tells_assistive_technologies_where_it_is_now() {
    use zonus_ui::taffy::{Display, FlexDirection};
    use zonus_ui::{Container, Label};
    // Not live: this test reads the incremental update itself.
    let mut h = Harness::new(Size::new(400.0, 100.0));
    let row = h.add_styled(
        Container::new(),
        taffy::Style {
            display: Display::Flex,
            flex_direction: FlexDirection::Row,
            ..Default::default()
        },
    );
    let first = h.add_child(row, Label::new("first"), fixed(100.0, 20.0));
    let group = h.add_child(row, Container::new(), fixed(100.0, 20.0));
    let inner = h.add_child(group, Button::new("inner"), fixed(80.0, 20.0));
    let _ = h.access();
    h.ui.set_style(first, fixed(160.0, 20.0));
    h.frame();
    let sent: Vec<_> =
        h.ui.access_update(h.window, false)
            .map(|u| {
                u.nodes
                    .into_iter()
                    .map(|(id, n)| (id, n.bounds()))
                    .collect()
            })
            .unwrap_or_default();
    let moved = sent.iter().find(|(id, _)| *id == inner.access_id());
    assert!(
        moved.is_some_and(|(_, b)| b.is_some_and(|b| (b.x0 - 160.0).abs() < 0.5)),
        "the button inside the moved group is sent again at x 160: sent {sent:?}"
    );
}
