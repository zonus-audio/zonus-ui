//! The contexts handed to widget methods. A context gives a widget its own geometry, lets it ask
//! for work (layout, paint, accessibility, timers, animation frames) and lets it report actions.
//! It never gives access to another widget's data.

use std::any::Any;
use std::ops::{Deref, DerefMut};
use std::time::{Duration, Instant};

use crate::display::{Border, Colour, DisplayList, Paint, Primitive, Radii, TextTurn};
use crate::event::{CursorIcon, Phase};
use crate::geom::{Point, Rect, Size};
use crate::image::ImageId;
use crate::keys::Clipboard;
use crate::passes;
use crate::text::{TextLayout, TextStyle, TextSystem};
use crate::theme::{Theme, WidgetState};
use crate::timer::{TimerId, Timers};
use crate::tree::{Need, Node, Tree};
use crate::widget::{Widget, WidgetId};

/// Something a widget reported for the app to act on: a click, a new value, a drag ended. The
/// payload type is the widget's own; the app downcasts it.
pub struct Action {
    pub source: WidgetId,
    payload: Box<dyn Any>,
}

impl Action {
    pub fn get<T: Any>(&self) -> Option<&T> {
        self.payload.downcast_ref()
    }

    pub fn take<T: Any>(self) -> Result<T, Self> {
        match self.payload.downcast::<T>() {
            Ok(b) => Ok(*b),
            Err(payload) => Err(Self {
                source: self.source,
                payload,
            }),
        }
    }
}

impl std::fmt::Debug for Action {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Action")
            .field("source", &self.source)
            .finish_non_exhaustive()
    }
}

/// A focus change asked for during a dispatch, applied once it is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FocusOp {
    Take(WidgetId),
    Resign(WidgetId),
    /// The focusable widget after (or before) `from` in tree order.
    Next {
        from: WidgetId,
        backwards: bool,
    },
}

/// State outside the tree that widget methods may change.
pub(crate) struct Shared {
    pub now: Instant,
    pub timers: Timers,
    pub actions: Vec<Action>,
    /// Removals are applied after the running pass or dispatch, never in the middle of it.
    pub removals: Vec<WidgetId>,
    /// Removals asked for during the layout pass. The parent is placing its children right then,
    /// so unlike `removals` they do not lay it out again.
    pub removals_in_layout: Vec<WidgetId>,
    /// The layout pass is running.
    pub in_layout: bool,
    /// The widget the last pointer press landed on, until the next pointer event: a popup opened
    /// meanwhile was opened by it (`PopupRec::opener`).
    pub press_target: Option<WidgetId>,
    pub anim: Vec<WidgetId>,
    /// The scale of the window being laid out, for snapping taffy layouts to physical pixels.
    pub scale: f32,
    pub text: TextSystem,
    pub theme: Theme,
    pub clipboard: Box<dyn Clipboard>,
    /// Actions just submitted, still to offer to their source's ancestors.
    pub pending_actions: Vec<Action>,
    /// Focus requests (`true`) and resignations, applied once the running dispatch is over.
    pub focus_ops: Vec<FocusOp>,
    /// Text-input areas widgets asked for, in their own coordinates; `None` ends text input.
    pub ime_ops: Vec<(WidgetId, Option<Rect>)>,
    /// The offsets and ranges of synced scroll views, by group.
    pub scroll_groups: crate::scroll_view::ScrollGroups,
    /// Every window's open popups and tooltips, bottom to top.
    pub popups: Vec<crate::popup::PopupRec>,
    /// Popups to close once the running dispatch is over.
    pub popup_closes: Vec<WidgetId>,
    /// A drag a widget asked for, begun once the running dispatch is over.
    pub drag_start: Option<crate::drag::DragStart>,
    /// Widgets whose window the platform is to move with the pointer (`EventCtx::move_window`).
    pub window_moves: Vec<WidgetId>,
    /// The modifiers held, as the last event or the platform's last report said.
    pub modifiers: crate::Modifiers,
    /// The dock panels.
    pub dock: crate::dock_ui::DockRegistry,
    /// A widget's cursor changed outside a pointer event: the windows' cursors are resolved again
    /// when the call that changed it returns, not at the next event.
    pub cursor_changed: bool,
    /// Where each window's content is on the screen, if the platform says
    /// (`Ui::set_window_position`), in logical pixels of the UI scale.
    pub window_positions: std::collections::HashMap<crate::ui::WindowKey, Point>,
    /// The screen overlay's painter and its change for the platform adapter (`overlay.rs`).
    pub overlay: crate::overlay::OverlayState,
    /// The windows shown in a theme's variant (`Ui::set_window_variant`): its name and the
    /// theme as the variant has it.
    pub window_themes: std::collections::HashMap<crate::ui::WindowKey, (String, Theme)>,
}

