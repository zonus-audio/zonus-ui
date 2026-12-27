//! What the value controls (slider, fader, knob) share: a range and one gesture, after the C++
//! app's `ParamGesture` and `DeviceKnob`.
//!
//! - **Drag:** `Touch(true)` on the press, `Changed(v)` for each live value, then on the release
//!   `Touch(false)` *before* `Committed(v)`: a write pass closes on the touch, then the model takes
//!   the value the hand left. A press that does not move changes nothing.
//! - **Double-click** resets to the default (one commit).
//! - **Shift** moves ten times finer, by drag, wheel or key.
//! - **Wheel:** 1 % of the travel per notch, live; one commit when it stops (a short timer), so a
//!   turn of the wheel is one undo step.
//! - **Keys** (while focused): arrows 1 %, PageUp/PageDown 10 %, Home/End the ends; each press
//!   commits.
//! - **The app's value waits while the user drags** (`syncIfIdle` in C++): a value set mid-drag is
//!   ignored, and one set by the app is never reported back to it.
//! - **AccessKit:** a slider with its value and range, Increment and Decrement (1 %), SetValue.

use std::time::Duration;

use crate::ctx::{EventCtx, WidgetCtx};
use crate::event::{Phase, PointerButton, PointerEvent, PointerKind, ScrollDelta};
use crate::geom::Point;
use crate::keys::{Key, KeyEvent, NamedKey};
use crate::timer::TimerId;

/// A value's range, its default, and how its travel is spread.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ValueRange {
    pub min: f64,
    pub max: f64,
    pub default: f64,
    /// `proportion = linear ^ skew`; 1 is linear.
    skew: f64,
}

impl ValueRange {
    pub fn new(min: f64, max: f64, default: f64) -> Self {
        Self {
            min,
            max,
            default: default.clamp(min.min(max), max.max(min)),
            skew: 1.0,
        }
    }

    /// The value shown half way along the travel: a dB-like taper for a fader.
    pub fn with_mid(mut self, mid: f64) -> Self {
        let linear = (mid - self.min) / (self.max - self.min);
        if linear > 0.0 && linear < 1.0 {
            self.skew = 0.5_f64.ln() / linear.ln();
        }
        self
    }

    pub fn clamp(&self, v: f64) -> f64 {
        v.clamp(self.min.min(self.max), self.max.max(self.min))
    }

    /// Where `v` is along the travel, 0 to 1.
    pub fn to_proportion(&self, v: f64) -> f64 {
        let linear = ((self.clamp(v) - self.min) / (self.max - self.min)).clamp(0.0, 1.0);
        linear.powf(self.skew)
    }

    pub fn from_proportion(&self, p: f64) -> f64 {
        let linear = p.clamp(0.0, 1.0).powf(1.0 / self.skew);
        self.min + linear * (self.max - self.min)
    }
}

/// What a value control reports.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ValueAction {
    /// The user took hold of the control (`true`) or let go: the bounds of an automation write.
    Touch(bool),
    /// The live value, while it moves.
    Changed(f64),
    /// The value to keep: one undo step.
    Committed(f64),
}

/// How long a wheel must be still before its turn is committed.
const WHEEL_SETTLE: Duration = Duration::from_millis(400);
const FINE: f64 = 0.1;
const STEP: f64 = 0.01;
const PAGE: f64 = 0.1;

struct Drag {
    /// Where the travel is measured from: the press, or where Shift was last pressed or let go.
    start: Point,
    proportion: f64,
    fine: f64,
    /// The value at the press, to tell whether the drag changed it.
    initial: f64,
    moved: bool,
}

/// The shared gesture. A control gives it, per pointer event, how far the travel moves per pixel
/// along x and along y.
pub(crate) struct ValueGesture {
    pub range: ValueRange,
    pub value: f64,
    drag: Option<Drag>,
    wheel: Option<TimerId>,
    /// How near the default, as a fraction of the travel, a drag catches on it (0: never).
    pub detent: f64,
}

