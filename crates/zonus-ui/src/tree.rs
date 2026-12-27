//! The arena: every widget of every window, with its links, geometry and invalidation flags.
//!
//! Widgets are stored as `Option<Box<dyn Widget>>` so that a pass can take one out, hand it a
//! context that borrows the rest of the tree mutably, and put it back. A widget that is out (its
//! method is running) cannot be reached again; a re-entrant call finds `None` and is skipped.

use std::collections::HashSet;

use crate::display::DisplayList;
use crate::event::CursorIcon;
use crate::geom::{Point, Rect, Size};
use crate::layout::TaffyData;
use crate::ui::WindowKey;
use crate::widget::{Widget, WidgetId};

/// What a node needs before the next frame is complete. The `subtree_*` flags say that the node
/// itself or a descendant needs it, so a pass can skip clean branches without visiting them.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Flags {
    pub layout: bool,
    pub paint: bool,
    pub access: bool,
    pub subtree_layout: bool,
    pub subtree_paint: bool,
    pub subtree_access: bool,
}

pub(crate) struct Node {
    pub widget: Option<Box<dyn Widget>>,
    pub parent: Option<WidgetId>,
    pub children: Vec<WidgetId>,
    pub window: WindowKey,
    /// Relative to the parent, as the parent's layout placed it.
    pub origin: Point,
    pub size: Size,
    /// In window coordinates, recomputed after each layout pass.
    pub rect: Rect,
    /// `rect` intersected with every ancestor's clip: the part that can be seen and hit.
    pub clip: Rect,
    /// What the widget's own painting is cut by: the rectangles of the ancestors that clip their
    /// children, and the window. A widget may paint outside its rectangle, a shadow for instance.
    pub paint_clip: Rect,
    /// The widget cuts its descendants' painting to its rectangle (`Widget::clips_children`).
    pub clips_children: bool,
    /// The part of the window the display list touches: its bounds placed at `rect` and cut by
    /// `paint_clip`. Damaged when the widget repaints or moves.
    pub painted: Rect,
    pub flags: Flags,
    pub display: DisplayList,
    pub cursor: Option<CursorIcon>,
    pub hovered: bool,
    pub focused: bool,
    /// The focus ring is drawn around this widget: it has the focus, and the keyboard moved it.
    pub ring: bool,
    /// The widget lets taffy lay out its children (`Widget::layout_with_taffy`).
    pub taffy_container: bool,
    /// The widget's layout depends on its children's measured sizes
    /// (`Widget::sizes_from_children`).
    pub child_sized: bool,
    /// The toolkit's own node (a window's frame, its popup layer): left out of frame reports.
    pub internal: bool,
    /// Never hit, nor anything under it (a drag's preview).
    pub no_hit: bool,
    /// Hidden from assistive technologies (a page behind another tab), its subtree with it.
    pub access_hidden: bool,
    /// Not shown (`LayoutCtx::hide_child`): its descendants paint nowhere, as if it clipped them
    /// to nothing; with `access_hidden`, out of the access tree too.
    pub hidden: bool,
    /// Its taffy style is `Display::None` (set when its container places it): hidden as by
    /// `hidden` and `access_hidden`, its subtree with it.
    pub display_none: bool,
    /// Where its subtree is hit and painted, in window coordinates, instead of within its
    /// ancestors: the popup layer's room beyond its window (`Ui::set_popup_room`).
    pub free_clip: Option<Rect>,
    /// Style, cache and computed layout, once the node takes part in a taffy layout.
    pub taffy: Option<Box<TaffyData>>,
}

impl Node {
    pub fn new(widget: Box<dyn Widget>, parent: Option<WidgetId>, window: WindowKey) -> Self {
        let dirty = Flags {
            layout: true,
            paint: true,
            access: true,
            subtree_layout: true,
            subtree_paint: true,
            subtree_access: true,
        };
        let taffy_container = widget.layout_with_taffy();
        let clips_children = widget.clips_children();
        let child_sized = widget.sizes_from_children();
        Self {
            taffy_container,
            child_sized,
            internal: false,
            no_hit: false,
            access_hidden: false,
            hidden: false,
            display_none: false,
            free_clip: None,
            taffy: None,
            widget: Some(widget),
            parent,
            children: Vec::new(),
            window,
            origin: Point::ZERO,
            size: Size::ZERO,
            rect: Rect::ZERO,
            clip: Rect::ZERO,
            paint_clip: Rect::ZERO,
            clips_children,
            painted: Rect::ZERO,
            flags: dirty,
            display: DisplayList::default(),
            cursor: None,
            hovered: false,
            focused: false,
            ring: false,
        }
    }
}

struct Slot {
    generation: u32,
    node: Option<Node>,
}

#[derive(Default)]
pub(crate) struct Tree {
    slots: Vec<Slot>,
    free: Vec<u32>,
    /// Windows that gained or lost widgets since their last frame.
    pub structure_changed: HashSet<WindowKey>,
    /// The native hosts (`NativeHost`), found as they are inserted.
    pub natives: HashSet<WidgetId>,
    /// The surface views (`SurfaceView`), likewise.
    pub surface_views: HashSet<WidgetId>,
}

