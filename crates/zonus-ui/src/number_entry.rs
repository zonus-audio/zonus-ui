//! `NumberEntry`: a number that is dragged, or clicked and typed.
//!
//! Dragging up or down changes the value live (`NumberAction::Changed`) and commits once on the
//! release (`NumberAction::Committed`): the gesture pattern of the app, where only the commit
//! becomes an undo step. Shift drags ten times finer. A click that did not move opens a
//! `TextField` over the value; what is typed is read by the parser the caller gives (the app's
//! rule for typed numbers lives in its model) and held to the range. Text that is not a number,
//! and Escape, change nothing. Disabled, it shows its value and takes nothing: no focus, no drag,
//! no click to type, no key, and a field open when it was disabled closes unread.

use std::rc::Rc;

use crate::ctx::{Action, EventCtx, LayoutCtx, PaintCtx, WidgetCtx};
use crate::display::Border;
use crate::event::{CursorIcon, Phase, PointerButton, PointerEvent, PointerKind};
use crate::geom::{Point, Rect, Size};
use crate::keys::{Key, KeyEvent, NamedKey};
use crate::text::TextLayout;
use crate::text_field::{CommitBy, FieldAction, FieldOptions, TextField};
use crate::theme::{WidgetState, tokens};
use crate::widget::{Widget, WidgetId};

/// Movement, in logical pixels, below which a press is a click rather than a drag.
const DRAG_THRESHOLD: f32 = 3.0;
/// Shift's drag is this much finer.
const FINE: f64 = 0.1;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NumberAction {
    /// The value while it is being dragged.
    Changed(f64),
    /// The value a drag ended on, or a typed one.
    Committed(f64),
}

struct Drag {
    start_y: f32,
    start: f64,
    moved: bool,
}

pub struct NumberEntry {
    value: f64,
    min: f64,
    max: f64,
    /// Value per logical pixel of vertical drag.
    step: f64,
    /// Value per arrow key press.
    key_step: f64,
    format: Rc<dyn Fn(f64) -> String>,
    parse: fn(&str) -> Option<f64>,
    /// The theme's text style token for the value.
    text_token: &'static str,
    /// A well of this colour token in place of the bordered box (`in_well`).
    well: Option<&'static str>,
    drag: Option<Drag>,
    field: Option<WidgetId>,
    text: Option<TextLayout>,
    label: Option<String>,
    enabled: bool,
}

