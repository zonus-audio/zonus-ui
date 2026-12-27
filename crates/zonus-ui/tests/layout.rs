//! Layout on taffy: flex and grid placement, measured leaves, pixel snapping, and relayout that
//! touches only what changed.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use zonus_ui::taffy::{self, prelude::*};
use zonus_ui::{Container, LayoutCtx, Rect, Size, Ui, Widget, WidgetId, WindowKey};

type Log = Rc<RefCell<Vec<String>>>;

/// A leaf with an intrinsic size, logging every measure and layout.
struct Leaf {
    name: &'static str,
    log: Log,
    want: zonus_ui::Size,
}

impl Widget for Leaf {
    fn measure(
        &mut self,
        _ctx: &mut zonus_ui::MeasureCtx,
        known: taffy::Size<Option<f32>>,
        _available: taffy::Size<AvailableSpace>,
    ) -> Size {
        self.log.borrow_mut().push(format!("{} measure", self.name));
        Size::new(
            known.width.unwrap_or(self.want.w),
            known.height.unwrap_or(self.want.h),
        )
    }

    fn layout(&mut self, _ctx: &mut LayoutCtx, size: Size) {
        self.log
            .borrow_mut()
            .push(format!("{} layout {}x{}", self.name, size.w, size.h));
    }
}

struct Fixture {
    ui: Ui,
    win: WindowKey,
    log: Log,
}

impl Fixture {
    /// A window whose root is a taffy container with `style`, at scale 1.
    fn new(size: Size, style: Style) -> Self {
        Self::with_scale(size, style, 1.0)
    }

    fn with_scale(size: Size, style: Style, scale: f32) -> Self {
        let mut ui = Ui::new(Instant::now());
        let win = ui.add_window(Container::new(), size, scale);
        let root = ui.root(win).unwrap();
        ui.set_style(root, style);
        Self {
            ui,
            win,
            log: Rc::new(RefCell::new(Vec::new())),
        }
    }

    fn root(&self) -> WidgetId {
        self.ui.root(self.win).unwrap()
    }

    fn leaf(
        &mut self,
        parent: WidgetId,
        name: &'static str,
        w: f32,
        h: f32,
        style: Style,
    ) -> WidgetId {
        let leaf = Leaf {
            name,
            log: self.log.clone(),
            want: Size::new(w, h),
        };
        self.ui.add_child_styled(parent, leaf, style).unwrap()
    }

    fn frame(&mut self) -> zonus_ui::FrameReport {
        self.ui.frame(self.win, Instant::now())
    }

    fn take_log(&self) -> Vec<String> {
        std::mem::take(&mut *self.log.borrow_mut())
    }

    fn rect(&self, id: WidgetId) -> Rect {
        self.ui.rect(id).unwrap()
    }
}

fn row(gap: f32, padding: f32) -> Style {
    Style {
        display: Display::Flex,
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::START,
        gap: taffy::Size {
            width: length(gap),
            height: length(gap),
        },
        padding: taffy::Rect {
            left: length(padding),
            right: length(padding),
            top: length(padding),
            bottom: length(padding),
        },
        ..Style::DEFAULT
    }
}

#[test]
fn a_flex_row_places_measured_children_and_grows_the_flexible_one() {
    let mut f = Fixture::new(Size::new(300.0, 100.0), row(10.0, 5.0));
    let root = f.root();
    let a = f.leaf(root, "a", 40.0, 20.0, Style::DEFAULT);
    let b = f.leaf(
        root,
        "b",
        0.0,
        30.0,
        Style {
            flex_grow: 1.0,
            ..Style::DEFAULT
        },
    );
    let c = f.leaf(root, "c", 60.0, 10.0, Style::DEFAULT);
    f.frame();
    // Inner width 290; fixed 40 + 60 + two gaps of 10 leave 170 for b.
    assert_eq!(f.rect(a), Rect::new(5.0, 5.0, 40.0, 20.0));
    assert_eq!(f.rect(b), Rect::new(55.0, 5.0, 170.0, 30.0));
    assert_eq!(f.rect(c), Rect::new(235.0, 5.0, 60.0, 10.0));
}

#[test]
fn a_grid_splits_its_tracks_by_fractions() {
    let style = Style {
        display: Display::Grid,
        grid_template_columns: vec![fr(1.0), fr(3.0)],
        grid_template_rows: vec![length(20.0), fr(1.0)],
        ..Style::DEFAULT
    };
    let mut f = Fixture::new(Size::new(400.0, 100.0), style);
    let root = f.root();
    let cells: Vec<_> = (0..4)
        .map(|_| f.leaf(root, "cell", 0.0, 0.0, Style::DEFAULT))
        .collect();
    f.frame();
    let got: Vec<Rect> = cells.iter().map(|&c| f.rect(c)).collect();
    assert_eq!(
        got,
        [
            Rect::new(0.0, 0.0, 100.0, 20.0),
            Rect::new(100.0, 0.0, 300.0, 20.0),
            Rect::new(0.0, 20.0, 100.0, 80.0),
            Rect::new(100.0, 20.0, 300.0, 80.0)
        ]
    );
}

