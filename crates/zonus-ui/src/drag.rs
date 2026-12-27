//! Drag and drop between widgets, in one window and across the app's windows.
//!
//! - **The source decides when a drag starts** (`WidgetCtx::start_drag`), usually once a press
//!   moved `DRAG_DISTANCE`; until then a press is a press. From then on the toolkit owns the
//!   pointer: the source's capture ends, and it hears `Widget::on_drag_end` with the outcome.
//! - **Targets choose.** Over each move, the widget under the pointer and then its ancestors are
//!   asked (`Widget::on_drag_over`) until one accepts with an effect; the one that did hears
//!   `on_drag_leave` when the drag moves off it, or `on_drop` on release. The effect proposed is
//!   a move, or a copy with the platform's copy modifier (⌥ on macOS, Ctrl elsewhere), when the
//!   data allows it. The cursor shows the effect, or that nothing would take the drop.
//! - **Escape cancels**, as does the platform cutting the gesture short.
//! - **A preview** the source gives follows the pointer in the popup layer, held where the
//!   source says (`DragPreview::offset`, usually where the dragged thing was grabbed), never
//!   flipped or pushed inside the window as a popup is, and never hit.
//! - **Across windows.** The window the pointer is over is found in two ways, as the brief asks
//!   for Wayland's sake: by the windows' screen positions where the platform reports them
//!   (`Ui::set_window_position`), mapping a point outside the source window to the window under
//!   it; and by identity, when a move arrives from another window. With neither (Wayland, which
//!   gives no positions and keeps the pointer with the source), a drag stays in its window.
//! - **From outside the app.** Files dragged in from the OS (a file manager) are a drag too, with
//!   no source widget: its data is `DroppedFiles`, which may only be copied, and the platform
//!   adapter drives it (`Ui::external_drag_enter`, `…_moved`, `external_drop`, `…_left`). The
//!   targets see it as any other drag.

use std::any::Any;
use std::path::PathBuf;
use std::rc::Rc;

use crate::event::{CursorIcon, Modifiers, PointerButtons, PointerEvent, PointerKind};
use crate::geom::{Point, Rect};
use crate::popup::{Placement, PopupKind};
use crate::ui::{Ui, WindowKey};
use crate::widget::{Widget, WidgetId};

/// How far, in logical pixels, a press moves before a source should start a drag.
pub const DRAG_DISTANCE: f32 = 4.0;

/// What a drop does with the data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropEffect {
    None,
    Move,
    Copy,
    Link,
}

/// What is being dragged: any value, and the effects the source allows.
#[derive(Clone)]
pub struct DragData {
    payload: Rc<dyn Any>,
    allowed: Vec<DropEffect>,
}

impl DragData {
    /// Data that may be moved.
    pub fn new(payload: impl Any) -> Self {
        Self {
            payload: Rc::new(payload),
            allowed: vec![DropEffect::Move],
        }
    }

    /// The effects the source allows; the first is the one proposed without a modifier.
    pub fn allow(mut self, effects: &[DropEffect]) -> Self {
        self.allowed = effects
            .iter()
            .copied()
            .filter(|&e| e != DropEffect::None)
            .collect();
        self
    }

    pub fn get<T: Any>(&self) -> Option<&T> {
        self.payload.downcast_ref()
    }

    pub fn allowed(&self) -> &[DropEffect] {
        &self.allowed
    }

    /// The effect a drag with `modifiers` proposes.
    fn proposed(&self, modifiers: Modifiers) -> DropEffect {
        let copy = if crate::platform::COPY_IS_ALT {
            modifiers.alt
        } else {
            modifiers.ctrl
        };
        if copy && self.allowed.contains(&DropEffect::Copy) {
            return DropEffect::Copy;
        }
        self.allowed.first().copied().unwrap_or(DropEffect::None)
    }
}

impl std::fmt::Debug for DragData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DragData")
            .field("allowed", &self.allowed)
            .finish_non_exhaustive()
    }
}

/// What a drag from outside the app carries: the files dragged in, as the OS names them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedFiles(pub Vec<PathBuf>);

/// A drag over a widget, as `Widget::on_drag_over` sees it.
pub struct DragOver<'a> {
    pub data: &'a DragData,
    /// The pointer, in the widget's coordinates.
    pub pos: Point,
    pub proposed: DropEffect,
    pub modifiers: Modifiers,
}

/// What follows the pointer during a drag: a widget, and where its top left is relative to the
/// pointer.
pub struct DragPreview {
    widget: Box<dyn Widget>,
    offset: Point,
}

