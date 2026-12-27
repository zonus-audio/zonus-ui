//! Drag and drop: a source starts a drag when it decides to, targets accept or refuse what is
//! dragged over them, the drop reaches the target and the end reaches the source; Escape cancels;
//! a preview follows the pointer; and a drag goes on into another of our windows.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use zonus_ui::{
    Container, DRAG_DISTANCE, DragData, DragOver, DragPreview, DropEffect, EventCtx, Key, KeyEvent,
    MeasureCtx, Modifiers, NamedKey, Point, PointerButton, PointerEvent, PointerKind, Rect, Size,
    Ui, Widget, WindowKey, taffy,
};

type Log = Rc<RefCell<Vec<String>>>;

fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.borrow_mut())
}

/// A clip being dragged: what the tests' sources carry.
#[derive(Debug, Clone, PartialEq)]
struct Clip(&'static str);

/// Starts a drag of its clip once the pointer moved `DRAG_DISTANCE` with the button down.
struct Source {
    clip: &'static str,
    log: Log,
    down: Option<Point>,
    preview: bool,
}

impl Widget for Source {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        match e.kind {
            PointerKind::Down(PointerButton::Primary) => {
                self.down = Some(e.pos);
                ctx.capture_pointer();
                ctx.set_handled();
            }
            PointerKind::Move => {
                if let Some(d) = self.down
                    && d.distance(e.pos) >= DRAG_DISTANCE
                {
                    self.down = None;
                    let data =
                        DragData::new(Clip(self.clip)).allow(&[DropEffect::Move, DropEffect::Copy]);
                    // Held where it was grabbed: 20 px in from its left, 5 down from its top.
                    let preview = self
                        .preview
                        .then(|| DragPreview::new(Ghost).offset(Point::new(-20.0, -5.0)));
                    ctx.start_drag(data, preview);
                }
            }
            PointerKind::Up(_) => {
                if self.down.take().is_some() {
                    self.log.borrow_mut().push(format!("{} clicked", self.clip));
                }
            }
            _ => {}
        }
    }

    fn on_drag_end(&mut self, _: &mut EventCtx, effect: DropEffect) {
        self.log
            .borrow_mut()
            .push(format!("{} drag ended {effect:?}", self.clip));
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
}

/// Accepts clips (or refuses everything) and logs what reaches it.
struct Target {
    name: &'static str,
    accepts: bool,
    log: Log,
}

impl Widget for Target {
    fn on_drag_over(&mut self, _: &mut EventCtx, over: &DragOver) -> DropEffect {
        if !self.accepts || over.data.get::<Clip>().is_none() {
            return DropEffect::None;
        }
        self.log.borrow_mut().push(format!(
            "{} over {:?} at {},{}",
            self.name, over.proposed, over.pos.x, over.pos.y
        ));
        over.proposed
    }

    fn on_drag_leave(&mut self, _: &mut EventCtx) {
        self.log.borrow_mut().push(format!("{} leave", self.name));
    }

    fn on_drop(
        &mut self,
        _: &mut EventCtx,
        data: &DragData,
        pos: Point,
        effect: DropEffect,
    ) -> bool {
        let clip = data.get::<Clip>().unwrap();
        self.log.borrow_mut().push(format!(
            "{} dropped {} {effect:?} at {},{}",
            self.name, clip.0, pos.x, pos.y
        ));
        true
    }

    fn layout(&mut self, ctx: &mut zonus_ui::LayoutCtx, _: Size) {
        // An inner target, if any, sits at (10, 10) 40x40.
        for c in ctx.children() {
            ctx.place_child(c, Rect::new(10.0, 10.0, 40.0, 40.0));
        }
    }
}

struct Fx {
    ui: Ui,
    win: WindowKey,
    log: Log,
}

/// A 400x100 window: the source at 0..100, target A (accepts) at 100..200 with a refusing inner
/// target, target B (accepts) at 200..300, and a refusing target C at 300..400.
fn fx(preview: bool) -> Fx {
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Container::new(), Size::new(400.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    ui.add_child_styled(
        root,
        Source {
            clip: "kick",
            log: log.clone(),
            down: None,
            preview,
        },
        cell(),
    )
    .unwrap();
    let a = ui
        .add_child_styled(
            root,
            Target {
                name: "A",
                accepts: true,
                log: log.clone(),
            },
            cell(),
        )
        .unwrap();
    ui.add_child(
        a,
        Target {
            name: "inner",
            accepts: false,
            log: log.clone(),
        },
    )
    .unwrap();
    ui.add_child_styled(
        root,
        Target {
            name: "B",
            accepts: true,
            log: log.clone(),
        },
        cell(),
    )
    .unwrap();
    ui.add_child_styled(
        root,
        Target {
            name: "C",
            accepts: false,
            log: log.clone(),
        },
        cell(),
    )
    .unwrap();
    ui.frame(win, Instant::now());
    Fx { ui, win, log }
}

/// A 100x100 cell of the window's flex row.
fn cell() -> taffy::Style {
    taffy::Style {
        flex_shrink: 0.0,
        size: taffy::Size {
            width: taffy::Dimension::length(100.0),
            height: taffy::Dimension::length(100.0),
        },
        ..Default::default()
    }
}

fn ev(kind: PointerKind, x: f32, y: f32, m: Modifiers) -> PointerEvent {
    PointerEvent::new(kind, Point::new(x, y), m)
}

impl Fx {
    fn pointer(&mut self, win: WindowKey, kind: PointerKind, x: f32, y: f32, m: Modifiers) -> bool {
        let h = self
            .ui
            .pointer_event(win, ev(kind, x, y, m), Instant::now());
        self.ui.frame(win, Instant::now());
        h
    }

    /// Press on the source and move far enough to start dragging.
    fn start(&mut self) {
        let w = self.win;
        self.pointer(
            w,
            PointerKind::Down(PointerButton::Primary),
            50.0,
            50.0,
            Modifiers::default(),
        );
        self.pointer(
            w,
            PointerKind::Move,
            50.0 + DRAG_DISTANCE,
            50.0,
            Modifiers::default(),
        );
        assert!(self.ui.is_dragging(), "the source started a drag");
    }

    fn move_to(&mut self, x: f32, y: f32) {
        let w = self.win;
        self.pointer(w, PointerKind::Move, x, y, Modifiers::default());
    }

    fn release(&mut self, x: f32, y: f32) {
        let w = self.win;
        self.pointer(
            w,
            PointerKind::Up(PointerButton::Primary),
            x,
            y,
            Modifiers::default(),
        );
    }
}

#[test]
fn a_drag_reaches_a_target_that_accepts_and_the_drop_lands_there() {
    let mut fx = fx(false);
    fx.start();
    fx.move_to(260.0, 30.0);
    assert_eq!(
        take(&fx.log),
        ["B over Move at 60,30"],
        "in the target's coordinates; moving is the default"
    );
    fx.move_to(270.0, 40.0);
    fx.release(270.0, 40.0);
    assert_eq!(
        take(&fx.log),
        [
            "B over Move at 70,40",
            "B dropped kick Move at 70,40",
            "kick drag ended Move"
        ],
    );
    assert!(!fx.ui.is_dragging());
    assert!(!fx.ui.needs_frame(fx.win));
}

#[test]
fn a_press_that_does_not_move_far_stays_a_click() {
    let mut fx = fx(false);
    let w = fx.win;
    fx.pointer(
        w,
        PointerKind::Down(PointerButton::Primary),
        50.0,
        50.0,
        Modifiers::default(),
    );
    fx.pointer(w, PointerKind::Move, 51.0, 51.0, Modifiers::default());
    fx.release(51.0, 51.0);
    assert!(!fx.ui.is_dragging());
    assert_eq!(take(&fx.log), ["kick clicked"]);
}

#[test]
fn a_refusing_widget_passes_the_drag_to_its_ancestors_and_targets_hear_leaving() {
    let mut fx = fx(false);
    fx.start();
    fx.move_to(120.0, 20.0);
    assert_eq!(
        take(&fx.log),
        ["A over Move at 20,20"],
        "the refusing inner target let A take it"
    );
    fx.move_to(250.0, 20.0);
    assert_eq!(take(&fx.log), ["A leave", "B over Move at 50,20"]);
    fx.move_to(350.0, 20.0);
    assert_eq!(take(&fx.log), ["B leave"], "C refuses: no target");
    assert_eq!(
        fx.ui.cursor(fx.win),
        zonus_ui::CursorIcon::NotAllowed,
        "and the cursor says so"
    );
    fx.release(350.0, 20.0);
    assert_eq!(
        take(&fx.log),
        ["kick drag ended None"],
        "a drop on nothing is no drop"
    );
}

#[test]
fn the_copy_modifier_proposes_a_copy() {
    let mut fx = fx(false);
    fx.start();
    let copy = if cfg!(target_os = "macos") {
        Modifiers {
            alt: true,
            ..Modifiers::default()
        }
    } else {
        Modifiers {
            ctrl: true,
            ..Modifiers::default()
        }
    };
    let w = fx.win;
    fx.pointer(w, PointerKind::Move, 250.0, 20.0, copy);
    assert_eq!(take(&fx.log), ["B over Copy at 50,20"]);
    assert_eq!(fx.ui.cursor(fx.win), zonus_ui::CursorIcon::Copy);
    fx.pointer(
        w,
        PointerKind::Up(PointerButton::Primary),
        250.0,
        20.0,
        copy,
    );
    assert_eq!(
        take(&fx.log),
        ["B dropped kick Copy at 50,20", "kick drag ended Copy"]
    );
}

#[test]
fn escape_cancels_the_drag_and_the_release_after_it_does_nothing() {
    let mut fx = fx(false);
    fx.start();
    fx.move_to(250.0, 20.0);
    take(&fx.log);
    assert!(fx.ui.key_event(
        fx.win,
        KeyEvent::press(Key::Named(NamedKey::Escape), Modifiers::default()),
        Instant::now()
    ));
    assert!(!fx.ui.is_dragging());
    assert_eq!(take(&fx.log), ["B leave", "kick drag ended None"]);
    fx.release(250.0, 20.0);
    assert!(take(&fx.log).is_empty(), "no drop and no click");
}

#[test]
fn a_preview_follows_the_pointer_and_goes_with_the_drag() {
    let mut fx = fx(true);
    fx.start();
    fx.move_to(250.0, 20.0);
    let preview = fx.ui.drag_preview(fx.win).expect("a preview");
    let r = fx.ui.rect(preview).unwrap();
    assert_eq!(
        r.origin(),
        Point::new(230.0, 15.0),
        "held under the pointer where the source said, not beside it (the user saw a clip's preview a lane below its drop)"
    );
    // Near the window's edge it is not flipped, as a popup would be: it stays under the pointer.
    fx.move_to(395.0, 95.0);
    assert_eq!(
        fx.ui.rect(preview).unwrap().origin(),
        Point::new(375.0, 90.0)
    );
    assert_ne!(
        fx.ui.hit_test(fx.win, Point::new(r.x + 1.0, r.y + 1.0)),
        Some(preview),
        "and never in the way"
    );
    fx.release(250.0, 20.0);
    assert!(!fx.ui.contains(preview), "gone after the drop");
}

#[test]
fn a_drag_goes_on_into_another_window_where_the_platform_says_where_windows_are() {
    let mut fx = fx(false);
    let log = fx.log.clone();
    let second = fx
        .ui
        .add_window(Container::new(), Size::new(200.0, 100.0), 1.0);
    let root = fx.ui.root(second).unwrap();
    fx.ui
        .add_child_styled(
            root,
            Target {
                name: "D",
                accepts: true,
                log: log.clone(),
            },
            cell(),
        )
        .unwrap();
    fx.ui.frame(second, Instant::now());
    // The first window at (0, 0) on the screen, the second at (500, 300).
    fx.ui
        .set_window_position(fx.win, Some(Point::new(0.0, 0.0)));
    fx.ui
        .set_window_position(second, Some(Point::new(500.0, 300.0)));
    fx.start();
    // The source window still gets the events (it has the pointer); (540, 320) in its coordinates
    // is (40, 20) in the second window's.
    fx.move_to(540.0, 320.0);
    assert_eq!(take(&log), ["D over Move at 40,20"]);
    fx.release(540.0, 320.0);
    assert_eq!(
        take(&log),
        ["D dropped kick Move at 40,20", "kick drag ended Move"]
    );
}

#[test]
fn a_layer_of_the_screen_overlay_over_both_windows_is_never_the_drags_target() {
    // A send cable is drawn on the overlay while its drag goes on: the layer covers the screen,
    // and was found first, ahead of the window under the pointer, before it was skipped.
    let mut fx = fx(false);
    let log = fx.log.clone();
    struct Nothing;
    impl zonus_ui::ScreenPaint for Nothing {
        fn paint(&mut self, _: &mut zonus_ui::PaintCtx) {}
    }
    fx.ui.show_screen_overlay(Nothing);
    let layer = fx
        .ui
        .add_screen_layer(Point::ZERO, Size::new(3000.0, 2000.0), 1.0)
        .unwrap();
    fx.ui.set_window_position(layer, Some(Point::ZERO));
    let second = fx
        .ui
        .add_window(Container::new(), Size::new(200.0, 100.0), 1.0);
    let root = fx.ui.root(second).unwrap();
    fx.ui
        .add_child_styled(
            root,
            Target {
                name: "D",
                accepts: true,
                log: log.clone(),
            },
            cell(),
        )
        .unwrap();
    fx.ui.frame(second, Instant::now());
    fx.ui
        .set_window_position(fx.win, Some(Point::new(0.0, 0.0)));
    fx.ui
        .set_window_position(second, Some(Point::new(500.0, 300.0)));
    fx.start();
    fx.move_to(540.0, 320.0);
    assert_eq!(take(&log), ["D over Move at 40,20"]);
}

#[test]
fn a_move_reported_by_another_window_drags_over_that_window() {
    // Where the platform gives no window positions (Wayland) but tells which window the pointer is
    // over, the move arrives from that window.
    let mut fx = fx(false);
    let log = fx.log.clone();
    let second = fx
        .ui
        .add_window(Container::new(), Size::new(200.0, 100.0), 1.0);
    let root = fx.ui.root(second).unwrap();
    fx.ui
        .add_child_styled(
            root,
            Target {
                name: "D",
                accepts: true,
                log: log.clone(),
            },
            cell(),
        )
        .unwrap();
    fx.ui.frame(second, Instant::now());
    fx.start();
    fx.pointer(second, PointerKind::Move, 40.0, 20.0, Modifiers::default());
    assert_eq!(take(&log), ["D over Move at 40,20"]);
    fx.pointer(
        second,
        PointerKind::Up(PointerButton::Primary),
        40.0,
        20.0,
        Modifiers::default(),
    );
    assert_eq!(
        take(&log),
        ["D dropped kick Move at 40,20", "kick drag ended Move"]
    );
}

#[test]
fn without_window_positions_a_drag_outside_its_window_has_no_target() {
    let mut fx = fx(false);
    let second = fx
        .ui
        .add_window(Container::new(), Size::new(200.0, 100.0), 1.0);
    let root = fx.ui.root(second).unwrap();
    fx.ui
        .add_child_styled(
            root,
            Target {
                name: "D",
                accepts: true,
                log: fx.log.clone(),
            },
            cell(),
        )
        .unwrap();
    fx.ui.frame(second, Instant::now());
    fx.start();
    fx.move_to(540.0, 320.0);
    fx.release(540.0, 320.0);
    assert_eq!(take(&fx.log), ["kick drag ended None"]);
}
