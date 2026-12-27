//! Frames: invalidation, layout, damage, timers, animation frames, removal and accessibility.

use std::time::Duration;

use crate::common::*;
use zonus_ui::{Colour, Paint, Primitive, Radii, Rect, Size, Ui, accesskit};

#[test]
fn an_idle_window_needs_no_frame_and_wakes_nobody() {
    let mut s = scene();
    assert!(
        !s.ui.needs_frame(s.win),
        "nothing changed after the first frame"
    );
    assert_eq!(s.ui.next_deadline(), None, "no timer pending");
    let report = s.ui.frame(s.win, s.clock.at(10));
    assert_eq!(
        report,
        Default::default(),
        "an idle frame does no work: {report:?}"
    );
    assert_eq!(take(&s.log), Vec::<String>::new());
}

#[test]
fn the_first_frame_lays_out_and_paints_everything() {
    let log = log();
    let clock = Clock::new();
    let mut ui = Ui::new(clock.at(0));
    let win = ui.add_window(Probe::new("root", &log), Size::new(100.0, 50.0), 1.0);
    let root = ui.root(win).unwrap();
    let child = ui
        .add_child(root, Probe::new("child", &log).places(&[]))
        .unwrap();
    assert!(ui.needs_frame(win));
    let report = ui.frame(win, clock.at(0));
    assert_eq!(
        take(&log),
        [
            "root layout 100x50",
            "child layout 100x50",
            "root paint",
            "child paint"
        ]
    );
    assert_eq!(report.repainted, [root, child]);
    assert_eq!(
        report.damage,
        [Rect::new(0.0, 0.0, 100.0, 50.0)],
        "child's damage is inside the root's"
    );
    assert!(report.structure_changed);
    assert_eq!(ui.rect(child), Some(Rect::new(0.0, 0.0, 100.0, 50.0)));
}

#[test]
fn a_repaint_of_one_widget_touches_only_that_widget() {
    let mut s = scene();
    s.ui.with_widget::<Probe, _>(s.button, |p, ctx| {
        p.colour = Colour::rgb(0xff0000);
        ctx.request_paint();
    });
    assert!(s.ui.needs_frame(s.win));
    let report = s.ui.frame(s.win, s.clock.at(10));
    assert_eq!(take(&s.log), ["button paint"]);
    assert_eq!(report.repainted, [s.button]);
    assert_eq!(report.damage, [Rect::new(20.0, 20.0, 60.0, 30.0)]);
    assert_eq!(report.moved, Vec::new(), "nothing moved");
    let list = s.ui.display_list(s.button).unwrap();
    let want = Primitive::Rect {
        rect: Rect::new(0.0, 0.0, 60.0, 30.0),
        radii: Radii::ZERO,
        fill: Paint::Solid(Colour::rgb(0xff0000)),
        border: None,
    };
    assert_eq!(list.items(), [want]);
    assert!(!s.ui.needs_frame(s.win), "clean again after the frame");
}

#[test]
fn damage_in_two_corners_stays_two_rectangles() {
    let mut s = scene();
    for id in [s.button, s.right] {
        s.ui.with_widget::<Probe, _>(id, |_, ctx| ctx.request_paint());
    }
    let report = s.ui.frame(s.win, s.clock.at(10));
    assert_eq!(
        report.damage,
        [
            Rect::new(20.0, 20.0, 60.0, 30.0),
            Rect::new(200.0, 0.0, 200.0, 300.0)
        ],
        "two regions, not their bounding box"
    );
}

#[test]
fn moving_a_widget_does_not_repaint_it_but_damages_both_places() {
    let mut s = scene();
    s.ui.with_widget::<Probe, _>(s.left, |p, ctx| {
        p.places = vec![Rect::new(100.0, 200.0, 60.0, 30.0)];
        ctx.request_layout();
    });
    let report = s.ui.frame(s.win, s.clock.at(10));
    assert_eq!(
        take(&s.log),
        ["left layout 200x300"],
        "the button keeps its size: no layout, no paint"
    );
    assert_eq!(report.repainted, Vec::new());
    assert_eq!(report.moved, [s.button]);
    assert_eq!(
        report.damage,
        [
            Rect::new(20.0, 20.0, 60.0, 30.0),
            Rect::new(100.0, 200.0, 60.0, 30.0)
        ]
    );
    assert_eq!(
        s.ui.rect(s.button),
        Some(Rect::new(100.0, 200.0, 60.0, 30.0))
    );
}

