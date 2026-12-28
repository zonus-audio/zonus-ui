//! Popups: widgets shown above a window's content, placed beside an anchor, inside the window.
//!
//! Every window's top node is a `Frame` (the toolkit's own) holding the app's root and, above it,
//! the popup `Layer`. A popup is a child of the layer, so hit testing, paint order, Tab and the
//! frame passes cover it with no special case; to assistive technologies it is a child of the
//! app's root. The rules:
//!
//! - **Placement.** A popup is as big as its content (measured) and sits beside its anchor
//!   (`Placement`). Where it does not fit it flips to the other side if that side has room, or
//!   more room than this one; then it is moved to lie inside its room: the window, or, where the
//!   adapter gives one (`Ui::set_popup_room`, macOS), the monitor's work area around it, the
//!   popups past the window's edge drawn on a window of their own. Without a room they stay in
//!   the window, as Wayland allows nothing else.
//! - **Owner.** The widget that opened a popup owns it. The popup's actions bubble on from the
//!   popup to its owner and the owner's ancestors, as if it were the owner's child; the owner
//!   hears `Widget::on_popup_closed`, and so does the popup itself, first, while its actions still
//!   reach the owner (a colour picker commits as it closes); removing the owner closes its popups.
//! - **Closing.** A press outside every popup closes them all and goes no further (it does not
//!   reach what is under it, as on macOS), except on a widget that opens a menu
//!   (`Widget::opens_menu`) and opened none of them: it goes on to it, so a press on the next
//!   menu button switches menus, as between menu-bar titles; a press in a popup closes the popups above it that are
//!   not its own ancestors. Escape that no widget took closes the top popup. Closing a popup
//!   closes the popups it owns.
//! - **Focus.** A popup that accepts the focus takes it when it opens. When a popup closes with
//!   the focus inside it, the focus goes back to its owner, if the owner accepts it, else to
//!   whoever had it when the popup took it (a menu bar's menu, over a focused editor).
//!
//! Toolkit-drawn popups go *under* a native child view (a plugin editor): design menus to open
//! beside an editor, not over it.

use crate::ctx::{LayoutCtx, Shared, WidgetCtx};
use crate::geom::{Point, Rect, Size};
use crate::tree::Tree;
use crate::ui::{Ui, WindowKey};
use crate::widget::{Widget, WidgetId};

/// Where a popup goes relative to its anchor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// Under the anchor, left edges aligned: a drop-down.
    Below,
    Above,
    /// Right of the anchor, top edges aligned: a submenu.
    Right,
    Left,
    /// Its top left at the anchor's: a context menu at the pointer. It flips left and up where it
    /// does not fit.
    At,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PopupKind {
    Popup,
    Tooltip,
    /// A drag's preview.
    Drag,
}

pub(crate) struct PopupRec {
    pub id: WidgetId,
    pub window: WindowKey,
    pub owner: WidgetId,
    /// In window coordinates.
    pub anchor: Rect,
    pub placement: Placement,
    pub kind: PopupKind,
    /// The widget whose press opened it, if a press did (a menu button's).
    pub opener: Option<WidgetId>,
    /// It scrolls what does not fit (`Widget::scrolls_in_popup`).
    pub scrolls: bool,
    /// Who had the focus when it took it: given it back on closing when its owner will not take
    /// it (a menu bar's menu hands the focus back to the editor it was opened over).
    pub focus_before: Option<WidgetId>,
}

/// A window's top node: the app's root, and the popup layer above it.
pub(crate) struct Frame;

impl Widget for Frame {
    fn hit_test(&self, _: Point, _: Size) -> bool {
        false
    }

    /// The root of the window's AccessKit tree.
    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Window
    }
}

/// Holds a window's open popups, above its content, and places them.
pub(crate) struct Layer;

impl Widget for Layer {
    fn hit_test(&self, _: Point, _: Size) -> bool {
        false
    }

