//! The docking widget: one window's split tree of tab groups, as the app's layout model describes
//! it (`DockNode`), rendered and made interactive. The model is the app's (the C++ app's
//! `DockLayout`, ported to `zonus-app-core` in P6): the toolkit owns no tree operations. It shows
//! a tree it is given (`Ui::set_dock_tree`) and reports what the user did as `DockAction`s; the app
//! applies them to its model and gives each changed window its new tree. The rules follow the C++
//! app's:
//!
//! - **Panels are made once, moved, never made again** (`Ui::add_dock_panel`). A panel behind
//!   another tab, or in no tree at all, waits on a hidden shelf; a closed window's panels go back
//!   to the first dock's shelf rather than with the window.
//! - **Splits** divide by their ratios, less 6 px dividers. A divider drag resizes live and reports
//!   `Resized` once, on release, as every gesture here does; a pane keeps 40 px.
//! - **Tab groups** have a 24 px header with a tab per panel, and a float and a close button for
//!   the active one. A leaf holding the central panel (the arrangement) has no header: it is never
//!   dragged, closed or tabbed onto.
//! - **Dropping a tab** (a drag of step 9, so across windows too): within 22 px of the dock's own
//!   edge it goes to that wall (the whole tree split, a quarter for it, 28 % at the bottom);
//!   otherwise onto the leaf under the pointer, its middle (25 % in from each edge) a tab there,
//!   its edges a split. The overlay shows the area the panel would take.
//! - **A floating dock** (`Dock::floating`) is the dock of a window without a frame, whose tab
//!   headers are its only chrome: a header's background moves the window
//!   (`EventCtx::move_window`), the float button docks the panel back, and a pin beside it reports
//!   `DockAction::Pin` to keep the window above the others, lit while the app says it is
//!   (`Ui::set_dock_pinned`).
//! - **Bars** (`PanelInfo::bar`, a toolbar) have a natural size, which no other panel has. A leaf
//!   whose panels are all bars takes its own thickness instead of a share of its split (the other
//!   children divide what is left), shows all its panels side by side, each with a grip it is
//!   dragged by instead of a header, and has no divider beside it. A split of nothing but bars is
//!   a bar area too: along its axis its children sit end to end, across it it is as thick as the
//!   thickest. The size is the panel's content, measured, never its last bounds. A bar leaf in a
//!   row beside a pane stands up (C++ `ToolbarStrip::isVertical`, read off the shape): as wide as
//!   its thickness, its bars stacked down it, each grip across its bar's top; a row of nothing but
//!   bars stays a row.

use crate::ctx::{EventCtx, LayoutCtx, PaintCtx};
use crate::drag::{DragData, DragOver, DropEffect};
use crate::event::{CursorIcon, Phase, PointerButton, PointerEvent, PointerKind};
use crate::geom::{Point, Rect, Size};
use crate::scroll_bar::Axis;
use crate::theme::{WidgetState, tokens};
use crate::widget::{Widget, WidgetId};

pub(crate) const DIVIDER: f32 = 6.0;
pub(crate) const HEADER: f32 = 24.0;
/// The width of a bar's grip.
pub(crate) const GRIP: f32 = 10.0;
pub(crate) const MIN_PANE: f32 = 40.0;
const WALL: f32 = 22.0;
const EDGE: f32 = 0.25;

/// One window's dock tree, as the app's layout model gives it.
#[derive(Debug, Clone, PartialEq)]
pub enum DockNode {
    /// Children side by side along `axis` (`Horizontal`: left to right), sized by `ratios`.
    Split {
        axis: Axis,
        children: Vec<DockNode>,
        ratios: Vec<f32>,
    },
    /// A tab group: the panels by id, `active` the one shown.
    Tabs { panels: Vec<String>, active: usize },
}