impl Shared {
    /// The theme a window's widgets resolve their tokens in.
    pub(crate) fn theme_of(&self, window: crate::ui::WindowKey) -> &Theme {
        self.window_themes
            .get(&window)
            .map_or(&self.theme, |(_, t)| t)
    }
}

/// What every widget method can do.
pub struct WidgetCtx<'a> {
    pub(crate) id: WidgetId,
    pub(crate) tree: &'a mut Tree,
    pub(crate) shared: &'a mut Shared,
}

impl WidgetCtx<'_> {
    fn node(&self) -> &Node {
        self.tree
            .get(self.id)
            .expect("a running widget's node is alive")
    }

    pub fn id(&self) -> WidgetId {
        self.id
    }

    pub fn size(&self) -> Size {
        self.node().size
    }

    /// The widget's rectangle in window coordinates.
    pub fn window_rect(&self) -> Rect {
        self.node().rect
    }

    /// A window-coordinate point in this widget's coordinates.
    pub fn local(&self, window_pos: Point) -> Point {
        window_pos.minus(self.node().rect.origin())
    }

    pub fn is_hovered(&self) -> bool {
        self.node().hovered
    }

    pub fn has_focus(&self) -> bool {
        self.node().focused
    }

    /// Gives the keyboard focus to `id` (a child this widget just opened, say).
    pub fn focus_widget(&mut self, id: WidgetId) {
        self.shared.focus_ops.push(FocusOp::Take(id));
    }

    /// Takes the keyboard focus, once the running dispatch is over.
    pub fn request_focus(&mut self) {
        self.shared.focus_ops.push(FocusOp::Take(self.id));
    }

    /// Gives the focus up, if this widget has it.
    pub fn resign_focus(&mut self) {
        self.shared.focus_ops.push(FocusOp::Resign(self.id));
    }

    /// Moves the focus to the focusable widget after this one in tree order (`backwards`: before
    /// it), as Tab would: what a field committed by Tab does to move on.
    pub fn focus_next(&mut self, backwards: bool) {
        self.shared.focus_ops.push(FocusOp::Next {
            from: self.id,
            backwards,
        });
    }

    /// While focused, asks the platform for text input (the IME) with its candidate window placed
    /// at `area`, in this widget's coordinates; `None` ends text input.
    pub fn set_ime_area(&mut self, area: Option<Rect>) {
        self.shared.ime_ops.push((self.id, area));
    }

    pub fn clipboard_text(&mut self) -> Option<String> {
        self.shared.clipboard.get()
    }

    pub fn set_clipboard_text(&mut self, text: &str) {
        self.shared.clipboard.set(text);
    }

    pub fn now(&self) -> Instant {
        self.shared.now
    }

    /// The theme of the widget's window: the app's, or its variant (`Ui::set_window_variant`).
    pub fn theme(&self) -> &Theme {
        match self.tree.get(self.id) {
            Some(n) => self.shared.theme_of(n.window),
            None => &self.shared.theme,
        }
    }

    /// The widget's state as the toolkit knows it: hovered, focused.
    pub fn state(&self) -> WidgetState {
        let n = self.node();
        WidgetState {
            hovered: n.hovered,
            focused: n.focused,
            ..WidgetState::default()
        }
    }

    /// Lays out `text`, wrapped at `max_width` if given.
    pub fn text_layout(
        &mut self,
        text: &str,
        style: &TextStyle,
        max_width: Option<f32>,
    ) -> TextLayout {
        self.shared.text.layout(text, style, max_width)
    }

    pub fn request_paint(&mut self) {
        self.tree.mark(self.id, Need::Paint);
    }

    /// The widget's layout or its measured size changed. Its taffy containers, if it sits in
    /// one, are laid out again too.
    pub fn request_layout(&mut self) {
        crate::layout::invalidate(self.tree, self.id);
    }

    /// The children must be placed again (a scroll view's offset changed), but this widget's own
    /// size is what it was: unlike `request_layout`, no taffy container above lays out again.
    pub fn request_arrange(&mut self) {
        self.tree.mark(self.id, Need::Layout);
    }

    /// Sets the widget's layout style: how its parent places it when the parent lays out with
    /// taffy, and how its children are placed when it does.
    pub fn set_style(&mut self, style: taffy::Style) {
        passes::set_style(self.tree, self.id, style);
    }

    /// The AccessKit node changed: label, value, state.
    pub fn request_access(&mut self) {
        self.tree.mark(self.id, Need::Access);
    }

    pub fn request_anim_frame(&mut self) {
        if !self.shared.anim.contains(&self.id) {
            self.shared.anim.push(self.id);
        }
    }

    pub fn start_timer(&mut self, after: Duration) -> TimerId {
        let at = self.shared.now + after;
        self.shared.timers.start(self.id, at)
    }

    pub fn cancel_timer(&mut self, timer: TimerId) {
        self.shared.timers.cancel(timer);
    }

    /// Reports an action. It is offered first to this widget's ancestors, nearest first
    /// (`Widget::on_child_action`), and reaches the app (`Ui::take_actions`) unless one of them
    /// takes it.
    pub fn submit<T: Any>(&mut self, payload: T) {
        self.shared.pending_actions.push(Action {
            source: self.id,
            payload: Box::new(payload),
        });
    }

    /// The cursor shown while the pointer is over this widget, or `None` to use the parent's.
    pub fn set_cursor(&mut self, cursor: Option<CursorIcon>) {
        if let Some(node) = self.tree.get_mut(self.id)
            && node.cursor != cursor
        {
            node.cursor = cursor;
            self.shared.cursor_changed = true;
        }
    }

    pub fn children(&self) -> Vec<WidgetId> {
        self.node().children.clone()
    }

    /// Where `child` was laid out, in this widget's coordinates (the item under a press, an
    /// insertion point at the items' midpoints: lane I's toolbar edited in place); `None` for a
    /// widget that is not its child.
    pub fn child_rect(&self, child: WidgetId) -> Option<Rect> {
        child_rect_in(self.tree, self.id, child)
    }

    /// Appends a child, painted above the existing ones. It is laid out, painted and exposed to
    /// accessibility in the next frame.
    pub fn add_child(&mut self, widget: impl Widget) -> WidgetId {
        passes::add_child(self.tree, self.id, Box::new(widget))
    }

    /// `add_child` for a widget already boxed.
    pub fn add_boxed_child(&mut self, widget: Box<dyn Widget>) -> WidgetId {
        passes::add_child(self.tree, self.id, widget)
    }

    /// Removes a child and its subtree once the current pass or dispatch is over. Does nothing if
    /// `child` is not a child of this widget.
    pub fn remove_child(&mut self, child: WidgetId) {
        if self.tree.get(child).and_then(|n| n.parent) == Some(self.id) {
            if self.shared.in_layout {
                self.shared.removals_in_layout.push(child);
            } else {
                self.shared.removals.push(child);
            }
        }
    }
}

