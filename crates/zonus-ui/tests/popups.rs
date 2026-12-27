//! Popups: placed beside their anchor inside the window (flipping and clamping), drawn and hit
//! above the content, closed by a press outside or Escape, with the focus handed back, actions
//! reaching the owner, nested popups, and their owner's lifetime.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use zonus_ui::{
    Action, Container, EventCtx, Key, KeyEvent, MeasureCtx, Modifiers, NamedKey, PaintCtx,
    Placement, Point, PointerButton, PointerEvent, PointerKind, Rect, Size, Ui, Widget, WidgetCtx,
    WidgetId, WindowKey, taffy, tokens,
};

type Log = Rc<RefCell<Vec<String>>>;

/// A box of a given size that reports a press as an action, and can grow.
struct Boxy {
    size: Size,
    focusable: bool,
}

#[derive(Debug, PartialEq)]
struct Poked;

impl Boxy {
    fn new(w: f32, h: f32) -> Self {
        Self {
            size: Size::new(w, h),
            focusable: false,
        }
    }

    fn grow(&mut self, ctx: &mut WidgetCtx, to: Size) {
        self.size = to;
        ctx.request_layout();
    }
}

impl Widget for Boxy {
    fn measure(
        &mut self,
        _: &mut MeasureCtx,
        _: taffy::Size<Option<f32>>,
        _: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        self.size
    }

    fn accepts_focus(&self) -> bool {
        self.focusable
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if matches!(e.kind, PointerKind::Down(_)) && ctx.phase() == zonus_ui::Phase::Target {
            ctx.set_handled();
            ctx.submit(Poked);
        }
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let c = ctx.colour(tokens::PANEL, ctx.state());
        ctx.fill(ctx.bounds(), c);
    }
}

/// The widget that opens popups: it logs what reaches it.
struct Owner {
    log: Log,
}

impl Widget for Owner {
    fn accepts_focus(&self) -> bool {
        true
    }

    fn on_pointer(&mut self, _ctx: &mut EventCtx, e: &PointerEvent) {
        if matches!(e.kind, PointerKind::Down(_)) {
            self.log.borrow_mut().push("owner pressed".into());
        }
    }

    fn on_child_action(&mut self, _: &mut EventCtx, action: &Action) -> bool {
        if action.get::<Poked>().is_some() {
            self.log.borrow_mut().push("owner got poked".into());
            return true;
        }
        false
    }

    fn on_popup_closed(&mut self, _: &mut EventCtx, _popup: WidgetId) {
        self.log.borrow_mut().push("owner: popup closed".into());
    }
}

struct Fx {
    ui: Ui,
    win: WindowKey,
    owner: WidgetId,
    log: Log,
}

/// A 400x300 window with the owner at (100, 100) 80x20.
fn fx() -> Fx {
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Container::new(), Size::new(400.0, 300.0), 1.0);
    let root = ui.root(win).unwrap();
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let owner = ui.add_child(root, Owner { log: log.clone() }).unwrap();
    ui.set_style(
        owner,
        taffy::Style {
            position: taffy::Position::Relative,
            margin: taffy::Rect {
                left: taffy::LengthPercentageAuto::length(100.0),
                top: taffy::LengthPercentageAuto::length(100.0),
                right: taffy::LengthPercentageAuto::auto(),
                bottom: taffy::LengthPercentageAuto::auto(),
            },
            size: taffy::Size {
                width: taffy::Dimension::length(80.0),
                height: taffy::Dimension::length(20.0),
            },
            ..Default::default()
        },
    );
    ui.frame(win, Instant::now());
    assert_eq!(ui.rect(owner), Some(Rect::new(100.0, 100.0, 80.0, 20.0)));
    Fx {
        ui,
        win,
        owner,
        log,
    }
}

impl Fx {
    fn open(&mut self, w: f32, h: f32, placement: Placement) -> WidgetId {
        let anchor = self.ui.rect(self.owner).unwrap();
        let p = self
            .ui
            .open_popup(self.owner, Boxy::new(w, h), anchor, placement)
            .unwrap();
        self.ui.frame(self.win, Instant::now());
        p
    }

    fn press(&mut self, x: f32, y: f32) -> bool {
        let down = PointerEvent::new(
            PointerKind::Down(PointerButton::Primary),
            Point::new(x, y),
            Modifiers::default(),
        );
        let handled = self.ui.pointer_event(self.win, down, Instant::now());
        let up = PointerEvent::new(
            PointerKind::Up(PointerButton::Primary),
            Point::new(x, y),
            Modifiers::default(),
        );
        self.ui.pointer_event(self.win, up, Instant::now());
        self.ui.frame(self.win, Instant::now());
        handled
    }

