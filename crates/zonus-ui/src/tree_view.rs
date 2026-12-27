//! `Tree`: rows of a hierarchy, each opened or closed by its triangle (or Right and Left), on the
//! rows the list and the table share (`rows.rs`). The tree keeps which rows are open; the items
//! are the app's, by id. A choice reports `TreeAction::Selected` (ids), Return or a double click
//! `Activated`, opening or closing `Expanded`. Right opens a closed row and goes into an open one;
//! Left closes an open row and goes to the parent of a closed one.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use crate::ctx::{Action, EventCtx, LayoutCtx, WidgetCtx};
use crate::geom::{Point, Rect, Size};
use crate::keys::{Key, KeyEvent, NamedKey};
use crate::rows::{RowContent, RowEvent, RowPress, Rows};
use crate::widget::Widget;

/// One item of the hierarchy: the app's id for it, its label, its children.
#[derive(Debug, Clone, PartialEq)]
pub struct TreeItem {
    pub id: u64,
    pub label: String,
    pub children: Vec<TreeItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeAction {
    Selected(Vec<u64>),
    Activated(u64),
    Expanded(u64, bool),
}

#[derive(Debug, Clone)]
struct Flat {
    id: u64,
    label: String,
    depth: usize,
    /// `Some(open)` with children.
    open: Option<bool>,
    parent: Option<u64>,
}

pub struct Tree {
    items: Vec<TreeItem>,
    open: BTreeSet<u64>,
    flat: Rc<RefCell<Vec<Flat>>>,
    rows: Rows,
}

fn flatten(
    items: &[TreeItem],
    open: &BTreeSet<u64>,
    depth: usize,
    parent: Option<u64>,
    out: &mut Vec<Flat>,
) {
    for it in items {
        let is_open = open.contains(&it.id);
        out.push(Flat {
            id: it.id,
            label: it.label.clone(),
            depth,
            open: (!it.children.is_empty()).then_some(is_open),
            parent,
        });
        if is_open {
            flatten(&it.children, open, depth + 1, Some(it.id), out);
        }
    }
}

impl Tree {
    pub fn new(items: Vec<TreeItem>) -> Self {
        let flat: Rc<RefCell<Vec<Flat>>> = Rc::new(RefCell::new(Vec::new()));
        let f = flat.clone();
        let content = Rc::new(move |i: usize| {
            let f = f.borrow();
            f.get(i).map_or_else(RowContent::default, |r| RowContent {
                cells: vec![r.label.clone()],
                depth: r.depth,
                open: r.open,
                icon: None,
                gutter: false,
                muted: Vec::new(),
            })
        });
        let mut tree = Self {
            items,
            open: BTreeSet::new(),
            flat,
            rows: Rows::new(0, content, accesskit::Role::TreeItem, true),
        };
        tree.rows.count = tree.reflatten();
        tree
    }

    /// Several rows may be chosen at once.
    pub fn multi(mut self) -> Self {
        self.rows.multi = true;
        self
    }

    fn reflatten(&mut self) -> usize {
        let mut out = Vec::new();
        flatten(&self.items, &self.open, 0, None, &mut out);
        let n = out.len();
        *self.flat.borrow_mut() = out;
        n
    }

    fn id_at(&self, i: usize) -> Option<u64> {
        self.flat.borrow().get(i).map(|r| r.id)
    }

    fn index_of(&self, id: u64) -> Option<usize> {
        self.flat.borrow().iter().position(|r| r.id == id)
    }

    /// Opens or closes row `i`, keeping the chosen ids chosen.
    fn set_open(&mut self, ctx: &mut WidgetCtx, i: usize, open: bool) {
        let Some(id) = self.id_at(i) else { return };
        let has = self.flat.borrow().get(i).is_some_and(|r| r.open.is_some());
        if !has || self.open.contains(&id) == open {
            return;
        }
        let chosen: Vec<u64> = self
            .rows
            .selected()
            .iter()
            .filter_map(|&i| self.id_at(i))
            .collect();
        let cursor = self.rows.cursor().and_then(|c| self.id_at(c));
        if open {
            self.open.insert(id);
        } else {
            self.open.remove(&id);
        }
        let n = self.reflatten();
        self.rows.set_count(ctx, n);
        {
            let mut st = self.rows.state.borrow_mut();
            st.selected = chosen
                .iter()
                .filter_map(|&c| self.flat.borrow().iter().position(|r| r.id == c))
                .collect();
            st.cursor = cursor.and_then(|c| self.flat.borrow().iter().position(|r| r.id == c));
        }
        ctx.submit(TreeAction::Expanded(id, open));
        ctx.request_access();
    }

    fn report(&self, ctx: &mut WidgetCtx, e: RowEvent) {
        match e {
            RowEvent::Selected(s) => {
                let ids = s.iter().filter_map(|&i| self.id_at(i)).collect();
                ctx.submit(TreeAction::Selected(ids));
            }
            RowEvent::Activated(i) => {
                if let Some(id) = self.id_at(i) {
                    ctx.submit(TreeAction::Activated(id));
                }
            }
            RowEvent::Toggle(_) => {}
        }
    }
}

impl Widget for Tree {
    fn accepts_focus(&self) -> bool {
        true
    }

    fn on_child_action(&mut self, ctx: &mut EventCtx, action: &Action) -> bool {
        let Some(&p) = action.get::<RowPress>() else {
            return false;
        };
        ctx.request_focus();
        match self.rows.press(ctx, p) {
            Some(RowEvent::Toggle(i)) => {
                let open = self
                    .flat
                    .borrow()
                    .get(i)
                    .and_then(|r| r.open)
                    .unwrap_or(false);
                self.set_open(ctx, i, !open);
            }
            Some(e) => self.report(ctx, e),
            None => {}
        }
        true
    }

    fn on_key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) {
        if ctx.phase() == crate::event::Phase::Target
            && e.is_press()
            && let Some(c) = self.rows.cursor()
        {
            let row = self.flat.borrow().get(c).cloned();
            match (&e.key, row) {
                (Key::Named(NamedKey::ArrowRight), Some(r)) => {
                    ctx.set_handled();
                    match r.open {
                        Some(false) => self.set_open(ctx, c, true),
                        Some(true) => {
                            if let Some(ev) = self.rows.go(ctx, c + 1, false) {
                                self.report(ctx, ev);
                            }
                        }
                        None => {}
                    }
                    return;
                }
                (Key::Named(NamedKey::ArrowLeft), Some(r)) => {
                    ctx.set_handled();
                    if r.open == Some(true) {
                        self.set_open(ctx, c, false);
                    } else if let Some(p) = r.parent.and_then(|p| self.index_of(p))
                        && let Some(ev) = self.rows.go(ctx, p, false)
                    {
                        self.report(ctx, ev);
                    }
                    return;
                }
                _ => {}
            }
        }
        if let Some(ev) = self.rows.key(ctx, e) {
            self.report(ctx, ev);
        }
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        self.rows
            .build(ctx, Rect::from_origin_size(Point::ZERO, size));
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Tree
    }
}