impl DockNode {
    /// Whether this is a bar area: a leaf of nothing but bars, or a split of bar areas.
    fn only_bars(&self, is_bar: &dyn Fn(&str) -> bool) -> bool {
        match self {
            DockNode::Tabs { panels, .. } => !panels.is_empty() && panels.iter().all(|p| is_bar(p)),
            DockNode::Split { children, .. } => {
                !children.is_empty() && children.iter().all(|c| c.only_bars(is_bar))
            }
        }
    }

    /// Which of a split's `children` stand up: the bar leaves of a row (`Horizontal`) that also
    /// holds something other than bars. A row of nothing but bars stays a row.
    fn standing_children(
        axis: Axis,
        children: &[DockNode],
        is_bar: &dyn Fn(&str) -> bool,
    ) -> Vec<bool> {
        let all_bars = children.iter().all(|c| c.only_bars(is_bar));
        children
            .iter()
            .map(|c| {
                axis == Axis::Horizontal
                    && !all_bars
                    && matches!(c, DockNode::Tabs { .. })
                    && c.only_bars(is_bar)
            })
            .collect()
    }

    /// The bars of this tree that stand up (C++ `ToolbarStrip::isVertical`): each in a bar leaf
    /// in a row beside a pane. The dock lays them out down the row; the app lays their content out
    /// as a column, icons only. `is_bar` says which panels are bars.
    pub fn standing_bars(&self, is_bar: &dyn Fn(&str) -> bool) -> Vec<String> {
        let mut out = Vec::new();
        self.collect_standing(is_bar, false, &mut out);
        out
    }

    fn collect_standing(&self, is_bar: &dyn Fn(&str) -> bool, up: bool, out: &mut Vec<String>) {
        match self {
            DockNode::Tabs { panels, .. } => {
                if up {
                    out.extend(panels.iter().cloned());
                }
            }
            DockNode::Split { axis, children, .. } => {
                let standing = Self::standing_children(*axis, children, is_bar);
                for (c, up) in children.iter().zip(standing) {
                    c.collect_standing(is_bar, up, out);
                }
            }
        }
    }
}

/// What the dock needs to know about a panel.
#[derive(Debug, Clone, PartialEq)]
pub struct PanelInfo {
    pub title: String,
    pub closable: bool,
    /// The arrangement: its leaf has no header, takes no tab, and is never moved.
    pub central: bool,
    /// A bar (a toolbar): a natural size, measured from its content; a grip instead of a header.
    pub bar: bool,
}