/// Up to two decimals, without the zeros nobody typed: 120, 120.5, 97.75.
fn shown(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A plain number, a comma serving as the decimal point.
fn plain(text: &str) -> Option<f64> {
    text.trim().replace(',', ".").parse().ok()
}

impl NumberEntry {
    pub fn new(value: f64, min: f64, max: f64) -> Self {
        Self {
            value: value.clamp(min, max),
            min,
            max,
            step: (max - min) / 200.0,
            key_step: 1.0,
            format: Rc::new(shown),
            parse: plain,
            text_token: tokens::NUMBER_TEXT,
            well: None,
            drag: None,
            field: None,
            text: None,
            label: None,
            enabled: true,
        }
    }

    /// Made disabled: it shows its value and takes no input.
    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Off, it shows its value and takes no input; a drag under way stops and a field open for
    /// typing closes without its text being read.
    pub fn set_enabled(&mut self, ctx: &mut WidgetCtx, enabled: bool) {
        if self.enabled == enabled {
            return;
        }
        self.enabled = enabled;
        if !enabled {
            self.drag = None;
            self.close_field(ctx);
        }
        self.refresh(ctx);
    }

    /// What assistive technologies call it, beside its value ("Tempo", "Track 1 level").
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn with_drag_step(mut self, per_pixel: f64) -> Self {
        self.step = per_pixel;
        self
    }

    /// How much an arrow key changes the value (Shift: a tenth of it).
    pub fn with_key_step(mut self, step: f64) -> Self {
        self.key_step = step;
        self
    }

    pub fn with_format(mut self, format: fn(f64) -> String) -> Self {
        self.format = Rc::new(format);
        self
    }

    /// A read-out that depends on more than the value (a tempo-synced rate shown as the period it
    /// runs at): any closure, set now or later.
    pub fn with_format_fn(mut self, format: Rc<dyn Fn(f64) -> String>) -> Self {
        self.format = format;
        self
    }

    /// The value as it is written now.
    pub fn shown(&self) -> String {
        (self.format)(self.value)
    }

    /// Replaces the read-out's formatter and shows the value through it.
    pub fn set_format(&mut self, ctx: &mut WidgetCtx, format: Rc<dyn Fn(f64) -> String>) {
        self.format = format;
        self.refresh(ctx);
    }

    pub fn with_parse(mut self, parse: fn(&str) -> Option<f64>) -> Self {
        self.parse = parse;
        self
    }

    /// Drawn as a well of colour token `token`, with no border: a large knob's value.
    pub fn in_well(mut self, token: &'static str) -> Self {
        self.well = Some(token);
        self
    }

    /// The value in another of the theme's text styles.
    pub fn with_text_token(mut self, token: &'static str) -> Self {
        self.text_token = token;
        self
    }

    pub fn value(&self) -> f64 {
        self.value
    }

    /// Sets the value as the caller's model changed it; reports nothing.
    pub fn set_value(&mut self, ctx: &mut WidgetCtx, value: f64) {
        self.value = value.clamp(self.min, self.max);
        self.refresh(ctx);
    }

    fn refresh(&mut self, ctx: &mut WidgetCtx) {
        let state = WidgetState {
            disabled: !self.enabled,
            ..WidgetState::default()
        };
        let style = ctx.theme().text(self.text_token, state);
        self.text = Some(ctx.text_layout(&(self.format)(self.value), &style, None));
        ctx.request_paint();
        ctx.request_access();
    }

    fn open_field(&mut self, ctx: &mut WidgetCtx) {
        let options = FieldOptions {
            centred: true,
            sit_out_clicks: true,
            text_token: self.text_token,
            ..FieldOptions::default()
        };
        let field = TextField::new((self.format)(self.value)).with_options(options);
        let id = ctx.add_child(field);
        self.field = Some(id);
        ctx.focus_widget(id);
    }

    fn close_field(&mut self, ctx: &mut WidgetCtx) {
        if let Some(f) = self.field.take() {
            ctx.remove_child(f);
        }
    }
}

impl Widget for NumberEntry {
    fn accepts_focus(&self) -> bool {
        self.enabled
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if ctx.phase() != Phase::Target || !self.enabled {
            return;
        }
        ctx.set_cursor(Some(CursorIcon::NsResize));
        match e.kind {
            PointerKind::Down(PointerButton::Primary) => {
                self.drag = Some(Drag {
                    start_y: e.pos.y,
                    start: self.value,
                    moved: false,
                });
                ctx.capture_pointer();
                ctx.set_handled();
            }
            PointerKind::Move => {
                let Some(drag) = &mut self.drag else { return };
                let dy = drag.start_y - e.pos.y;
                if !drag.moved && dy.abs() < DRAG_THRESHOLD {
                    return;
                }
                drag.moved = true;
                let step = if e.modifiers.shift {
                    self.step * FINE
                } else {
                    self.step
                };
                let v = (drag.start + f64::from(dy) * step).clamp(self.min, self.max);
                if v != self.value {
                    self.value = v;
                    ctx.submit(NumberAction::Changed(v));
                    self.refresh(ctx);
                }
            }
            PointerKind::Up(PointerButton::Primary) => {
                let Some(drag) = self.drag.take() else { return };
                if !drag.moved {
                    self.open_field(ctx);
                } else if self.value != drag.start {
                    ctx.submit(NumberAction::Committed(self.value));
                }
            }
            _ => {}
        }
    }

    /// Up and Right step up, Down and Left step down, each step a commit; Enter opens the field.
    fn on_key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) {
        if ctx.phase() != Phase::Target || !e.is_press() || self.field.is_some() || !self.enabled {
            return;
        }
        let step = if e.modifiers.shift {
            self.key_step * FINE
        } else {
            self.key_step
        };
        let delta = match &e.key {
            Key::Named(NamedKey::ArrowUp | NamedKey::ArrowRight) => step,
            Key::Named(NamedKey::ArrowDown | NamedKey::ArrowLeft) => -step,
            Key::Named(NamedKey::Enter) => {
                self.open_field(ctx);
                ctx.set_handled();
                return;
            }
            _ => return,
        };
        ctx.set_handled();
        let v = (self.value + delta).clamp(self.min, self.max);
        if v != self.value {
            self.value = v;
            ctx.submit(NumberAction::Committed(v));
            self.refresh(ctx);
        }
    }

    fn on_child_action(&mut self, ctx: &mut EventCtx, action: &Action) -> bool {
        if Some(action.source) != self.field {
            return false;
        }
        if !self.enabled {
            self.close_field(ctx);
            return true;
        }
        match action.get::<FieldAction>() {
            Some(FieldAction::Committed { text, by }) => {
                if let Some(v) = (self.parse)(text).map(|v| v.clamp(self.min, self.max))
                    && v != self.value
                {
                    self.value = v;
                    ctx.submit(NumberAction::Committed(v));
                    self.refresh(ctx);
                }
                self.close_field(ctx);
                // Tab moves on, as Tab does; Return keeps the focus here. A click away went
                // somewhere else, and keeps it.
                match by {
                    CommitBy::Tab { backwards } => ctx.focus_next(*backwards),
                    CommitBy::Enter => ctx.request_focus(),
                    CommitBy::FocusLost => {}
                }
            }
            Some(FieldAction::Cancelled) => {
                self.close_field(ctx);
                ctx.request_focus();
            }
            _ => {}
        }
        true
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        if let Some(f) = self.field {
            ctx.place_child(f, Rect::from_origin_size(Point::ZERO, size));
        }
        if self.text.is_none() {
            self.refresh(ctx);
        }
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let b = ctx.bounds();
        let state = WidgetState {
            disabled: !self.enabled,
            ..ctx.state()
        };
        let radius = ctx.theme().metric(tokens::FIELD_RADIUS, state);
        if let Some(well) = self.well {
            ctx.rounded(b, radius.min(3.0), ctx.colour(well, state));
        } else {
            let edge = Border {
                width: 1.0,
                colour: ctx.colour(tokens::NUMBER_BORDER, state),
            };
            ctx.bordered(
                b,
                radius,
                ctx.colour(tokens::NUMBER_BACKGROUND, state),
                edge,
            );
        }
        if let Some(t) = &self.text {
            let at = Point::new(
                ((b.w - t.width()) / 2.0).round(),
                ((b.h - t.height()) / 2.0).round(),
            );
            ctx.text(t, at);
        }
    }

    fn theme_changed(&mut self, ctx: &mut WidgetCtx) {
        self.text = None;
        ctx.request_layout();
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::SpinButton
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_numeric_value(self.value);
        node.set_min_numeric_value(self.min);
        node.set_max_numeric_value(self.max);
        node.set_value((self.format)(self.value));
        if !self.enabled {
            node.set_disabled();
        }
        if let Some(l) = &self.label {
            node.set_label(l.as_str());
        }
    }
}
