//! Layout on taffy, run directly over the widget arena: no second tree to keep in step.
//!
//! A widget either lays out its children itself (`Widget::layout`, the default) or lets taffy do
//! it (`Widget::layout_with_taffy`), following its `taffy::Style` (flex, grid or block). A run of
//! nested taffy containers is one *region*: taffy computes it in one call from the region's root,
//! which is a taffy container whose parent is not one. Inside a region, a widget that lays out its
//! own children is a leaf whose size comes from `Widget::measure`.
//!
//! Incremental relayout is taffy's cache plus our invalidation: `invalidate` clears the cache of a
//! node and of every taffy container above it up to the region's root, and marks them for layout.
//! Everything else in the region answers from its cache.
//!
//! Absolute positioning is not supported: taffy hoists such boxes to a containing block that need
//! not be their parent, and our tree keeps every child relative to its parent. Overlays are
//! widgets that place their children themselves.

use taffy::{
    AvailableSpace, Cache, CacheTree, Display, Layout, LayoutBlockContainer,
    LayoutFlexboxContainer, LayoutGridContainer, LayoutInput, LayoutOutput, LayoutPartialTree,
    NodeId, RequestedAxis, RunMode, SizingMode, Style, TraversePartialTree, compute_block_layout,
    compute_cached_layout, compute_flexbox_layout, compute_grid_layout, compute_leaf_layout,
};

use crate::ctx::{MeasureCtx, Shared};
use crate::geom::{Rect, Size};
use crate::passes;
use crate::text::TextSystem;
use crate::theme::Theme;
use crate::tree::{Need, Tree};
use crate::widget::WidgetId;

/// A node's taffy state, allocated the first time the node takes part in a taffy layout.
#[derive(Default)]
pub(crate) struct TaffyData {
    pub style: Style,
    pub cache: Cache,
    pub layout: Layout,
}

fn node_id(id: WidgetId) -> NodeId {
    NodeId::from(id.access_id().0)
}

fn widget_id(id: NodeId) -> WidgetId {
    WidgetId::from_access_id(crate::accesskit::NodeId(u64::from(id)))
}

/// Marks `id` for layout and clears its cached sizes, then does the same for every taffy
/// container above it: a child's new size can change its container's layout, up to the region's
/// root. A container that lays out its children itself stops the climb; it decides their sizes.
pub(crate) fn invalidate(tree: &mut Tree, id: WidgetId) {
    let mut at = Some(id);
    while let Some(cur) = at {
        let Some(node) = tree.get_mut(cur) else {
            return;
        };
        if let Some(t) = node.taffy.as_mut() {
            t.cache.clear();
        }
        let parent = node.parent;
        tree.mark(cur, Need::Layout);
        at = parent.filter(|&p| tree.get(p).is_some_and(|n| n.taffy_container));
        // A parent that sizes from its children (a scroll view) lays out again, but its own size
        // does not follow theirs: the climb ends there.
        if at.is_none()
            && let Some(p) = parent.filter(|&p| tree.get(p).is_some_and(|n| n.child_sized))
        {
            tree.mark(p, Need::Layout);
        }
    }
}

/// How big `id` wants to be in `available`: its style and `Widget::measure` for a leaf, its
/// content for a taffy container. Answers from taffy's cache when it can.
pub(crate) fn measure(
    tree: &mut Tree,
    shared: &mut Shared,
    id: WidgetId,
    available: taffy::Size<AvailableSpace>,
) -> Size {
    let inputs = LayoutInput {
        run_mode: RunMode::ComputeSize,
        sizing_mode: SizingMode::InherentSize,
        axis: RequestedAxis::Both,
        known_dimensions: taffy::Size::NONE,
        known_dimensions_are_definite: taffy::Size {
            width: false,
            height: false,
        },
        parent_size: taffy::Size::NONE,
        available_space: available,
        vertical_margins_are_collapsible: taffy::Line::FALSE,
    };
    let window = tree.get(id).map(|n| n.window);
    let out = Adapter {
        tree: &mut *tree,
        text: &mut shared.text,
        theme: window
            .and_then(|w| shared.window_themes.get(&w))
            .map_or(&shared.theme, |(_, t)| t),
        default_style: Style::DEFAULT,
    }
    .compute_child_layout(node_id(id), inputs);
    Size::new(out.size.width, out.size.height)
}

