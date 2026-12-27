//! The widget trait: what a widget can be asked to do, every method with a default.

use std::any::Any;
use std::time::Duration;

use crate::ctx::{Action, EventCtx, LayoutCtx, MeasureCtx, PaintCtx, WidgetCtx};
use crate::event::PointerEvent;
use crate::geom::{Point, Rect, Size};
use crate::keys::{ImeEvent, KeyEvent};
use crate::timer::TimerId;

/// A widget's handle. It stays valid until the widget is removed; after that every lookup with it
/// fails, even when the slot is reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WidgetId {
    pub(crate) index: u32,
    pub(crate) generation: u32,
}

impl WidgetId {
    /// The AccessKit node id of this widget. Unique in the whole `Ui`, not only in one window.
    pub fn access_id(self) -> accesskit::NodeId {
        accesskit::NodeId((u64::from(self.generation) << 32) | u64::from(self.index))
    }

    pub fn from_access_id(id: accesskit::NodeId) -> Self {
        Self {
            index: id.0 as u32,
            generation: (id.0 >> 32) as u32,
        }
    }
}

/// A node of the retained tree. The tree owns the children, the geometry and the invalidation
/// state; a widget owns only its own behaviour and data.
///
/// The toolkit knows nothing about Zonus: a widget reports what the user did through
/// `WidgetCtx::submit`, and the app answers by changing the widget through `Ui::with_widget`.
#[allow(unused_variables)]
pub trait Widget: Any {
    /// A pointer event, in the routing phase `ctx.phase()`. Most widgets act in `Phase::Target`
    /// only; a container that wants to intercept its children's input acts in `Phase::Capture`.
    fn on_pointer(&mut self, ctx: &mut EventCtx, event: &PointerEvent) {}

    /// The pointer entered (`true`) or left this widget or one of its descendants.
    fn on_hover(&mut self, ctx: &mut EventCtx, hovered: bool) {}

    /// This widget held the pointer capture and lost it without a button release: the window
    /// lost focus, the capture moved to another widget, or the platform cancelled the gesture.
    fn on_capture_lost(&mut self, ctx: &mut EventCtx) {}

    /// A modifier key was pressed or let go on its own, with no pointer event (C++
    /// `modifierKeysChanged`): routed in the phases along the path to the widget holding the
    /// pointer, or else the one under it, so its cursor can follow a bare ⇧ (lane A's point tool).
    /// The cursor is read again afterwards.
    fn on_modifiers(&mut self, ctx: &mut EventCtx, modifiers: crate::event::Modifiers) {}

    /// A key, in the routing phase `ctx.phase()`: from the root down to the focused widget and
    /// back up (the root alone when nothing has the focus). `set_handled` stops it.
    fn on_key(&mut self, ctx: &mut EventCtx, event: &KeyEvent) {}

    /// Input-method text for the focused widget: composing and committing.
    fn on_ime(&mut self, ctx: &mut EventCtx, event: &ImeEvent) {}

    /// This widget got (`true`) or lost the keyboard focus. A widget takes it with
    /// `request_focus`, usually on a press; a press anywhere outside it takes it away.
    fn on_focus(&mut self, ctx: &mut EventCtx, focused: bool) {}

    /// A descendant submitted `action`. Return `true` to take it: then neither the ancestors
    /// above nor the app see it. A widget that opens a field of its own takes the field's actions.
    fn on_child_action(&mut self, ctx: &mut EventCtx, action: &Action) -> bool {
        false
    }

    /// The theme changed: drop anything derived from the old one (laid-out text carries its
    /// colour) and ask for the work to rebuild it. The toolkit repaints every widget anyway.
    fn theme_changed(&mut self, ctx: &mut WidgetCtx) {}

    /// A drag is over this widget (or one of its descendants that refused it): return the effect
    /// a drop here would have, usually `over.proposed`, or `DropEffect::None` to let the ancestors
    /// choose. Asked on every move. A target that accepts may show where the drop would land.
    fn on_drag_over(
        &mut self,
        ctx: &mut EventCtx,
        over: &crate::drag::DragOver,
    ) -> crate::drag::DropEffect {
        crate::drag::DropEffect::None
    }

    /// The drag this widget accepted moved off it, or was cancelled.
    fn on_drag_leave(&mut self, ctx: &mut EventCtx) {}

    /// The drag this widget accepted was dropped here, at `pos` in its coordinates. Return whether
    /// it took the data.
    fn on_drop(
        &mut self,
        ctx: &mut EventCtx,
        data: &crate::drag::DragData,
        pos: Point,
        effect: crate::drag::DropEffect,
    ) -> bool {
        false
    }

    /// A drag this widget started ended: `effect` is what the drop did, `None` when it was
    /// cancelled or nothing took it. A source that moves its data removes it on `Move`.
    fn on_drag_end(&mut self, ctx: &mut EventCtx, effect: crate::drag::DropEffect) {}

    /// A popup this widget opened closed (by the user, by `close_popup`, or with its own closing).
    /// A popup hears its own close too (`popup` is its own id), first, while what it submits
    /// still reaches its owner.
    fn on_popup_closed(&mut self, ctx: &mut EventCtx, popup: WidgetId) {}

