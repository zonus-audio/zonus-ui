//! The `Ui` side of docking: the panel registry, giving a dock its tree, and placing a dock's
//! children. Panels are registered once (`add_dock_panel`) and only ever moved: into the dock
//! that shows them, onto a shelf while they wait, back to the first dock's window when theirs
//! closes.

use std::collections::HashMap;

use crate::ctx::LayoutCtx;
use crate::dock::{DIVIDER, Dock, DockNode, GRIP, HEADER, MIN_PANE, Overlay, PanelInfo, Shelf};
use crate::dock_grip::BarGrip;
use crate::dock_header::{Chrome, DockButton, HeaderButton, MIN_TAB, TabHeader, TabInfo};
use crate::geom::{Point, Rect, Size};
use crate::scroll_bar::Axis;
use crate::tree::Need;
use crate::ui::{Ui, WindowKey};
use crate::widget::{Widget, WidgetId};

/// Every dock panel, by id.
#[derive(Default)]
pub(crate) struct DockRegistry {
    pub panels: HashMap<String, (WidgetId, PanelInfo)>,
    /// The first dock: where panels wait when their window closes.
    pub home: Option<WidgetId>,
}

/// The leaves of a tree, in order: path, panels, active index.
fn leaves(node: &DockNode, path: &mut Vec<usize>, out: &mut Vec<(Vec<usize>, Vec<String>, usize)>) {
    match node {
        DockNode::Tabs { panels, active } => out.push((
            path.clone(),
            panels.clone(),
            (*active).min(panels.len().saturating_sub(1)),
        )),
        DockNode::Split { children, .. } => {
            for (i, c) in children.iter().enumerate() {
                path.push(i);
                leaves(c, path, out);
                path.pop();
            }
        }
    }
}

impl Ui {
    fn dock(&self, id: WidgetId) -> Option<&Dock> {
        self.widget::<Dock>(id)
    }

    /// Gives a dock its shelf and overlay, once.
    fn dock_parts(&mut self, dock: WidgetId) -> Option<(WidgetId, WidgetId)> {
        let d = self.dock(dock)?;
        if let (Some(s), Some(o)) = (d.shelf, d.overlay) {
            return Some((s, o));
        }
        let shelf = crate::passes::add_child(&mut self.tree, dock, Box::new(Shelf));
        let overlay = crate::passes::add_child(&mut self.tree, dock, Box::new(Overlay(None)));
        if let Some(n) = self.tree.get_mut(overlay) {
            n.no_hit = true;
        }
        // The waiting panels leave the access tree with all they hold, as a page behind a tab.
        if let Some(n) = self.tree.get_mut(shelf) {
            n.access_hidden = true;
        }
        self.with_widget::<Dock, _>(dock, |d, _| {
            d.shelf = Some(shelf);
            d.overlay = Some(overlay);
        });
        if self.shared.dock.home.is_none() {
            self.shared.dock.home = Some(dock);
        }
        Some((shelf, overlay))
    }

    /// Registers a panel under `id`, its widget made now and kept for the session: it waits on
    /// `dock`'s shelf until a tree shows it. `None` if `dock` is not a `Dock`, or `id` is taken.
    pub fn add_dock_panel(
        &mut self,
        dock: WidgetId,
        id: &str,
        widget: impl Widget,
        info: PanelInfo,
    ) -> Option<WidgetId> {
        if self.shared.dock.panels.contains_key(id) {
            return None;
        }
        let (shelf, _) = self.dock_parts(dock)?;
        let w = crate::passes::add_child(&mut self.tree, shelf, Box::new(widget));
        self.shared.dock.panels.insert(id.to_owned(), (w, info));
        Some(w)
    }

    pub fn dock_panel(&self, id: &str) -> Option<WidgetId> {
        self.shared.dock.panels.get(id).map(|p| p.0)
    }