#[test]
fn nested_containers_are_one_region_and_place_in_window_coordinates() {
    let column = Style {
        display: Display::Flex,
        flex_direction: FlexDirection::Column,
        ..Style::DEFAULT
    };
    let mut f = Fixture::new(Size::new(200.0, 200.0), column);
    let root = f.root();
    let header = f.leaf(root, "header", 0.0, 30.0, Style::DEFAULT);
    let body =
        f.ui.add_child_styled(
            root,
            Container::new(),
            Style {
                flex_grow: 1.0,
                ..row(0.0, 10.0)
            },
        )
        .unwrap();
    let inner = f.leaf(body, "inner", 50.0, 25.0, Style::DEFAULT);
    f.frame();
    assert_eq!(f.rect(header), Rect::new(0.0, 0.0, 200.0, 30.0));
    assert_eq!(f.rect(body), Rect::new(0.0, 30.0, 200.0, 170.0));
    assert_eq!(
        f.rect(inner),
        Rect::new(10.0, 40.0, 50.0, 25.0),
        "inside body's padding"
    );
}

#[test]
fn a_widget_that_lays_out_its_own_children_gets_the_size_taffy_gave_it() {
    let mut f = Fixture::new(Size::new(100.0, 50.0), row(0.0, 0.0));
    let root = f.root();
    f.leaf(
        root,
        "custom",
        0.0,
        0.0,
        Style {
            flex_grow: 1.0,
            align_self: Some(AlignSelf::STRETCH),
            ..Style::DEFAULT
        },
    );
    f.frame();
    let log = f.take_log();
    assert!(
        log.contains(&"custom layout 100x50".to_string()),
        "log: {log:?}"
    );
}

#[test]
fn a_leaf_that_grows_moves_its_siblings_without_measuring_them_again() {
    let mut f = Fixture::new(Size::new(300.0, 100.0), row(0.0, 0.0));
    let root = f.root();
    let a = f.leaf(root, "a", 40.0, 20.0, Style::DEFAULT);
    let b = f.leaf(root, "b", 30.0, 20.0, Style::DEFAULT);
    f.frame();
    f.take_log();

    f.ui.with_widget::<Leaf, _>(a, |leaf, ctx| {
        leaf.want = Size::new(70.0, 20.0);
        ctx.request_layout();
    });
    let report = f.frame();
    let log = f.take_log();
    assert_eq!(
        f.rect(b),
        Rect::new(70.0, 0.0, 30.0, 20.0),
        "b moved right by 30"
    );
    assert!(
        report.repainted.contains(&a),
        "a grew, so it repaints: {:?}",
        report.repainted
    );
    assert!(
        !log.iter().any(|l| l.starts_with("b measure")),
        "b answered from the cache: {log:?}"
    );
    assert!(
        log.iter().any(|l| l.starts_with("a measure")),
        "a measured again: {log:?}"
    );
    assert!(
        report.moved.contains(&b) && report.moved.contains(&a),
        "moved: {:?}",
        report.moved
    );
    assert!(
        !report.repainted.contains(&b),
        "b is not repainted, only moved: {:?}",
        report.repainted
    );
}

#[test]
fn a_change_in_one_region_does_not_touch_another() {
    // A root that lays out its children itself, holding two taffy regions side by side.
    struct Split;
    impl Widget for Split {
        fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
            let kids = ctx.children();
            ctx.place_child(kids[0], Rect::new(0.0, 0.0, size.w / 2.0, size.h));
            ctx.place_child(kids[1], Rect::new(size.w / 2.0, 0.0, size.w / 2.0, size.h));
        }
    }
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Split, Size::new(200.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    let left = ui
        .add_child_styled(root, Container::new(), row(0.0, 0.0))
        .unwrap();
    let right = ui
        .add_child_styled(root, Container::new(), row(0.0, 0.0))
        .unwrap();
    let l = ui
        .add_child(
            left,
            Leaf {
                name: "l",
                log: log.clone(),
                want: Size::new(10.0, 10.0),
            },
        )
        .unwrap();
    ui.add_child(
        right,
        Leaf {
            name: "r",
            log: log.clone(),
            want: Size::new(10.0, 10.0),
        },
    )
    .unwrap();
    ui.frame(win, Instant::now());
    log.borrow_mut().clear();

    ui.with_widget::<Leaf, _>(l, |leaf, ctx| {
        leaf.want = Size::new(20.0, 10.0);
        ctx.request_layout();
    });
    ui.frame(win, Instant::now());
    let got = log.borrow().clone();
    assert!(
        got.iter().all(|e| e.starts_with("l ")),
        "only the left region worked: {got:?}"
    );
    assert_eq!(ui.rect(l).unwrap().w, 20.0);
}

