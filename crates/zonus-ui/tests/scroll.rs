//! Scrolling: the scroll bar's geometry (with the zoom grips of the C++ app's `ZoomScrollBar`),
//! wheels and trackpads, chaining to an outer view, scrolling without repainting, bars only when
//! needed, synced views that keep one range, a virtualised list, and keys.

use std::time::Instant;

use zonus_ui::{
    Axis, Container, EventCtx, Grip, Key, KeyEvent, MeasureCtx, Modifiers, NamedKey, PaintCtx,
    Point, PointerButton, PointerEvent, PointerKind, Rect, ScrollAction, ScrollBar,
    ScrollBarAction, ScrollDelta, ScrollPhase, ScrollView, Size, Ui, VirtualList, Widget, WidgetId,
    WindowKey, taffy,
};

#[test]
fn the_thumb_sits_where_the_visible_range_is_and_its_ends_are_grips() {
    let bar = ScrollBar::new(Axis::Horizontal)
        .with_zoom_grips()
        .with_metrics(1000.0, 500.0, 250.0);
    let size = Size::new(400.0, 14.0);
    let thumb = bar.thumb_area(size).expect("something to scroll");
    assert_eq!(
        (thumb.x, thumb.w),
        (100.0, 200.0),
        "half visible from a quarter in: {thumb:?}"
    );
    assert_eq!(
        bar.grip_at(size, Point::new(thumb.x + 1.0, 7.0)),
        Grip::Start
    );
    assert_eq!(
        bar.grip_at(size, Point::new(thumb.right() - 1.0, 7.0)),
        Grip::End
    );
    assert_eq!(
        bar.grip_at(size, Point::new(thumb.x + thumb.w / 2.0, 7.0)),
        Grip::None,
        "the middle scrolls"
    );
    assert_eq!(
        bar.grip_at(size, Point::new(thumb.x - 4.0, 7.0)),
        Grip::None,
        "the track is no grip"
    );

    let full = ScrollBar::new(Axis::Horizontal)
        .with_zoom_grips()
        .with_metrics(1000.0, 1000.0, 0.0);
    assert_eq!(full.thumb_area(size), None, "nothing to scroll: no thumb");
    assert_eq!(
        full.grip_at(size, Point::new(200.0, 7.0)),
        Grip::None,
        "and no grip"
    );

    let tiny = ScrollBar::new(Axis::Horizontal)
        .with_zoom_grips()
        .with_metrics(1000.0, 20.0, 0.0);
    let t = tiny.thumb_area(size).unwrap();
    assert!(
        t.w < 27.0,
        "a thumb of {} px is under three grips' width",
        t.w
    );
    assert_eq!(
        tiny.grip_at(size, Point::new(t.x, 7.0)),
        Grip::None,
        "so it is all scroll"
    );

    let vertical = ScrollBar::new(Axis::Vertical)
        .with_zoom_grips()
        .with_metrics(1000.0, 500.0, 250.0);
    assert_eq!(
        vertical.grip_at(Size::new(14.0, 400.0), Point::new(7.0, 200.0)),
        Grip::None,
        "vertical bars have no grips"
    );
    let plain = ScrollBar::new(Axis::Horizontal).with_metrics(1000.0, 500.0, 250.0);
    assert_eq!(
        plain.grip_at(size, Point::new(101.0, 7.0)),
        Grip::None,
        "grips are asked for"
    );
}

/// Content of a fixed size, painting a fill.
struct Canvas(Size);

impl Widget for Canvas {
    fn measure(
        &mut self,
        _: &mut MeasureCtx,
        _: taffy::Size<Option<f32>>,
        _: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        self.0
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let c = ctx.colour(zonus_ui::tokens::PANEL, ctx.state());
        ctx.fill(ctx.bounds(), c);
    }
}

struct Fx {
    ui: Ui,
    win: WindowKey,
    view: WidgetId,
    content: WidgetId,
}