impl ValueGesture {
    pub fn new(range: ValueRange, value: f64) -> Self {
        Self {
            value: range.clamp(value),
            range,
            drag: None,
            wheel: None,
            detent: 0.0,
        }
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn proportion(&self) -> f64 {
        self.range.to_proportion(self.value)
    }

    /// The app's value; ignored while the user drags. Whether it changed.
    pub fn set(&mut self, v: f64) -> bool {
        let v = self.range.clamp(v);
        if self.drag.is_some() || v == self.value {
            return false;
        }
        self.value = v;
        true
    }

    /// Moves to `proportion` and reports it live. Whether it moved.
    fn move_to(&mut self, ctx: &mut EventCtx, proportion: f64) -> bool {
        let v = self.range.from_proportion(proportion);
        if v == self.value {
            return false;
        }
        self.value = v;
        ctx.submit(ValueAction::Changed(v));
        true
    }

    /// Moves by `steps` of `STEP` (fine with Shift) and commits.
    fn step(&mut self, ctx: &mut WidgetCtx, by: f64) -> bool {
        let p = (self.proportion() + by).clamp(0.0, 1.0);
        self.set_and_commit(ctx, self.range.from_proportion(p))
    }

    fn set_and_commit(&mut self, ctx: &mut WidgetCtx, v: f64) -> bool {
        let v = self.range.clamp(v);
        if v == self.value {
            return false;
        }
        self.value = v;
        ctx.submit(ValueAction::Changed(v));
        ctx.submit(ValueAction::Committed(v));
        true
    }

    /// A pointer event. `per_px` is the travel per pixel along x and y (a slider: one axis; a
    /// knob: both, up and right increasing). Whether the value changed (to repaint).
    pub fn pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent, per_px: (f64, f64)) -> bool {
        if ctx.phase() != Phase::Target {
            return false;
        }
        let fine = if e.modifiers.shift { FINE } else { 1.0 };
        match e.kind {
            PointerKind::Down(PointerButton::Primary) => {
                ctx.capture_pointer();
                ctx.set_handled();
                if e.click_count >= 2 {
                    let d = self.range.default;
                    return self.set_and_commit(ctx, d);
                }
                self.drag = Some(Drag {
                    start: e.pos,
                    proportion: self.proportion(),
                    fine,
                    initial: self.value,
                    moved: false,
                });
                ctx.submit(ValueAction::Touch(true));
                false
            }
            PointerKind::Move => {
                let current = self.proportion();
                let Some(d) = &mut self.drag else {
                    return false;
                };
                if fine != d.fine {
                    // Shift pressed or let go mid-drag: go on from here, at the new rate, so the
                    // value does not jump.
                    (d.start, d.proportion, d.fine) = (e.pos, current, fine);
                }
                let (dx, dy) = (e.pos.x - d.start.x, d.start.y - e.pos.y);
                d.moved |= dx.abs() + dy.abs() >= 1.0;
                let p = d.proportion + (f64::from(dx) * per_px.0 + f64::from(dy) * per_px.1) * fine;
                let mut p = p.clamp(0.0, 1.0);
                // The detent: near the default the drag holds on it, so home is found by feel.
                let home = self.range.to_proportion(self.range.default);
                if self.detent > 0.0 && (p - home).abs() < self.detent {
                    p = home;
                }
                self.move_to(ctx, p)
            }
            PointerKind::Up(PointerButton::Primary) => {
                let Some(d) = self.drag.take() else {
                    return false;
                };
                ctx.set_handled();
                ctx.submit(ValueAction::Touch(false));
                if d.moved && self.value != d.initial {
                    ctx.submit(ValueAction::Committed(self.value));
                }
                false
            }
            PointerKind::Wheel { delta, .. } => {
                let notches = match delta {
                    ScrollDelta::Lines(x, y) => f64::from(y + x),
                    // A trackpad: a notch per 20 px.
                    ScrollDelta::Pixels(x, y) => f64::from(y + x) / 20.0,
                };
                let p = (self.proportion() + notches * STEP * fine).clamp(0.0, 1.0);
                ctx.set_handled();
                if let Some(t) = self.wheel.take() {
                    ctx.cancel_timer(t);
                }
                self.wheel = Some(ctx.start_timer(WHEEL_SETTLE));
                self.move_to(ctx, p)
            }
            _ => false,
        }
    }

    /// The wheel's timer: the turn is over, commit it.
    pub fn timer(&mut self, ctx: &mut EventCtx, timer: TimerId) {
        if self.wheel == Some(timer) {
            self.wheel = None;
            ctx.submit(ValueAction::Committed(self.value));
        }
    }

    /// A key. Whether the value changed.
    pub fn key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) -> bool {
        if ctx.phase() != Phase::Target || !e.is_press() {
            return false;
        }
        let fine = if e.modifiers.shift { FINE } else { 1.0 };
        let changed = match &e.key {
            Key::Named(NamedKey::ArrowUp | NamedKey::ArrowRight) => self.step(ctx, STEP * fine),
            Key::Named(NamedKey::ArrowDown | NamedKey::ArrowLeft) => self.step(ctx, -STEP * fine),
            Key::Named(NamedKey::PageUp) => self.step(ctx, PAGE * fine),
            Key::Named(NamedKey::PageDown) => self.step(ctx, -PAGE * fine),
            Key::Named(NamedKey::Home) => self.step(ctx, -1.0),
            Key::Named(NamedKey::End) => self.step(ctx, 1.0),
            _ => return false,
        };
        ctx.set_handled();
        changed
    }

    /// An assistive technology's request. Whether the value changed.
    pub fn access(&mut self, ctx: &mut EventCtx, r: &accesskit::ActionRequest) -> bool {
        match r.action {
            accesskit::Action::Increment => self.step(ctx, STEP),
            accesskit::Action::Decrement => self.step(ctx, -STEP),
            accesskit::Action::SetValue => match r.data {
                Some(accesskit::ActionData::NumericValue(v)) => self.set_and_commit(ctx, v),
                _ => false,
            },
            _ => false,
        }
    }

    pub fn capture_lost(&mut self, ctx: &mut EventCtx) {
        if self.drag.take().is_some() {
            ctx.submit(ValueAction::Touch(false));
            ctx.submit(ValueAction::Committed(self.value));
        }
    }

    pub fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_numeric_value(self.value);
        node.set_min_numeric_value(self.range.min.min(self.range.max));
        node.set_max_numeric_value(self.range.max.max(self.range.min));
        node.add_action(accesskit::Action::Increment);
        node.add_action(accesskit::Action::Decrement);
        node.add_action(accesskit::Action::SetValue);
    }
}
