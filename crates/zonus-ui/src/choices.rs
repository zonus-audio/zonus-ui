//! The catalogue's checkbox and radio group. A checkbox may show a mixed state (some of a
//! selection on, some off) that only the app sets; a click on it turns it on. A radio group is one
//! focusable widget whose options are its children, each its own AccessKit node: a click chooses
//! one, the arrows move the choice (wrapping), and choosing the chosen one is no change.
//!
//! An option may carry a **detail**, a muted line under its label indented to the label's text
//! ("Whole project" over "12.3 s", lane G's Export Audio), and the app may turn one option **off**
//! ("Loop region" while no loop is set): it is greyed, takes no press, and the arrows pass over it.

use crate::buttons::measure_marked;
use crate::ctx::{Action, EventCtx, LayoutCtx, MeasureCtx, PaintCtx, WidgetCtx};
use crate::display::Border;
use crate::event::{Phase, PointerEvent};
use crate::geom::{Point, Rect, Size};
use crate::keys::{Key, KeyEvent, NamedKey};
use crate::press::Press;
use crate::text::TextLayout;
use crate::theme::{WidgetState, tokens};
use crate::widget::{Widget, WidgetId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    Off,
    On,
    /// Some on, some off: shown, never chosen by a click.
    Mixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckAction {
    Changed(CheckState),
}

const BOX: f32 = 16.0;
const GAP: f32 = 8.0;

pub struct Checkbox {
    label: String,
    state: CheckState,
    press: Press,
    text: Option<TextLayout>,
    mark: Option<TextLayout>,
}

impl Checkbox {
    pub fn new(label: impl Into<String>, state: CheckState) -> Self {
        Self {
            label: label.into(),
            state,
            press: Press::new(),
            text: None,
            mark: None,
        }
    }

    pub fn disabled(mut self) -> Self {
        self.press.enabled = false;
        self
    }

    pub fn state(&self) -> CheckState {
        self.state
    }

    /// Sets the state, as the app knows it; nothing is reported.
    pub fn set_state(&mut self, ctx: &mut WidgetCtx, state: CheckState) {
        if self.state != state {
            self.state = state;
            self.mark = None;
            ctx.request_layout();
            ctx.request_access();
        }
    }

    pub fn set_enabled(&mut self, ctx: &mut WidgetCtx, enabled: bool) {
        if self.press.enabled != enabled {
            self.press.enabled = enabled;
            self.text = None;
            ctx.request_layout();
            ctx.request_access();
        }
    }

    fn flip(&mut self, ctx: &mut EventCtx) {
        self.state = match self.state {
            CheckState::On => CheckState::Off,
            CheckState::Off | CheckState::Mixed => CheckState::On,
        };
        ctx.submit(CheckAction::Changed(self.state));
        self.mark = None;
        ctx.request_layout();
        ctx.request_access();
    }
}

impl Widget for Checkbox {
    fn accepts_focus(&self) -> bool {
        self.press.enabled
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if self.press.pointer(ctx, e).is_some() {
            self.flip(ctx);
        }
    }

    fn on_key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) {
        if self.press.key(ctx, e) {
            self.flip(ctx);
        }
    }

    fn on_access(&mut self, ctx: &mut EventCtx, request: &accesskit::ActionRequest) {
        if self.press.access(request) {
            self.flip(ctx);
        }
    }

    fn on_hover(&mut self, ctx: &mut EventCtx, _: bool) {
        ctx.request_paint();
    }

    fn on_capture_lost(&mut self, ctx: &mut EventCtx) {
        self.press.capture_lost(ctx);
    }

    fn measure(
        &mut self,
        ctx: &mut MeasureCtx,
        known: taffy::Size<Option<f32>>,
        _: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        measure_marked(ctx, &self.label, BOX, known)
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, _: Size) {
        let s = self.press.state(WidgetState::default());
        let style = ctx.theme().text(tokens::CONTROL_TEXT, s);
        self.text = Some(ctx.text_layout(&self.label, &style, None));
        let mark = ctx.theme().text(tokens::CHECK_MARK, s);
        self.mark = match self.state {
            CheckState::On => Some(ctx.text_layout("\u{2713}", &mark, None)),
            CheckState::Mixed => Some(ctx.text_layout("\u{2013}", &mark, None)),
            CheckState::Off => None,
        };
        ctx.request_paint();
    }

    fn theme_changed(&mut self, ctx: &mut WidgetCtx) {
        self.text = None;
        self.mark = None;
        ctx.request_layout();
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let s = WidgetState {
            checked: self.state != CheckState::Off,
            ..self.press.state(ctx.state())
        };
        let h = ctx.size().h;
        let b = Rect::new(0.0, ((h - BOX) / 2.0).round(), BOX, BOX);
        let border = Border {
            width: 1.0,
            colour: ctx.colour(tokens::CHECK_BORDER, s),
        };
        let fill = ctx.colour(tokens::CHECK_BOX, s);
        ctx.bordered(b, 3.0, fill, border);
        if let Some(m) = &self.mark {
            let at = Point::new(
                (b.x + (BOX - m.width()) / 2.0).round(),
                (b.y + (BOX - m.height()) / 2.0).round(),
            );
            ctx.text(m, at);
        }
        if let Some(t) = &self.text {
            ctx.text(t, Point::new(BOX + GAP, ((h - t.height()) / 2.0).round()));
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::CheckBox
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label(self.label.as_str());
        node.set_toggled(match self.state {
            CheckState::On => accesskit::Toggled::True,
            CheckState::Off => accesskit::Toggled::False,
            CheckState::Mixed => accesskit::Toggled::Mixed,
        });
        self.press.accessibility(node);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RadioAction {
    Selected(usize),
}

/// What an option tells its group.
#[derive(Debug, Clone, Copy)]
struct Chosen(usize);

/// One choice of a group, as a column of options.
pub struct RadioGroup {
    labels: Vec<String>,
    /// Each option's detail line; empty for none.
    details: Vec<String>,
    /// Each option's own enabled state, as the app sets it.
    option_enabled: Vec<bool>,
    selected: usize,
    enabled: bool,
    options: Vec<WidgetId>,
}

impl RadioGroup {
    pub fn new(labels: &[&str], selected: usize) -> Self {
        Self {
            labels: labels.iter().map(|s| s.to_string()).collect(),
            details: vec![String::new(); labels.len()],
            option_enabled: vec![true; labels.len()],
            selected: selected.min(labels.len().saturating_sub(1)),
            enabled: true,
            options: Vec::new(),
        }
    }

    /// A muted line under each option's label, in order; an empty one, or one past the end, is
    /// none.
    pub fn with_details(mut self, details: &[&str]) -> Self {
        for (d, &text) in self.details.iter_mut().zip(details) {
            *d = text.to_string();
        }
        self
    }

    /// Changes option `index`'s detail line (empty for none); nothing is reported.
    pub fn set_detail(&mut self, ctx: &mut WidgetCtx, index: usize, detail: impl Into<String>) {
        let detail = detail.into();
        let Some(d) = self.details.get_mut(index).filter(|d| **d != detail) else {
            return;
        };
        // Gaining or losing a line changes the group's height.
        if d.is_empty() != detail.is_empty() {
            ctx.request_layout();
        }
        *d = detail.clone();
        if let Some(&o) = self.options.get(index) {
            crate::passes::with::<RadioOption, _>(ctx, o, |opt, c| {
                opt.detail = detail;
                opt.detail_text = None;
                c.request_layout();
                c.request_access();
            });
        }
    }

    /// Turns option `index` on or off: an option off is greyed, takes no press, and the arrows
    /// pass over it. Its choice, if it is the chosen one, stays: the app chooses another.
    pub fn set_option_enabled(&mut self, ctx: &mut WidgetCtx, index: usize, enabled: bool) {
        let Some(e) = self
            .option_enabled
            .get_mut(index)
            .filter(|e| **e != enabled)
        else {
            return;
        };
        *e = enabled;
        let enabled = enabled && self.enabled;
        if let Some(&o) = self.options.get(index) {
            crate::passes::with::<RadioOption, _>(ctx, o, |opt, c| {
                opt.enabled = enabled;
                opt.press.enabled = enabled;
                opt.text = None;
                opt.detail_text = None;
                c.request_layout();
                c.request_access();
            });
        }
    }

    /// Whether option `index` takes a press (`set_option_enabled`); one past the end does not.
    pub fn is_option_enabled(&self, index: usize) -> bool {
        self.option_enabled.get(index).copied().unwrap_or(false)
    }

    /// The next option on from the chosen one in `step`'s direction (wrapping) that takes a press.
    fn next_enabled(&self, step: isize) -> Option<usize> {
        let n = self.labels.len() as isize;
        (1..n)
            .map(|k| (self.selected as isize + step * k).rem_euclid(n) as usize)
            .find(|&i| self.option_enabled[i])
    }

    /// Each option's height: a row, and its detail line under it.
    fn heights(
        &self,
        theme: &crate::theme::Theme,
        mut text: impl FnMut(&str, &crate::TextStyle) -> TextLayout,
    ) -> Vec<f32> {
        let style = theme.text(tokens::CONTROL_DETAIL, WidgetState::default());
        self.details
            .iter()
            .map(|d| {
                if d.is_empty() {
                    ROW
                } else {
                    ROW + text(d, &style).height().ceil()
                }
            })
            .collect()
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Sets the choice, as the app knows it; nothing is reported.
    pub fn set_selected(&mut self, ctx: &mut WidgetCtx, index: usize) {
        if index < self.labels.len() && index != self.selected {
            self.selected = index;
            self.refresh(ctx);
        }
    }

    fn refresh(&self, ctx: &mut WidgetCtx) {
        for (i, &o) in self.options.iter().enumerate() {
            let on = i == self.selected;
            crate::passes::with::<RadioOption, _>(ctx, o, |opt, c| {
                if opt.on != on {
                    opt.on = on;
                    c.request_paint();
                    c.request_access();
                }
            });
        }
    }

    fn choose(&mut self, ctx: &mut WidgetCtx, index: usize) {
        if index != self.selected && self.is_option_enabled(index) && self.enabled {
            self.selected = index;
            ctx.submit(RadioAction::Selected(index));
            self.refresh(ctx);
        }
    }
}

const ROW: f32 = 24.0;

impl Widget for RadioGroup {
    fn accepts_focus(&self) -> bool {
        self.enabled
    }

    fn on_child_action(&mut self, ctx: &mut EventCtx, action: &Action) -> bool {
        if let Some(&Chosen(i)) = action.get::<Chosen>() {
            self.choose(ctx, i);
            ctx.request_focus();
            return true;
        }
        false
    }

    fn on_key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) {
        if ctx.phase() != Phase::Target || !e.is_press() || self.labels.is_empty() {
            return;
        }
        let step = match &e.key {
            Key::Named(NamedKey::ArrowDown | NamedKey::ArrowRight) => 1,
            Key::Named(NamedKey::ArrowUp | NamedKey::ArrowLeft) => -1,
            _ => return,
        };
        ctx.set_handled();
        if let Some(next) = self.next_enabled(step) {
            self.choose(ctx, next);
        }
    }

    fn measure(
        &mut self,
        ctx: &mut MeasureCtx,
        known: taffy::Size<Option<f32>>,
        _: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        let theme = ctx.theme().clone();
        let detail = theme.text(tokens::CONTROL_DETAIL, WidgetState::default());
        let mut w = self
            .labels
            .iter()
            .map(|l| measure_marked(ctx, l, BOX, taffy::Size::NONE).w)
            .fold(0.0, f32::max);
        for d in self.details.iter().filter(|d| !d.is_empty()) {
            w = w.max((BOX + GAP + ctx.text_layout(d, &detail, None).width()).ceil());
        }
        let h: f32 = self
            .heights(&theme, |t, s| ctx.text_layout(t, s, None))
            .iter()
            .sum();
        Size::new(known.width.unwrap_or(w), known.height.unwrap_or(h))
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        if self.options.is_empty() {
            for (i, l) in self.labels.iter().enumerate() {
                let enabled = self.enabled && self.option_enabled[i];
                let mut press = Press::new();
                press.enabled = enabled;
                let option = RadioOption {
                    index: i,
                    label: l.clone(),
                    detail: self.details[i].clone(),
                    on: i == self.selected,
                    enabled,
                    press,
                    text: None,
                    detail_text: None,
                };
                self.options.push(ctx.add_child(option));
            }
        }
        let theme = ctx.theme().clone();
        let heights = self.heights(&theme, |t, s| ctx.text_layout(t, s, None));
        let mut y = 0.0;
        for (&o, h) in self.options.iter().zip(heights) {
            ctx.place_child(o, Rect::new(0.0, y, size.w, h));
            y += h;
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::RadioGroup
    }
}

struct RadioOption {
    index: usize,
    label: String,
    /// The muted line under the label; empty for none.
    detail: String,
    on: bool,
    enabled: bool,
    press: Press,
    text: Option<TextLayout>,
    detail_text: Option<TextLayout>,
}

impl Widget for RadioOption {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        self.press.enabled = self.enabled;
        if self.press.pointer(ctx, e).is_some() {
            ctx.submit(Chosen(self.index));
        }
    }

    fn on_access(&mut self, ctx: &mut EventCtx, request: &accesskit::ActionRequest) {
        if self.enabled && request.action == accesskit::Action::Click {
            ctx.submit(Chosen(self.index));
        }
    }

    fn on_hover(&mut self, ctx: &mut EventCtx, _: bool) {
        ctx.request_paint();
    }

    fn on_capture_lost(&mut self, ctx: &mut EventCtx) {
        self.press.capture_lost(ctx);
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, _: Size) {
        let s = self.press.state(WidgetState::default());
        let style = ctx.theme().text(tokens::CONTROL_TEXT, s);
        self.text = Some(ctx.text_layout(&self.label, &style, None));
        self.detail_text = (!self.detail.is_empty()).then(|| {
            let style = ctx.theme().text(tokens::CONTROL_DETAIL, s);
            ctx.text_layout(&self.detail, &style, None)
        });
        ctx.request_paint();
    }

    fn theme_changed(&mut self, ctx: &mut WidgetCtx) {
        self.text = None;
        self.detail_text = None;
        ctx.request_layout();
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let s = WidgetState {
            checked: self.on,
            ..self.press.state(ctx.state())
        };
        // The mark and the label in the first row, the detail under the label.
        let h = ROW;
        let c = Rect::new(0.0, ((h - BOX) / 2.0).round(), BOX, BOX);
        let border = Border {
            width: 1.0,
            colour: ctx.colour(tokens::CHECK_BORDER, s),
        };
        ctx.bordered(c, BOX / 2.0, ctx.colour(tokens::CHECK_BOX, s), border);
        // Always the dot, transparent when off, so choosing rewrites in place.
        let dot = c.inset(4.0);
        let colour = if self.on {
            ctx.colour(tokens::RADIO_DOT, s)
        } else {
            crate::display::Colour::TRANSPARENT
        };
        ctx.rounded(dot, dot.w / 2.0, colour);
        if let Some(t) = &self.text {
            let y = ((h - t.height()) / 2.0).round();
            ctx.text(t, Point::new(BOX + GAP, y));
            if let Some(d) = &self.detail_text {
                ctx.text(d, Point::new(BOX + GAP, (y + t.height()).round()));
            }
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::RadioButton
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label(self.label.as_str());
        if !self.detail.is_empty() {
            node.set_description(self.detail.as_str());
        }
        node.set_toggled(if self.on {
            accesskit::Toggled::True
        } else {
            accesskit::Toggled::False
        });
        if self.enabled {
            node.add_action(accesskit::Action::Click);
        } else {
            node.set_disabled();
        }
    }
}