#[test]
fn resizing_a_widget_lays_it_out_again() {
    let mut s = scene();
    s.ui.with_widget::<Probe, _>(s.left, |p, ctx| {
        p.places = vec![Rect::new(20.0, 20.0, 80.0, 30.0)];
        ctx.request_layout();
    });
    let report = s.ui.frame(s.win, s.clock.at(10));
    assert_eq!(
        take(&s.log),
        ["left layout 200x300", "button layout 80x30", "button paint"]
    );
    assert_eq!(
        report.repainted,
        [s.button],
        "a new size is a new display list"
    );
}

#[test]
fn a_layout_request_deep_in_the_tree_lays_out_only_that_widget() {
    let mut s = scene();
    s.ui.with_widget::<Probe, _>(s.button, |_, ctx| ctx.request_layout());
    s.ui.frame(s.win, s.clock.at(10));
    assert_eq!(take(&s.log), ["button layout 60x30"]);
}

#[test]
fn a_window_resize_lays_out_from_the_root_and_damages_the_window() {
    let mut s = scene();
    s.ui.resize_window(s.win, Size::new(500.0, 300.0), 2.0);
    let report = s.ui.frame(s.win, s.clock.at(10));
    assert_eq!(
        take(&s.log),
        ["root layout 500x300", "root paint"],
        "children keep their places and sizes"
    );
    assert_eq!(report.damage, [Rect::new(0.0, 0.0, 500.0, 300.0)]);
    s.ui.resize_window(s.win, Size::new(500.0, 300.0), 2.0);
    assert!(
        !s.ui.needs_frame(s.win),
        "a repeated resize to the same size needs no frame"
    );
}

#[test]
fn a_clip_cuts_children_to_their_parent() {
    let mut s = scene();
    s.ui.with_widget::<Probe, _>(s.left, |p, ctx| {
        p.places = vec![Rect::new(180.0, 20.0, 60.0, 30.0)];
        ctx.request_layout();
    });
    s.ui.frame(s.win, s.clock.at(10));
    assert_eq!(
        s.ui.rect(s.button),
        Some(Rect::new(180.0, 20.0, 60.0, 30.0))
    );
    assert_eq!(
        s.ui.clip(s.button),
        Some(Rect::new(180.0, 20.0, 20.0, 30.0)),
        "cut at left's right edge"
    );
    assert_eq!(
        s.ui.hit_test(s.win, zonus_ui::Point::new(210.0, 30.0)),
        Some(s.right),
        "the cut part hits the neighbour"
    );
}

#[test]
fn timers_fire_in_deadline_order_and_can_be_cancelled() {
    let mut s = scene();
    let (a, b, c) =
        s.ui.with_widget::<Probe, _>(s.button, |_, ctx| {
            (
                ctx.start_timer(Duration::from_millis(300)),
                ctx.start_timer(Duration::from_millis(100)),
                ctx.start_timer(Duration::from_millis(200)),
            )
        })
        .unwrap();
    s.ui.with_widget::<Probe, _>(s.button, |_, ctx| ctx.cancel_timer(c));
    assert_eq!(s.ui.next_deadline(), Some(s.clock.at(100)));
    s.ui.fire_timers(s.clock.at(99));
    assert_eq!(take(&s.log), Vec::<String>::new(), "nothing due at 99 ms");
    s.ui.fire_timers(s.clock.at(1000));
    assert_eq!(
        take(&s.log),
        [format!("button timer {b:?}"), format!("button timer {a:?}")]
    );
    assert_eq!(s.ui.next_deadline(), None);
}

#[test]
fn a_removed_widget_takes_its_timers_capture_and_hover_with_it() {
    let mut s = scene_with(|b| b.capturing(), |l| l);
    s.ui.with_widget::<Probe, _>(s.button, |_, ctx| {
        ctx.start_timer(Duration::from_millis(100))
    });
    s.ui.pointer_event(s.win, down(30.0, 25.0), s.clock.at(0));
    take(&s.log);
    s.ui.remove(s.button);
    assert!(!s.ui.contains(s.button));
    assert_eq!(s.ui.captured(s.win), None, "capture dropped");
    assert_eq!(s.ui.next_deadline(), None, "timer dropped");
    assert_eq!(s.ui.children(s.left), []);
    let report = s.ui.frame(s.win, s.clock.at(10));
    assert!(report.structure_changed);
    assert!(
        report.damage.contains(&Rect::new(20.0, 20.0, 60.0, 30.0)),
        "the hole is damaged: {:?}",
        report.damage
    );
    // The slot is reused, but the old id stays dead.
    let again = s.ui.add_child(s.left, Probe::new("again", &s.log)).unwrap();
    assert_ne!(again, s.button);
    assert!(s.ui.widget::<Probe>(s.button).is_none() && s.ui.widget::<Probe>(again).is_some());
}

