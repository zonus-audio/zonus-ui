//! The passes of a frame that walk the tree: layout, geometry, paint and accessibility. Each one
//! visits only the branches whose `subtree_*` flag is set, so an idle tree costs nothing.

use crate::ctx::{LayoutCtx, PaintCtx, Shared, WidgetCtx};
use crate::damage::Damage;
use crate::display::{Border, Colour, Paint, Primitive};
use crate::geom::{Point, Rect};
use crate::theme::{Theme, WidgetState, tokens};
use crate::tree::{Need, Node, Tree};
use crate::widget::{Widget, WidgetId};

/// Takes the widget out of its node, runs `f` with a context over the rest of the tree, and puts
/// it back. `None` if the widget is dead or already running (a re-entrant call).
pub(crate) fn call<R>(
    tree: &mut Tree,
    shared: &mut Shared,
    id: WidgetId,
    f: impl FnOnce(&mut dyn Widget, WidgetCtx<'_>) -> R,
) -> Option<R> {
    let mut widget = tree.get_mut(id)?.widget.take()?;
    let result = f(
        widget.as_mut(),
        WidgetCtx {
            id,
            tree: &mut *tree,
            shared,
        },
    );
    if let Some(node) = tree.get_mut(id) {
        node.widget = Some(widget);
    }
    Some(result)
}

/// Moves `id` (and its subtree) under `parent`, possibly into another window: it is laid out,
/// painted and exposed there in the next frame. Damaging where it was is the caller's.
pub(crate) fn reparent(tree: &mut Tree, id: WidgetId, parent: WidgetId) {
    let Some(old_parent) = tree.get(id).and_then(|n| n.parent) else {
        return;
    };
    let Some(window) = tree.get(parent).map(|n| n.window) else {
        return;
    };
    let old_window = tree.get(id).map(|n| n.window);
    if let Some(p) = tree.get_mut(old_parent) {
        p.children.retain(|&c| c != id);
    }
    tree.mark(old_parent, Need::Access);
    crate::layout::invalidate(tree, old_parent);
    if let Some(p) = tree.get_mut(parent) {
        p.children.push(id);
    }
    // Both parents' children changed, so both go to AccessKit again: an update that carries the
    // moved node without its new parent is one the platform rejects (the gallery panicked on it,
    // a drag's preview moving into another window).
    tree.mark(parent, Need::Access);
    let mut ids = Vec::new();
    paint_order(tree, id, &mut ids);
    for &d in &ids {
        if let Some(n) = tree.get_mut(d) {
            n.window = window;
        }
    }
    if let Some(n) = tree.get_mut(id) {
        n.parent = Some(parent);
    }
    if let Some(w) = old_window {
        tree.structure_changed.insert(w);
    }
    tree.structure_changed.insert(window);
    for need in [Need::Layout, Need::Paint, Need::Access] {
        tree.mark_subtree(id, need);
    }
    crate::layout::invalidate(tree, parent);
}

/// Runs `f` on widget `id` if it is a `T`, with a context of its own: how a widget reaches one it
/// made (a menu its rows, a scroll view its bars).
pub(crate) fn with<T: Widget, R>(
    ctx: &mut crate::ctx::WidgetCtx,
    id: WidgetId,
    f: impl FnOnce(&mut T, &mut crate::ctx::WidgetCtx) -> R,
) -> Option<R> {
    call(ctx.tree, ctx.shared, id, |w, mut c| {
        (w as &mut dyn std::any::Any)
            .downcast_mut::<T>()
            .map(|t| f(t, &mut c))
    })
    .flatten()
}

pub(crate) fn add_child(tree: &mut Tree, parent: WidgetId, widget: Box<dyn Widget>) -> WidgetId {
    let id = add_child_in_layout(tree, parent, widget);
    // The parent must place the new child.
    crate::layout::invalidate(tree, parent);
    id
}

/// `add_child` from the parent's own layout, which places the child itself: the parent is not
/// marked for layout again.
pub(crate) fn add_child_in_layout(
    tree: &mut Tree,
    parent: WidgetId,
    widget: Box<dyn Widget>,
) -> WidgetId {
    let window = tree.get(parent).expect("the parent is alive").window;
    let id = tree.insert(Node::new(widget, Some(parent), window));
    tree.structure_changed.insert(window);
    if let Some(p) = tree.get_mut(parent) {
        p.children.push(id);
    }
    for need in [Need::Layout, Need::Paint, Need::Access] {
        tree.mark(id, need);
    }
    // Its AccessKit node lists one more child.
    tree.mark(parent, Need::Access);
    id
}

pub(crate) fn set_style(tree: &mut Tree, id: WidgetId, style: taffy::Style) {
    let Some(node) = tree.get_mut(id) else { return };
    node.taffy.get_or_insert_with(Default::default).style = style;
    crate::layout::invalidate(tree, id);
    // Item properties (flex-grow, margins, size) change the parent's layout even when the parent
    // lays out its children itself.
    if let Some(parent) = tree.get(id).and_then(|n| n.parent) {
        crate::layout::invalidate(tree, parent);
    }
}

/// Lays out the branches under `id` that need it.
pub(crate) fn layout_pass(tree: &mut Tree, shared: &mut Shared, id: WidgetId) {
    let Some(node) = tree.get(id) else { return };
    let flags = node.flags;
    if flags.layout {
        layout_node(tree, shared, id);
    } else if flags.subtree_layout {
        for child in node.children.clone() {
            layout_pass(tree, shared, child);
        }
        if let Some(node) = tree.get_mut(id) {
            node.flags.subtree_layout = false;
        }
    }
}

/// Runs the widget's layout at its current size, then catches up on any child that still needs
/// layout because the widget did not place it.
fn layout_node(tree: &mut Tree, shared: &mut Shared, id: WidgetId) {
    let Some(node) = tree.get_mut(id) else { return };
    if node.taffy_container {
        crate::layout::layout_region(tree, shared, id);
        return;
    }
    node.flags.layout = false;
    let size = node.size;
    call(tree, shared, id, |w, base| {
        w.layout(&mut LayoutCtx { base }, size)
    });
    let children = tree.get(id).map(|n| n.children.clone()).unwrap_or_default();
    for child in children {
        layout_pass(tree, shared, child);
    }
    if let Some(node) = tree.get_mut(id) {
        node.flags.subtree_layout = false;
    }
}

/// Sets a child's place. A new size means a new layout and a repaint (the display list is drawn
/// for a size); a pure move needs neither.
pub(crate) fn place(tree: &mut Tree, shared: &mut Shared, child: WidgetId, rect: Rect) {
    let resized = set_place(tree, child, rect);
    let Some(node) = tree.get(child) else { return };
    if resized || node.flags.layout {
        layout_node(tree, shared, child);
    } else if node.flags.subtree_layout {
        layout_pass(tree, shared, child);
    }
}

/// Stores a node's origin and size; on a new size, marks it for repaint. Returns whether the size
/// changed.
pub(crate) fn set_place(tree: &mut Tree, id: WidgetId, rect: Rect) -> bool {
    let Some(node) = tree.get_mut(id) else {
        return false;
    };
    node.origin = rect.origin();
    let resized = node.size != rect.size();
    node.size = rect.size();
    if resized {
        tree.mark(id, Need::Paint);
    }
    resized
}

/// What a parent hands its children: where they can be hit, and what cuts their painting.
#[derive(Clone, Copy)]
pub(crate) struct ParentClips {
    pub origin: Point,
    /// Every ancestor's rectangle: input never reaches a part of a widget outside its parents.
    pub hit: Rect,
    /// Only the rectangles of ancestors that clip their children (`Widget::clips_children`), and
    /// the window: painting overflows the others, as CSS `overflow: visible` does.
    pub paint: Rect,
}

/// Recomputes window rectangles and clips under `id` from the origins the layout set. Every node
/// whose rectangle or clips changed is damaged where it painted and where it now paints, and its
/// AccessKit bounds are marked stale.
pub(crate) fn update_geometry(
    tree: &mut Tree,
    id: WidgetId,
    parent: ParentClips,
    damage: &mut Damage,
    moved: &mut Vec<WidgetId>,
) {
    let Some(node) = tree.get_mut(id) else { return };
    let rect = Rect::from_origin_size(parent.origin.offset(node.origin), node.size);
    // The popup layer's room reaches past the window and its ancestors.
    let parent = match node.free_clip {
        Some(room) => ParentClips {
            hit: room,
            paint: room,
            ..parent
        },
        None => parent,
    };
    let clip = match node.free_clip {
        Some(room) => room,
        None => rect.intersect(&parent.hit),
    };
    // A hidden node paints nowhere, itself included (a tab's title overflows its empty place).
    let hidden = node.hidden || node.display_none;
    let own_paint = if hidden {
        Rect::new(rect.x, rect.y, 0.0, 0.0)
    } else {
        parent.paint
    };
    let changed = rect != node.rect || clip != node.clip || own_paint != node.paint_clip;
    if changed {
        damage.add(node.painted);
        node.rect = rect;
        node.clip = clip;
        node.paint_clip = own_paint;
        node.painted = painted_area(node);
        damage.add(node.painted);
        if !node.internal {
            moved.push(id);
        }
    }
    let children = node.children.clone();
    let paint = if hidden {
        Rect::new(rect.x, rect.y, 0.0, 0.0)
    } else if node.clips_children {
        parent.paint.intersect(&rect)
    } else {
        parent.paint
    };
    if changed {
        tree.mark(id, Need::Access);
    }
    let mine = ParentClips {
        origin: rect.origin(),
        hit: clip,
        paint,
    };
    for child in children {
        update_geometry(tree, child, mine, damage, moved);
    }
}

/// The window area a node's display list touches, cut by its paint clip.
fn painted_area(node: &Node) -> Rect {
    node.display.bounds().map_or(Rect::ZERO, |b| {
        b.translate(node.rect.origin()).intersect(&node.paint_clip)
    })
}

/// Records the display lists of the widgets that asked for it, in paint order.
pub(crate) fn paint_pass(
    tree: &mut Tree,
    id: WidgetId,
    damage: &mut Damage,
    repainted: &mut Vec<WidgetId>,
    theme: &Theme,
) {
    let Some(node) = tree.get_mut(id) else { return };
    if !node.flags.subtree_paint {
        return;
    }
    node.flags.subtree_paint = false;
    if node.flags.paint {
        node.flags.paint = false;
        let mut list = std::mem::take(&mut node.display);
        list.clear();
        let state = WidgetState {
            hovered: node.hovered,
            focused: node.focused,
            ..WidgetState::default()
        };
        let size = node.size;
        // Out of its node while it paints, so the context can read the tree (`child_rect`).
        let mut widget = node.widget.take();
        if let Some(w) = widget.as_mut() {
            w.paint(&mut PaintCtx {
                list: &mut list,
                size,
                state,
                theme,
                tree,
                id,
            });
        }
        let Some(node) = tree.get_mut(id) else { return };
        node.widget = widget;
        if node.ring {
            // The focus ring, the toolkit's: outside the widget, so it covers none of it.
            let width = theme.metric(tokens::FOCUS_RING_WIDTH, state);
            let radius = theme.metric(tokens::FIELD_RADIUS, state) + width;
            let rect = Rect::from_origin_size(Point::ZERO, size).inset(-(width + 1.0));
            let border = Some(Border {
                width,
                colour: theme.colour(tokens::FOCUS_RING, state),
            });
            list.push(Primitive::Rect {
                rect,
                radii: radius.into(),
                fill: Paint::Solid(Colour::TRANSPARENT),
                border,
            });
        }
        node.display = list;
        damage.add(node.painted);
        node.painted = painted_area(node);
        damage.add(node.painted);
        if !node.internal {
            repainted.push(id);
        }
    }
    let children = tree.get(id).map(|n| n.children.clone()).unwrap_or_default();
    for child in children {
        paint_pass(tree, child, damage, repainted, theme);
    }
}

/// Builds the AccessKit nodes under `id` that changed, or all of them when `full`.
pub(crate) fn access_pass(
    tree: &mut Tree,
    id: WidgetId,
    scale: f64,
    full: bool,
    out: &mut Vec<(accesskit::NodeId, accesskit::Node)>,
) {
    let Some(node) = tree.get_mut(id) else { return };
    if !full && !node.flags.subtree_access {
        return;
    }
    let build = full || node.flags.access;
    node.flags.access = false;
    node.flags.subtree_access = false;
    if build && let Some(widget) = node.widget.as_ref() {
        let mut a = accesskit::Node::new(widget.accessibility_role());
        widget.accessibility(&mut a);
        let access_hidden = node.access_hidden || node.display_none;
        if access_hidden {
            a.set_hidden();
        }
        // A hidden node's subtree is left out: AccessKit drops what no node lists any more, and
        // a test finding nodes by role finds only what can be seen.
        let children: Vec<accesskit::NodeId> = if access_hidden {
            Vec::new()
        } else {
            node.children.iter().map(|c| c.access_id()).collect()
        };
        if widget.accepts_focus() {
            a.add_action(accesskit::Action::Focus);
        }
        let r = node.rect;
        a.set_bounds(accesskit::Rect {
            x0: f64::from(r.x) * scale,
            y0: f64::from(r.y) * scale,
            x1: f64::from(r.right()) * scale,
            y1: f64::from(r.bottom()) * scale,
        });
        a.set_children(children);
        out.push((id.access_id(), a));
    }
    if node.access_hidden || node.display_none {
        return;
    }
    for child in node.children.clone() {
        access_pass(tree, child, scale, full, out);
    }
}

/// Every live node under `id`, in paint order: a parent before its children, earlier children
/// before later ones.
pub(crate) fn paint_order(tree: &Tree, id: WidgetId, out: &mut Vec<WidgetId>) {
    let Some(node) = tree.get(id) else { return };
    out.push(id);
    for &child in &node.children {
        paint_order(tree, child, out);
    }
}

/// The deepest widget under `p`: children before parents, the last (topmost) child first.
pub(crate) fn hit_test(tree: &Tree, id: WidgetId, p: Point) -> Option<WidgetId> {
    let node = tree.get(id)?;
    if node.no_hit {
        return None;
    }
    // Outside this node, only a child with a room of its own (the popup layer) can be hit.
    let inside = node.clip.contains(p);
    if let Some(hit) = node
        .children
        .iter()
        .rev()
        .filter(|&&c| inside || tree.get(c).is_some_and(|n| n.free_clip.is_some()))
        .find_map(|&c| hit_test(tree, c, p))
    {
        return Some(hit);
    }
    if !inside {
        return None;
    }
    let widget = node.widget.as_ref()?;
    widget
        .hit_test(p.minus(node.rect.origin()), node.size)
        .then_some(id)
}