/// Lays out the taffy region rooted at `id` at its current size, then places every node of the
/// region. Widgets that lay out their own children get `Widget::layout` when their size changed
/// or they asked for it.
pub(crate) fn layout_region(tree: &mut Tree, shared: &mut Shared, id: WidgetId) {
    let Some(node) = tree.get(id) else { return };
    let size = node.size;
    let known = taffy::Size {
        width: Some(size.w),
        height: Some(size.h),
    };
    let inputs = LayoutInput {
        run_mode: RunMode::PerformLayout,
        sizing_mode: SizingMode::InherentSize,
        axis: RequestedAxis::Both,
        known_dimensions: known,
        known_dimensions_are_definite: taffy::Size {
            width: true,
            height: true,
        },
        parent_size: known,
        available_space: taffy::Size {
            width: AvailableSpace::Definite(size.w),
            height: AvailableSpace::Definite(size.h),
        },
        vertical_margins_are_collapsible: taffy::Line::FALSE,
    };
    let window = tree.get(id).map(|n| n.window);
    Adapter {
        tree: &mut *tree,
        text: &mut shared.text,
        theme: window
            .and_then(|w| shared.window_themes.get(&w))
            .map_or(&shared.theme, |(_, t)| t),
        default_style: Style::DEFAULT,
    }
    .compute_child_layout(node_id(id), inputs);
    place_region(tree, shared, id);
}

/// Applies the computed layouts to the children of a taffy container, snapped to the physical
/// pixel grid of the window relative to the container.
fn place_region(tree: &mut Tree, shared: &mut Shared, id: WidgetId) {
    let scale = shared.scale.max(f32::EPSILON);
    let snap = |v: f32| (v * scale).round() / scale;
    if let Some(node) = tree.get_mut(id) {
        node.flags.layout = false;
    }
    let children = tree.get(id).map(|n| n.children.clone()).unwrap_or_default();
    for child in children {
        let Some(node) = tree.get_mut(child) else {
            continue;
        };
        let l = node
            .taffy
            .as_ref()
            .map(|t| t.layout)
            .unwrap_or_else(|| Layout::with_order(0));
        // `Display::None` hides the whole subtree, as `hide_child` does: taffy only gives the
        // node an empty layout, and its children kept painting where they last were (lane G).
        let none = node
            .taffy
            .as_ref()
            .is_some_and(|t| t.style.display == Display::None);
        if node.display_none != none {
            node.display_none = none;
            tree.mark_subtree(child, Need::Paint);
            tree.mark_subtree(child, Need::Access);
        }
        let Some(node) = tree.get_mut(child) else {
            continue;
        };
        let (x0, y0) = (snap(l.location.x), snap(l.location.y));
        let rect = Rect::new(
            x0,
            y0,
            snap(l.location.x + l.size.width) - x0,
            snap(l.location.y + l.size.height) - y0,
        );
        if node.taffy_container {
            // Computed with the region already; only its place is new.
            passes::set_place(tree, child, rect);
            place_region(tree, shared, child);
        } else {
            passes::place(tree, shared, child, rect);
        }
    }
    if let Some(node) = tree.get_mut(id) {
        node.flags.subtree_layout = false;
    }
}

/// The arena seen through taffy's traits.
struct Adapter<'a> {
    tree: &'a mut Tree,
    text: &'a mut TextSystem,
    theme: &'a Theme,
    /// The style of a node that never had one set.
    default_style: Style,
}

impl Adapter<'_> {
    fn style(&self, id: NodeId) -> &Style {
        self.tree
            .get(widget_id(id))
            .and_then(|n| n.taffy.as_deref())
            .map_or(&self.default_style, |t| &t.style)
    }

    fn data(&mut self, id: NodeId) -> Option<&mut TaffyData> {
        Some(
            self.tree
                .get_mut(widget_id(id))?
                .taffy
                .get_or_insert_with(Default::default),
        )
    }
}

pub(crate) struct ChildIter<'a>(std::slice::Iter<'a, WidgetId>);

impl Iterator for ChildIter<'_> {
    type Item = NodeId;
    fn next(&mut self) -> Option<NodeId> {
        self.0.next().map(|&c| node_id(c))
    }
}

