//! Keyboard focus, key routing, input-method text and the clipboard seam.
//!
//! The rules:
//!
//! - One widget per window has the focus, or none. A widget takes it with `request_focus`
//!   (usually on a press); the change happens once the running dispatch is over, and the widget
//!   that loses it hears `on_focus(false)` before the one that gets it hears `on_focus(true)`.
//! - A press anywhere outside the focused widget (and its descendants) takes the focus away
//!   before the press is dispatched, so a text field commits before the click lands.
//!   A press on a widget that leaves the focus (`Widget::leaves_focus`: the menu bar) does not.
//! - Keys go from the root down to the focused widget and back up, in the three phases; with no
//!   focus, to the root alone, so the app's shortcuts still work.
//! - Input-method text goes to the focused widget only. While it has the focus it may ask for
//!   text input with an area for the candidate window (`set_ime_area`); the platform adapter reads
//!   it with `Ui::ime_area`. Losing the focus ends text input.

use std::time::Instant;

use crate::ctx::{CaptureOp, FocusOp};
use crate::geom::{Point, Rect};
use crate::keys::{Clipboard, ImeEvent, Key, KeyEvent, NamedKey};
use crate::passes;
use crate::tree::Need;
use crate::ui::{Ui, WindowKey};
use crate::widget::WidgetId;

impl Ui {
    /// Delivers a key to the window. Returns whether a widget handled it.
    pub fn key_event(&mut self, key: WindowKey, event: KeyEvent, now: Instant) -> bool {
        self.shared.now = now;
        self.shared.modifiers = event.modifiers;
        if let Some(win) = self.window_mut(key)
            && event.is_press()
            && !is_modifier(&event)
        {
            win.keyboard = true;
        }
        if event.is_press() && !is_modifier(&event) {
            self.hide_tooltip(key, true);
        }
        if event.is_press() && event.is_named(NamedKey::Escape) && self.cancel_drag() {
            self.refresh_cursor(key);
            return true;
        }
        let Some(win) = self.window(key) else {
            return false;
        };
        let target = win
            .focus
            .filter(|&f| self.tree.contains(f))
            .unwrap_or(win.root);
        let path = self.tree.path(target);
        let mut handled = false;
        let mut op = CaptureOp::Keep;
        let captured = win.capture;
        self.route(&path, captured, &mut handled, &mut op, |w, ctx| {
            w.on_key(ctx, &event)
        });
        self.flush_removals();
        // Tab that no widget took moves the focus; with Cmd, Ctrl or Alt it is a shortcut.
        let m = event.modifiers;
        if !handled
            && event.is_press()
            && event.is_named(NamedKey::Tab)
            && !(m.ctrl || m.meta || m.alt)
        {
            self.focus_next(key, m.shift);
            handled = true;
        }
        // Escape that no widget took closes the top popup.
        if !handled && event.is_press() && event.is_named(NamedKey::Escape) {
            handled = self.escape_popup(key);
            self.flush_removals();
        }
        self.refresh_cursor(key);
        handled
    }

    /// Moves the focus to the next focusable widget of the window in tree order (`backwards`:
    /// the previous), wrapping around. Widgets that cannot be seen (no size, cut away) are
    /// skipped. Shows the focus ring.
    pub fn focus_next(&mut self, key: WindowKey, backwards: bool) {
        let from = self.focused(key);
        self.focus_after(key, from, backwards);
        self.flush_removals();
    }

    /// Focuses the focusable widget after `from` in tree order (`backwards`: before it),
    /// wrapping; with no `from`, the first (or last). `from` need not be focusable itself.
    fn focus_after(&mut self, key: WindowKey, from: Option<WidgetId>, backwards: bool) {
        let mut order = self.paint_order(key);
        // A modal popup keeps the focus inside it.
        let modal = self.popups(key).into_iter().rev().find(|&p| {
            self.tree
                .get(p)
                .and_then(|n| n.widget.as_ref())
                .is_some_and(|w| w.modal())
        });
        if let Some(m) = modal {
            order.retain(|&id| self.tree.path(id).contains(&m));
        }
        let anchor = from.and_then(|f| order.iter().position(|&id| id == f));
        let focusable = |ui: &Ui, id: WidgetId| {
            ui.tree.get(id).is_some_and(|n| {
                !n.clip.is_empty() && n.widget.as_ref().is_some_and(|w| w.accepts_focus())
            })
        };
        // Start just past the anchor and go round once.
        let n = order.len();
        if n == 0 {
            return;
        }
        let start = match (anchor, backwards) {
            (Some(i), false) => i + 1,
            (Some(i), true) => i + n - 1,
            (None, false) => 0,
            (None, true) => n - 1,
        };
        let step = if backwards { n - 1 } else { 1 };
        let next = (0..n)
            .map(|k| order[(start + k * step) % n])
            .find(|&id| focusable(self, id));
        order.clear();
        let Some(next) = next else { return };
        if let Some(win) = self.window_mut(key) {
            win.keyboard = true;
        }
        self.set_focus(key, Some(next));
    }

    /// Delivers input-method text to the focused widget. Returns whether one took it.
    pub fn ime_event(&mut self, key: WindowKey, event: ImeEvent, now: Instant) -> bool {
        self.shared.now = now;
        let Some(focus) = self.focused(key) else {
            return false;
        };
        self.deliver_simple(focus, |w, ctx| w.on_ime(ctx, &event));
        self.flush_removals();
        true
    }