/// A 200x100 window filled by a scroll view over a 1000x500 canvas.
fn view(make: impl FnOnce(ScrollView) -> ScrollView) -> Fx {
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Container::new(), Size::new(200.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    ui.set_style(root, taffy::Style::default());
    let grow = taffy::Style {
        flex_grow: 1.0,
        ..Default::default()
    };
    let view = ui
        .add_child_styled(root, make(ScrollView::new()), grow)
        .unwrap();
    let content = ui
        .add_child(view, Canvas(Size::new(1000.0, 500.0)))
        .unwrap();
    ui.frame(win, Instant::now());
    Fx {
        ui,
        win,
        view,
        content,
    }
}

fn wheel(fx: &mut Fx, delta: ScrollDelta, m: Modifiers) -> bool {
    let kind = PointerKind::Wheel {
        delta,
        phase: ScrollPhase::None,
    };
    let handled = fx.ui.pointer_event(
        fx.win,
        PointerEvent::new(kind, Point::new(50.0, 50.0), m),
        Instant::now(),
    );
    fx.ui.frame(fx.win, Instant::now());
    handled
}

fn offset(fx: &Fx) -> Point {
    fx.ui.widget::<ScrollView>(fx.view).unwrap().offset()
}

#[test]
fn a_wheel_scrolls_by_lines_and_a_trackpad_by_pixels_up_to_the_end() {
    let mut fx = view(|v| v);
    assert!(wheel(
        &mut fx,
        ScrollDelta::Lines(0.0, -1.0),
        Modifiers::default()
    ));
    let line = offset(&fx).y;
    assert!(line > 10.0, "one notch down scrolls a line: {line}");
    wheel(
        &mut fx,
        ScrollDelta::Pixels(0.0, -7.0),
        Modifiers::default(),
    );
    assert_eq!(offset(&fx).y, line + 7.0, "a trackpad moves by its pixels");
    let content = fx.ui.rect(fx.content).unwrap();
    assert_eq!(
        content.y,
        -(line + 7.0),
        "the content moved up by the offset"
    );
    for _ in 0..100 {
        wheel(&mut fx, ScrollDelta::Lines(0.0, -1.0), Modifiers::default());
    }
    let visible = fx.ui.rect(fx.view).unwrap().h - 12.0; // the horizontal bar takes 12 px
    assert_eq!(
        offset(&fx).y,
        500.0 - visible,
        "it stops at the end of the content"
    );
    assert!(
        !wheel(&mut fx, ScrollDelta::Lines(0.0, -1.0), Modifiers::default()),
        "at the end the wheel is not taken"
    );
}

#[test]
fn shift_turns_a_mouse_wheel_sideways() {
    let mut fx = view(|v| v);
    wheel(
        &mut fx,
        ScrollDelta::Lines(0.0, -1.0),
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    );
    assert!(
        offset(&fx).x > 10.0 && offset(&fx).y == 0.0,
        "{:?}",
        offset(&fx)
    );
}

#[test]
fn scrolling_moves_the_content_without_repainting_it() {
    let mut fx = view(|v| v);
    let kind = PointerKind::Wheel {
        delta: ScrollDelta::Pixels(0.0, -30.0),
        phase: ScrollPhase::Moved,
    };
    fx.ui.pointer_event(
        fx.win,
        PointerEvent::new(kind, Point::new(50.0, 50.0), Modifiers::default()),
        Instant::now(),
    );
    let report = fx.ui.frame(fx.win, Instant::now());
    assert!(
        report.moved.contains(&fx.content),
        "the content moved: {:?}",
        report.moved
    );
    assert!(
        !report.repainted.contains(&fx.content),
        "and was not repainted: {:?}",
        report.repainted
    );
    let actions: Vec<ScrollAction> = fx
        .ui
        .take_actions()
        .into_iter()
        .filter_map(|a| a.take::<ScrollAction>().ok())
        .collect();
    assert_eq!(actions, [ScrollAction::Scrolled(Point::new(0.0, 30.0))]);
}

/// A view that takes every wheel event it gets, around an inner scroll view.
struct Outer(u32);

impl Widget for Outer {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if matches!(e.kind, PointerKind::Wheel { .. }) && ctx.phase() == zonus_ui::Phase::Bubble {
            self.0 += 1;
        }
    }

    fn layout(&mut self, ctx: &mut zonus_ui::LayoutCtx, size: Size) {
        for c in ctx.children() {
            ctx.place_child(c, Rect::new(0.0, 0.0, size.w, size.h));
        }
    }
}