    /// Shows `tree` in `dock`: its panels move in (from wherever they are, another window
    /// included), the ones it no longer shows wait on its shelf.
    pub fn set_dock_tree(&mut self, dock: WidgetId, tree: DockNode) {
        let Some((shelf, overlay)) = self.dock_parts(dock) else {
            return;
        };
        let mut found = Vec::new();
        leaves(&tree, &mut Vec::new(), &mut found);
        let name = self.dock(dock).map(|d| d.name.clone()).unwrap_or_default();
        let chrome = self
            .dock(dock)
            .map(|d| Chrome {
                floating: d.floating,
                pinned: d.pinned,
            })
            .unwrap_or_default();
        let central: Vec<String> = self
            .shared
            .dock
            .panels
            .iter()
            .filter(|(_, (_, i))| i.central)
            .map(|(id, _)| id.clone())
            .collect();
        let bars: Vec<String> = self
            .shared
            .dock
            .panels
            .iter()
            .filter(|(_, (_, i))| i.bar)
            .map(|(id, _)| id.clone())
            .collect();
        // New headers for the leaves that have one.
        let old: Vec<WidgetId> = self
            .dock(dock)
            .map(|d| {
                d.headers
                    .iter()
                    .map(|h| h.1)
                    .chain(d.grips.iter().map(|g| g.1))
                    .collect()
            })
            .unwrap_or_default();
        for h in old {
            self.shared.removals.push(h);
        }
        let mut headers = Vec::new();
        let mut grips = Vec::new();
        let mut shown = Vec::new();
        for (path, panels, active) in &found {
            // A leaf of bars shows every bar, each with its grip, and has no header.
            if !panels.is_empty() && panels.iter().all(|p| bars.contains(p)) {
                for p in panels {
                    shown.push(p.clone());
                    let title = self
                        .shared
                        .dock
                        .panels
                        .get(p)
                        .map_or_else(|| p.clone(), |x| x.1.title.clone());
                    let grip = BarGrip::new(p.clone(), title);
                    let id = crate::passes::add_child(&mut self.tree, dock, Box::new(grip));
                    grips.push((p.clone(), id));
                }
                continue;
            }
            if let Some(p) = panels.get(*active) {
                shown.push(p.clone());
            }
            if panels.iter().any(|p| central.contains(p)) {
                continue;
            }
            let tabs = panels
                .iter()
                .map(|p| {
                    let info = self.shared.dock.panels.get(p).map(|x| x.1.clone());
                    TabInfo {
                        id: p.clone(),
                        title: info.as_ref().map_or_else(|| p.clone(), |i| i.title.clone()),
                        closable: info.is_some_and(|i| i.closable),
                    }
                })
                .collect();
            let header = TabHeader::new(name.clone(), path.clone(), tabs, *active, chrome);
            let id = crate::passes::add_child(&mut self.tree, dock, Box::new(header));
            headers.push((path.clone(), id));
        }
        // Panels: shown ones into the dock, the rest of this dock's onto its shelf.
        let registered: Vec<(String, WidgetId)> = self
            .shared
            .dock
            .panels
            .iter()
            .map(|(id, (w, _))| (id.clone(), *w))
            .collect();
        let in_tree: Vec<&String> = found.iter().flat_map(|l| l.1.iter()).collect();
        for (id, w) in &registered {
            let parent = self.tree.get(*w).and_then(|n| n.parent);
            let target = if shown.contains(id) {
                Some(dock)
            } else if in_tree.contains(&id) || parent == Some(dock) {
                Some(shelf)
            } else {
                None
            };
            if let Some(t) = target
                && parent != Some(t)
            {
                self.move_panel(*w, t);
            }
        }
        // Paint order: the shelf, the panels, the headers, the overlay.
        let panels: Vec<WidgetId> = shown
            .iter()
            .filter_map(|p| self.shared.dock.panels.get(p).map(|x| x.0))
            .collect();
        if let Some(n) = self.tree.get_mut(dock) {
            let mut order = vec![shelf];
            order.extend(panels.iter().copied());
            order.extend(headers.iter().map(|h| h.1));
            order.extend(grips.iter().map(|g| g.1));
            order.push(overlay);
            let rest: Vec<WidgetId> = n
                .children
                .iter()
                .copied()
                .filter(|c| !order.contains(c))
                .collect();
            // Headers about to be removed stay until then, under everything.
            n.children = rest.into_iter().chain(order).collect();
        }
        self.with_widget::<Dock, _>(dock, |d, ctx| {
            d.tree = Some(tree);
            d.central = central;
            d.bars = bars;
            d.headers = headers;
            d.grips = grips;
            ctx.request_layout();
            ctx.request_paint();
            ctx.request_access();
        });
        self.flush_removals();
    }

    /// Moves a panel widget under `parent`, its old window repainting where it was.
    fn move_panel(&mut self, panel: WidgetId, parent: WidgetId) {
        let old = self.window_of(panel);
        let new = self.window_of(parent);
        if old != new
            && let Some(o) = old
        {
            let mut ids = Vec::new();
            crate::passes::paint_order(&self.tree, panel, &mut ids);
            let holes: Vec<Rect> = ids
                .iter()
                .filter_map(|&d| self.tree.get(d).map(|n| n.painted))
                .collect();
            if let Some(w) = self.window_mut(o) {
                for h in holes {
                    w.damage.add(h);
                }
            }
        }
        if let Some(n) = self.tree.get(panel).and_then(|n| n.parent) {
            self.tree.mark(n, Need::Paint);
        }
        crate::passes::reparent(&mut self.tree, panel, parent);
    }

