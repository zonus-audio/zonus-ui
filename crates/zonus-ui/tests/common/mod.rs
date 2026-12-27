//! Test widgets and helpers shared by the core tests. Every test drives the public `Ui` API, the
//! same entry points a platform adapter calls.

#![allow(dead_code)]

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use zonus_ui::{
    Colour, CursorIcon, EventCtx, LayoutCtx, Modifiers, PaintCtx, Phase, Point, PointerButton,
    PointerEvent, PointerKind, Rect, ScrollDelta, ScrollPhase, Size, TimerId, Ui, Widget, WidgetId,
    WindowKey, accesskit,
};

pub type Log = Rc<RefCell<Vec<String>>>;

pub fn log() -> Log {
    Rc::new(RefCell::new(Vec::new()))
}

pub fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.borrow_mut())
}

/// A widget that records what happens to it and does what its fields say.
pub struct Probe {
    pub name: &'static str,
    pub log: Log,
    /// Child rectangles, in order of `add_child`; children beyond the list fill the probe.
    pub places: Vec<Rect>,
    pub colour: Colour,
    pub handle_in: Option<Phase>,
    pub capture_on_down: bool,
    pub cursor: Option<CursorIcon>,
    pub log_pointer_moves: bool,
    pub value: f64,
}

impl Probe {
    pub fn new(name: &'static str, log: &Log) -> Self {
        Self {
            name,
            log: log.clone(),
            places: Vec::new(),
            colour: Colour::rgb(0x336699),
            handle_in: None,
            capture_on_down: false,
            cursor: None,
            log_pointer_moves: false,
            value: 0.0,
        }
    }

    pub fn places(mut self, places: &[Rect]) -> Self {
        self.places = places.to_vec();
        self
    }

    pub fn handle_in(mut self, phase: Phase) -> Self {
        self.handle_in = Some(phase);
        self
    }

    pub fn capturing(mut self) -> Self {
        self.capture_on_down = true;
        self
    }

    pub fn cursor(mut self, c: CursorIcon) -> Self {
        self.cursor = Some(c);
        self
    }

    pub fn logging_moves(mut self) -> Self {
        self.log_pointer_moves = true;
        self
    }

    fn note(&self, what: String) {
        self.log
            .borrow_mut()
            .push(format!("{} {}", self.name, what));
    }
}

/// What a probe reports through `submit`.
#[derive(Debug, Clone, PartialEq)]
pub struct Clicked {
    pub count: u8,
}

impl Widget for Probe {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if self.cursor.is_some() && ctx.phase() == Phase::Target {
            ctx.set_cursor(self.cursor);
        }
        let kind = match e.kind {
            PointerKind::Down(_) => "down",
            PointerKind::Up(_) => "up",
            PointerKind::Move if self.log_pointer_moves => "move",
            PointerKind::Move => return,
            PointerKind::Wheel { .. } => "wheel",
        };
        let local = ctx.local(e.pos);
        self.note(format!(
            "{kind} {:?} at {},{} clicks {}",
            ctx.phase(),
            local.x,
            local.y,
            e.click_count
        ));
        if self.capture_on_down
            && matches!(e.kind, PointerKind::Down(_))
            && ctx.phase() == Phase::Target
        {
            ctx.capture_pointer();
        }
        if matches!(e.kind, PointerKind::Up(_)) && ctx.phase() == Phase::Target {
            ctx.submit(Clicked {
                count: e.click_count,
            });
        }
        if Some(ctx.phase()) == self.handle_in {
            ctx.set_handled();
        }
    }

    fn on_hover(&mut self, _ctx: &mut EventCtx, hovered: bool) {
        self.note(if hovered {
            "enter".into()
        } else {
            "leave".into()
        });
    }

    fn on_capture_lost(&mut self, _ctx: &mut EventCtx) {
        self.note("capture-lost".into());
    }

    fn on_timer(&mut self, _ctx: &mut EventCtx, timer: TimerId) {
        self.note(format!("timer {timer:?}"));
    }

    fn on_anim_frame(&mut self, _ctx: &mut EventCtx, interval: Duration) {
        self.note(format!("anim {}ms", interval.as_millis()));
    }

    fn on_access(&mut self, ctx: &mut EventCtx, request: &accesskit::ActionRequest) {
        if request.action == accesskit::Action::Increment {
            self.value += 1.0;
            ctx.request_access();
        }
        self.note(format!("access {:?}", request.action));
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        self.note(format!("layout {}x{}", size.w, size.h));
        for (i, child) in ctx.children().into_iter().enumerate() {
            let r = self
                .places
                .get(i)
                .copied()
                .unwrap_or(Rect::new(0.0, 0.0, size.w, size.h));
            ctx.place_child(child, r);
        }
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        self.note("paint".into());
        ctx.fill(ctx.bounds(), self.colour);
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Slider
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label(self.name);
        node.set_numeric_value(self.value);
        node.add_action(accesskit::Action::Increment);
    }
}