pub(crate) enum CaptureOp {
    Keep,
    Capture(WidgetId),
    Release,
}

/// The context of an event handler.
pub struct EventCtx<'a> {
    pub(crate) base: WidgetCtx<'a>,
    pub(crate) phase: Phase,
    pub(crate) handled: &'a mut bool,
    pub(crate) capture: &'a mut CaptureOp,
    pub(crate) captured: Option<WidgetId>,
}

impl<'a> Deref for EventCtx<'a> {
    type Target = WidgetCtx<'a>;
    fn deref(&self) -> &Self::Target {
        &self.base
    }
}

impl DerefMut for EventCtx<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.base
    }
}

impl EventCtx<'_> {
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Stops the event here: no later phase and no other widget sees it.
    pub fn set_handled(&mut self) {
        *self.handled = true;
    }

    pub fn is_handled(&self) -> bool {
        *self.handled
    }

    /// Hands the press to the platform, which moves this widget's window with the pointer until
    /// the button is released: the chrome of a window without a frame. Only during a press; the
    /// adapter cancels the toolkit's own pointer state once the platform takes it over.
    pub fn move_window(&mut self) {
        let id = self.base.id;
        self.base.shared.window_moves.push(id);
    }

    /// Sends every pointer move and button event to this widget until all buttons are up or
    /// `release_pointer` is called, wherever the pointer is. Wheel events still go to the widget
    /// under the pointer.
    pub fn capture_pointer(&mut self) {
        *self.capture = CaptureOp::Capture(self.base.id);
    }

    pub fn release_pointer(&mut self) {
        if self.has_capture() {
            *self.capture = CaptureOp::Release;
        }
    }

    pub fn has_capture(&self) -> bool {
        match &*self.capture {
            CaptureOp::Capture(id) => *id == self.base.id,
            CaptureOp::Release => false,
            CaptureOp::Keep => self.captured == Some(self.base.id),
        }
    }
}