    /// Before a window goes: the dock panels in it move to the first dock's shelf, or to any
    /// other dock's, so they outlive it.
    pub(crate) fn rescue_dock_panels(&mut self, key: WindowKey) {
        let home = self
            .shared
            .dock
            .home
            .filter(|&h| self.window_of(h).is_some_and(|w| w != key))
            .or_else(|| {
                let panels: Vec<WidgetId> = self.shared.dock.panels.values().map(|p| p.0).collect();
                panels
                    .iter()
                    .filter_map(|&p| self.tree.get(p).and_then(|n| n.parent))
                    .filter_map(|shelf| self.tree.get(shelf).and_then(|n| n.parent))
                    .find(|&d| self.dock(d).is_some() && self.window_of(d) != Some(key))
            });
        let Some(home) = home else { return };
        self.shared.dock.home = Some(home);
        let Some(shelf) = self.dock(home).and_then(|d| d.shelf) else {
            return;
        };
        let mine: Vec<WidgetId> = self
            .shared
            .dock
            .panels
            .values()
            .map(|p| p.0)
            .filter(|&w| self.window_of(w) == Some(key))
            .collect();
        for w in mine {
            crate::passes::reparent(&mut self.tree, w, shelf);
        }
    }

    /// Shows a floating dock's window as pinned above the others, or not: its headers' pins are
    /// lit while it is. The app keeps the window there (`Shell::set_always_on_top`).
    pub fn set_dock_pinned(&mut self, dock: WidgetId, pinned: bool) {
        let Some(headers) = self.dock(dock).map(|d| d.headers.clone()) else {
            return;
        };
        self.with_widget::<Dock, _>(dock, |d, _| d.pinned = pinned);
        for (_, h) in headers {
            let pin = self
                .with_widget::<TabHeader, _>(h, |t, _| t.set_pinned(pinned))
                .flatten();
            if let Some(pin) = pin {
                self.with_widget::<HeaderButton, _>(pin, |b, ctx| {
                    b.set_pinned(pinned);
                    ctx.request_paint();
                    ctx.request_access();
                });
            }
        }
    }

    /// Where `panel`'s tab is in `dock`, in window coordinates.
    pub fn dock_tab_rect(&self, dock: WidgetId, panel: &str) -> Option<Rect> {
        self.dock(dock)?.headers.iter().find_map(|&(_, h)| {
            let header = self.widget::<TabHeader>(h)?;
            let tab = header.tab_widget(panel)?;
            self.rect(tab)
        })
    }

    /// Where a header button is, for the leaf whose active panel is `panel`.
    pub fn dock_button_rect(
        &self,
        dock: WidgetId,
        panel: &str,
        button: DockButton,
    ) -> Option<Rect> {
        self.dock(dock)?.headers.iter().find_map(|&(_, h)| {
            let header = self.widget::<TabHeader>(h)?;
            if header.active_panel() != Some(panel) {
                return None;
            }
            let b = header.button_widget(button)?;
            self.widget::<HeaderButton>(b)?;
            self.rect(b)
        })
    }

    /// The drop zone a dragged tab shows in `dock`, in the dock's coordinates.
    pub fn dock_overlay(&self, dock: WidgetId) -> Option<Rect> {
        self.dock(dock)?.zone
    }

    /// The smallest size `dock` still shows its chrome at: each leaf's header at its height, as
    /// wide as its buttons and a short tab; a central leaf `MIN_PANE` square; a bar its measured
    /// size. Leaves add up along their split's axis, with the dividers between, and take the
    /// largest across it. A floating dock's window is kept at least this big
    /// (`Shell::set_min_window_size`), or its edges shrink it to a line. `None` if `dock` is not
    /// a `Dock` or shows no tree.
    pub fn dock_min_size(&self, dock: WidgetId) -> Option<Size> {
        let d = self.dock(dock)?;
        Some(min_size(d, &self.shared.dock, d.tree.as_ref()?))
    }
}

