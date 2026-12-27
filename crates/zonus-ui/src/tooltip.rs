//! Tooltips: `Widget::tooltip` shown when the pointer rests on the widget.
//!
//! - The pointer comes to rest on the deepest hovered widget that has a tooltip there
//!   (`Widget::tooltip_at`; a widget's parts may say different things); after
//!   `tooltip.delay` (a theme metric, in seconds) the tooltip shows below and right of the
//!   pointer, inside the window. Moving within the same widget keeps the clock running.
//! - Leaving the widget, a press, a wheel or a key hides it; it does not come back until the
//!   pointer leaves the widget and returns. Moving to a part of it with another text counts as
//!   another widget (lane A's track header pads).
//! - While a tooltip is up, and for `WARM` after one went, the next widget's tooltip shows at
//!   once: moving along a toolbar reads it without waiting at every button.
//! - Waiting costs one timer and no frames. The timer belongs to the window's popup layer, and
//!   the `Ui` handles it itself.

use std::time::{Duration, Instant};

use crate::ctx::{LayoutCtx, MeasureCtx, PaintCtx};
use crate::display::Border;
use crate::geom::{Point, Rect, Size};
use crate::popup::{Placement, PopupKind};
use crate::text::TextLayout;
use crate::theme::{WidgetState, tokens};
use crate::timer::TimerId;
use crate::ui::{Ui, WindowKey};
use crate::widget::{Widget, WidgetId};

/// How long after a tooltip went the next one still shows at once.
const WARM: Duration = Duration::from_millis(500);
/// The widest a tooltip is before its text wraps.
const MAX_WIDTH: f32 = 320.0;

#[derive(Default)]
pub(crate) struct TipState {
    /// The widget the pointer rests on whose tooltip is pending or shown, and its text there.
    target: Option<WidgetId>,
    text: Option<String>,
    timer: Option<TimerId>,
    shown: Option<WidgetId>,
    warm_until: Option<Instant>,
    /// Hidden by a press or a key: stays hidden until the target changes.
    suppressed: bool,
}

/// The tooltip's own widget: a label on a panel.
pub struct Tooltip {
    text: String,
    layout: Option<TextLayout>,
}

impl Tooltip {
    pub fn text(&self) -> &str {
        &self.text
    }
}

fn padding(theme: &crate::theme::Theme) -> Size {
    let p = theme.metric(tokens::TOOLTIP_PADDING, WidgetState::default());
    Size::new(p * 1.5, p)
}

impl Widget for Tooltip {
    fn hit_test(&self, _: Point, _: Size) -> bool {
        false
    }

    fn measure(
        &mut self,
        ctx: &mut MeasureCtx,
        _: taffy::Size<Option<f32>>,
        _: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        let style = ctx
            .theme()
            .text(tokens::TOOLTIP_TEXT, WidgetState::default());
        let pad = padding(ctx.theme());
        let l = ctx.text_layout(&self.text, &style, Some(MAX_WIDTH));
        Size::new(
            l.width().ceil() + 2.0 * pad.w,
            l.height().ceil() + 2.0 * pad.h,
        )
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        let style = ctx
            .theme()
            .text(tokens::TOOLTIP_TEXT, WidgetState::default());
        let pad = padding(ctx.theme());
        self.layout = Some(ctx.text_layout(&self.text, &style, Some(size.w - 2.0 * pad.w + 1.0)));
        ctx.request_paint();
    }

    fn theme_changed(&mut self, ctx: &mut crate::ctx::WidgetCtx) {
        self.layout = None;
        ctx.request_layout();
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let s = WidgetState::default();
        let border = Border {
            width: 1.0,
            colour: ctx.colour(tokens::TOOLTIP_BORDER, s),
        };
        let radius = ctx.theme().metric(tokens::TOOLTIP_RADIUS, s);
        let bg = ctx.colour(tokens::TOOLTIP_BACKGROUND, s);
        ctx.bordered(ctx.bounds(), radius, bg, border);
        let pad = padding(ctx.theme());
        if let Some(l) = &self.layout {
            ctx.text(l, Point::new(pad.w, pad.h));
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Tooltip
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label(self.text.as_str());
    }
}

impl Ui {
    /// The tooltip shown in the window, if any.
    pub fn tooltip(&self, key: WindowKey) -> Option<WidgetId> {
        self.window(key)?
            .tip
            .shown
            .filter(|&t| self.tree.contains(t))
    }