    /// The text shown when the pointer rests on this widget, if any. Read when the pointer comes
    /// to rest, so it may change at any time.
    fn tooltip(&self) -> Option<String> {
        None
    }

    /// The tooltip at `p` (the widget's coordinates), for a widget whose parts say different
    /// things (a pad's two halves): moving to a part with another text shows it, at once while a
    /// tooltip is up; a part with none hides it. `tooltip()` everywhere by default.
    fn tooltip_at(&self, p: Point) -> Option<String> {
        let _ = p;
        self.tooltip()
    }

    /// Whether the toolkit draws the focus ring around this widget when the keyboard focuses it.
    /// A menu shows its focus by its highlighted item instead.
    fn shows_focus_ring(&self) -> bool {
        true
    }

    /// A timer started with `WidgetCtx::start_timer` fired.
    fn on_timer(&mut self, ctx: &mut EventCtx, timer: TimerId) {}

    /// The animation frame this widget asked for with `WidgetCtx::request_anim_frame`.
    /// `interval` is the time since the previous animation frame of the same window, zero for the
    /// first one after an idle period. Ask again to keep animating.
    fn on_anim_frame(&mut self, ctx: &mut EventCtx, interval: Duration) {}

    /// An assistive technology asked this widget to act (focus, increment, set a value, ...).
    fn on_access(&mut self, ctx: &mut EventCtx, request: &accesskit::ActionRequest) {}

    /// Pressed on the pointer's press to open a menu (`Button::opens_menu`, `Combo`): a press on it
    /// while another widget's popups are open closes them and still reaches it, so the press
    /// switches menus.
    fn opens_menu(&self) -> bool {
        false
    }

    /// As a popup, it scrolls what does not fit (a `Menu`): a drop-down of it too tall for either
    /// side of its anchor is made shorter on the roomier side rather than moved over the anchor.
    fn scrolls_in_popup(&self) -> bool {
        false
    }

    /// A modal popup (`MessageDialog`): while it is open, Tab moves the focus only among the
    /// widgets inside it.
    fn modal(&self) -> bool {
        false
    }

    /// Whether Tab can bring the focus here (and an assistive technology can, through its Focus
    /// action). A widget that takes the focus on a press should say so too.
    fn accepts_focus(&self) -> bool {
        false
    }

    /// Whether a press on this widget leaves the focus where it is, instead of taking it away
    /// from the focused widget (a menu bar never does, so the Edit menu
    /// opened over a focused editor still acts on that editor).
    fn leaves_focus(&self) -> bool {
        false
    }

    /// Whether taffy lays out this widget's children, following the styles set with
    /// `WidgetCtx::set_style` / `Ui::set_style` (flex, grid or block). Then `layout` is not called.
    /// Read once, when the widget is added.
    fn layout_with_taffy(&self) -> bool {
        false
    }

    /// Whether the painting of this widget's descendants is cut to its rectangle, as a scroll view
    /// needs. By default it is not: a child's shadow may spill over its parent, as CSS
    /// `overflow: visible`. Input is always cut to every ancestor's rectangle. Read once, when the
    /// widget is added.
    fn clips_children(&self) -> bool {
        false
    }

    /// Whether this widget's layout depends on its children's measured sizes, as a scroll view's
    /// does: then a child's `request_layout` lays this widget out again too, where otherwise a
    /// widget that places its children itself stops the climb. Read once, when the widget is added.
    fn sizes_from_children(&self) -> bool {
        false
    }

    /// Part of this widget is shown through a scroll view: `area`, in this widget's coordinates.
    /// Called by the scroll view on its content before placing it, so a widget with many children
    /// can make only the visible ones (`VirtualList`).
    fn visible_area_changed(&mut self, ctx: &mut WidgetCtx, area: Rect) {}

    /// The widget's size as a leaf of a taffy layout: given the sizes already known and the space
    /// available, how big it wants to be. Used only when its parent lays out with taffy. The
    /// default wants no space; flex-grow and the style's size still give it some.
    fn measure(
        &mut self,
        ctx: &mut MeasureCtx,
        known: taffy::Size<Option<f32>>,
        available: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        Size::new(known.width.unwrap_or(0.0), known.height.unwrap_or(0.0))
    }

    /// Places the children inside `size`. The default stacks every child over the whole area.
    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        for child in ctx.children() {
            ctx.place_child(child, Rect::from_origin_size(Point::ZERO, size));
        }
    }

    /// Records what this widget draws, in its own coordinates. Children paint themselves, on top.
    fn paint(&mut self, ctx: &mut PaintCtx) {}

    /// Whether a point inside the widget's rectangle hits it, for widgets that are not
    /// rectangular. Children are tested before their parent either way.
    fn hit_test(&self, local: Point, size: Size) -> bool {
        true
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::GenericContainer
    }

    /// Fills in the AccessKit node: label, value, actions. The toolkit sets the role, the bounds
    /// and the children.
    fn accessibility(&self, node: &mut accesskit::Node) {}

    /// A short name for traces and test output.
    fn debug_name(&self) -> &'static str {
        let full = std::any::type_name::<Self>();
        full.rsplit("::").next().unwrap_or(full)
    }
}