    fn sizes_from_children(&self) -> bool {
        true
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        let window = ctx.base.tree.get(ctx.id()).map(|n| n.window);
        let window_rect = Rect::from_origin_size(Point::ZERO, size);
        // The window, or the room beyond it an adapter gave (`Ui::set_popup_room`).
        let room = ctx
            .base
            .tree
            .get(ctx.id())
            .and_then(|n| n.free_clip)
            .unwrap_or(window_rect);
        let mine: Vec<(WidgetId, Rect, Placement, PopupKind, bool)> = ctx
            .shared
            .popups
            .iter()
            .filter(|r| Some(r.window) == window)
            .map(|r| (r.id, r.anchor, r.placement, r.kind, r.scrolls))
            .collect();
        let max = taffy::AvailableSpace::MaxContent;
        for (id, anchor, placement, kind, scrolls) in mine {
            let wanted = ctx.measure_child(
                id,
                taffy::Size {
                    width: max,
                    height: max,
                },
            );
            let rect = if kind == PopupKind::Drag {
                // A drag preview stays exactly under the pointer, partly outside if need be.
                Rect::from_origin_size(anchor.origin(), wanted)
            } else {
                // A modal dialog's scrim belongs to its window even when menus can
                // extend onto the desktop.
                let modal = ctx
                    .base
                    .tree
                    .get(id)
                    .and_then(|n| n.widget.as_ref())
                    .is_some_and(|w| w.modal());
                let bounds = if modal { window_rect } else { room };
                place(anchor, wanted, placement, bounds, scrolls)
            };
            ctx.place_child(id, rect);
        }
    }
}

/// The least room beside its anchor a drop-down scrolls in rather than covering the anchor: a
/// few rows.
const MIN_SIDE: f32 = 80.0;

/// Where a popup of `size` goes beside `anchor` inside `room` (the window, or the room beyond it);
/// one that `scrolls` may be made shorter to keep its anchor in view.
pub(crate) fn place(
    anchor: Rect,
    size: Size,
    placement: Placement,
    room: Rect,
    scrolls: bool,
) -> Rect {
    let (w, h) = (size.w.min(room.w), size.h.min(room.h));
    // One axis from `lo` to `hi`: `start` is where it goes on the preferred side, `alt` on the
    // other; where neither fits, the side with more space.
    let pick = |start: f32, alt: f32, len: f32, lo: f32, hi: f32| -> f32 {
        let fits = |at: f32| at >= lo && at + len <= hi;
        if fits(start)
            || !fits(alt) && space(start, alt, len, lo, hi) >= space(alt, start, len, lo, hi)
        {
            start
        } else {
            alt
        }
    };
    let (x0, x1, y0, y1) = (room.x, room.right(), room.y, room.bottom());
    // A scrolling drop-down too tall for both sides of its anchor stays on the side with more
    // room, as tall as that side, and scrolls (`menu/scroll.rs`): moved inside the room whole, it rose over its
    // anchor, a menu-bar title included (the user, 2026-10-25). Only where neither side holds a
    // few rows does it cover the anchor, as before.
    if scrolls && matches!(placement, Placement::Below | Placement::Above) {
        let (below, above) = (y1 - anchor.bottom(), anchor.y - y0);
        let down = if placement == Placement::Below {
            size.h <= below || (size.h > above && below >= above)
        } else {
            !(size.h <= above || (size.h > below && above >= below))
        };
        let side = if down { below } else { above };
        if size.h > side && side >= MIN_SIDE.min(size.h) {
            let x = anchor.x.clamp(x0, (x1 - w).max(x0));
            let y = if down {
                anchor.bottom()
            } else {
                anchor.y - side
            };
            return Rect::new(x, y, w, side);
        }
    }
    let (x, y) = match placement {
        Placement::Below => (anchor.x, pick(anchor.bottom(), anchor.y - h, h, y0, y1)),
        Placement::Above => (anchor.x, pick(anchor.y - h, anchor.bottom(), h, y0, y1)),
        Placement::Right => (pick(anchor.right(), anchor.x - w, w, x0, x1), anchor.y),
        Placement::Left => (pick(anchor.x - w, anchor.right(), w, x0, x1), anchor.y),
        Placement::At => (
            pick(anchor.x, anchor.x - w, w, x0, x1),
            pick(anchor.y, anchor.y - h, h, y0, y1),
        ),
    };
    let x = x.clamp(x0, (x1 - w).max(x0));
    let y = y.clamp(y0, (y1 - h).max(y0));
    Rect::new(x, y, w, h)
}

