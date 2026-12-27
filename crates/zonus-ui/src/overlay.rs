//! The screen overlay: one layer over every window and the desktop between them, for what is
//! dragged across views and windows (Zonus's send cable, lane J, 2026-10-22). The app shows a
//! painter (`ScreenPaint`) that paints in screen coordinates, changes it while the drag moves and
//! hides it at the end, from a widget (`EventCtx`) or from the `Ui`. The platform adapter reads
//! whether to show or hide it (`Ui::take_screen_overlay_change`) and shows a window per monitor
//! that takes no pointer, no keyboard and no focus (`Ui::add_screen_layer`); each paints the
//! painter, and a change of it repaints them all.
//!
//! Screen coordinates are the windows' (`Ui::window_position`): logical pixels of the UI scale.
//! `Ui::to_screen` and `EventCtx::to_screen` give a widget's point in them.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use crate::ctx::{EventCtx, PaintCtx};
use crate::geom::{Point, Size};
use crate::tree::{Need, Tree};
use crate::ui::{Ui, WindowKey};
use crate::widget::{Widget, WidgetId};

/// What the screen overlay shows.
pub trait ScreenPaint: Any {
    /// Paints in screen coordinates. `ctx.size()` is one layer's, not the screen's.
    fn paint(&mut self, ctx: &mut PaintCtx);
}

/// The painter shown, if any: one cell for the `Ui`'s life, which every layer holds, so a layer
/// kept between drags paints whatever is shown now.
type Painter = Rc<RefCell<Option<Box<dyn ScreenPaint>>>>;

/// What the platform adapter is to do with the overlay's windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayChange {
    /// Show a layer on every monitor (`Ui::add_screen_layer`); kept ones paint the new painter.
    Show,
    /// Hide them: nothing is left on the screen.
    Hide,
}

#[derive(Default)]
pub(crate) struct OverlayState {
    painter: Painter,
    change: Option<OverlayChange>,
    /// The layers' roots, repainted with every change of the painter.
    layers: Vec<WidgetId>,
}

impl OverlayState {
    fn show(&mut self, painter: impl ScreenPaint, tree: &mut Tree) {
        *self.painter.borrow_mut() = Some(Box::new(painter));
        self.change = Some(OverlayChange::Show);
        self.repaint(tree);
    }

    fn repaint(&mut self, tree: &mut Tree) {
        self.layers.retain(|&id| tree.get(id).is_some());
        for &id in &self.layers {
            tree.mark(id, Need::Paint);
        }
    }

    fn shown(&self) -> bool {
        self.painter.borrow().is_some()
    }

    fn with<P: ScreenPaint, R>(
        &mut self,
        tree: &mut Tree,
        f: impl FnOnce(&mut P) -> R,
    ) -> Option<R> {
        let r = {
            let mut p = self.painter.borrow_mut();
            let any: &mut dyn Any = &mut **p.as_mut()?;
            f(any.downcast_mut::<P>()?)
        };
        self.repaint(tree);
        Some(r)
    }

    fn hide(&mut self, tree: &mut Tree) {
        if self.painter.borrow_mut().take().is_some() {
            self.change = Some(OverlayChange::Hide);
            self.repaint(tree);
        }
    }
}

/// A layer of the screen overlay, the root of one monitor's overlay window: paints the overlay's
/// painter moved from screen coordinates to the layer's, whose top left is `origin` on the screen.
struct ScreenLayer {
    painter: Painter,
    origin: Point,
}

impl Widget for ScreenLayer {
    fn paint(&mut self, ctx: &mut PaintCtx) {
        let start = ctx.list.len();
        if let Some(p) = self.painter.borrow_mut().as_mut() {
            p.paint(ctx);
        }
        ctx.list
            .translate_from(start, Point::new(-self.origin.x, -self.origin.y));
    }
}

impl Ui {
    /// Shows `painter` over every window and the desktop, replacing what was shown.
    pub fn show_screen_overlay(&mut self, painter: impl ScreenPaint) {
        self.shared.overlay.show(painter, &mut self.tree);
    }

    /// Changes the shown painter and paints it again; `None` when none is shown or it is not a `P`.
    pub fn with_screen_overlay<P: ScreenPaint, R>(
        &mut self,
        f: impl FnOnce(&mut P) -> R,
    ) -> Option<R> {
        self.shared.overlay.with(&mut self.tree, f)
    }

    /// Takes the overlay off the screen.
    pub fn hide_screen_overlay(&mut self) {
        self.shared.overlay.hide(&mut self.tree);
    }

    pub fn screen_overlay_shown(&self) -> bool {
        self.shared.overlay.shown()
    }

    /// For the platform adapter: what changed since the last call, the newest change winning.
    pub fn take_screen_overlay_change(&mut self) -> Option<OverlayChange> {
        self.shared.overlay.change.take()
    }

    /// For the platform adapter: a window of the overlay, its top left at `origin` on the screen
    /// (in screen coordinates) and `size` in the platform's logical pixels, as `add_window` takes
    /// them. `None` when no overlay is shown. It is never a drag's target. The adapter may keep it
    /// hidden after `Hide` and show it again for the next `Show`: it paints what is shown then.
    pub fn add_screen_layer(&mut self, origin: Point, size: Size, scale: f32) -> Option<WindowKey> {
        if !self.shared.overlay.shown() {
            return None;
        }
        let layer = ScreenLayer {
            painter: self.shared.overlay.painter.clone(),
            origin,
        };
        let key = self.add_window(layer, size, scale);
        if let Some(w) = self.window_mut(key) {
            w.overlay = true;
        }
        if let Some(root) = self.root(key) {
            self.shared.overlay.layers.push(root);
        }
        Some(key)
    }

    /// Whether `key` is a layer of the screen overlay.
    pub fn is_screen_layer(&self, key: WindowKey) -> bool {
        self.window(key).is_some_and(|w| w.overlay)
    }

    /// `p`, in `id`'s coordinates, on the screen: its window's place (`window_position`, `None`
    /// where the platform does not say) plus the widget's place in the window. Exact with title
    /// bars and at any scale: the window's place is its content's, in the same logical pixels.
    pub fn to_screen(&self, id: WidgetId, p: Point) -> Option<Point> {
        let at = self.window_position(self.window_of(id)?)?;
        Some(at.offset(self.rect(id)?.origin()).offset(p))
    }
}

impl EventCtx<'_> {
    /// `Ui::show_screen_overlay`, from a widget (a drag that starts here).
    pub fn show_screen_overlay(&mut self, painter: impl ScreenPaint) {
        self.base.shared.overlay.show(painter, self.base.tree);
    }

    /// `Ui::with_screen_overlay`, from a widget.
    pub fn with_screen_overlay<P: ScreenPaint, R>(
        &mut self,
        f: impl FnOnce(&mut P) -> R,
    ) -> Option<R> {
        self.base.shared.overlay.with(self.base.tree, f)
    }

    /// `Ui::hide_screen_overlay`, from a widget.
    pub fn hide_screen_overlay(&mut self) {
        self.base.shared.overlay.hide(self.base.tree);
    }

    /// `p`, in this widget's coordinates, on the screen (`Ui::to_screen`).
    pub fn to_screen(&self, p: Point) -> Option<Point> {
        let node = self.base.tree.get(self.base.id)?;
        let at = self.base.shared.window_positions.get(&node.window)?;
        Some(at.offset(node.rect.origin()).offset(p))
    }
}