impl PanelInfo {
    /// An ordinary panel: closable, not central, not a bar.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            closable: true,
            central: false,
            bar: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropZone {
    Centre,
    Left,
    Right,
    Top,
    Bottom,
}

/// Where a dropped panel goes.
#[derive(Debug, Clone, PartialEq)]
pub enum DropPlace {
    /// Onto the leaf at `path` (child indices from the root): `Centre` as a tab, an edge as a split.
    Leaf { path: Vec<usize>, zone: DropZone },
    /// Along a wall of the whole tree.
    Wall(DropZone),
}

/// What the user did, for the app to apply to its layout model. `dock` names the dock (as given
/// to `Dock::new`); `path` is a node's child indices from that dock's root.
#[derive(Debug, Clone, PartialEq)]
pub enum DockAction {
    Activate {
        dock: String,
        path: Vec<usize>,
        index: usize,
    },
    Resized {
        dock: String,
        path: Vec<usize>,
        ratios: Vec<f32>,
    },
    Drop {
        panel: String,
        dock: String,
        place: DropPlace,
    },
    Close {
        panel: String,
    },
    /// Into a window of its own; in a floating dock, back to the app's dock.
    Float {
        panel: String,
    },
    /// A secondary click on a tab, at `at` (in the window's coordinates, for the app's menu to open
    /// there): the app shows its menu for `panel` (the C++ dock's Move to new window, Move to
    /// main window, Close). The tab is not selected. A floating dock's tabs report it too.
    TabMenu {
        panel: String,
        at: Point,
    },
    /// The pin of a floating dock's header: keep its window above the others (`on`), or not.
    Pin {
        dock: String,
        on: bool,
    },
}

/// What a dragged tab carries.
#[derive(Debug, Clone)]
pub(crate) struct DockDrag {
    pub panel: String,
}

/// A leaf as laid out: its place, its panels, which is shown.
#[derive(Debug, Clone)]
pub(crate) struct LeafPlace {
    pub path: Vec<usize>,
    pub rect: Rect,
    pub panels: Vec<String>,
    pub active: usize,
    pub central: bool,
    /// Every panel a bar: all shown, side by side.
    pub bar: bool,
    /// A bar leaf standing up, in a row beside a pane: its bars stacked down it.
    pub vertical: bool,
}

#[derive(Debug, Clone)]
struct DividerPlace {
    path: Vec<usize>,
    /// Between child `index` and `index + 1`.
    index: usize,
    rect: Rect,
    axis: Axis,
    /// The room the split's flexible children share (its length less the bars and dividers), and
    /// which children are flexible: a divider moves only those.
    room: f32,
    flexible: Vec<bool>,
}

struct DividerDrag {
    divider: DividerPlace,
    start: Point,
    ratios: Vec<f32>,
}

/// One window's docking area. Its children are kept in paint order by the `Ui`: the shelf, the
/// shown panels, the headers, then the overlay.
pub struct Dock {
    pub(crate) name: String,
    pub(crate) tree: Option<DockNode>,
    pub(crate) shelf: Option<WidgetId>,
    pub(crate) overlay: Option<WidgetId>,
    /// Header widgets by leaf path.
    pub(crate) headers: Vec<(Vec<usize>, WidgetId)>,
    /// Which panels are central, filled by the `Ui` from the registry on each rebuild.
    pub(crate) central: Vec<String>,
    pub(crate) leaves: Vec<LeafPlace>,
    /// The bar panels, from the registry, and each shown one's measured size.
    pub(crate) bars: Vec<String>,
    pub(crate) bar_sizes: std::collections::HashMap<String, Size>,
    /// The grip of each bar panel shown, by panel.
    pub(crate) grips: Vec<(String, WidgetId)>,
    dividers: Vec<DividerPlace>,
    drag: Option<DividerDrag>,
    pub(crate) zone: Option<Rect>,
    /// The dock of a frameless window of its own, and whether that window is pinned on top.
    pub(crate) floating: bool,
    pub(crate) pinned: bool,
}

impl Dock {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            tree: None,
            shelf: None,
            overlay: None,
            headers: Vec::new(),
            central: Vec::new(),
            leaves: Vec::new(),
            bars: Vec::new(),
            bar_sizes: std::collections::HashMap::new(),
            grips: Vec::new(),
            dividers: Vec::new(),
            drag: None,
            zone: None,
            floating: false,
            pinned: false,
        }
    }

    /// The dock of a floating window: its headers move the window, pin it and dock back.
    pub fn floating(mut self) -> Self {
        self.floating = true;
        self
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn is_floating(&self) -> bool {
        self.floating
    }

    /// Lays the tree out in `size`: the leaves' and dividers' places.
    fn place(&mut self, size: Size) {
        self.leaves.clear();
        self.dividers.clear();
        if let Some(tree) = self.tree.clone() {
            let area = Rect::from_origin_size(Point::ZERO, size);
            self.place_node(&tree, area, &mut Vec::new(), false);
        }
    }

    fn is_bar_leaf(&self, panels: &[String]) -> bool {
        !panels.is_empty() && panels.iter().all(|p| self.bars.contains(p))
    }

    /// A bar area's natural length along `axis`, or None for anything holding another panel. A
    /// bar runs horizontally: across it is its height, along it its width plus its grip.
    pub(crate) fn natural(&self, node: &DockNode, axis: Axis) -> Option<f32> {
        match node {
            DockNode::Tabs { panels, .. } => {
                if !self.is_bar_leaf(panels) {
                    return None;
                }
                let sizes = panels
                    .iter()
                    .map(|p| self.bar_sizes.get(p).copied().unwrap_or(Size::ZERO));
                Some(match axis {
                    Axis::Vertical => sizes.map(|s| s.h).fold(0.0, f32::max),
                    Axis::Horizontal => sizes.map(|s| s.w + GRIP).sum(),
                })
            }
            DockNode::Split {
                axis: own,
                children,
                ..
            } => {
                let all: Option<Vec<f32>> =
                    children.iter().map(|c| self.natural(c, axis)).collect();
                let all = all.filter(|v| !v.is_empty())?;
                // Along its own axis its children sit end to end; across it, side by side.
                Some(if *own == axis {
                    all.iter().sum()
                } else {
                    all.iter().copied().fold(0.0, f32::max)
                })
            }
        }
    }

    /// A standing bar leaf's thickness: its thickest bar's short side. A bar measures as its
    /// content is laid out -- a row, or a column once the app has stood it up -- so the short side
    /// is its thickness either way.
    pub(crate) fn thickness(&self, panels: &[String]) -> f32 {
        panels
            .iter()
            .map(|p| self.bar_sizes.get(p).map_or(0.0, |s| s.w.min(s.h)))
            .fold(0.0, f32::max)
    }

    /// A bar's length along it, standing: its long side.
    pub(crate) fn bar_length(&self, panel: &str) -> f32 {
        self.bar_sizes.get(panel).map_or(0.0, |s| s.w.max(s.h))
    }

    /// Which children of a split stand up: the bar leaves of a row that holds a pane too.
    pub(crate) fn standing(&self, axis: Axis, children: &[DockNode]) -> Vec<bool> {
        DockNode::standing_children(axis, children, &|p| self.bars.iter().any(|b| b == p))
    }

    fn place_node(&mut self, node: &DockNode, area: Rect, path: &mut Vec<usize>, vertical: bool) {
        match node {
            DockNode::Tabs { panels, active } => {
                let central = panels.iter().any(|p| self.central.contains(p));
                let bar = self.is_bar_leaf(panels);
                self.leaves.push(LeafPlace {
                    path: path.clone(),
                    rect: area,
                    panels: panels.clone(),
                    active: (*active).min(panels.len().saturating_sub(1)),
                    central,
                    bar,
                    vertical: bar && vertical,
                });
            }
            DockNode::Split {
                axis,
                children,
                ratios,
            } => {
                let standing = self.standing(*axis, children);
                let natural: Vec<Option<f32>> = (children.iter().zip(&standing))
                    .map(|(c, &up)| match c {
                        DockNode::Tabs { panels, .. } if up => Some(self.thickness(panels)),
                        _ => self.natural(c, *axis),
                    })
                    .collect();
                let (rects, room) = split_sizes(area, *axis, ratios, &natural);
                let flexible: Vec<bool> = natural.iter().map(Option::is_none).collect();
                for (i, child) in children.iter().enumerate() {
                    path.push(i);
                    self.place_node(child, rects[i], path, standing[i]);
                    path.pop();
                    // A divider only between two flexible children: a bar has a size of its own.
                    if i + 1 < children.len() && flexible[i] && flexible[i + 1] {
                        let r = rects[i];
                        let rect = match axis {
                            Axis::Horizontal => Rect::new(r.right(), area.y, DIVIDER, area.h),
                            Axis::Vertical => Rect::new(area.x, r.bottom(), area.w, DIVIDER),
                        };
                        self.dividers.push(DividerPlace {
                            path: path.clone(),
                            index: i,
                            rect,
                            axis: *axis,
                            room,
                            flexible: flexible.clone(),
                        });
                    }
                }
            }
        }
    }

    /// The ratios of the split node at `path`, mutable.
    fn split_at(&mut self, path: &[usize]) -> Option<&mut Vec<f32>> {
        let mut node = self.tree.as_mut()?;
        for &i in path {
            let DockNode::Split { children, .. } = node else {
                return None;
            };
            node = children.get_mut(i)?;
        }
        match node {
            DockNode::Split { ratios, .. } => Some(ratios),
            DockNode::Tabs { .. } => None,
        }
    }

    fn divider_at(&self, p: Point) -> Option<&DividerPlace> {
        self.dividers.iter().find(|d| d.rect.contains(p))
    }

    /// Where a drop at `p` would go, and the area the panel would take.
    fn drop_at(&self, p: Point, size: Size) -> Option<(DropPlace, Rect)> {
        let all = Rect::from_origin_size(Point::ZERO, size);
        let wall = if p.y >= size.h - WALL {
            Some(DropZone::Bottom)
        } else if p.x >= size.w - WALL {
            Some(DropZone::Right)
        } else if p.x <= WALL {
            Some(DropZone::Left)
        } else if p.y <= WALL {
            Some(DropZone::Top)
        } else {
            None
        };
        if let Some(z) = wall {
            let strip = match z {
                DropZone::Left => Rect::new(0.0, 0.0, size.w / 4.0, size.h),
                DropZone::Right => Rect::new(size.w * 0.75, 0.0, size.w / 4.0, size.h),
                DropZone::Top => Rect::new(0.0, 0.0, size.w, size.h / 4.0),
                _ => {
                    let h = (size.h * 0.28).round();
                    Rect::new(0.0, size.h - h, size.w, h)
                }
            };
            return Some((DropPlace::Wall(z), strip.intersect(&all)));
        }
        let leaf = self.leaves.iter().find(|l| l.rect.contains(p))?;
        let r = leaf.rect;
        let (fx, fy) = ((p.x - r.x) / r.w.max(1.0), (p.y - r.y) / r.h.max(1.0));
        let middle = fx > EDGE && fx < 1.0 - EDGE && fy > EDGE && fy < 1.0 - EDGE;
        let zone = if middle && !leaf.central {
            DropZone::Centre
        } else {
            let (dl, dr, dt, db) = (fx, 1.0 - fx, fy, 1.0 - fy);
            let m = dl.min(dr).min(dt).min(db);
            if m == dl {
                DropZone::Left
            } else if m == dr {
                DropZone::Right
            } else if m == dt {
                DropZone::Top
            } else {
                DropZone::Bottom
            }
        };
        let area = match zone {
            DropZone::Centre => r,
            DropZone::Left => Rect::new(r.x, r.y, r.w / 2.0, r.h),
            DropZone::Right => Rect::new(r.x + r.w / 2.0, r.y, r.w / 2.0, r.h),
            DropZone::Top => Rect::new(r.x, r.y, r.w, r.h / 2.0),
            DropZone::Bottom => Rect::new(r.x, r.y + r.h / 2.0, r.w, r.h / 2.0),
        };
        Some((
            DropPlace::Leaf {
                path: leaf.path.clone(),
                zone,
            },
            area,
        ))
    }

    fn set_zone(&mut self, ctx: &mut EventCtx, zone: Option<Rect>) {
        if zone != self.zone {
            self.zone = zone;
            if let Some(o) = self.overlay {
                crate::passes::with::<Overlay, _>(ctx, o, |ov, c| {
                    ov.0 = zone;
                    c.request_paint();
                });
            }
        }
    }
}