/// The space a popup placed at `at` (rather than at `other`) has on its side, from `lo` to `hi`.
fn space(at: f32, other: f32, len: f32, lo: f32, hi: f32) -> f32 {
    if at >= other { hi - at } else { at + len - lo }
}

/// The popup layer of the window `id` is in: the last child of its frame.
fn layer_of(tree: &Tree, id: WidgetId) -> Option<WidgetId> {
    let frame = *tree.path(id).first()?;
    tree.get(frame)?.children.last().copied()
}

/// Opens `widget` as a popup owned by `owner`, beside `anchor` (window coordinates).
pub(crate) fn open(
    tree: &mut Tree,
    shared: &mut Shared,
    owner: WidgetId,
    widget: Box<dyn Widget>,
    anchor: Rect,
    placement: Placement,
    kind: PopupKind,
) -> Option<WidgetId> {
    let layer = layer_of(tree, owner)?;
    let window = tree.get(owner)?.window;
    let focusable = kind == PopupKind::Popup && widget.accepts_focus();
    let scrolls = widget.scrolls_in_popup();
    let id = crate::passes::add_child(tree, layer, widget);
    shared.popups.push(PopupRec {
        id,
        window,
        owner,
        anchor,
        placement,
        kind,
        opener: shared.press_target,
        scrolls,
        focus_before: None,
    });
    if focusable {
        shared.focus_ops.push(crate::ctx::FocusOp::Take(id));
    }
    Some(id)
}

impl WidgetCtx<'_> {
    /// Opens `widget` as a popup beside `anchor` (in this widget's coordinates), owned by this
    /// widget. A popup that accepts the focus takes it. Returns the popup's id; it stays valid
    /// until the popup closes.
    pub fn open_popup(
        &mut self,
        widget: impl Widget,
        anchor: Rect,
        placement: Placement,
    ) -> WidgetId {
        let origin = self.window_rect().origin();
        open(
            self.tree,
            self.shared,
            self.id,
            Box::new(widget),
            anchor.translate(origin),
            placement,
            PopupKind::Popup,
        )
        .expect("a running widget is in a window")
    }

    /// Closes a popup, and the popups it owns, once the running dispatch is over.
    pub fn close_popup(&mut self, popup: WidgetId) {
        self.shared.popup_closes.push(popup);
    }
}

impl Ui {
    /// Opens `widget` as a popup owned by `owner`, beside `anchor` in window coordinates. `None`
    /// if `owner` is not alive.
    pub fn open_popup(
        &mut self,
        owner: WidgetId,
        widget: impl Widget,
        anchor: Rect,
        placement: Placement,
    ) -> Option<WidgetId> {
        let id = open(
            &mut self.tree,
            &mut self.shared,
            owner,
            Box::new(widget),
            anchor,
            placement,
            PopupKind::Popup,
        );
        self.flush_removals();
        id
    }

    pub fn close_popup(&mut self, popup: WidgetId) {
        self.shared.popup_closes.push(popup);
        self.flush_removals();
    }

    /// The window's open popups, bottom to top. Tooltips are not among them (`Ui::tooltip`).
    pub fn popups(&self, key: WindowKey) -> Vec<WidgetId> {
        self.shared
            .popups
            .iter()
            .filter(|r| r.window == key && r.kind == PopupKind::Popup)
            .map(|r| r.id)
            .collect()
    }