    fn key(&mut self, k: NamedKey) -> bool {
        let handled = self.ui.key_event(
            self.win,
            KeyEvent::press(Key::Named(k), Modifiers::default()),
            Instant::now(),
        );
        self.ui.frame(self.win, Instant::now());
        handled
    }

    fn log(&self) -> Vec<String> {
        std::mem::take(&mut *self.log.borrow_mut())
    }
}

#[test]
fn a_popup_opens_beside_its_anchor_above_the_content() {
    let mut fx = fx();
    let p = fx.open(120.0, 50.0, Placement::Below);
    assert_eq!(
        fx.ui.rect(p),
        Some(Rect::new(100.0, 120.0, 120.0, 50.0)),
        "below, left edges aligned, sized by its content"
    );
    assert_eq!(fx.ui.popups(fx.win), [p]);
    assert_eq!(
        fx.ui.hit_test(fx.win, Point::new(150.0, 140.0)),
        Some(p),
        "it is hit above the content"
    );
    let order = fx.ui.paint_order(fx.win);
    let (owner_at, popup_at) = (
        order.iter().position(|&i| i == fx.owner),
        order.iter().position(|&i| i == p),
    );
    assert!(popup_at > owner_at, "and drawn above it: {order:?}");
    for (placement, want) in [
        (Placement::Above, Rect::new(100.0, 50.0, 120.0, 50.0)),
        (Placement::Right, Rect::new(180.0, 100.0, 120.0, 50.0)),
        (Placement::Left, Rect::new(0.0, 100.0, 100.0, 50.0)),
        (Placement::At, Rect::new(100.0, 100.0, 120.0, 50.0)),
    ] {
        let mut fx = self::fx();
        let p = fx.open(
            if placement == Placement::Left {
                100.0
            } else {
                120.0
            },
            50.0,
            placement,
        );
        assert_eq!(fx.ui.rect(p), Some(want), "{placement:?}");
    }
}

#[test]
fn a_popup_without_room_flips_and_stays_inside_the_window() {
    let mut fx = fx();
    // Above, 150 px would start at -50; below there is room: flipped below.
    let p = fx.open(60.0, 150.0, Placement::Above);
    let r = fx.ui.rect(p).unwrap();
    assert_eq!(r.y, 120.0, "flipped below: {r:?}");
    // 200 px fits neither side (180 below, 100 above): it stays on the roomier side, below, and is
    // held inside the window.
    let mut fx = self::fx();
    let p = fx.open(60.0, 200.0, Placement::Below);
    let r = fx.ui.rect(p).unwrap();
    assert_eq!((r.y, r.bottom()), (100.0, 300.0), "held inside: {r:?}");
    // 350 px wide from x 100 would end at 450: moved left to end at the window's edge.
    let mut fx = self::fx();
    let p = fx.open(350.0, 40.0, Placement::Below);
    let r = fx.ui.rect(p).unwrap();
    assert_eq!((r.x, r.right(), r.y), (50.0, 400.0, 120.0), "{r:?}");
    // Left of the anchor with no room there but room to its right: flipped right.
    let mut fx = self::fx();
    let p = fx.open(150.0, 40.0, Placement::Left);
    let r = fx.ui.rect(p).unwrap();
    assert_eq!(r.x, 180.0, "flipped to the right: {r:?}");
}

#[test]
fn a_press_outside_closes_it_without_reaching_what_is_under_it() {
    let mut fx = fx();
    let p = fx.open(120.0, 50.0, Placement::Below);
    fx.log();
    assert!(fx.press(140.0, 110.0), "the press was taken");
    assert!(fx.ui.popups(fx.win).is_empty(), "the popup closed");
    assert!(!fx.ui.contains(p), "and is gone");
    assert_eq!(
        fx.log(),
        ["owner: popup closed"],
        "the press on the owner itself did not reach it"
    );
    assert!(!fx.ui.needs_frame(fx.win));
}

#[test]
fn a_press_inside_keeps_it_open_and_its_actions_reach_the_owner() {
    let mut fx = fx();
    let p = fx.open(120.0, 50.0, Placement::Below);
    fx.log();
    fx.press(150.0, 140.0);
    assert_eq!(fx.ui.popups(fx.win), [p]);
    assert_eq!(
        fx.log(),
        ["owner got poked"],
        "the popup's action bubbled to its owner"
    );
    assert!(fx.ui.take_actions().is_empty(), "which took it");
}