impl DragPreview {
    /// Just below and right of the pointer, where it hides nothing under it.
    pub fn new(widget: impl Widget) -> Self {
        Self {
            widget: Box::new(widget),
            offset: Point::new(12.0, 12.0),
        }
    }

    /// The preview's top left relative to the pointer: for a thing dragged by its body, minus
    /// where it was grabbed, so it stays under the pointer as it was picked up.
    pub fn offset(mut self, offset: Point) -> Self {
        self.offset = offset;
        self
    }
}

/// A drag asked for during a dispatch, begun once it is over.
pub(crate) struct DragStart {
    pub source: WidgetId,
    pub data: DragData,
    pub preview: Option<DragPreview>,
}

pub(crate) struct DragSession {
    /// None for a drag from outside the app.
    source: Option<WidgetId>,
    data: DragData,
    /// The window whose events drive the drag: the source's.
    origin: WindowKey,
    target: Option<WidgetId>,
    effect: DropEffect,
    preview: Option<WidgetId>,
    offset: Point,
    /// Where the pointer is: the window under it and the point in that window.
    at: Option<(WindowKey, Point)>,
    /// The last event's window, position and modifiers, as reported.
    last: Option<(WindowKey, Point, Modifiers)>,
}

impl crate::ctx::WidgetCtx<'_> {
    /// Starts dragging `data` from this widget once the running dispatch is over, with a
    /// `preview` that follows the pointer. The widget's pointer capture ends; it hears
    /// `Widget::on_drag_end` with what became of the drag.
    pub fn start_drag(&mut self, data: DragData, preview: Option<DragPreview>) {
        self.shared.drag_start = Some(DragStart {
            source: self.id,
            data,
            preview,
        });
    }
}

impl Ui {
    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// The drag's preview, while it is shown in `key`.
    pub fn drag_preview(&self, key: WindowKey) -> Option<WidgetId> {
        let p = self.drag.as_ref()?.preview?;
        (self.window_of(p) == Some(key)).then_some(p)
    }

    /// Where the window's content is on the screen, as last reported.
    pub fn window_position(&self, key: WindowKey) -> Option<Point> {
        self.shared.window_positions.get(&key).copied()
    }

    /// Where the window's content is on the screen, in logical pixels, if the platform says (not
    /// on Wayland). Used to follow a drag into another window.
    pub fn set_window_position(&mut self, key: WindowKey, position: Option<Point>) {
        let u = self.ui_scale;
        let position = position.map(|p| Point::new(p.x / u, p.y / u));
        if self.window(key).is_none() {
            return;
        }
        match position {
            Some(p) => self.shared.window_positions.insert(key, p),
            None => self.shared.window_positions.remove(&key),
        };
    }

    /// After a dispatch: begins the drag a widget asked for.
    pub(crate) fn begin_drag(&mut self, key: WindowKey, event: &PointerEvent) {
        let Some(start) = self.shared.drag_start.take() else {
            return;
        };
        if self.drag.is_some() || !self.tree.contains(start.source) {
            return;
        }
        self.hide_tooltip(key, true);
        if let Some(win) = self.window_mut(key) {
            win.capture = None;
        }
        let offset = start.preview.as_ref().map_or(Point::ZERO, |p| p.offset);
        let preview = start.preview.and_then(|p| {
            let anchor = preview_anchor(event.pos, p.offset);
            let id = crate::popup::open(
                &mut self.tree,
                &mut self.shared,
                start.source,
                p.widget,
                anchor,
                Placement::At,
                PopupKind::Drag,
            )?;
            if let Some(n) = self.tree.get_mut(id) {
                n.no_hit = true;
            }
            Some(id)
        });
        self.drag = Some(DragSession {
            source: Some(start.source),
            data: start.data,
            origin: key,
            target: None,
            effect: DropEffect::None,
            preview,
            offset,
            at: None,
            last: None,
        });
        self.drag_moved(key, event.pos, event.modifiers);
    }

    /// A pointer event while dragging. Always taken.
    pub(crate) fn drag_pointer(&mut self, key: WindowKey, event: &PointerEvent) -> bool {
        match event.kind {
            PointerKind::Move => self.drag_moved(key, event.pos, event.modifiers),
            PointerKind::Up(_) if event.buttons.is_empty() => {
                // A release where the last move was asks the targets nothing new.
                let here = Some((key, event.pos, event.modifiers));
                if self.drag.as_ref().is_some_and(|d| d.last != here) {
                    self.drag_moved(key, event.pos, event.modifiers);
                }
                self.finish_drag(true);
            }
            _ => {}
        }
        self.flush_removals();
        true
    }