    /// The node a window's popups hang from: for a platform adapter that draws them on a surface
    /// of their own (over a native view, which covers the window's own surface).
    pub fn popup_layer(&self, key: WindowKey) -> Option<WidgetId> {
        self.window(key).map(|w| w.layer)
    }

    /// Where the window's open popups and tooltips draw, shadows included, in window
    /// coordinates; `None` when none is open.
    pub fn popup_bounds(&self, key: WindowKey) -> Option<Rect> {
        self.shared
            .popups
            .iter()
            .filter(|r| r.window == key && r.kind != PopupKind::Drag)
            .filter_map(|r| self.tree.get(r.id))
            .map(|n| {
                if n.painted.is_empty() {
                    n.rect
                } else {
                    n.rect.union(&n.painted)
                }
            })
            .reduce(|a, b| a.union(&b))
    }

    /// Each open popup's and tooltip's own box, shadows left out, in window coordinates; of a
    /// dialog its panel, not the scrim round it. What an adapter shows of a popup window that
    /// cannot be transparent.
    pub fn popup_boxes(&self, key: WindowKey) -> Vec<Rect> {
        self.shared
            .popups
            .iter()
            .filter(|r| r.window == key && r.kind != PopupKind::Drag)
            .filter_map(|r| self.dialog_panel(r.id).or(Some(self.tree.get(r.id)?.rect)))
            .collect()
    }

    /// Closes every popup of the window, the owners told: the window moved, or the app lost the
    /// focus (a popup on a surface of its own would stay behind).
    pub fn close_popups(&mut self, key: WindowKey) {
        let all: Vec<WidgetId> = self
            .shared
            .popups
            .iter()
            .filter(|r| r.window == key && r.kind == PopupKind::Popup)
            .map(|r| r.id)
            .collect();
        self.shared.popup_closes.extend(all);
        self.apply_popup_closes();
        self.flush_removals();
    }

    pub(crate) fn popup_rec(&self, id: WidgetId) -> Option<&PopupRec> {
        self.shared.popups.iter().find(|r| r.id == id)
    }

    /// The parent an action bubbles to: the tree parent, except that a popup's is its owner.
    pub(crate) fn logical_parent(&self, id: WidgetId) -> Option<WidgetId> {
        match self.popup_rec(id) {
            Some(r) => Some(r.owner),
            None => self.tree.get(id).and_then(|n| n.parent),
        }
    }

    /// The popup `id` is in (itself included), if any.
    fn popup_containing(&self, id: WidgetId) -> Option<WidgetId> {
        self.tree.path(id).into_iter().rev().find(|&p| {
            self.popup_rec(p)
                .is_some_and(|r| r.kind == PopupKind::Popup)
        })
    }

    /// Before a press: closes the popups it is not in. Returns whether the press is outside every
    /// popup and must go no further: it does go on to a widget that opens a menu, unless it opened
    /// one of the popups just closed (a press on a menu's own button only closes it).
    pub(crate) fn dismiss_for_press(&mut self, key: WindowKey, pos: Point) -> bool {
        if self.popups(key).is_empty() {
            return false;
        }
        let hit = self.hit_test(key, pos);
        let inside = hit.and_then(|h| self.popup_containing(h));
        // Keep the popup pressed in and the popups it hangs from.
        let mut keep = Vec::new();
        let mut at = inside;
        while let Some(p) = at {
            keep.push(p);
            at = self
                .popup_rec(p)
                .map(|r| r.owner)
                .and_then(|o| self.popup_containing(o));
        }
        let closing: Vec<WidgetId> = self
            .popups(key)
            .into_iter()
            .filter(|p| !keep.contains(p))
            .collect();
        let opened_one = |h: WidgetId| {
            closing
                .iter()
                .any(|&p| self.popup_rec(p).is_some_and(|r| r.opener == Some(h)))
        };
        let goes_on = inside.is_none()
            && hit.is_some_and(|h| {
                !opened_one(h)
                    && self
                        .tree
                        .get(h)
                        .and_then(|n| n.widget.as_ref())
                        .is_some_and(|w| w.opens_menu())
            });
        self.shared.popup_closes.extend(closing);
        self.apply_popup_closes();
        inside.is_none() && !goes_on
    }