impl TraversePartialTree for Adapter<'_> {
    type ChildIter<'a>
        = ChildIter<'a>
    where
        Self: 'a;

    fn child_ids(&self, parent: NodeId) -> Self::ChildIter<'_> {
        ChildIter(
            self.tree
                .get(widget_id(parent))
                .map(|n| n.children.as_slice())
                .unwrap_or(&[])
                .iter(),
        )
    }

    fn child_count(&self, parent: NodeId) -> usize {
        self.tree
            .get(widget_id(parent))
            .map_or(0, |n| n.children.len())
    }

    fn get_child_id(&self, parent: NodeId, index: usize) -> NodeId {
        node_id(
            self.tree
                .get(widget_id(parent))
                .expect("taffy asks only for live nodes")
                .children[index],
        )
    }
}

impl LayoutPartialTree for Adapter<'_> {
    type CustomIdent = String;

    type CoreContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;

    fn get_core_container_style(&self, id: NodeId) -> Self::CoreContainerStyle<'_> {
        self.style(id)
    }

    fn set_unrounded_layout(&mut self, id: NodeId, layout: &Layout) {
        if let Some(d) = self.data(id) {
            d.layout = *layout;
        }
    }

    fn compute_child_layout(&mut self, id: NodeId, inputs: LayoutInput) -> LayoutOutput {
        compute_cached_layout(self, id, inputs, |adapter, id, inputs| {
            let wid = widget_id(id);
            let container = adapter.tree.get(wid).is_some_and(|n| n.taffy_container);
            if container {
                return match adapter.style(id).display {
                    Display::Grid => compute_grid_layout(adapter, id, inputs),
                    Display::Block | Display::FlowRoot => {
                        compute_block_layout(adapter, id, inputs, None)
                    }
                    Display::None => LayoutOutput::HIDDEN,
                    Display::Flex => compute_flexbox_layout(adapter, id, inputs),
                };
            }
            // A leaf: the widget measures itself.
            let Some(node) = adapter.tree.get_mut(wid) else {
                return LayoutOutput::HIDDEN;
            };
            let style: &Style = node
                .taffy
                .as_deref()
                .map_or(&adapter.default_style, |t| &t.style);
            if style.display == Display::None {
                return LayoutOutput::HIDDEN;
            }
            let widget = &mut node.widget;
            let text = &mut *adapter.text;
            let theme = adapter.theme;
            compute_leaf_layout(
                inputs,
                style,
                |_, _| 0.0,
                |known, available| {
                    let s = widget.as_mut().map_or(Size::ZERO, |w| {
                        w.measure(&mut MeasureCtx { text, theme }, known, available)
                    });
                    taffy::Size {
                        width: s.w,
                        height: s.h,
                    }
                },
            )
        })
    }
}

impl CacheTree for Adapter<'_> {
    fn cache_get(&mut self, id: NodeId, inputs: &LayoutInput) -> Option<LayoutOutput> {
        self.data(id)?.cache.get(inputs)
    }

    fn cache_store(&mut self, id: NodeId, inputs: &LayoutInput, output: LayoutOutput) {
        if let Some(d) = self.data(id) {
            d.cache.store(inputs, output);
        }
    }

    fn cache_clear(&mut self, id: NodeId) {
        if let Some(d) = self.data(id) {
            d.cache.clear();
        }
    }
}

impl LayoutFlexboxContainer for Adapter<'_> {
    type FlexboxContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;
    type FlexboxItemStyle<'a>
        = &'a Style
    where
        Self: 'a;

    fn get_flexbox_container_style(&self, id: NodeId) -> Self::FlexboxContainerStyle<'_> {
        self.style(id)
    }

    fn get_flexbox_child_style(&self, id: NodeId) -> Self::FlexboxItemStyle<'_> {
        self.style(id)
    }
}

impl LayoutGridContainer for Adapter<'_> {
    type GridContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;
    type GridItemStyle<'a>
        = &'a Style
    where
        Self: 'a;

    fn get_grid_container_style(&self, id: NodeId) -> Self::GridContainerStyle<'_> {
        self.style(id)
    }

    fn get_grid_child_style(&self, id: NodeId) -> Self::GridItemStyle<'_> {
        self.style(id)
    }
}

impl LayoutBlockContainer for Adapter<'_> {
    type BlockContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;
    type BlockItemStyle<'a>
        = &'a Style
    where
        Self: 'a;

    fn get_block_container_style(&self, id: NodeId) -> Self::BlockContainerStyle<'_> {
        self.style(id)
    }

    fn get_block_child_style(&self, id: NodeId) -> Self::BlockItemStyle<'_> {
        self.style(id)
    }
}