    /// Ends the drag without a drop (Escape, a cancelled gesture). Whether there was one.
    pub(crate) fn cancel_drag(&mut self) -> bool {
        if self.drag.is_none() {
            return false;
        }
        self.finish_drag(false);
        self.flush_removals();
        true
    }

    /// The window and point a pointer at `pos` in `key` is over, during a drag.
    fn drag_window(&self, key: WindowKey, pos: Point) -> Option<(WindowKey, Point)> {
        let origin = self.drag.as_ref()?.origin;
        let inside = |k: WindowKey, p: Point| {
            self.window_size(k)
                .is_some_and(|s| Rect::from_origin_size(Point::ZERO, s).contains(p))
        };
        if key != origin || inside(key, pos) {
            // A move reported by another window is over that window.
            return inside(key, pos).then_some((key, pos));
        }
        let at = self.window_position(key)?;
        let screen = at.offset(pos);
        // A layer of the screen overlay covers every window and is never under the pointer.
        self.windows
            .iter()
            .flatten()
            .filter(|w| !w.overlay)
            .find_map(|w| {
                let k = self.window_of(w.frame)?;
                let local = screen.minus(self.window_position(k)?);
                inside(k, local).then_some((k, local))
            })
    }

    fn drag_moved(&mut self, key: WindowKey, pos: Point, modifiers: Modifiers) {
        let at = self.drag_window(key, pos);
        let Some(session) = self.drag.as_mut() else {
            return;
        };
        session.at = at;
        session.last = Some((key, pos, modifiers));
        let data = session.data.clone();
        let previous = session.target;
        let proposed = data.proposed(modifiers);
        let path = at
            .and_then(|(k, p)| self.hit_test(k, p))
            .map(|h| self.tree.path(h))
            .unwrap_or_default();
        if let Some(prev) = previous
            && !path.contains(&prev)
        {
            self.deliver_simple(prev, |w, ctx| w.on_drag_leave(ctx));
        }
        let mut found = None;
        if let Some((_, p)) = at {
            for &id in path.iter().rev() {
                let local = self.tree.get(id).map_or(p, |n| p.minus(n.rect.origin()));
                let mut effect = DropEffect::None;
                let over = DragOver {
                    data: &data,
                    pos: local,
                    proposed,
                    modifiers,
                };
                self.deliver_simple(id, |w, ctx| effect = w.on_drag_over(ctx, &over));
                if effect != DropEffect::None && data.allowed.contains(&effect) {
                    found = Some((id, effect));
                    break;
                }
            }
        }
        if let Some(prev) = previous
            && path.contains(&prev)
            && found.map(|f| f.0) != Some(prev)
        {
            self.deliver_simple(prev, |w, ctx| w.on_drag_leave(ctx));
        }
        if let Some(s) = self.drag.as_mut() {
            s.target = found.map(|f| f.0);
            s.effect = found.map_or(DropEffect::None, |f| f.1);
        }
        self.move_preview(at);
        for k in [Some(key), at.map(|a| a.0)].into_iter().flatten() {
            self.refresh_cursor(k);
        }
    }

    /// Moves the preview to the pointer, into the window under it.
    fn move_preview(&mut self, at: Option<(WindowKey, Point)>) {
        let Some((preview, offset)) = self
            .drag
            .as_ref()
            .and_then(|d| Some((d.preview?, d.offset)))
        else {
            return;
        };
        let Some((key, p)) = at else { return };
        if let Some(old) = self.window_of(preview)
            && old != key
            && let Some(layer) = self.window(key).map(|w| w.layer)
        {
            // Its old window repaints where it was.
            let mut ids = Vec::new();
            crate::passes::paint_order(&self.tree, preview, &mut ids);
            let holes: Vec<Rect> = ids
                .iter()
                .filter_map(|&d| self.tree.get(d).map(|n| n.painted))
                .collect();
            if let Some(w) = self.window_mut(old) {
                for h in holes {
                    w.damage.add(h);
                }
            }
            crate::passes::reparent(&mut self.tree, preview, layer);
            if let Some(r) = self.shared.popups.iter_mut().find(|r| r.id == preview) {
                r.window = key;
            }
        }
        if let Some(r) = self.shared.popups.iter_mut().find(|r| r.id == preview) {
            r.anchor = preview_anchor(p, offset);
        }
        if let Some(layer) = self.window(key).map(|w| w.layer) {
            self.tree.mark(layer, crate::tree::Need::Layout);
        }
    }