#[test]
fn changing_an_item_style_lays_out_its_container_again() {
    let mut f = Fixture::new(Size::new(100.0, 20.0), row(0.0, 0.0));
    let root = f.root();
    let a = f.leaf(root, "a", 10.0, 20.0, Style::DEFAULT);
    let b = f.leaf(root, "b", 10.0, 20.0, Style::DEFAULT);
    f.frame();
    f.ui.set_style(
        a,
        Style {
            flex_grow: 1.0,
            ..Style::DEFAULT
        },
    );
    f.frame();
    assert_eq!((f.rect(a).w, f.rect(b).x), (90.0, 90.0));
    f.ui.set_style(
        b,
        Style {
            display: Display::None,
            ..Style::DEFAULT
        },
    );
    f.frame();
    assert_eq!(
        (f.rect(a).w, f.rect(b).w),
        (100.0, 0.0),
        "a hidden b takes no space"
    );
}

#[test]
fn layouts_snap_to_physical_pixels_without_gaps() {
    let mut f = Fixture::with_scale(Size::new(100.0, 10.0), row(0.0, 0.0), 2.0);
    let root = f.root();
    let ids: Vec<_> = (0..3)
        .map(|_| {
            f.leaf(
                root,
                "third",
                0.0,
                10.0,
                Style {
                    flex_grow: 1.0,
                    ..Style::DEFAULT
                },
            )
        })
        .collect();
    f.frame();
    let rects: Vec<Rect> = ids.iter().map(|&i| f.rect(i)).collect();
    for r in &rects {
        assert_eq!(
            (r.x * 2.0).fract(),
            0.0,
            "x {} is on the 0.5 px grid: {rects:?}",
            r.x
        );
        assert_eq!(
            (r.w * 2.0).fract(),
            0.0,
            "w {} is on the 0.5 px grid: {rects:?}",
            r.w
        );
    }
    for pair in rects.windows(2) {
        assert_eq!(pair[0].right(), pair[1].x, "no gap or overlap: {rects:?}");
    }
    assert_eq!(
        rects[2].right(),
        100.0,
        "the last edge is the container's: {rects:?}"
    );
}

#[test]
fn adding_a_child_lays_out_its_region_again() {
    let mut f = Fixture::new(Size::new(100.0, 20.0), row(0.0, 0.0));
    let root = f.root();
    let a = f.leaf(
        root,
        "a",
        10.0,
        20.0,
        Style {
            flex_grow: 1.0,
            ..Style::DEFAULT
        },
    );
    f.frame();
    assert_eq!(f.rect(a).w, 100.0);
    let b = f.leaf(root, "b", 30.0, 20.0, Style::DEFAULT);
    f.frame();
    assert_eq!((f.rect(a).w, f.rect(b).x), (70.0, 70.0));
    f.ui.remove(b);
    f.frame();
    assert_eq!(f.rect(a).w, 100.0, "and again after the removal");
}

/// `Display::None` hides a container's whole subtree, as `hide_child` does: its children paint
/// nowhere and leave the access tree (lane G's Inspector drew every hidden row's captions in a
/// heap at the top left), and come back when it shows again.
#[test]
fn display_none_hides_a_containers_subtree() {
    let mut h = zonus_ui_testkit::Harness::new(Size::new(300.0, 200.0));
    let row = h.add_styled(
        Container::new(),
        Style {
            size: taffy::Size {
                width: length(200.0),
                height: length(30.0),
            },
            ..Default::default()
        },
    );
    let caption =
        h.ui.add_child_styled(row, zonus_ui::Label::new("Gain"), Style::default())
            .unwrap();
    h.frame();
    assert!(!h.ui.paint_clip(caption).unwrap().is_empty(), "shown first");
    assert!(
        h.access()
            .find(zonus_ui::accesskit::Role::Label, None)
            .is_some()
    );

    let mut hidden = h.ui.style(row).cloned().unwrap_or_default();
    hidden.display = Display::None;
    h.ui.set_style(row, hidden.clone());
    h.frame();
    let clip = h.ui.paint_clip(caption).unwrap();
    assert!(clip.is_empty(), "the caption paints nowhere: {clip:?}");
    assert!(
        h.access()
            .find(zonus_ui::accesskit::Role::Label, None)
            .is_none(),
        "and is out of the access tree"
    );

    hidden.display = Display::Flex;
    h.ui.set_style(row, hidden);
    h.frame();
    assert!(!h.ui.paint_clip(caption).unwrap().is_empty(), "shown again");
    assert!(
        h.access()
            .find(zonus_ui::accesskit::Role::Label, None)
            .is_some()
    );
}