/// The child rectangles of a split in `area`: a bar area (`natural` Some) takes its natural
/// length, the others share the rest by their ratios, with a divider only between two of those;
/// with no flexible child the last one takes what is left. Also the room the flexible ones share.
pub(crate) fn split_sizes(
    area: Rect,
    axis: Axis,
    ratios: &[f32],
    natural: &[Option<f32>],
) -> (Vec<Rect>, f32) {
    let n = natural.len();
    if n == 0 {
        return (Vec::new(), 0.0);
    }
    let total = match axis {
        Axis::Horizontal => area.w,
        Axis::Vertical => area.h,
    };
    let gaps = (0..n.saturating_sub(1))
        .filter(|&i| natural[i].is_none() && natural[i + 1].is_none())
        .count();
    let fixed: f32 = natural.iter().flatten().sum();
    let room = (total - fixed - DIVIDER * gaps as f32).max(0.0);
    let ratio = |i: usize| ratios.get(i).copied().unwrap_or(1.0);
    let sum: f32 = (0..n)
        .filter(|&i| natural[i].is_none())
        .map(ratio)
        .sum::<f32>()
        .max(1e-6);
    let last_flex = (0..n).rev().find(|&i| natural[i].is_none());
    let mut lens: Vec<f32> = (0..n)
        .map(|i| natural[i].unwrap_or_else(|| (room * ratio(i) / sum).round()))
        .collect();
    // What rounding left over, or all of the spare room when everything is a bar.
    let used: f32 = lens.iter().sum::<f32>() + DIVIDER * gaps as f32;
    let at = last_flex.unwrap_or(n - 1);
    lens[at] = (lens[at] + total - used).max(0.0);
    let mut out = Vec::with_capacity(n);
    let mut pos = 0.0;
    for i in 0..n {
        out.push(match axis {
            Axis::Horizontal => Rect::new(area.x + pos, area.y, lens[i], area.h),
            Axis::Vertical => Rect::new(area.x, area.y + pos, area.w, lens[i]),
        });
        pos += lens[i];
        if i + 1 < n && natural[i].is_none() && natural[i + 1].is_none() {
            pos += DIVIDER;
        }
    }
    (out, room)
}