/// The context of `Widget::layout`.
pub struct LayoutCtx<'a> {
    pub(crate) base: WidgetCtx<'a>,
}

impl<'a> Deref for LayoutCtx<'a> {
    type Target = WidgetCtx<'a>;
    fn deref(&self) -> &Self::Target {
        &self.base
    }
}

impl DerefMut for LayoutCtx<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.base
    }
}

impl LayoutCtx<'_> {
    /// Places a child at `rect`, in this widget's coordinates, and lays it out if its size changed
    /// or it asked for layout. A child that is only moved keeps its painting.
    pub fn place_child(&mut self, child: WidgetId, rect: Rect) {
        if self.base.tree.get(child).and_then(|n| n.parent) != Some(self.base.id) {
            return;
        }
        passes::place(self.base.tree, self.base.shared, child, rect);
    }

    /// How big a child wants to be in `available` (`Widget::measure` for a widget that places its
    /// own children, its content for a taffy container), for a widget that sizes from its
    /// children (`Widget::sizes_from_children`).
    pub fn measure_child(
        &mut self,
        child: WidgetId,
        available: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        if self.base.tree.get(child).and_then(|n| n.parent) != Some(self.base.id) {
            return Size::ZERO;
        }
        crate::layout::measure(self.base.tree, self.base.shared, child, available)
    }

    /// Hides a child from assistive technologies, or shows it again: a page behind another tab.
    pub fn hide_child_from_access(&mut self, child: WidgetId, hidden: bool) {
        if self.base.tree.get(child).and_then(|n| n.parent) != Some(self.base.id) {
            return;
        }
        if let Some(n) = self.base.tree.get_mut(child)
            && n.access_hidden != hidden
        {
            n.access_hidden = hidden;
            // Its subtree leaves the tree with it, and comes back whole.
            self.base.tree.mark_subtree(child, Need::Access);
        }
    }

    /// Hides a child, or shows it again (a page behind another tab): its descendants paint
    /// nowhere and take no input, and it is out of the access tree with its subtree. The child's
    /// own place is the caller's to give (`Rect::ZERO`, say).
    pub fn hide_child(&mut self, child: WidgetId, hidden: bool) {
        if self.base.tree.get(child).and_then(|n| n.parent) != Some(self.base.id) {
            return;
        }
        if let Some(n) = self.base.tree.get_mut(child)
            && n.hidden != hidden
        {
            n.hidden = hidden;
            self.base.tree.mark_subtree(child, Need::Paint);
        }
        self.hide_child_from_access(child, hidden);
    }

    /// Tells a child which part of it is visible (`Widget::visible_area_changed`).
    pub fn show_child_area(&mut self, child: WidgetId, area: Rect) {
        if self.base.tree.get(child).and_then(|n| n.parent) != Some(self.base.id) {
            return;
        }
        passes::call(self.base.tree, self.base.shared, child, |w, mut ctx| {
            w.visible_area_changed(&mut ctx, area)
        });
    }

    /// Adds a child during layout, to be placed by this same layout: unlike `add_child`, the
    /// widget is not asked to lay out again for it.
    pub fn add_child(&mut self, widget: impl Widget) -> WidgetId {
        passes::add_child_in_layout(self.base.tree, self.base.id, Box::new(widget))
    }
}

