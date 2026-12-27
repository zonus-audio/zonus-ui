//! Routing input to widgets: pointer events with capture and bubble, pointer capture, hover,
//! click counting and the cursor; timers, animation frames and accessibility actions.
//!
//! The rules:
//!
//! - A pointer event goes from the root down to the target's parent (`Phase::Capture`), to the
//!   target (`Phase::Target`), and back up (`Phase::Bubble`). `set_handled` stops it.
//! - While a widget holds the capture, moves and button events go to it alone, in
//!   `Phase::Target`, wherever the pointer is. Wheel events always follow the pointer. The capture
//!   ends when the last button is released, or on `release_pointer`.
//! - The hovered widgets are the hit widget and its ancestors. While a widget holds the capture,
//!   only the captured widget and its ancestors can be hovered, and they are exactly when the
//!   pointer is inside the captured widget.
//! - The cursor is the nearest one set on the captured widget's path, or else on the hovered path.

use std::time::{Duration, Instant};

use crate::ctx::{CaptureOp, EventCtx};
use crate::event::{Phase, PointerEvent, PointerKind};
use crate::passes;
use crate::ui::{LastClick, Ui, WindowKey};
use crate::widget::{Widget, WidgetId};

/// The longest gap between two presses that still counts them as one multi-click.
pub const MULTI_CLICK_INTERVAL: Duration = Duration::from_millis(500);
/// The furthest two presses may be apart, in logical pixels, to count as one multi-click.
pub const MULTI_CLICK_DISTANCE: f32 = 4.0;

impl Ui {
    /// Delivers a pointer event to the window. Returns whether a widget handled it.
    pub fn pointer_event(&mut self, key: WindowKey, mut event: PointerEvent, now: Instant) -> bool {
        self.shared.now = now;
        self.shared.modifiers = event.modifiers;
        self.pointer_from_platform(&mut event);
        let Some(win) = self.window_mut(key) else {
            return false;
        };
        match event.kind {
            PointerKind::Down(b) => {
                win.buttons.insert(b);
                let count = match win.last_click {
                    Some(c)
                        if c.button == b
                            && now.saturating_duration_since(c.at) <= MULTI_CLICK_INTERVAL
                            && c.pos.distance(event.pos) <= MULTI_CLICK_DISTANCE =>
                    {
                        c.count.saturating_add(1)
                    }
                    _ => 1,
                };
                win.last_click = Some(LastClick {
                    at: now,
                    pos: event.pos,
                    button: b,
                    count,
                });
                event.click_count = count;
            }
            PointerKind::Up(b) => {
                win.buttons.remove(b);
                event.click_count = win
                    .last_click
                    .filter(|c| c.button == b)
                    .map_or(1, |c| c.count);
            }
            PointerKind::Move | PointerKind::Wheel { .. } => event.click_count = 0,
        }
        event.buttons = win.buttons;
        win.pointer = Some(event.pos);
        let capture = win.capture.filter(|&c| self.tree.contains(c));
        let is_wheel = matches!(event.kind, PointerKind::Wheel { .. });
        if self.drag.is_some() && !is_wheel {
            return self.drag_pointer(key, &event);
        }

        self.update_hover(key);
        self.shared.press_target = None;
        if matches!(event.kind, PointerKind::Down(_)) {
            if let Some(win) = self.window_mut(key) {
                win.keyboard = false;
            }
            self.hide_tooltip(key, true);
            if self.dismiss_for_press(key, event.pos) {
                // A press outside every popup only closes them.
                self.flush_removals();
                self.update_hover(key);
                self.refresh_cursor(key);
                return true;
            }
            self.drop_focus_outside(key, event.pos);
            self.shared.press_target = self.hit_test(key, event.pos);
        }
        if is_wheel {
            self.hide_tooltip(key, true);
        }
        let mut handled = false;
        let mut op = CaptureOp::Keep;
        match capture {
            Some(target) if !is_wheel => {
                self.deliver(
                    target,
                    Phase::Target,
                    capture,
                    &mut handled,
                    &mut op,
                    |w, ctx| w.on_pointer(ctx, &event),
                );
            }
            _ => {
                let root = self.window(key).map(|w| w.frame);
                if let Some(target) = root.and_then(|r| passes::hit_test(&self.tree, r, event.pos))
                {
                    let path = self.tree.path(target);
                    self.route(&path, capture, &mut handled, &mut op, |w, ctx| {
                        w.on_pointer(ctx, &event)
                    });
                }
            }
        }
        self.apply_capture(key, op);
        self.flush_removals();
        self.begin_drag(key, &event);
        if matches!(event.kind, PointerKind::Up(_))
            && event.buttons.is_empty()
            && let Some(win) = self.window_mut(key)
        {
            win.capture = None;
        }
        self.update_hover(key);
        if matches!(event.kind, PointerKind::Move) && event.buttons.is_empty() {
            self.follow_tooltip(key);
        }
        self.flush_removals();
        self.refresh_cursor(key);
        handled
    }

