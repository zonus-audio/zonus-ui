//! `Combo`: one choice of a few, shown on a button face, chosen from a list that opens below it.
//! The list is the toolkit's menu, at least as wide as the combo, the current choice checked and
//! lit; a press (as a pop-up button: release on an item to choose it in one gesture), Space,
//! Return or Alt-Down opens it. While closed, Up and Down step the choice
//! (stopping at the ends). A new choice reports `ComboAction::Selected`; the app setting the
//! choice reports nothing.

use crate::ctx::{Action, EventCtx, LayoutCtx, MeasureCtx, PaintCtx, WidgetCtx};
use crate::display::{Border, Paint};
use crate::event::PointerEvent;
use crate::geom::{Point, Rect, Size};
use crate::keys::{Key, KeyEvent, NamedKey};
use crate::menu::{Menu, MenuAction, MenuCommand, MenuPopup};
use crate::popup::Placement;
use crate::press::Press;
use crate::text::TextLayout;
use crate::theme::{WidgetState, tokens};
use crate::widget::{Widget, WidgetId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComboAction {
    Selected(usize),
}

const PAD: f32 = 10.0;
const ARROW: f32 = 18.0;

pub struct Combo {
    items: Vec<String>,
    selected: usize,
    press: Press,
    open: Option<WidgetId>,
    text: Option<TextLayout>,
    arrow: Option<TextLayout>,
    label: Option<String>,
    tip: Option<String>,
}

impl Combo {
    pub fn new(items: &[&str], selected: usize) -> Self {
        Self {
            items: items.iter().map(|s| s.to_string()).collect(),
            selected: selected.min(items.len().saturating_sub(1)),
            press: Press::on_down(),
            open: None,
            text: None,
            arrow: None,
            label: None,
            tip: None,
        }
    }

    pub fn with_tooltip(mut self, tip: impl Into<String>) -> Self {
        self.tip = Some(tip.into());
        self
    }

    pub fn set_tooltip(&mut self, _: &mut WidgetCtx, tip: Option<String>) {
        self.tip = tip;
    }

    pub fn disabled(mut self) -> Self {
        self.press.enabled = false;
        self
    }

    pub fn is_enabled(&self) -> bool {
        self.press.enabled
    }

    /// Greyed and taking no input, or back (C++ `FxChainPanel` on a frozen track): disabled, it
    /// closes its list and gives up the focus.
    pub fn set_enabled(&mut self, ctx: &mut WidgetCtx, enabled: bool) {
        if self.press.enabled == enabled {
            return;
        }
        self.press.enabled = enabled;
        if !enabled {
            if let Some(list) = self.open.take() {
                ctx.close_popup(list);
            }
            ctx.resign_focus();
        }
        self.text = None;
        ctx.request_layout();
        ctx.request_paint();
        ctx.request_access();
    }

    /// What assistive technologies call it, beside its value ("Tempo", "Track 1 level").
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Sets the choice, as the app knows it; nothing is reported.
    pub fn set_selected(&mut self, ctx: &mut WidgetCtx, index: usize) {
        if index < self.items.len() && index != self.selected {
            self.selected = index;
            self.text = None;
            ctx.request_layout();
            ctx.request_access();
        }
    }

    /// Gives the combo new choices, `selected` among them (the last one if past the end); nothing
    /// is reported. An open list is closed: its items are the old ones.
    pub fn set_items(&mut self, ctx: &mut WidgetCtx, items: &[&str], selected: usize) {
        if let Some(list) = self.open.take() {
            ctx.close_popup(list);
        }
        self.items = items.iter().map(|s| s.to_string()).collect();
        self.selected = selected.min(items.len().saturating_sub(1));
        self.text = None;
        ctx.request_layout();
        ctx.request_access();
    }

    fn choose(&mut self, ctx: &mut WidgetCtx, index: usize) {
        if index < self.items.len() && index != self.selected {
            self.selected = index;
            ctx.submit(ComboAction::Selected(index));
            self.text = None;
            ctx.request_layout();
            ctx.request_access();
        }
    }

    fn open_list(&mut self, ctx: &mut WidgetCtx) {
        if self.open.is_some() || self.items.is_empty() {
            return;
        }
        let mut menu = Menu::new();
        for (i, label) in self.items.iter().enumerate() {
            menu =
                menu.command(MenuCommand::new(i as u32, label.clone()).checked(i == self.selected));
        }
        let size = ctx.size();
        let popup = MenuPopup::new(menu).at_least(size.w).lit(self.selected);
        let anchor = Rect::from_origin_size(Point::ZERO, size);
        self.open = Some(ctx.open_popup(popup, anchor, Placement::Below));
        ctx.request_access();
    }
}

impl Widget for Combo {
    fn accepts_focus(&self) -> bool {
        self.press.enabled
    }

    fn opens_menu(&self) -> bool {
        self.press.enabled
    }

    fn tooltip(&self) -> Option<String> {
        self.tip.clone()
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if self.press.pointer(ctx, e).is_some() {
            self.open_list(ctx);
        }
    }

    fn on_key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) {
        if self.press.key(ctx, e) {
            self.open_list(ctx);
            return;
        }
        if ctx.phase() != crate::event::Phase::Target || !e.is_press() || !self.press.enabled {
            return;
        }
        match &e.key {
            Key::Named(NamedKey::ArrowDown) if e.modifiers.alt => self.open_list(ctx),
            Key::Named(NamedKey::ArrowDown) => self.choose(ctx, self.selected + 1),
            Key::Named(NamedKey::ArrowUp) if self.selected > 0 => {
                self.choose(ctx, self.selected - 1)
            }
            Key::Named(NamedKey::ArrowUp) => {}
            _ => return,
        }
        ctx.set_handled();
    }

    fn on_access(&mut self, ctx: &mut EventCtx, request: &accesskit::ActionRequest) {
        let expand = request.action == accesskit::Action::Expand && self.press.enabled;
        if self.press.access(request) || expand {
            self.open_list(ctx);
        }
    }

    /// The list's choice is the combo's.
    fn on_child_action(&mut self, ctx: &mut EventCtx, action: &Action) -> bool {
        if let Some(&MenuAction::Chosen(id)) = action.get::<MenuAction>() {
            self.choose(ctx, id as usize);
            ctx.request_focus();
            return true;
        }
        false
    }

    fn on_popup_closed(&mut self, ctx: &mut EventCtx, popup: WidgetId) {
        if self.open == Some(popup) {
            self.open = None;
            ctx.request_access();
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
        let style = ctx
            .theme()
            .text(tokens::BUTTON_TEXT, WidgetState::default());
        let widest = self
            .items
            .iter()
            .map(|i| ctx.text_layout(i, &style, None).width())
            .fold(0.0, f32::max);
        let w = (PAD + widest + ARROW + PAD).ceil();
        Size::new(known.width.unwrap_or(w), known.height.unwrap_or(28.0))
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, _: Size) {
        let s = self.press.state(WidgetState::default());
        let style = ctx.theme().text(tokens::BUTTON_TEXT, s);
        let label = self.items.get(self.selected).cloned().unwrap_or_default();
        self.text = Some(ctx.text_layout(&label, &style, None));
        self.arrow = Some(ctx.text_layout("\u{2304}", &style, None));
        ctx.request_paint();
    }

    fn theme_changed(&mut self, ctx: &mut WidgetCtx) {
        self.text = None;
        ctx.request_layout();
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let s = self.press.state(ctx.state());
        let b = ctx.bounds();
        let radius = ctx.theme().metric(tokens::BUTTON_RADIUS, s);
        let fill = Paint::Linear {
            from: Point::new(0.0, 0.0),
            to: Point::new(0.0, b.h),
            start: ctx.colour(tokens::BUTTON_TOP, s),
            end: ctx.colour(tokens::BUTTON_BOTTOM, s),
        };
        let border = Border {
            width: 1.0,
            colour: ctx.colour(tokens::BUTTON_EDGE, s),
        };
        ctx.bordered(b, radius, fill, border);
        let mid = |l: &TextLayout| ((b.h - l.height()) / 2.0).round();
        if let Some(t) = &self.text {
            ctx.text(t, Point::new(PAD, mid(t)));
        }
        if let Some(a) = &self.arrow {
            ctx.text(a, Point::new(b.w - PAD - a.width(), mid(a)));
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::ComboBox
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        if let Some(v) = self.items.get(self.selected) {
            node.set_value(v.as_str());
        }
        if let Some(l) = &self.label {
            node.set_label(l.as_str());
        }
        if !self.press.enabled {
            node.set_disabled();
        }
        node.set_expanded(self.open.is_some());
        node.add_action(accesskit::Action::Expand);
        self.press.accessibility(node);
    }
}