    /// The deepest hovered widget with a tooltip at the pointer, and that tooltip.
    fn tooltip_target(&self, key: WindowKey) -> Option<(WidgetId, String)> {
        let win = self.window(key)?;
        let p = win.pointer?;
        win.hovered.iter().rev().find_map(|&id| {
            let node = self.tree.get(id)?;
            let text = node
                .widget
                .as_ref()?
                .tooltip_at(p.minus(node.rect.origin()))?;
            Some((id, text))
        })
    }

    /// After the pointer moved (or left): starts, keeps or ends the wait for a tooltip.
    pub(crate) fn follow_tooltip(&mut self, key: WindowKey) {
        let (target, text) = self.tooltip_target(key).unzip();
        let Some(win) = self.window(key) else { return };
        if target == win.tip.target && text == win.tip.text {
            return;
        }
        let warm =
            win.tip.shown.is_some() || win.tip.warm_until.is_some_and(|t| self.shared.now < t);
        self.hide_tooltip(key, false);
        let delay = self
            .shared
            .theme
            .metric(tokens::TOOLTIP_DELAY, WidgetState::default());
        let layer = self.window(key).map(|w| w.layer);
        let now = self.shared.now;
        let Some(win) = self.window_mut(key) else {
            return;
        };
        win.tip.target = target;
        win.tip.text = text;
        win.tip.suppressed = false;
        if target.is_none() {
            return;
        }
        if warm {
            self.show_tooltip(key);
        } else if let Some(layer) = layer {
            let at = now + Duration::from_secs_f32(delay.max(0.0));
            let timer = self.shared.timers.start(layer, at);
            if let Some(win) = self.window_mut(key) {
                win.tip.timer = Some(timer);
            }
        }
    }

    /// Hides the tooltip and stops the wait. `suppress`: a press or a key, after which the
    /// same widget shows none until the pointer leaves it.
    pub(crate) fn hide_tooltip(&mut self, key: WindowKey, suppress: bool) {
        let now = self.shared.now;
        let Some(win) = self.window_mut(key) else {
            return;
        };
        let timer = win.tip.timer.take();
        let shown = win.tip.shown.take();
        if suppress {
            win.tip.suppressed = true;
        }
        if shown.is_some() {
            win.tip.warm_until = Some(now + WARM);
        }
        if let Some(t) = timer {
            self.shared.timers.cancel(t);
        }
        if let Some(s) = shown {
            self.shared.popups.retain(|r| r.id != s);
            self.shared.removals.push(s);
        }
    }

    /// Which window's tooltip timer `timer` is, if it is one.
    pub(crate) fn tooltip_timer_window(
        &self,
        owner: WidgetId,
        timer: TimerId,
    ) -> Option<WindowKey> {
        let key = self.window_of(owner)?;
        let win = self.window(key)?;
        (win.layer == owner && win.tip.timer == Some(timer)).then_some(key)
    }

    /// Shows the target's tooltip beside the pointer.
    pub(crate) fn show_tooltip(&mut self, key: WindowKey) {
        let Some(win) = self.window_mut(key) else {
            return;
        };
        win.tip.timer = None;
        let (Some(target), Some(p), false) = (win.tip.target, win.pointer, win.tip.suppressed)
        else {
            return;
        };
        let Some(text) = win.tip.text.clone() else {
            return;
        };
        // Below the pointer by a cursor's height, so the cursor does not cover it.
        let anchor = Rect::new(p.x, p.y, 0.0, 20.0);
        let widget = Box::new(Tooltip { text, layout: None });
        let id = crate::popup::open(
            &mut self.tree,
            &mut self.shared,
            target,
            widget,
            anchor,
            Placement::Below,
            PopupKind::Tooltip,
        );
        if let Some(win) = self.window_mut(key) {
            win.tip.shown = id;
        }
    }
}