/// A fixed clock for a test; `at(ms)` is that many milliseconds after the start.
#[derive(Clone, Copy)]
pub struct Clock(pub Instant);

impl Clock {
    pub fn new() -> Self {
        Self(Instant::now())
    }

    pub fn at(self, ms: u64) -> Instant {
        self.0 + Duration::from_millis(ms)
    }
}

pub fn down(x: f32, y: f32) -> PointerEvent {
    PointerEvent::new(
        PointerKind::Down(PointerButton::Primary),
        Point::new(x, y),
        Modifiers::default(),
    )
}

pub fn down_with(button: PointerButton, x: f32, y: f32) -> PointerEvent {
    PointerEvent::new(
        PointerKind::Down(button),
        Point::new(x, y),
        Modifiers::default(),
    )
}

pub fn up(x: f32, y: f32) -> PointerEvent {
    PointerEvent::new(
        PointerKind::Up(PointerButton::Primary),
        Point::new(x, y),
        Modifiers::default(),
    )
}

pub fn up_with(button: PointerButton, x: f32, y: f32) -> PointerEvent {
    PointerEvent::new(
        PointerKind::Up(button),
        Point::new(x, y),
        Modifiers::default(),
    )
}

pub fn moved(x: f32, y: f32) -> PointerEvent {
    PointerEvent::new(PointerKind::Move, Point::new(x, y), Modifiers::default())
}

pub fn wheel(x: f32, y: f32) -> PointerEvent {
    let kind = PointerKind::Wheel {
        delta: ScrollDelta::Lines(0.0, 1.0),
        phase: ScrollPhase::None,
    };
    PointerEvent::new(kind, Point::new(x, y), Modifiers::default())
}

/// The standard scene: a 400x300 window, root "root" with two children side by side,
/// "left" at (0,0,200,300) and "right" at (200,0,200,300); "left" holds "button" at (20,20,60,30).
pub struct Scene {
    pub ui: Ui,
    pub win: WindowKey,
    pub root: WidgetId,
    pub left: WidgetId,
    pub right: WidgetId,
    pub button: WidgetId,
    pub log: Log,
    pub clock: Clock,
}

pub fn scene_with(button: impl FnOnce(Probe) -> Probe, left: impl FnOnce(Probe) -> Probe) -> Scene {
    let log = log();
    let clock = Clock::new();
    let mut ui = Ui::new(clock.at(0));
    let root = Probe::new("root", &log).places(&[
        Rect::new(0.0, 0.0, 200.0, 300.0),
        Rect::new(200.0, 0.0, 200.0, 300.0),
    ]);
    let win = ui.add_window(root, Size::new(400.0, 300.0), 2.0);
    let root = ui.root(win).unwrap();
    let left_probe = left(Probe::new("left", &log).places(&[Rect::new(20.0, 20.0, 60.0, 30.0)]));
    let left = ui.add_child(root, left_probe).unwrap();
    let right = ui.add_child(root, Probe::new("right", &log)).unwrap();
    let button = ui
        .add_child(left, button(Probe::new("button", &log)))
        .unwrap();
    ui.frame(win, clock.at(0));
    take(&log);
    Scene {
        ui,
        win,
        root,
        left,
        right,
        button,
        log,
        clock,
    }
}

pub fn scene() -> Scene {
    scene_with(|b| b, |l| l)
}
