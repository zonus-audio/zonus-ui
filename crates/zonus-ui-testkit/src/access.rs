//! AccessKit queries: what an assistive technology sees, read the way it reads it.
//!
//! `Harness::access` takes the window's full AccessKit tree. A query finds nodes by role and
//! label (`get`, `find`, `all`) or by widget (`of`), and gives their bounds in the platform's
//! logical pixels, where `Harness::click` aims, so a test can press what a screen reader would
//! name instead of a coordinate it worked out. `outline` writes the tree as indented text, one node
//! a line, for a text snapshot.

use std::collections::HashMap;
use std::fmt::Write;

use zonus_ui::accesskit::{self, Node, NodeId, Role, Toggled};
use zonus_ui::{Point, Rect, WidgetId};

use crate::Harness;

/// A node of the tree, with its id and its bounds in the platform's logical pixels.
#[derive(Debug, Clone)]
pub struct AccessNode {
    pub id: NodeId,
    pub node: Node,
    pub bounds: Option<Rect>,
}

impl AccessNode {
    pub fn role(&self) -> Role {
        self.node.role()
    }

    pub fn label(&self) -> Option<&str> {
        self.node.label()
    }

    /// The widget the node is, unless it is one the toolkit made for itself.
    pub fn widget(&self) -> WidgetId {
        WidgetId::from_access_id(self.id)
    }

    /// The middle of its bounds: where a click on it goes.
    pub fn centre(&self) -> Point {
        let b = self
            .bounds
            .unwrap_or_else(|| panic!("{:?} {:?} has no bounds", self.role(), self.label()));
        Point::new(b.x + b.w / 2.0, b.y + b.h / 2.0)
    }
}

/// A window's whole tree as an assistive technology would receive it.
pub struct AccessTree {
    root: NodeId,
    focus: NodeId,
    nodes: HashMap<NodeId, Node>,
    /// AccessKit bounds are in physical pixels; this many make a platform logical pixel.
    per_pixel: f64,
}

impl AccessTree {
    fn wrap(&self, id: NodeId) -> Option<AccessNode> {
        let node = self.nodes.get(&id)?.clone();
        let s = self.per_pixel;
        let bounds = node.bounds().map(|b| {
            Rect::new(
                (b.x0 / s) as f32,
                (b.y0 / s) as f32,
                ((b.x1 - b.x0) / s) as f32,
                ((b.y1 - b.y0) / s) as f32,
            )
        });
        Some(AccessNode { id, node, bounds })
    }

    /// Every node, in tree order from the root.
    pub fn nodes(&self) -> Vec<AccessNode> {
        let mut out = Vec::new();
        self.walk(self.root, 0, &mut |id, _| out.push(id));
        out.into_iter().filter_map(|id| self.wrap(id)).collect()
    }

    fn walk(&self, id: NodeId, depth: usize, f: &mut impl FnMut(NodeId, usize)) {
        let Some(node) = self.nodes.get(&id) else {
            return;
        };
        f(id, depth);
        for &c in node.children() {
            self.walk(c, depth + 1, f);
        }
    }

    /// The first node of `role` with `label` (any label when `None`), in tree order, as an
    /// assistive technology finds it: a node flagged hidden is skipped (a tab waiting behind
    /// "»"); `of` still finds it by its widget.
    pub fn find(&self, role: Role, label: Option<&str>) -> Option<AccessNode> {
        self.nodes().into_iter().find(|n| {
            n.role() == role && (label.is_none() || n.label() == label) && !n.node.is_hidden()
        })
    }

    /// Like `find`, but a missing node fails the test, listing what there is.
    pub fn get(&self, role: Role, label: Option<&str>) -> AccessNode {
        self.find(role, label)
            .unwrap_or_else(|| panic!("no {role:?} {label:?} in the tree:\n{}", self.outline()))
    }

    /// Every node of `role`, in tree order.
    pub fn all(&self, role: Role) -> Vec<AccessNode> {
        self.nodes()
            .into_iter()
            .filter(|n| n.role() == role)
            .collect()
    }

    /// The node of a widget.
    pub fn of(&self, widget: WidgetId) -> Option<AccessNode> {
        self.wrap(widget.access_id())
    }

    /// The focused node: a widget's, or the window's own when none has the focus.
    pub fn focus(&self) -> AccessNode {
        self.wrap(self.focus).expect("the focus is in the tree")
    }

    /// The tree as text, a node a line, indented by depth: its role, its label in quotes, then
    /// its value and states. Bounds are left out, so a layout change of a pixel does not churn it.
    pub fn outline(&self) -> String {
        let mut out = String::new();
        self.walk(self.root, 0, &mut |id, depth| {
            let n = &self.nodes[&id];
            let _ = write!(out, "{}{:?}", "  ".repeat(depth), n.role());
            if let Some(l) = n.label() {
                let _ = write!(out, " {l:?}");
            }
            if let Some(v) = n.value() {
                let _ = write!(out, " value={v:?}");
            }
            if let Some(v) = n.numeric_value() {
                let _ = write!(out, " value={v}");
            }
            match n.toggled() {
                Some(Toggled::True) => out.push_str(" [on]"),
                Some(Toggled::False) => out.push_str(" [off]"),
                Some(Toggled::Mixed) => out.push_str(" [mixed]"),
                None => {}
            }
            for (on, mark) in [
                (n.is_selected() == Some(true), " [selected]"),
                (n.is_disabled(), " [disabled]"),
                (n.is_hidden(), " [hidden]"),
                (id == self.focus && id != self.root, " [focused]"),
            ] {
                if on {
                    out.push_str(mark);
                }
            }
            out.push('\n');
        });
        out
    }
}

impl Harness {
    /// The current window's full AccessKit tree.
    pub fn access(&mut self) -> AccessTree {
        // A full update marks everything as sent: the live trees (`live_access`) must see it too.
        self.update_live_before_full();
        let update = self
            .ui
            .access_update(self.window, true)
            .expect("the harness's window is open");
        self.apply_live(self.window, update.clone());
        let tree = update.tree.expect("a full update names its root");
        let scale = self.ui.scale(self.window).unwrap_or(1.0) / self.ui.ui_scale();
        AccessTree {
            root: tree.root,
            focus: update.focus,
            nodes: update.nodes.into_iter().collect(),
            per_pixel: f64::from(scale),
        }
    }

    /// Clicks the middle of the node of `role` and `label`.
    pub fn click_on(&mut self, role: Role, label: Option<&str>) {
        let at = self.access().get(role, label).centre();
        self.click(at);
    }

    /// Asks the node of `role` and `label` for an AccessKit action, as an assistive technology
    /// does. Returns whether its widget exists.
    pub fn access_action(
        &mut self,
        role: Role,
        label: Option<&str>,
        action: accesskit::Action,
        data: Option<accesskit::ActionData>,
    ) -> bool {
        let target = self.access().get(role, label).id;
        self.access_action_to(target, action, data)
    }

    /// Asks the node `target` (a widget's `access_id()`) for an AccessKit action.
    pub fn access_action_to(
        &mut self,
        target: NodeId,
        action: accesskit::Action,
        data: Option<accesskit::ActionData>,
    ) -> bool {
        let request = accesskit::ActionRequest {
            action,
            target_tree: accesskit::TreeId::ROOT,
            target_node: target,
            data,
        };
        let done = self.ui.access_action(&request, self.now());
        self.frame();
        done
    }
}