    /// Ends the drag: drops on the target if `drop`, tells the source, takes the preview away.
    /// What the drop did.
    fn finish_drag(&mut self, drop: bool) -> DropEffect {
        let Some(s) = self.drag.take() else {
            return DropEffect::None;
        };
        let mut effect = DropEffect::None;
        if let Some(target) = s.target {
            if drop && s.effect != DropEffect::None {
                let pos = s.at.map_or(Point::ZERO, |(_, p)| {
                    self.tree
                        .get(target)
                        .map_or(p, |n| p.minus(n.rect.origin()))
                });
                let mut taken = false;
                let data = s.data.clone();
                self.deliver_simple(target, |w, ctx| {
                    taken = w.on_drop(ctx, &data, pos, s.effect)
                });
                if taken {
                    effect = s.effect;
                }
            } else {
                self.deliver_simple(target, |w, ctx| w.on_drag_leave(ctx));
            }
        }
        if let Some(source) = s.source {
            self.deliver_simple(source, |w, ctx| w.on_drag_end(ctx, effect));
        }
        if let Some(p) = s.preview {
            self.shared.popups.retain(|r| r.id != p);
            self.shared.removals.push(p);
        }
        for key in [Some(s.origin), s.at.map(|a| a.0)].into_iter().flatten() {
            if let Some(win) = self.window_mut(key) {
                win.buttons = PointerButtons::default();
            }
            self.refresh_cursor(key);
        }
        effect
    }

    /// The cursor a drag shows, if one is under way.
    pub(crate) fn drag_cursor(&self) -> Option<CursorIcon> {
        let s = self.drag.as_ref()?;
        Some(match s.effect {
            DropEffect::None => CursorIcon::NotAllowed,
            DropEffect::Copy => CursorIcon::Copy,
            DropEffect::Link => CursorIcon::Alias,
            DropEffect::Move => CursorIcon::Grabbing,
        })
    }
}

impl Ui {
    /// The drag's source went away: the drag ends with it, quietly.
    pub(crate) fn forget_drag(&mut self, freed: &std::collections::HashSet<WidgetId>) {
        if !self
            .drag
            .as_ref()
            .is_some_and(|d| d.source.is_some_and(|s| freed.contains(&s)))
        {
            return;
        }
        let Some(s) = self.drag.take() else { return };
        if let Some(t) = s.target.filter(|t| !freed.contains(t)) {
            self.deliver_simple(t, |w, ctx| w.on_drag_leave(ctx));
        }
        if let Some(p) = s.preview.filter(|p| !freed.contains(p)) {
            self.shared.removals.push(p);
        }
    }
}

impl Ui {
    /// Files dragged in from the OS entered window `key`. A drag already under way is replaced.
    pub fn external_drag_enter(&mut self, key: WindowKey, files: Vec<PathBuf>) {
        if self.drag.is_some() {
            self.finish_drag(false);
        }
        self.hide_tooltip(key, true);
        self.drag = Some(DragSession {
            source: None,
            data: DragData::new(DroppedFiles(files)).allow(&[DropEffect::Copy]),
            origin: key,
            target: None,
            effect: DropEffect::None,
            preview: None,
            offset: Point::ZERO,
            at: None,
            last: None,
        });
        self.flush_removals();
    }

    /// The files are over `pos` in `key` (logical pixels): the targets are asked. What a drop
    /// there would do, for the platform to show (`DropEffect::None` refuses it).
    pub fn external_drag_moved(
        &mut self,
        key: WindowKey,
        pos: Point,
        modifiers: Modifiers,
    ) -> DropEffect {
        if self.drag.as_ref().is_none_or(|d| d.source.is_some()) {
            return DropEffect::None;
        }
        let u = self.ui_scale;
        self.drag_moved(key, Point::new(pos.x / u, pos.y / u), modifiers);
        self.flush_removals();
        self.drag.as_ref().map_or(DropEffect::None, |d| d.effect)
    }

    /// The files were dropped where they were last moved to. What the target did with them.
    pub fn external_drop(&mut self) -> DropEffect {
        if self.drag.as_ref().is_none_or(|d| d.source.is_some()) {
            return DropEffect::None;
        }
        let effect = self.finish_drag(true);
        self.flush_removals();
        effect
    }

    /// The files left the window, or the drag was cancelled.
    pub fn external_drag_left(&mut self) {
        if self.drag.as_ref().is_some_and(|d| d.source.is_none()) {
            self.finish_drag(false);
            self.flush_removals();
        }
    }
}

/// Where a preview held at `offset` goes for a pointer at `p`.
fn preview_anchor(p: Point, offset: Point) -> Rect {
    Rect::new(p.x + offset.x, p.y + offset.y, 0.0, 0.0)
}