#[test]
fn animation_frames_report_the_interval_and_stop_when_not_asked_again() {
    let mut s = scene();
    s.ui.with_widget::<Probe, _>(s.button, |_, ctx| ctx.request_anim_frame());
    assert!(s.ui.needs_frame(s.win), "an animation frame is pending");
    s.ui.frame(s.win, s.clock.at(100));
    s.ui.with_widget::<Probe, _>(s.button, |_, ctx| ctx.request_anim_frame());
    s.ui.frame(s.win, s.clock.at(116));
    assert_eq!(take(&s.log), ["button anim 0ms", "button anim 16ms"]);
    assert!(
        !s.ui.needs_frame(s.win),
        "no more frames once the widget stops asking"
    );
    s.ui.frame(s.win, s.clock.at(500));
    s.ui.with_widget::<Probe, _>(s.button, |_, ctx| ctx.request_anim_frame());
    s.ui.frame(s.win, s.clock.at(600));
    assert_eq!(
        take(&s.log),
        ["button anim 0ms"],
        "after an idle frame the interval starts again at zero"
    );
}

#[test]
fn the_access_tree_starts_full_and_then_sends_only_changes() {
    let mut s = scene();
    let full = s.ui.access_update(s.win, true).unwrap();
    assert_eq!(
        full.nodes.len(),
        6,
        "the window, the popup layer, root, left, right, button"
    );
    let window = full.tree.as_ref().map(|t| t.root).unwrap();
    let (_, w) = full.nodes.iter().find(|(id, _)| *id == window).unwrap();
    assert_eq!(
        w.children().first(),
        Some(&s.root.access_id()),
        "the app's root is the window's first child"
    );
    let (_, button) = full
        .nodes
        .iter()
        .find(|(id, _)| *id == s.button.access_id())
        .unwrap();
    assert_eq!(button.label(), Some("button"));
    let b = button.bounds().unwrap();
    assert_eq!(
        (b.x0, b.y0, b.x1, b.y1),
        (40.0, 40.0, 160.0, 100.0),
        "bounds in physical pixels at scale 2"
    );
    let (_, left) = full
        .nodes
        .iter()
        .find(|(id, _)| *id == s.left.access_id())
        .unwrap();
    assert_eq!(left.children(), [s.button.access_id()]);

    assert!(
        s.ui.access_update(s.win, false).is_none(),
        "nothing changed since"
    );

    let request = accesskit::ActionRequest {
        action: accesskit::Action::Increment,
        target_tree: accesskit::TreeId::ROOT,
        target_node: s.button.access_id(),
        data: None,
    };
    assert!(s.ui.access_action(&request, s.clock.at(10)));
    assert_eq!(take(&s.log), ["button access Increment"]);
    let update = s.ui.access_update(s.win, false).unwrap();
    let ids: Vec<_> = update.nodes.iter().map(|(id, _)| *id).collect();
    assert_eq!(ids, [s.button.access_id()], "only the changed node");
    assert_eq!(update.nodes[0].1.numeric_value(), Some(1.0));
}

#[test]
fn an_access_action_for_a_dead_widget_is_refused() {
    let mut s = scene();
    let id = s.button.access_id();
    s.ui.remove(s.button);
    let request = accesskit::ActionRequest {
        action: accesskit::Action::Increment,
        target_tree: accesskit::TreeId::ROOT,
        target_node: id,
        data: None,
    };
    assert!(!s.ui.access_action(&request, s.clock.at(10)));
}