impl Widget for Dock {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if ctx.phase() != Phase::Target {
            // Over a panel, not a divider: the resize cursor goes, or it would stay on everything
            // inside the dock that names no cursor of its own.
            if e.kind == PointerKind::Move && self.drag.is_none() {
                ctx.set_cursor(None);
            }
            return;
        }
        let p = ctx.local(e.pos);
        match e.kind {
            PointerKind::Down(PointerButton::Primary) => {
                if let Some(d) = self.divider_at(p).cloned() {
                    let ratios = self.split_at(&d.path).cloned().unwrap_or_default();
                    self.drag = Some(DividerDrag {
                        divider: d,
                        start: p,
                        ratios,
                    });
                    ctx.capture_pointer();
                    ctx.set_handled();
                }
            }
            PointerKind::Move => {
                if let Some(drag) = &self.drag {
                    let d = &drag.divider;
                    let delta = match d.axis {
                        Axis::Horizontal => p.x - drag.start.x,
                        Axis::Vertical => p.y - drag.start.y,
                    };
                    let ratios = moved(&drag.ratios, d, delta);
                    let path = d.path.clone();
                    if let Some(r) = self.split_at(&path) {
                        *r = ratios;
                    }
                    ctx.request_arrange();
                }
                let over = self
                    .drag
                    .as_ref()
                    .map(|d| d.divider.axis)
                    .or_else(|| self.divider_at(p).map(|d| d.axis));
                ctx.set_cursor(over.map(|a| match a {
                    Axis::Horizontal => CursorIcon::ColResize,
                    Axis::Vertical => CursorIcon::RowResize,
                }));
            }
            PointerKind::Up(PointerButton::Primary) => {
                if let Some(drag) = self.drag.take() {
                    let ratios = self
                        .split_at(&drag.divider.path)
                        .cloned()
                        .unwrap_or_default();
                    ctx.submit(DockAction::Resized {
                        dock: self.name.clone(),
                        path: drag.divider.path,
                        ratios,
                    });
                    ctx.set_handled();
                }
            }
            _ => {}
        }
    }

    fn on_drag_over(&mut self, ctx: &mut EventCtx, over: &DragOver) -> DropEffect {
        if over.data.get::<DockDrag>().is_none() {
            return DropEffect::None;
        }
        let Some((_, area)) = self.drop_at(over.pos, ctx.size()) else {
            self.set_zone(ctx, None);
            return DropEffect::None;
        };
        self.set_zone(ctx, Some(area));
        DropEffect::Move
    }

    fn on_drag_leave(&mut self, ctx: &mut EventCtx) {
        self.set_zone(ctx, None);
    }

    fn on_drop(&mut self, ctx: &mut EventCtx, data: &DragData, pos: Point, _: DropEffect) -> bool {
        self.set_zone(ctx, None);
        let (Some(d), Some((place, _))) = (data.get::<DockDrag>(), self.drop_at(pos, ctx.size()))
        else {
            return false;
        };
        ctx.submit(DockAction::Drop {
            panel: d.panel.clone(),
            dock: self.name.clone(),
            place,
        });
        true
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        // The bars' sizes from their content, before anything is placed: their last bounds are
        // whatever this arithmetic chose, and reading them back would keep a stale size.
        let max = taffy::Size {
            width: taffy::AvailableSpace::MaxContent,
            height: taffy::AvailableSpace::MaxContent,
        };
        self.bar_sizes.clear();
        for p in self.bars.clone() {
            if let Some(&(w, _)) = ctx.shared.dock.panels.get(&p) {
                let s = ctx.measure_child(w, max);
                self.bar_sizes.insert(p, s);
            }
        }
        self.place(size);
        crate::dock_ui::arrange(self, ctx, size);
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let s = WidgetState::default();
        let c = ctx.colour(tokens::DOCK_DIVIDER, s);
        // The dividers are the dock's own: what shows between the panes.
        for d in &self.dividers {
            ctx.fill(d.rect, c);
        }
    }

    // A group, not a pane: AccessKit for macOS maps a pane to AXUnknown, a role VoiceOver does
    // not know (accesskit_macos 0.27).
    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Group
    }
}