    /// A bare modifier change (`set_modifiers`) to every window's widget holding the pointer, or
    /// else the one under it (`Widget::on_modifiers`), then its cursor read again.
    pub(crate) fn modifiers_changed(&mut self, modifiers: crate::Modifiers) {
        let keys: Vec<WindowKey> = self.windows().collect();
        for key in keys {
            let Some(win) = self.window(key) else {
                continue;
            };
            let capture = win.capture.filter(|&c| self.tree.contains(c));
            let path = match capture {
                Some(c) => self.tree.path(c),
                None => win.hovered.clone(),
            };
            if path.is_empty() {
                continue;
            }
            let (mut handled, mut op) = (false, CaptureOp::Keep);
            self.route(&path, capture, &mut handled, &mut op, |w, ctx| {
                w.on_modifiers(ctx, modifiers)
            });
            self.apply_capture(key, op);
            self.flush_removals();
            self.refresh_cursor(key);
        }
    }

    /// The pointer left the window. Hover ends; a capture stays, since drags go on outside.
    pub fn pointer_left(&mut self, key: WindowKey, now: Instant) {
        self.shared.now = now;
        if let Some(win) = self.window_mut(key) {
            win.pointer = None;
        }
        self.update_hover(key);
        self.follow_tooltip(key);
        self.flush_removals();
        self.refresh_cursor(key);
    }

    /// The gesture was cut short (the window lost focus, the OS took the pointer): buttons are
    /// forgotten and the captured widget, if any, gets `on_capture_lost`.
    pub fn pointer_cancel(&mut self, key: WindowKey, now: Instant) {
        self.shared.now = now;
        let Some(win) = self.window_mut(key) else {
            return;
        };
        win.buttons = Default::default();
        self.cancel_drag();
        let Some(win) = self.window_mut(key) else {
            return;
        };
        if let Some(lost) = win.capture.take() {
            self.deliver_simple(lost, |w, ctx| w.on_capture_lost(ctx));
        }
        self.update_hover(key);
        self.flush_removals();
        self.refresh_cursor(key);
    }

    /// Fires every timer due at `now`, earliest first.
    pub fn fire_timers(&mut self, now: Instant) {
        self.shared.now = now;
        for (timer, owner) in self.shared.timers.take_due(now) {
            if let Some(key) = self.tooltip_timer_window(owner, timer) {
                self.show_tooltip(key);
                continue;
            }
            self.deliver_simple(owner, |w, ctx| w.on_timer(ctx, timer));
        }
        self.flush_removals();
    }

    /// Delivers an AccessKit action request to the widget it names. Returns whether that widget
    /// exists.
    pub fn access_action(&mut self, request: &accesskit::ActionRequest, now: Instant) -> bool {
        self.shared.now = now;
        let target = WidgetId::from_access_id(request.target_node);
        if !self.tree.contains(target) {
            return false;
        }
        let focusable = self
            .tree
            .get(target)
            .and_then(|n| n.widget.as_ref())
            .is_some_and(|w| w.accepts_focus());
        if request.action == accesskit::Action::Focus
            && focusable
            && let Some(key) = self.window_of(target)
        {
            // An assistive technology moving the focus is the keyboard's kind of focus.
            if let Some(win) = self.window_mut(key) {
                win.keyboard = true;
            }
            self.focus(target);
            return true;
        }
        self.deliver_simple(target, |w, ctx| w.on_access(ctx, request));
        self.flush_removals();
        true
    }