#[test]
fn a_view_at_its_end_lets_the_wheel_go_on_to_the_outer_one() {
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Outer(0), Size::new(200.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    let inner = ui.add_child(root, ScrollView::new()).unwrap();
    ui.add_child(inner, Canvas(Size::new(150.0, 150.0)))
        .unwrap();
    ui.frame(win, Instant::now());
    let down = |ui: &mut Ui| {
        let kind = PointerKind::Wheel {
            delta: ScrollDelta::Pixels(0.0, -40.0),
            phase: ScrollPhase::Moved,
        };
        ui.pointer_event(
            win,
            PointerEvent::new(kind, Point::new(50.0, 50.0), Modifiers::default()),
            Instant::now(),
        );
        ui.frame(win, Instant::now());
    };
    down(&mut ui);
    assert_eq!(
        ui.widget::<Outer>(root).unwrap().0,
        0,
        "the inner view took it"
    );
    down(&mut ui);
    down(&mut ui);
    assert_eq!(
        ui.widget::<ScrollView>(inner).unwrap().offset().y,
        50.0,
        "it stopped at its end"
    );
    assert!(
        ui.widget::<Outer>(root).unwrap().0 >= 1,
        "and the rest went to the outer view"
    );
}

#[test]
fn bars_appear_only_where_there_is_something_to_scroll() {
    let fx = view(|v| v);
    let bars: Vec<WidgetId> = fx
        .ui
        .children(fx.view)
        .iter()
        .copied()
        .filter(|&c| fx.ui.widget::<ScrollBar>(c).is_some())
        .filter(|&c| !fx.ui.rect(c).unwrap().is_empty())
        .collect();
    assert_eq!(bars.len(), 2, "both axes overflow: two bars");
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Container::new(), Size::new(200.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    ui.set_style(root, taffy::Style::default());
    let v = ui
        .add_child_styled(
            root,
            ScrollView::new(),
            taffy::Style {
                flex_grow: 1.0,
                ..Default::default()
            },
        )
        .unwrap();
    let c = ui.add_child(v, Canvas(Size::new(150.0, 400.0))).unwrap();
    ui.frame(win, Instant::now());
    let visible: Vec<Rect> = ui
        .children(v)
        .iter()
        .filter(|&&id| id != c)
        .filter_map(|&id| ui.rect(id))
        .filter(|r| !r.is_empty())
        .collect();
    assert_eq!(visible.len(), 1, "only the vertical bar: {visible:?}");
    assert!(
        visible[0].h > visible[0].w,
        "and it is vertical: {visible:?}"
    );
}

fn press_at(ui: &mut Ui, win: WindowKey, kind: PointerKind, x: f32, y: f32) {
    ui.pointer_event(
        win,
        PointerEvent::new(kind, Point::new(x, y), Modifiers::default()),
        Instant::now(),
    );
    ui.frame(win, Instant::now());
}

#[test]
fn dragging_the_thumb_scrolls_and_a_click_on_the_track_pages() {
    let mut fx = view(|v| v);
    // The horizontal bar runs along the bottom, y 88..100; its thumb starts at the left.
    press_at(
        &mut fx.ui,
        fx.win,
        PointerKind::Down(PointerButton::Primary),
        10.0,
        94.0,
    );
    press_at(&mut fx.ui, fx.win, PointerKind::Move, 40.0, 94.0);
    press_at(
        &mut fx.ui,
        fx.win,
        PointerKind::Up(PointerButton::Primary),
        40.0,
        94.0,
    );
    let x = offset(&fx).x;
    assert!(x > 100.0, "30 px of thumb is many pixels of content: {x}");
    let before = offset(&fx).x;
    press_at(
        &mut fx.ui,
        fx.win,
        PointerKind::Down(PointerButton::Primary),
        180.0,
        94.0,
    );
    press_at(
        &mut fx.ui,
        fx.win,
        PointerKind::Up(PointerButton::Primary),
        180.0,
        94.0,
    );
    let paged = offset(&fx).x - before;
    let visible = fx.ui.rect(fx.view).unwrap().w - 12.0;
    assert_eq!(
        paged, visible,
        "a click on the track pages by the visible width"
    );
}

#[test]
fn a_zoom_grip_reports_a_zoom_and_scrolls_nothing() {
    let mut fx = view(|v| v.with_zoom_grips());
    let bar = fx
        .ui
        .children(fx.view)
        .iter()
        .copied()
        .find(|&c| {
            fx.ui
                .widget::<ScrollBar>(c)
                .is_some_and(|b| b.axis() == Axis::Horizontal)
        })
        .unwrap();
    let thumb = fx
        .ui
        .widget::<ScrollBar>(bar)
        .unwrap()
        .thumb_area(fx.ui.rect(bar).unwrap().size())
        .unwrap();
    let origin = fx.ui.rect(bar).unwrap().origin();
    let (gx, y) = (origin.x + thumb.right() - 2.0, origin.y + 6.0);
    press_at(
        &mut fx.ui,
        fx.win,
        PointerKind::Down(PointerButton::Primary),
        gx,
        y,
    );
    press_at(&mut fx.ui, fx.win, PointerKind::Move, gx - 2.0, y);
    press_at(
        &mut fx.ui,
        fx.win,
        PointerKind::Up(PointerButton::Primary),
        gx - 2.0,
        y,
    );
    let zooms: Vec<ScrollBarAction> = fx
        .ui
        .take_actions()
        .into_iter()
        .filter_map(|a| a.take::<ScrollBarAction>().ok())
        .collect();
    assert!(
        !zooms.is_empty(),
        "the view hands its bar's zoom on to the app"
    );
    for z in &zooms {
        let ScrollBarAction::Zoom {
            factor,
            anchor_start,
        } = z
        else {
            panic!("a zoom, not {z:?}")
        };
        assert!(
            *factor > 1.0 && *factor <= 1.35 && *anchor_start,
            "dragging the end in zooms in, anchored at the start: {z:?}"
        );
    }
    assert_eq!(offset(&fx).x, 0.0, "the bar reports; it does not scroll");
}

#[test]
fn synced_views_keep_one_offset_and_one_range_when_only_one_has_a_bar() {
    // Two views side by side scroll together vertically. The left one's content is wider than it,
    // so it has a horizontal bar and sees 12 px less height: without a shared range it could not
    // reach the right one's end, and their content would slide apart.
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Container::new(), Size::new(400.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    ui.set_style(root, taffy::Style::default());
    let half = taffy::Style {
        flex_grow: 1.0,
        flex_basis: taffy::Dimension::length(0.0),
        ..Default::default()
    };
    let left = ui
        .add_child_styled(
            root,
            ScrollView::new().synced("lanes", Axis::Vertical),
            half.clone(),
        )
        .unwrap();
    ui.add_child(left, Canvas(Size::new(500.0, 300.0))).unwrap();
    let right = ui
        .add_child_styled(
            root,
            ScrollView::new().synced("lanes", Axis::Vertical),
            half,
        )
        .unwrap();
    ui.add_child(right, Canvas(Size::new(100.0, 300.0)))
        .unwrap();
    ui.frame(win, Instant::now());
    for _ in 0..30 {
        let kind = PointerKind::Wheel {
            delta: ScrollDelta::Pixels(0.0, -20.0),
            phase: ScrollPhase::Moved,
        };
        ui.pointer_event(
            win,
            PointerEvent::new(kind, Point::new(300.0, 50.0), Modifiers::default()),
            Instant::now(),
        );
        ui.frame(win, Instant::now());
    }
    let (l, r) = (
        ui.widget::<ScrollView>(left).unwrap().offset().y,
        ui.widget::<ScrollView>(right).unwrap().offset().y,
    );
    assert_eq!(l, r, "one offset");
    assert_eq!(
        l,
        300.0 - (100.0 - 12.0),
        "the larger of the two ranges: the view with the bar sets it"
    );
}

/// A row that remembers its index.
struct Row(usize);

impl Widget for Row {}

#[test]
fn a_virtual_list_makes_only_the_rows_in_view() {
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Container::new(), Size::new(200.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    ui.set_style(root, taffy::Style::default());
    let v = ui
        .add_child_styled(
            root,
            ScrollView::new(),
            taffy::Style {
                flex_grow: 1.0,
                ..Default::default()
            },
        )
        .unwrap();
    let list = ui
        .add_child(
            v,
            VirtualList::new(
                10_000,
                20.0,
                Box::new(|i| Box::new(Row(i)) as Box<dyn Widget>),
            ),
        )
        .unwrap();
    ui.frame(win, Instant::now());
    let rows = |ui: &Ui| -> Vec<usize> {
        let mut r: Vec<usize> = ui
            .children(list)
            .iter()
            .filter_map(|&c| ui.widget::<Row>(c).map(|w| w.0))
            .collect();
        r.sort();
        r
    };
    let first = rows(&ui);
    assert!(
        first.len() <= 8 && first.contains(&0) && first.contains(&4),
        "a window of 100 px shows rows 0 to 4, plus a spare: {first:?}"
    );
    assert_eq!(ui.rect(ui.children(list)[0]).unwrap().h, 20.0);
    let kind = PointerKind::Wheel {
        delta: ScrollDelta::Pixels(0.0, -1_000_000.0),
        phase: ScrollPhase::Moved,
    };
    ui.pointer_event(
        win,
        PointerEvent::new(kind, Point::new(50.0, 50.0), Modifiers::default()),
        Instant::now(),
    );
    ui.frame(win, Instant::now());
    let last = rows(&ui);
    assert!(
        last.contains(&9_999) && !last.contains(&0) && last.len() <= 8,
        "at the end, the last rows only: {last:?}"
    );
}

#[test]
fn page_down_scrolls_a_page_when_nothing_inside_takes_it() {
    let mut fx = view(|v| v);
    fx.ui.focus(fx.view);
    fx.ui.key_event(
        fx.win,
        KeyEvent::press(Key::Named(NamedKey::PageDown), Modifiers::default()),
        Instant::now(),
    );
    fx.ui.frame(fx.win, Instant::now());
    let visible = fx.ui.rect(fx.view).unwrap().h - 12.0;
    assert_eq!(offset(&fx).y, visible, "a page is the visible height");
}

impl Canvas {
    fn grow(&mut self, ctx: &mut zonus_ui::WidgetCtx, to: Size) {
        self.0 = to;
        ctx.request_layout();
    }
}

#[test]
fn content_that_grows_gives_the_view_a_longer_range() {
    let mut fx = view(|v| v);
    fx.ui
        .with_widget::<Canvas, _>(fx.content, |c, ctx| c.grow(ctx, Size::new(1000.0, 900.0)));
    fx.ui.frame(fx.win, Instant::now());
    let kind = PointerKind::Wheel {
        delta: ScrollDelta::Pixels(0.0, -10_000.0),
        phase: ScrollPhase::Moved,
    };
    fx.ui.pointer_event(
        fx.win,
        PointerEvent::new(kind, Point::new(50.0, 50.0), Modifiers::default()),
        Instant::now(),
    );
    fx.ui.frame(fx.win, Instant::now());
    let visible = fx.ui.rect(fx.view).unwrap().h - 12.0;
    assert_eq!(
        offset(&fx).y,
        900.0 - visible,
        "the view measured its content again"
    );
}

#[test]
fn after_a_scroll_the_window_goes_idle() {
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Container::new(), Size::new(200.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    ui.set_style(root, taffy::Style::default());
    let grow = taffy::Style {
        flex_grow: 1.0,
        ..Default::default()
    };
    let v = ui.add_child_styled(root, ScrollView::new(), grow).unwrap();
    ui.add_child(
        v,
        VirtualList::new(
            1000,
            20.0,
            Box::new(|i| Box::new(Row(i)) as Box<dyn Widget>),
        ),
    )
    .unwrap();
    ui.frame(win, Instant::now());
    assert!(!ui.needs_frame(win), "idle after the first frame");
    let kind = PointerKind::Wheel {
        delta: ScrollDelta::Pixels(0.0, -300.0),
        phase: ScrollPhase::Moved,
    };
    ui.pointer_event(
        win,
        PointerEvent::new(kind, Point::new(50.0, 50.0), Modifiers::default()),
        Instant::now(),
    );
    let mut frames = 0;
    while ui.needs_frame(win) && frames < 5 {
        ui.frame(win, Instant::now());
        frames += 1;
    }
    assert_eq!(
        frames, 1,
        "one frame settles a scroll, rows made and removed included"
    );
}

#[test]
fn the_bars_draw_with_the_neutral_themes_tokens() {
    let fx = view(|v| v.with_zoom_grips());
    for &bar in fx.ui.children(fx.view).iter().filter(|&&c| c != fx.content) {
        for p in fx.ui.display_list(bar).unwrap().items() {
            if let zonus_ui::Primitive::Rect {
                fill: zonus_ui::Paint::Solid(c),
                ..
            } = p
            {
                assert_ne!(*c, zonus_ui::Theme::MISSING, "a bar drew a missing token");
            }
        }
    }
}

#[test]
fn an_offset_the_app_sets_with_wider_content_is_clamped_by_the_new_width() {
    // What a zoom does: the app widens the content and moves the offset in one go, before any
    // layout knows the new width. The offset must survive to that layout, and be clamped there.
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Container::new(), Size::new(200.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    let grow = taffy::Style {
        flex_grow: 1.0,
        ..Default::default()
    };
    let v = ui.add_child_styled(root, ScrollView::new(), grow).unwrap();
    let rows = Box::new(|i| Box::new(Row(i)) as Box<dyn Widget>);
    let list = ui
        .add_child(v, VirtualList::new(3, 20.0, rows).with_width(400.0))
        .unwrap();
    ui.frame(win, Instant::now());
    ui.with_widget::<VirtualList, _>(list, |l, ctx| l.set_width(ctx, 4000.0));
    ui.with_widget::<ScrollView, _>(v, |s, ctx| s.set_offset(ctx, Point::new(3000.0, 0.0)));
    ui.frame(win, Instant::now());
    assert_eq!(
        ui.widget::<ScrollView>(v).unwrap().offset().x,
        3000.0,
        "beyond the old range"
    );
    ui.with_widget::<ScrollView, _>(v, |s, ctx| s.set_offset(ctx, Point::new(9000.0, 0.0)));
    ui.frame(win, Instant::now());
    assert_eq!(
        ui.widget::<ScrollView>(v).unwrap().offset().x,
        4000.0 - 200.0,
        "clamped by the new one"
    );
    assert_eq!(
        ui.rect(ui.children(list)[0]).unwrap().w,
        4000.0,
        "the rows are as wide as the list"
    );
}

#[test]
fn where_both_bars_meet_the_content_does_not_show_through() {
    let fx = view(|v| v);
    // The corner square, bottom right: 188..200 x 88..100. The topmost widget there is not the
    // content.
    let others: Vec<WidgetId> = fx
        .ui
        .children(fx.view)
        .iter()
        .copied()
        .filter(|&c| c != fx.content)
        .collect();
    let corner = Rect::new(188.0, 88.0, 12.0, 12.0);
    assert!(
        others.iter().any(|&c| fx.ui.rect(c) == Some(corner)),
        "something covers the corner: {:?}",
        others.iter().map(|&c| fx.ui.rect(c)).collect::<Vec<_>>()
    );
}

#[test]
fn a_view_without_its_bar_still_follows_its_synced_partner_to_the_end() {
    // The arrangement's track headers: no bar of their own, scrolled by the lanes beside them.
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Container::new(), Size::new(400.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    ui.set_style(root, taffy::Style::default());
    let half = taffy::Style {
        flex_grow: 1.0,
        flex_basis: taffy::Dimension::length(0.0),
        ..Default::default()
    };
    let headers = ScrollView::new()
        .synced("t", Axis::Vertical)
        .without_bar(Axis::Vertical);
    let left = ui.add_child_styled(root, headers, half.clone()).unwrap();
    ui.add_child(left, Canvas(Size::new(100.0, 300.0))).unwrap();
    let right = ui
        .add_child_styled(root, ScrollView::new().synced("t", Axis::Vertical), half)
        .unwrap();
    ui.add_child(right, Canvas(Size::new(500.0, 300.0)))
        .unwrap();
    ui.frame(win, Instant::now());
    let shown: Vec<Rect> = ui
        .children(left)
        .iter()
        .filter_map(|&c| ui.rect(c))
        .filter(|r| !r.is_empty() && r.w < 50.0)
        .collect();
    assert!(shown.is_empty(), "no bar on the headers: {shown:?}");
    let kind = PointerKind::Wheel {
        delta: ScrollDelta::Pixels(0.0, -1000.0),
        phase: ScrollPhase::Moved,
    };
    ui.pointer_event(
        win,
        PointerEvent::new(kind, Point::new(50.0, 50.0), Modifiers::default()),
        Instant::now(),
    );
    ui.frame(win, Instant::now());
    let (l, r) = (
        ui.widget::<ScrollView>(left).unwrap().offset().y,
        ui.widget::<ScrollView>(right).unwrap().offset().y,
    );
    assert_eq!(
        (l, r),
        (212.0, 212.0),
        "the headers reach the lanes' end, which their bar shortens"
    );
}