/// The context of `Widget::paint`: the widget's display list, emptied before the call.
pub struct PaintCtx<'a> {
    pub(crate) list: &'a mut DisplayList,
    pub(crate) size: Size,
    pub(crate) state: WidgetState,
    pub(crate) theme: &'a Theme,
    pub(crate) tree: &'a Tree,
    pub(crate) id: WidgetId,
}

/// Where `child` of `id` was laid out, in `id`'s coordinates; `None` for a widget that is not
/// its child.
fn child_rect_in(tree: &Tree, id: WidgetId, child: WidgetId) -> Option<Rect> {
    let n = tree.get(child)?;
    (n.parent == Some(id)).then(|| Rect::from_origin_size(n.origin, n.size))
}

impl PaintCtx<'_> {
    /// This widget's children, in paint order.
    pub fn children(&self) -> Vec<WidgetId> {
        self.tree
            .get(self.id)
            .map(|n| n.children.clone())
            .unwrap_or_default()
    }

    /// Where `child` was laid out, in this widget's coordinates (a toolbar's marker between two
    /// items); `None` for a widget that is not its child.
    pub fn child_rect(&self, child: WidgetId) -> Option<Rect> {
        child_rect_in(self.tree, self.id, child)
    }

    pub fn size(&self) -> Size {
        self.size
    }

    pub fn bounds(&self) -> Rect {
        Rect::from_origin_size(Point::ZERO, self.size)
    }

    pub fn is_hovered(&self) -> bool {
        self.state.hovered
    }

    pub fn has_focus(&self) -> bool {
        self.state.focused
    }

    /// The widget's state as the toolkit knows it (hovered, focused); a widget adds its own
    /// (pressed, checked) before looking tokens up.
    pub fn state(&self) -> WidgetState {
        self.state
    }

    pub fn theme(&self) -> &Theme {
        self.theme
    }

    /// The colour of `token` in `state`.
    pub fn colour(&self, token: &str, state: WidgetState) -> Colour {
        self.theme.colour(token, state)
    }

    pub fn fill(&mut self, rect: Rect, colour: Colour) {
        self.list.fill(rect, colour);
    }

    /// A rounded rectangle, filled with a colour or a gradient.
    pub fn rounded(&mut self, rect: Rect, radii: impl Into<Radii>, fill: impl Into<Paint>) {
        self.list.push(Primitive::Rect {
            rect,
            radii: radii.into(),
            fill: fill.into(),
            border: None,
        });
    }

    /// A rounded rectangle with a border inside its edge.
    pub fn bordered(
        &mut self,
        rect: Rect,
        radii: impl Into<Radii>,
        fill: impl Into<Paint>,
        border: Border,
    ) {
        self.list.push(Primitive::Rect {
            rect,
            radii: radii.into(),
            fill: fill.into(),
            border: Some(border),
        });
    }

    /// Only the border of a rounded rectangle.
    pub fn stroke(&mut self, rect: Rect, radii: impl Into<Radii>, border: Border) {
        self.bordered(rect, radii, Colour::TRANSPARENT, border);
    }

    /// A straight line, `width` across, with round ends.
    pub fn line(&mut self, from: Point, to: Point, width: f32, colour: Colour) {
        self.list.push(Primitive::Line {
            from,
            to,
            width,
            colour,
        });
    }

    /// Lines through `points` in turn: a polyline, its joints round.
    pub fn polyline(&mut self, points: &[Point], width: f32, colour: Colour) {
        for pair in points.windows(2) {
            self.line(pair[0], pair[1], width, colour);
        }
    }

    /// The soft shadow of a rounded rectangle; `blur` is the Gaussian's standard deviation. It may
    /// reach outside the widget, up to the nearest ancestor that clips its children.
    pub fn shadow(&mut self, rect: Rect, radii: impl Into<Radii>, blur: f32, colour: Colour) {
        self.list.push(Primitive::Shadow {
            rect,
            radii: radii.into(),
            blur,
            colour,
        });
    }

    /// Laid-out text with its top left at `origin`.
    pub fn text(&mut self, layout: &TextLayout, origin: Point) {
        self.text_turned(layout, origin, TextTurn::Upright);
    }

    /// Laid-out text turned a quarter turn (or not), the turned box's top left at `origin`: it
    /// is as wide as the layout is high (`TextTurn::turn_size`).
    pub fn text_turned(&mut self, layout: &TextLayout, origin: Point, turn: TextTurn) {
        let size = turn.turn_size(Size::new(layout.width(), layout.height()));
        self.list.push(Primitive::Text {
            rect: Rect::from_origin_size(origin, size),
            origin,
            runs: layout.shared_runs(),
            turn,
        });
    }

    /// Gives `rect` to a surface's painter (see `SurfaceView`).
    pub fn surface(&mut self, rect: Rect, surface: crate::surface::SurfaceId) {
        self.list.push(Primitive::Surface { rect, surface });
    }

    /// A registered image stretched over `rect`.
    pub fn image(&mut self, rect: Rect, image: ImageId) {
        self.list.push(Primitive::Image {
            rect,
            image,
            radii: Radii::ZERO,
            tint: None,
        });
    }

    /// A registered image stretched over `rect`, its corners rounded.
    pub fn rounded_image(&mut self, rect: Rect, image: ImageId, radii: impl Into<Radii>) {
        self.list.push(Primitive::Image {
            rect,
            image,
            radii: radii.into(),
            tint: None,
        });
    }

    /// An icon: the image's alpha, coloured by `tint`.
    pub fn icon(&mut self, rect: Rect, image: ImageId, tint: Colour) {
        self.list.push(Primitive::Image {
            rect,
            image,
            radii: Radii::ZERO,
            tint: Some(tint),
        });
    }

    /// Cuts what follows, up to `pop_clip`, to a rounded rectangle.
    pub fn push_clip(&mut self, rect: Rect, radius: f32) {
        self.list.push(Primitive::PushClip { rect, radius });
    }

    pub fn pop_clip(&mut self) {
        self.list.push(Primitive::PopClip);
    }
}

/// The context of `Widget::measure`.
pub struct MeasureCtx<'a> {
    pub(crate) text: &'a mut TextSystem,
    pub(crate) theme: &'a Theme,
}

impl MeasureCtx<'_> {
    pub fn theme(&self) -> &Theme {
        self.theme
    }

    /// Lays out `text`, wrapped at `max_width` if given.
    pub fn text_layout(
        &mut self,
        text: &str,
        style: &TextStyle,
        max_width: Option<f32>,
    ) -> TextLayout {
        self.text.layout(text, style, max_width)
    }
}