fn min_size(dock: &Dock, reg: &DockRegistry, node: &DockNode) -> Size {
    match node {
        DockNode::Tabs { panels, .. } => {
            let info = |p: &String| reg.panels.get(p).map(|(_, i)| i);
            if !panels.is_empty() && panels.iter().all(|p| info(p).is_some_and(|i| i.bar)) {
                return Size::new(
                    dock.natural(node, Axis::Horizontal).unwrap_or(GRIP),
                    dock.natural(node, Axis::Vertical).unwrap_or(0.0),
                );
            }
            if panels.iter().any(|p| info(p).is_some_and(|i| i.central)) {
                return Size::new(MIN_PANE, MIN_PANE);
            }
            // The header's buttons (`TabHeader`): the pin in a floating dock, the float button,
            // and a close button, counted when any of its panels has one so that choosing
            // another tab does not change the minimum.
            let closable = panels.iter().any(|p| info(p).is_some_and(|i| i.closable));
            let buttons = usize::from(dock.floating) + 1 + usize::from(closable);
            Size::new(MIN_TAB + buttons as f32 * HEADER, HEADER)
        }
        DockNode::Split { axis, children, .. } => {
            let standing = dock.standing(*axis, children);
            let sizes: Vec<Size> = (children.iter().zip(standing))
                .map(|(c, up)| match c {
                    // A bar standing up: its thickness across, a grip down.
                    DockNode::Tabs { panels, .. } if up => Size::new(dock.thickness(panels), GRIP),
                    _ => min_size(dock, reg, c),
                })
                .collect();
            let gaps = DIVIDER * sizes.len().saturating_sub(1) as f32;
            let along = |s: &Size| if *axis == Axis::Horizontal { s.w } else { s.h };
            let across = |s: &Size| if *axis == Axis::Horizontal { s.h } else { s.w };
            let a = sizes.iter().map(along).sum::<f32>() + gaps;
            let b = sizes.iter().map(across).fold(0.0, f32::max);
            if *axis == Axis::Horizontal {
                Size::new(a, b)
            } else {
                Size::new(b, a)
            }
        }
    }
}

/// Places a dock's children: the shelf nowhere, each leaf's header and shown panel in it, the
/// overlay over everything.
pub(crate) fn arrange(dock: &mut Dock, ctx: &mut LayoutCtx, size: Size) {
    let all = Rect::from_origin_size(Point::ZERO, size);
    if let Some(s) = dock.shelf {
        ctx.place_child(s, Rect::ZERO);
    }
    let leaves = dock.leaves.clone();
    for leaf in &leaves {
        let r = leaf.rect;
        if leaf.vertical {
            // Stacked down it, each under its grip at its length; the last takes what is left.
            let mut y = r.y;
            for (k, p) in leaf.panels.iter().enumerate() {
                let len = if k + 1 == leaf.panels.len() {
                    (r.bottom() - y - GRIP).max(0.0)
                } else {
                    dock.bar_length(p)
                };
                if let Some(&(_, g)) = dock.grips.iter().find(|(id, _)| id == p) {
                    ctx.place_child(g, Rect::new(r.x, y, r.w, GRIP));
                }
                if let Some(&(w, _)) = ctx.shared.dock.panels.get(p) {
                    ctx.place_child(w, Rect::new(r.x, y + GRIP, r.w, len));
                }
                y += GRIP + len;
            }
            continue;
        }
        if leaf.bar {
            // Side by side, each at its own length after its grip; the last takes what is left.
            let mut x = r.x;
            for (k, p) in leaf.panels.iter().enumerate() {
                let len = if k + 1 == leaf.panels.len() {
                    (r.right() - x - GRIP).max(0.0)
                } else {
                    dock.bar_sizes.get(p).map_or(0.0, |s| s.w)
                };
                if let Some(&(_, g)) = dock.grips.iter().find(|(id, _)| id == p) {
                    ctx.place_child(g, Rect::new(x, r.y, GRIP, r.h));
                }
                if let Some(&(w, _)) = ctx.shared.dock.panels.get(p) {
                    ctx.place_child(w, Rect::new(x + GRIP, r.y, len, r.h));
                }
                x += GRIP + len;
            }
            continue;
        }
        let content = if leaf.central {
            r
        } else {
            if let Some(&(_, h)) = dock.headers.iter().find(|(p, _)| *p == leaf.path) {
                ctx.place_child(h, Rect::new(r.x, r.y, r.w, HEADER.min(r.h)));
            }
            Rect::new(r.x, r.y + HEADER, r.w, (r.h - HEADER).max(0.0))
        };
        let Some(id) = leaf.panels.get(leaf.active) else {
            continue;
        };
        if let Some(&(w, _)) = ctx.shared.dock.panels.get(id) {
            ctx.place_child(w, content);
        }
    }
    if let Some(o) = dock.overlay {
        ctx.place_child(o, all);
    }
}