#[test]
fn a_shadow_outside_the_widget_is_damaged_and_overflows_its_parent() {
    struct Shadowed;
    impl zonus_ui::Widget for Shadowed {
        fn paint(&mut self, ctx: &mut zonus_ui::PaintCtx) {
            ctx.shadow(ctx.bounds(), 0.0, 2.0, Colour::rgb(0));
        }
    }
    let mut s = scene();
    // In "left" (0,0,200,300) at its top left corner: the shadow reaches 7 px beyond the widget
    // (3 x blur + 1), and the parent cuts it at its edges.
    let w = s.ui.add_child(s.left, Shadowed).unwrap();
    s.ui.with_widget::<Probe, _>(s.left, |p, ctx| {
        p.places = vec![
            Rect::new(20.0, 20.0, 60.0, 30.0),
            Rect::new(0.0, 0.0, 50.0, 50.0),
        ];
        ctx.request_layout();
    });
    s.ui.frame(s.win, s.clock.at(10));
    s.ui.with_widget::<Shadowed, _>(w, |_, ctx| ctx.request_paint());
    let report = s.ui.frame(s.win, s.clock.at(20));
    assert_eq!(
        report.damage,
        [Rect::new(0.0, 0.0, 57.0, 57.0)],
        "the shadow's reach, cut at the window's top left"
    );
    assert_eq!(
        s.ui.paint_clip(w),
        Some(Rect::new(0.0, 0.0, 400.0, 300.0)),
        "no ancestor clips: only the window cuts"
    );
    assert_eq!(
        s.ui.clip(w),
        Some(Rect::new(0.0, 0.0, 50.0, 50.0)),
        "hit-testing still uses the widget's own rectangle"
    );
}

#[test]
fn a_clipping_container_cuts_its_descendants_painting() {
    struct Shadowed;
    impl zonus_ui::Widget for Shadowed {
        fn paint(&mut self, ctx: &mut zonus_ui::PaintCtx) {
            ctx.shadow(ctx.bounds(), 0.0, 2.0, Colour::rgb(0));
        }
    }
    let clock = Clock::new();
    let mut ui = Ui::new(clock.at(0));
    let win = ui.add_window(zonus_ui::Container::new(), Size::new(400.0, 300.0), 1.0);
    let root = ui.root(win).unwrap();
    let pad = |p: f32| zonus_ui::taffy::Rect {
        left: zonus_ui::taffy::prelude::length(p),
        right: zonus_ui::taffy::prelude::length(p),
        top: zonus_ui::taffy::prelude::length(p),
        bottom: zonus_ui::taffy::prelude::length(p),
    };
    ui.set_style(
        root,
        zonus_ui::taffy::Style {
            padding: pad(100.0),
            ..Default::default()
        },
    );
    let clipper = ui
        .add_child(root, zonus_ui::Container::new().clipped())
        .unwrap();
    ui.set_style(
        clipper,
        zonus_ui::taffy::Style {
            flex_grow: 1.0,
            ..Default::default()
        },
    );
    let w = ui.add_child(clipper, Shadowed).unwrap();
    ui.set_style(
        w,
        zonus_ui::taffy::Style {
            flex_grow: 1.0,
            ..Default::default()
        },
    );
    ui.frame(win, clock.at(0));
    assert_eq!(
        ui.rect(clipper),
        Some(Rect::new(100.0, 100.0, 200.0, 100.0))
    );
    assert_eq!(
        ui.paint_clip(w),
        Some(Rect::new(100.0, 100.0, 200.0, 100.0)),
        "cut to the clipping container"
    );
    ui.with_widget::<Shadowed, _>(w, |_, ctx| ctx.request_paint());
    let report = ui.frame(win, clock.at(10));
    assert_eq!(
        report.damage,
        [Rect::new(100.0, 100.0, 200.0, 100.0)],
        "the shadow stops at the container"
    );
}

#[test]
fn the_access_trees_root_is_a_window_whatever_has_the_focus() {
    // AccessKit leaves out a generic container that has no focus, its root included: on Linux the
    // whole tree went missing for AT-SPI once Tab took the focus off the root (the smoke test
    // found it). The root is the window's own node.
    let mut s = scene();
    let full = s.ui.access_update(s.win, true).unwrap();
    let root = full.tree.as_ref().map(|t| t.root).unwrap();
    let (_, node) = full.nodes.iter().find(|(id, _)| *id == root).unwrap();
    assert_eq!(node.role(), accesskit::Role::Window);
    assert_ne!(
        root,
        s.root.access_id(),
        "not the app's root, a generic container here"
    );
}