    pub(crate) fn run_anim_frames(&mut self, key: WindowKey, now: Instant) {
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.shared.anim)
            .into_iter()
            .partition(|&id| self.window_of(id) == Some(key));
        self.shared.anim = rest;
        let Some(win) = self.window_mut(key) else {
            return;
        };
        if mine.is_empty() {
            win.last_anim = None;
            return;
        }
        let interval = win
            .last_anim
            .map_or(Duration::ZERO, |t| now.saturating_duration_since(t));
        win.last_anim = Some(now);
        for id in mine {
            self.deliver_simple(id, |w, ctx| w.on_anim_frame(ctx, interval));
        }
        self.flush_removals();
    }

    /// Recomputes the hovered path from the pointer position and the capture, and tells the
    /// widgets that left it (deepest first) and those that entered it (outermost first).
    fn update_hover(&mut self, key: WindowKey) {
        let Some(win) = self.window(key) else { return };
        let new_path = match (win.pointer, win.capture.filter(|&c| self.tree.contains(c))) {
            (None, _) => Vec::new(),
            (Some(p), Some(c)) => {
                let inside = self.tree.get(c).is_some_and(|n| n.clip.contains(p));
                if inside {
                    self.tree.path(c)
                } else {
                    Vec::new()
                }
            }
            (Some(p), None) => passes::hit_test(&self.tree, win.frame, p)
                .map(|t| self.tree.path(t))
                .unwrap_or_default(),
        };
        let old_path = win.hovered.clone();
        let common = old_path
            .iter()
            .zip(&new_path)
            .take_while(|(a, b)| a == b)
            .count();
        if let Some(win) = self.window_mut(key) {
            win.hovered = new_path.clone();
        }
        for &id in old_path[common..].iter().rev() {
            if let Some(node) = self.tree.get_mut(id) {
                node.hovered = false;
            }
            self.deliver_simple(id, |w, ctx| w.on_hover(ctx, false));
        }
        for &id in &new_path[common..] {
            if let Some(node) = self.tree.get_mut(id) {
                node.hovered = true;
            }
            self.deliver_simple(id, |w, ctx| w.on_hover(ctx, true));
        }
    }

    pub(crate) fn refresh_cursor(&mut self, key: WindowKey) {
        let Some(win) = self.window(key) else { return };
        let path = match win.capture.filter(|&c| self.tree.contains(c)) {
            Some(c) => self.tree.path(c),
            None => win.hovered.clone(),
        };
        let cursor = self.drag_cursor().unwrap_or_else(|| {
            path.iter()
                .rev()
                .find_map(|&id| self.tree.get(id).and_then(|n| n.cursor))
                .unwrap_or_default()
        });
        if let Some(win) = self.window_mut(key) {
            win.cursor = cursor;
        }
    }

    fn apply_capture(&mut self, key: WindowKey, op: CaptureOp) {
        let Some(win) = self.window_mut(key) else {
            return;
        };
        match op {
            CaptureOp::Keep => {}
            CaptureOp::Release => win.capture = None,
            CaptureOp::Capture(id) => {
                let previous = win.capture.replace(id);
                if let Some(lost) = previous.filter(|&p| p != id) {
                    self.deliver_simple(lost, |w, ctx| w.on_capture_lost(ctx));
                }
            }
        }
    }

    /// Routes along `path` (root first, target last) through the three phases.
    pub(crate) fn route(
        &mut self,
        path: &[WidgetId],
        captured: Option<WidgetId>,
        handled: &mut bool,
        op: &mut CaptureOp,
        f: impl Fn(&mut dyn Widget, &mut EventCtx),
    ) {
        let Some((&target, ancestors)) = path.split_last() else {
            return;
        };
        for &id in ancestors {
            self.deliver(id, Phase::Capture, captured, handled, op, &f);
            if *handled {
                return;
            }
        }
        self.deliver(target, Phase::Target, captured, handled, op, &f);
        for &id in ancestors.iter().rev() {
            if *handled {
                return;
            }
            self.deliver(id, Phase::Bubble, captured, handled, op, &f);
        }
    }

    fn deliver(
        &mut self,
        id: WidgetId,
        phase: Phase,
        captured: Option<WidgetId>,
        handled: &mut bool,
        op: &mut CaptureOp,
        f: impl FnOnce(&mut dyn Widget, &mut EventCtx),
    ) {
        passes::call(&mut self.tree, &mut self.shared, id, |w, base| {
            f(
                w,
                &mut EventCtx {
                    base,
                    phase,
                    handled,
                    capture: op,
                    captured,
                },
            )
        });
    }

    /// Delivers a notification that is not routed and cannot take the capture (hover, timers,
    /// animation frames, accessibility actions, capture loss).
    pub(crate) fn deliver_simple(
        &mut self,
        id: WidgetId,
        f: impl FnOnce(&mut dyn Widget, &mut EventCtx),
    ) {
        let mut handled = false;
        let mut op = CaptureOp::Keep;
        self.deliver(id, Phase::Target, None, &mut handled, &mut op, f);
    }
}