    pub fn focused(&self, key: WindowKey) -> Option<WidgetId> {
        self.window(key)?.focus.filter(|&f| self.tree.contains(f))
    }

    /// Gives `id` the focus of its window, as `request_focus` would.
    pub fn focus(&mut self, id: WidgetId) {
        if let Some(key) = self.window_of(id) {
            self.set_focus(key, Some(id));
            self.flush_removals();
        }
    }

    pub fn clear_focus(&mut self, key: WindowKey) {
        self.set_focus(key, None);
        self.flush_removals();
    }

    /// Where the focused widget wants text input, in the platform's logical pixels, or `None`
    /// when no widget does. The platform adapter turns the IME on and places its candidate window
    /// here.
    pub fn ime_area(&self, key: WindowKey) -> Option<Rect> {
        let (owner, area) = self.window(key)?.ime?;
        let origin = self.tree.get(owner)?.rect.origin();
        Some(self.to_platform(area.translate(origin)))
    }

    /// Installs the system clipboard; until then the clipboard lives in memory.
    pub fn set_clipboard(&mut self, clipboard: Box<dyn Clipboard>) {
        self.shared.clipboard = clipboard;
    }

    /// Before a press: the focused widget loses the focus unless the press is on it or inside it.
    pub(crate) fn drop_focus_outside(&mut self, key: WindowKey, pos: Point) {
        let Some(focus) = self.focused(key) else {
            return;
        };
        let root = self.window(key).map(|w| w.frame);
        let hit = root.and_then(|r| passes::hit_test(&self.tree, r, pos));
        let path = hit.map(|h| self.tree.path(h)).unwrap_or_default();
        let inside = path.contains(&focus);
        let leaves = path.iter().any(|&w| {
            (self.tree.get(w))
                .and_then(|n| n.widget.as_ref())
                .is_some_and(|w| w.leaves_focus())
        });
        if !inside && !leaves {
            self.set_focus(key, None);
        }
    }

    pub(crate) fn apply_focus_ops(&mut self) {
        for op in std::mem::take(&mut self.shared.focus_ops) {
            let id = match op {
                FocusOp::Take(id) | FocusOp::Resign(id) | FocusOp::Next { from: id, .. } => id,
            };
            let Some(key) = self.window_of(id) else {
                continue;
            };
            match op {
                FocusOp::Take(id) => {
                    // A popup taking the focus remembers who had it, to give it back on closing.
                    let before = self.focused(key).filter(|&f| f != id);
                    if let Some(r) = self.shared.popups.iter_mut().find(|r| r.id == id)
                        && r.focus_before.is_none()
                    {
                        r.focus_before = before;
                    }
                    self.set_focus(key, Some(id))
                }
                FocusOp::Resign(id) if self.focused(key) == Some(id) => self.set_focus(key, None),
                FocusOp::Resign(_) => {}
                FocusOp::Next { from, backwards } => self.focus_after(key, Some(from), backwards),
            }
        }
    }

    pub(crate) fn apply_ime_ops(&mut self) {
        for (id, area) in std::mem::take(&mut self.shared.ime_ops) {
            let Some(key) = self.window_of(id) else {
                continue;
            };
            if self.focused(key) != Some(id) {
                continue;
            }
            if let Some(win) = self.window_mut(key) {
                win.ime = area.map(|a| (id, a));
            }
        }
    }

    pub(crate) fn set_focus(&mut self, key: WindowKey, new: Option<WidgetId>) {
        // Only a widget that accepts the focus gets it: a disabled control asking is refused.
        if let Some(n) = new
            && !self
                .tree
                .get(n)
                .and_then(|n| n.widget.as_ref())
                .is_some_and(|w| w.accepts_focus())
        {
            return;
        }
        let Some(win) = self.window(key) else { return };
        let old = win.focus.filter(|&f| self.tree.contains(f));
        if old == new {
            return;
        }
        if let Some(win) = self.window_mut(key) {
            win.focus = new;
            // Text input belongs to the widget that asked; a new focus asks again.
            win.ime = None;
        }
        let ring = self.window(key).is_some_and(|w| w.keyboard)
            && new
                .and_then(|n| self.tree.get(n))
                .and_then(|n| n.widget.as_ref())
                .is_none_or(|w| w.shows_focus_ring());
        if let Some(old) = old {
            if let Some(node) = self.tree.get_mut(old) {
                node.focused = false;
                node.ring = false;
            }
            self.tree.mark(old, Need::Paint);
            self.tree.mark(old, Need::Access);
            self.deliver_simple(old, |w, ctx| w.on_focus(ctx, false));
        }
        if let Some(new) = new {
            if let Some(node) = self.tree.get_mut(new) {
                node.focused = true;
                node.ring = ring;
            }
            self.tree.mark(new, Need::Paint);
            self.tree.mark(new, Need::Access);
            self.deliver_simple(new, |w, ctx| w.on_focus(ctx, true));
        }
    }
}

fn is_modifier(e: &KeyEvent) -> bool {
    matches!(
        e.key,
        Key::Named(NamedKey::Shift | NamedKey::Control | NamedKey::Alt | NamedKey::Meta)
    )
}