#[derive(Clone, Copy)]
pub(crate) enum Need {
    Layout,
    Paint,
    Access,
}

impl Tree {
    pub fn insert(&mut self, node: Node) -> WidgetId {
        let native = node
            .widget
            .as_deref()
            .is_some_and(|w| (w as &dyn std::any::Any).is::<crate::native::NativeHost>());
        let surface = node
            .widget
            .as_deref()
            .is_some_and(|w| (w as &dyn std::any::Any).is::<crate::surface::SurfaceView>());
        let id = self.insert_node(node);
        if native {
            self.natives.insert(id);
        }
        if surface {
            self.surface_views.insert(id);
        }
        id
    }

    fn insert_node(&mut self, node: Node) -> WidgetId {
        if let Some(index) = self.free.pop() {
            let slot = &mut self.slots[index as usize];
            slot.node = Some(node);
            WidgetId {
                index,
                generation: slot.generation,
            }
        } else {
            let index = u32::try_from(self.slots.len()).expect("more than u32::MAX widgets");
            self.slots.push(Slot {
                generation: 0,
                node: Some(node),
            });
            WidgetId {
                index,
                generation: 0,
            }
        }
    }

    pub fn get(&self, id: WidgetId) -> Option<&Node> {
        let slot = self.slots.get(id.index as usize)?;
        if slot.generation != id.generation {
            return None;
        }
        slot.node.as_ref()
    }

    pub fn get_mut(&mut self, id: WidgetId) -> Option<&mut Node> {
        let slot = self.slots.get_mut(id.index as usize)?;
        if slot.generation != id.generation {
            return None;
        }
        slot.node.as_mut()
    }

    /// Every live node, with its id.
    pub fn nodes(&self) -> impl Iterator<Item = (WidgetId, &Node)> {
        self.slots.iter().enumerate().filter_map(|(index, slot)| {
            let node = slot.node.as_ref()?;
            let id = WidgetId {
                index: index as u32,
                generation: slot.generation,
            };
            Some((id, node))
        })
    }

    pub fn contains(&self, id: WidgetId) -> bool {
        self.get(id).is_some()
    }

    /// Frees `id` and its whole subtree; returns the freed ids, `id` first. The caller has already
    /// unlinked `id` from its parent.
    pub fn remove_subtree(&mut self, id: WidgetId) -> Vec<WidgetId> {
        let mut freed = Vec::new();
        let mut stack = vec![id];
        while let Some(next) = stack.pop() {
            let Some(slot) = self.slots.get_mut(next.index as usize) else {
                continue;
            };
            if slot.generation != next.generation {
                continue;
            }
            if let Some(node) = slot.node.take() {
                stack.extend(node.children.iter().rev());
                slot.generation = slot.generation.wrapping_add(1);
                self.free.push(next.index);
                freed.push(next);
            }
        }
        freed
    }

    /// The ids from the root down to `id`, both included; empty if `id` is dead.
    pub fn path(&self, id: WidgetId) -> Vec<WidgetId> {
        let mut path = Vec::new();
        let mut at = Some(id);
        while let Some(cur) = at {
            let Some(node) = self.get(cur) else { break };
            path.push(cur);
            at = node.parent;
        }
        path.reverse();
        path
    }

    /// Marks `id` as needing `need`, and every ancestor as having a descendant that does. Stops
    /// at the first ancestor already marked, so a burst of requests costs O(depth) once.
    pub fn mark(&mut self, id: WidgetId, need: Need) {
        let Some(node) = self.get_mut(id) else { return };
        match need {
            Need::Layout => node.flags.layout = true,
            Need::Paint => node.flags.paint = true,
            Need::Access => node.flags.access = true,
        }
        let mut at = Some(id);
        while let Some(cur) = at {
            let Some(node) = self.get_mut(cur) else { break };
            let flag = match need {
                Need::Layout => &mut node.flags.subtree_layout,
                Need::Paint => &mut node.flags.subtree_paint,
                Need::Access => &mut node.flags.subtree_access,
            };
            if *flag && cur != id {
                break;
            }
            *flag = true;
            at = node.parent;
        }
    }

    /// Marks `id` and its whole subtree, as after a window resize or a reparent.
    pub fn mark_subtree(&mut self, id: WidgetId, need: Need) {
        let mut stack = vec![id];
        while let Some(cur) = stack.pop() {
            let Some(node) = self.get_mut(cur) else {
                continue;
            };
            match need {
                Need::Layout => {
                    node.flags.layout = true;
                    node.flags.subtree_layout = true;
                }
                Need::Paint => {
                    node.flags.paint = true;
                    node.flags.subtree_paint = true;
                }
                Need::Access => {
                    node.flags.access = true;
                    node.flags.subtree_access = true;
                }
            }
            stack.extend(node.children.iter().copied());
        }
        self.mark(id, need);
    }
}