#[test]
fn escape_closes_the_top_popup_and_the_focus_goes_back() {
    let mut fx = fx();
    fx.ui.focus(fx.owner);
    let anchor = fx.ui.rect(fx.owner).unwrap();
    let boxy = Boxy {
        size: Size::new(50.0, 50.0),
        focusable: true,
    };
    let p = fx
        .ui
        .open_popup(fx.owner, boxy, anchor, Placement::Below)
        .unwrap();
    fx.ui.frame(fx.win, Instant::now());
    assert_eq!(
        fx.ui.focused(fx.win),
        Some(p),
        "a focusable popup takes the focus"
    );
    assert!(fx.key(NamedKey::Escape));
    assert!(fx.ui.popups(fx.win).is_empty());
    assert_eq!(
        fx.ui.focused(fx.win),
        Some(fx.owner),
        "and gives it back to where it was"
    );
    assert!(
        !fx.key(NamedKey::Escape),
        "with nothing open, Escape is not taken"
    );
}

#[test]
fn a_popup_opened_from_a_popup_closes_alone_on_a_press_in_its_parent() {
    let mut fx = fx();
    let first = fx.open(120.0, 100.0, Placement::Below);
    let anchor = fx.ui.rect(first).unwrap();
    let second = fx
        .ui
        .open_popup(first, Boxy::new(60.0, 60.0), anchor, Placement::Right)
        .unwrap();
    fx.ui.frame(fx.win, Instant::now());
    assert_eq!(fx.ui.popups(fx.win), [first, second]);
    fx.press(110.0, 130.0);
    assert_eq!(
        fx.ui.popups(fx.win),
        [first],
        "a press in the parent closes what is above it"
    );
    fx.press(390.0, 290.0);
    assert!(
        fx.ui.popups(fx.win).is_empty(),
        "a press outside both closes all"
    );
}

#[test]
fn a_popup_closes_with_its_owner_and_follows_its_contents_size() {
    let mut fx = fx();
    let p = fx.open(120.0, 50.0, Placement::Below);
    fx.ui
        .with_widget::<Boxy, _>(p, |b, ctx| b.grow(ctx, Size::new(150.0, 70.0)));
    fx.ui.frame(fx.win, Instant::now());
    assert_eq!(
        fx.ui.rect(p).unwrap().size(),
        Size::new(150.0, 70.0),
        "it was measured again"
    );
    fx.ui.remove(fx.owner);
    fx.ui.frame(fx.win, Instant::now());
    assert!(
        fx.ui.popups(fx.win).is_empty() && !fx.ui.contains(p),
        "an owner takes its popups along"
    );
}

#[test]
fn assistive_technologies_find_a_new_popup_in_the_window() {
    let mut fx = fx();
    fx.ui.access_update(fx.win, true);
    let p = fx.open(120.0, 50.0, Placement::Below);
    let update = fx
        .ui
        .access_update(fx.win, false)
        .expect("the popup is new");
    // Its parent (the popup layer, which AccessKit sees through) says it has one more child.
    assert!(
        update
            .nodes
            .iter()
            .any(|(_, n)| n.children().contains(&p.access_id())),
        "a parent lists it"
    );
    assert!(update.nodes.iter().any(|(id, _)| *id == p.access_id()));
}

#[test]
fn a_windows_popups_have_a_layer_and_bounds_for_a_surface_of_their_own() {
    // Lane G: a popup over a plug-in's editor goes on its own OS window; the adapter needs where
    // the popups are and which part of the tree they are.
    let mut fx = fx();
    assert_eq!(fx.ui.popup_bounds(fx.win), None, "none open");
    let menu = fx.open(120.0, 80.0, Placement::Below);
    let sub = {
        let anchor = fx.ui.rect(menu).unwrap();
        let p = fx
            .ui
            .open_popup(menu, Boxy::new(60.0, 40.0), anchor, Placement::Right)
            .unwrap();
        fx.ui.frame(fx.win, Instant::now());
        p
    };
    let (a, b) = (fx.ui.rect(menu).unwrap(), fx.ui.rect(sub).unwrap());
    let bounds = fx.ui.popup_bounds(fx.win).unwrap();
    assert!(
        bounds.contains_rect(&a) && bounds.contains_rect(&b),
        "{bounds:?} holds {a:?} and {b:?}"
    );
    let layer = fx.ui.popup_layer(fx.win).unwrap();
    assert_eq!(fx.ui.parent(menu), Some(layer));
    assert!(fx.ui.paint_order(fx.win).contains(&layer));
    // The owner window moved or lost the focus: every popup closes, the owner told.
    fx.log();
    fx.ui.close_popups(fx.win);
    fx.ui.frame(fx.win, Instant::now());
    assert!(fx.ui.popups(fx.win).is_empty());
    assert_eq!(fx.ui.popup_bounds(fx.win), None);
    assert!(
        fx.log().iter().any(|l| l.contains("closed")),
        "the owner heard it"
    );
}