/// `ratios` with the divider after child `d.index` moved by `delta` pixels, each side kept at
/// `MIN_PANE` or more. Only the flexible children's ratios move; a bar's is left as it was.
fn moved(ratios: &[f32], d: &DividerPlace, delta: f32) -> Vec<f32> {
    let n = ratios.len().max(d.index + 2).max(d.flexible.len());
    let mut r = ratios.to_vec();
    r.resize(n, 1.0);
    let flex = |i: usize| d.flexible.get(i).copied().unwrap_or(true);
    let sum: f32 = (0..n)
        .filter(|&i| flex(i))
        .map(|i| r[i])
        .sum::<f32>()
        .max(1e-6);
    let room = d.room.max(1.0);
    let (a, b) = (r[d.index] / sum * room, r[d.index + 1] / sum * room);
    let pair = a + b;
    let min = MIN_PANE.min(pair / 2.0);
    let new_a = (a + delta).clamp(min, pair - min);
    r[d.index] = new_a / room * sum;
    r[d.index + 1] = (pair - new_a) / room * sum;
    r
}

/// Where waiting panels live: no size, so nothing in it is seen or hit, and out of the access
/// tree with its subtree (`access_hidden`, set as the dock makes it).
pub(crate) struct Shelf;

impl Widget for Shelf {
    fn clips_children(&self) -> bool {
        true
    }

    fn layout(&mut self, _: &mut LayoutCtx, _: Size) {}
}

/// The drop zone shown while a tab is dragged over the dock.
pub(crate) struct Overlay(pub Option<Rect>);

impl Widget for Overlay {
    fn hit_test(&self, _: Point, _: Size) -> bool {
        false
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let s = WidgetState::default();
        let border = crate::display::Border {
            width: 2.0,
            colour: ctx.colour(tokens::DOCK_OVERLAY_EDGE, s),
        };
        let fill = ctx.colour(tokens::DOCK_OVERLAY, s);
        // Always one primitive, so a moving zone rewrites in place.
        ctx.bordered(self.0.unwrap_or(Rect::ZERO), 4.0, fill, border);
    }
}