    /// Escape that nothing took: closes the top popup. Whether there was one.
    pub(crate) fn escape_popup(&mut self, key: WindowKey) -> bool {
        let Some(&top) = self.popups(key).last() else {
            return false;
        };
        self.shared.popup_closes.push(top);
        self.apply_popup_closes();
        true
    }

    /// Closes what `close_popup` asked for: each popup with the popups it owns, the focus handed
    /// back, the owners told.
    pub(crate) fn apply_popup_closes(&mut self) {
        let asked = std::mem::take(&mut self.shared.popup_closes);
        for first in asked {
            if self.popup_rec(first).is_none() {
                continue;
            }
            // The popup and, transitively, every popup owned by one of them.
            let mut set = vec![first];
            loop {
                let more: Vec<WidgetId> = self
                    .shared
                    .popups
                    .iter()
                    .filter(|r| !set.contains(&r.id))
                    .filter(|r| self.tree.path(r.owner).iter().any(|a| set.contains(a)))
                    .map(|r| r.id)
                    .collect();
                if more.is_empty() {
                    break;
                }
                set.extend(more);
            }
            let owner = self.popup_rec(first).map(|r| r.owner);
            let before = self.popup_rec(first).and_then(|r| r.focus_before);
            let key = self.popup_rec(first).map(|r| r.window);
            let focus_inside = key
                .and_then(|k| self.focused(k))
                .is_some_and(|f| self.tree.path(f).iter().any(|a| set.contains(a)));
            let recs: Vec<(WidgetId, WidgetId)> = self
                .shared
                .popups
                .iter()
                .filter(|r| set.contains(&r.id))
                .map(|r| (r.id, r.owner))
                .collect();
            // Each popup hears its own close while it is still its owner's, and what it reports
            // then bubbles on to the owner before the records go.
            for &(id, _) in &recs {
                self.deliver_simple(id, |w, ctx| w.on_popup_closed(ctx, id));
            }
            self.bubble_actions();
            self.shared.popups.retain(|r| !set.contains(&r.id));
            for &(id, _) in &recs {
                self.shared.removals.push(id);
            }
            if focus_inside && let (Some(k), Some(o)) = (key, owner) {
                let takes = self
                    .tree
                    .get(o)
                    .and_then(|n| n.widget.as_ref())
                    .is_some_and(|w| w.accepts_focus());
                let back = before.filter(|&b| {
                    self.tree.contains(b) && !self.tree.path(b).iter().any(|a| set.contains(a))
                });
                if takes && !set.contains(&o) {
                    self.shared.focus_ops.push(crate::ctx::FocusOp::Take(o));
                } else if let Some(b) = back {
                    self.shared.focus_ops.push(crate::ctx::FocusOp::Take(b));
                } else {
                    self.set_focus(k, None);
                }
            }
            for (id, owner) in recs {
                if !set.contains(&owner) {
                    self.deliver_simple(owner, |w, ctx| w.on_popup_closed(ctx, id));
                }
            }
        }
    }

    /// Popups whose owner or self was just removed: their records go, and owned ones close.
    pub(crate) fn forget_popups(&mut self, freed: &std::collections::HashSet<WidgetId>) {
        let (gone, kept): (Vec<PopupRec>, Vec<PopupRec>) = std::mem::take(&mut self.shared.popups)
            .into_iter()
            .partition(|r| freed.contains(&r.id) || freed.contains(&r.owner));
        self.shared.popups = kept;
        for r in gone {
            if !freed.contains(&r.id) {
                self.shared.removals.push(r.id);
            }
        }
    }
}
