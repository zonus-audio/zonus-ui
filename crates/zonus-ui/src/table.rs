//! `Table`: the list's rows (`rows.rs`) in columns under a header. The data is the app's: a click
//! on a column's title asks it to sort (`TableAction::Sort`, a second click on the same column
//! turning the order) and the header marks the column; dragging the edge between two titles
//! resizes the column on its left live and reports `ColumnResized` once, on release, as every
//! gesture here does; a column keeps 32 px.
//!
//! Cells may be typed into in place (lane J's MIDI event list, C++ `MidiEventListPanel`): with
//! `editable`, a double click on a cell it allows opens a field over the cell, seeded with its text
//! (`edit_cell` opens one from the app); Return or a click away reports `CellEdited`, Escape
//! nothing. The cells it refuses are drawn in the muted ink (`row.text:disabled`). A single click
//! reports `CellClicked` with the column, after any `Selected` it made (a cell that acts on a click:
//! a delete column, a toggle). A double click reports `CellActivated` with
//! the column, after `Activated`. A secondary press reports
//! `Context`, choosing its row first unless the row is chosen already; below the rows it names no
//! row. Delete, Backspace and the clipboard keys are left to the app.

use std::cell::RefCell;
use std::rc::Rc;

use crate::ctx::{Action, EventCtx, LayoutCtx, PaintCtx, WidgetCtx};
use crate::event::{CursorIcon, Phase, PointerButton, PointerEvent, PointerKind};
use crate::geom::{Point, Rect, Size};
use crate::keys::KeyEvent;
use crate::rows::{ROW, RowContent, RowEvent, RowPress, RowState, Rows};
use crate::text::TextLayout;
use crate::text_field::{FieldAction, FieldOptions, TextField};
use crate::theme::{WidgetState, tokens};
use crate::widget::{Widget, WidgetId};

const MIN_COLUMN: f32 = 32.0;
const EDGE: f32 = 4.0;
const PAD: f32 = 8.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub title: String,
    pub width: f32,
}

impl Column {
    pub fn new(title: impl Into<String>, width: f32) -> Self {
        Self {
            title: title.into(),
            width,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TableAction {
    Selected(Vec<usize>),
    Activated(usize),
    /// The app sorts its data, then tells the table (`set_count` if the rows changed).
    Sort {
        column: usize,
        ascending: bool,
    },
    ColumnResized {
        column: usize,
        width: f32,
    },
    /// A single primary click on a cell, after the `Selected` it made, if any.
    /// A double click's second press reports `CellActivated` instead.
    CellClicked {
        row: usize,
        column: usize,
    },
    /// A double click on a cell, after `Activated(row)`.
    CellActivated {
        row: usize,
        column: usize,
    },
    /// A cell's field committed, by Return or a click away (Escape reports nothing).
    CellEdited {
        row: usize,
        column: usize,
        text: String,
    },
    /// A secondary press: on a row (chosen first unless it was), or below the rows (`None`); `at`
    /// in the table's coordinates.
    Context {
        row: Option<usize>,
        at: Point,
    },
}

/// Which cells the table edits in place.
type Editable = Rc<RefCell<Option<Rc<dyn Fn(usize, usize) -> bool>>>>;

/// A cell being typed into: its field, once made.
struct Editing {
    row: usize,
    column: usize,
    field: Option<WidgetId>,
}

/// What the header tells the table.
#[derive(Debug, Clone, Copy)]
enum HeaderMsg {
    Clicked(usize),
    Resized(usize, f32),
}

pub struct Table {
    titles: Vec<String>,
    rows: Rows,
    header: Option<WidgetId>,
    sort: Option<(usize, bool)>,
    editable: Editable,
    editing: Option<Editing>,
}

impl Table {
    /// `count` rows; the cell of row `r` and column `c` shows `cell(r, c)`.
    pub fn new(
        columns: Vec<Column>,
        count: usize,
        cell: impl Fn(usize, usize) -> String + 'static,
    ) -> Self {
        let n = columns.len();
        let editable: Editable = Rc::default();
        let allows = editable.clone();
        let content = Rc::new(move |r: usize| RowContent {
            cells: (0..n).map(|c| cell(r, c)).collect(),
            muted: match allows.borrow().as_ref() {
                Some(f) => (0..n).map(|c| !f(r, c)).collect(),
                None => Vec::new(),
            },
            ..RowContent::default()
        });
        let rows = Rows::new(count, content, accesskit::Role::Row, false);
        {
            let mut st = rows.state.borrow_mut();
            st.widths = columns.iter().map(|c| c.width.max(MIN_COLUMN)).collect();
            st.context = true;
        }
        Self {
            titles: columns.into_iter().map(|c| c.title).collect(),
            rows,
            header: None,
            sort: None,
            editable,
            editing: None,
        }
    }

    /// Cells typed into in place: `editable(row, column)` says which; a double click on one opens
    /// its field, and the others are drawn muted.
    pub fn editable(self, editable: impl Fn(usize, usize) -> bool + 'static) -> Self {
        *self.editable.borrow_mut() = Some(Rc::new(editable));
        self
    }

    fn allows(&self, row: usize, column: usize) -> bool {
        self.editable
            .borrow()
            .as_ref()
            .is_some_and(|f| f(row, column))
    }

    /// Opens a field over a cell, seeded with its text, as a double click does; an open one is
    /// committed first. The app may open any cell, editable or not.
    pub fn edit_cell(&mut self, ctx: &mut WidgetCtx, row: usize, column: usize) {
        if row >= self.rows.count || column >= self.titles.len() {
            return;
        }
        self.commit(ctx);
        self.rows.reveal(ctx, row);
        self.editing = Some(Editing {
            row,
            column,
            field: None,
        });
        ctx.request_layout();
    }

    /// The app's data changed and the count did not: the rows in view show it again.
    pub fn refresh(&mut self, ctx: &mut WidgetCtx) {
        self.rows.refresh(ctx);
    }

    /// Ends an open field with its text, as a click away does.
    fn commit(&mut self, ctx: &mut WidgetCtx) {
        let Some(e) = &self.editing else { return };
        let text = e
            .field
            .and_then(|f| crate::passes::with::<TextField, _>(ctx, f, |t, _| t.text()));
        if let Some(text) = text {
            let (row, column) = (e.row, e.column);
            ctx.submit(TableAction::CellEdited { row, column, text });
        }
        self.close(ctx, false);
    }

    /// Takes the field away; the table takes the focus back when the field had it.
    fn close(&mut self, ctx: &mut WidgetCtx, refocus: bool) {
        if let Some(f) = self.editing.take().and_then(|e| e.field) {
            ctx.remove_child(f);
        }
        if refocus {
            ctx.request_focus();
        }
        ctx.request_layout();
    }

    pub fn multi(mut self) -> Self {
        self.rows.multi = true;
        self
    }

    pub fn column_width(&self, column: usize) -> f32 {
        self.rows
            .state
            .borrow()
            .widths
            .get(column)
            .copied()
            .unwrap_or(0.0)
    }

    pub fn selected(&self) -> Vec<usize> {
        self.rows.selected()
    }

    /// The app chooses `rows` (points chosen elsewhere, shown here), the last of them scrolled
    /// into view and the keyboard's cursor. No `TableAction` is reported.
    pub fn set_selected(&mut self, ctx: &mut WidgetCtx, rows: &[usize]) {
        self.rows.set_selected(ctx, rows);
    }

    /// The app's data changed: `count` rows now (after sorting, say).
    pub fn set_count(&mut self, ctx: &mut WidgetCtx, count: usize) {
        self.rows.set_count(ctx, count);
    }

    /// Makes the open cell's field, once, and places it over the cell.
    fn place_field(&mut self, ctx: &mut LayoutCtx) {
        let Some(e) = &self.editing else { return };
        let (row, column) = (e.row, e.column);
        let field = match e.field {
            Some(f) => f,
            None => {
                let text = (self.rows.state.borrow().content)(row)
                    .cells
                    .get(column)
                    .cloned()
                    .unwrap_or_default();
                let field = TextField::new(text).with_options(FieldOptions {
                    text_token: tokens::ROW_TEXT,
                    ..FieldOptions::default()
                });
                let f = ctx.add_child(field);
                ctx.focus_widget(f);
                if let Some(e) = &mut self.editing {
                    e.field = Some(f);
                }
                f
            }
        };
        let left: f32 = self.rows.state.borrow().widths.iter().take(column).sum();
        let w = self.column_width(column);
        let o = self.rows.scroll_offset(ctx);
        let y = ROW + row as f32 * ROW - o.y;
        ctx.place_child(field, Rect::new(left - o.x, y, w, ROW));
    }

    fn report(ctx: &mut WidgetCtx, e: RowEvent) {
        match e {
            RowEvent::Selected(s) => ctx.submit(TableAction::Selected(s)),
            RowEvent::Activated(i) => ctx.submit(TableAction::Activated(i)),
            RowEvent::Toggle(_) => {}
        }
    }
}

impl Widget for Table {
    fn accepts_focus(&self) -> bool {
        true
    }

    fn on_child_action(&mut self, ctx: &mut EventCtx, action: &Action) -> bool {
        if action.get::<RowsChanged>().is_some() {
            self.rows.refresh(ctx);
            return true;
        }
        if let Some(a) = action.get::<FieldAction>() {
            let Some(e) = &self.editing else {
                return true;
            };
            let (row, column) = (e.row, e.column);
            match a {
                FieldAction::Committed { text, by } => {
                    ctx.submit(TableAction::CellEdited {
                        row,
                        column,
                        text: text.clone(),
                    });
                    let refocus = *by != crate::text_field::CommitBy::FocusLost;
                    self.close(ctx, refocus);
                }
                FieldAction::Cancelled => self.close(ctx, true),
                _ => {}
            }
            return true;
        }
        if let Some(&p) = action.get::<RowPress>() {
            self.commit(ctx);
            ctx.request_focus();
            let event = self.rows.press(ctx, p);
            if p.secondary {
                if let Some(e) = event {
                    Self::report(ctx, e);
                }
                let at = ctx.local(p.at);
                ctx.submit(TableAction::Context {
                    row: Some(p.index),
                    at,
                });
                return true;
            }
            if p.clicks == 1 && !p.triangle {
                if let Some(e) = event {
                    Self::report(ctx, e);
                }
                ctx.submit(TableAction::CellClicked {
                    row: p.index,
                    column: p.column,
                });
                return true;
            }
            if let Some(e) = event {
                let activated = matches!(e, RowEvent::Activated(_));
                Self::report(ctx, e);
                if activated {
                    ctx.submit(TableAction::CellActivated {
                        row: p.index,
                        column: p.column,
                    });
                    if self.allows(p.index, p.column) {
                        self.edit_cell(ctx, p.index, p.column);
                    }
                }
            }
            return true;
        }
        match action.get::<HeaderMsg>() {
            Some(&HeaderMsg::Clicked(c)) => {
                let ascending = !matches!(self.sort, Some((s, true)) if s == c);
                self.sort = Some((c, ascending));
                ctx.submit(TableAction::Sort {
                    column: c,
                    ascending,
                });
                if let Some(h) = self.header {
                    crate::passes::with::<TableHeader, _>(ctx, h, |hd, cx| {
                        hd.sort = Some((c, ascending));
                        cx.request_layout();
                    });
                }
                true
            }
            Some(&HeaderMsg::Resized(c, w)) => {
                ctx.submit(TableAction::ColumnResized {
                    column: c,
                    width: w,
                });
                true
            }
            None => false,
        }
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        match e.kind {
            // A field does not follow a scroll: the wheel ends it first.
            PointerKind::Wheel { .. } if ctx.phase() == Phase::Capture => self.commit(ctx),
            // A secondary press no row took: below the rows.
            PointerKind::Down(PointerButton::Secondary) if ctx.phase() != Phase::Capture => {
                let at = ctx.local(e.pos);
                if at.y >= ROW {
                    ctx.set_handled();
                    ctx.submit(TableAction::Context { row: None, at });
                }
            }
            _ => {}
        }
    }

    fn on_key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) {
        if let Some(ev) = self.rows.key(ctx, e) {
            Self::report(ctx, ev);
        }
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        if self.header.is_none() {
            let header = TableHeader {
                titles: self.titles.clone(),
                state: self.rows.state.clone(),
                rows: Vec::new(),
                sort: None,
                drag: None,
                texts: Vec::new(),
                pressed: None,
            };
            self.header = Some(ctx.add_child(header));
        }
        if let Some(h) = self.header {
            ctx.place_child(h, Rect::new(0.0, 0.0, size.w, ROW));
        }
        self.rows
            .build(ctx, Rect::new(0.0, ROW, size.w, (size.h - ROW).max(0.0)));
        self.place_field(ctx);
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Table
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_column_count(self.titles.len());
        node.set_row_count(self.rows.count);
    }
}

struct Drag {
    column: usize,
    start_x: f32,
    start_width: f32,
}

/// The titles, each its own AccessKit column header; the edges between them resize.
struct TableHeader {
    titles: Vec<String>,
    state: Rc<RefCell<RowState>>,
    rows: Vec<WidgetId>,
    sort: Option<(usize, bool)>,
    drag: Option<Drag>,
    texts: Vec<TextLayout>,
    /// The column a press started on, which a release on it clicks.
    pressed: Option<usize>,
}

impl TableHeader {
    /// The column whose right edge is under `x`.
    fn edge_at(&self, x: f32) -> Option<usize> {
        let widths = self.state.borrow().widths.clone();
        let mut right = 0.0;
        for (i, w) in widths.iter().enumerate() {
            right += w;
            if (x - right).abs() <= EDGE {
                return Some(i);
            }
        }
        None
    }

    fn column_at(&self, x: f32) -> Option<usize> {
        let widths = self.state.borrow().widths.clone();
        let mut left = 0.0;
        widths.iter().position(|w| {
            let hit = x >= left && x < left + w;
            left += w;
            hit
        })
    }
}

impl Widget for TableHeader {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        // Captured before the cells, which cover the header: the edges are the header's.
        if !matches!(ctx.phase(), Phase::Capture | Phase::Target) {
            return;
        }
        let x = ctx.local(e.pos).x;
        match e.kind {
            PointerKind::Down(PointerButton::Primary) => {
                if let Some(c) = self.edge_at(x) {
                    let w = self.state.borrow().widths[c];
                    self.drag = Some(Drag {
                        column: c,
                        start_x: x,
                        start_width: w,
                    });
                    ctx.capture_pointer();
                    ctx.set_handled();
                } else if ctx.phase() == Phase::Capture {
                    self.pressed = self.column_at(x);
                    if self.pressed.is_some() {
                        ctx.capture_pointer();
                        ctx.set_handled();
                    }
                }
            }
            PointerKind::Move => {
                if let Some(d) = &self.drag {
                    let w = (d.start_width + x - d.start_x).max(MIN_COLUMN);
                    let c = d.column;
                    self.state.borrow_mut().widths[c] = w;
                    ctx.request_layout();
                    // The rows clip their cells to the new widths.
                    ctx.submit(RowsChanged);
                    ctx.set_handled();
                }
                let edge = self.drag.is_some() || self.edge_at(x).is_some();
                ctx.set_cursor(edge.then_some(CursorIcon::ColResize));
            }
            PointerKind::Up(PointerButton::Primary) => {
                if let Some(d) = self.drag.take() {
                    let w = self.state.borrow().widths[d.column];
                    if w != d.start_width {
                        ctx.submit(HeaderMsg::Resized(d.column, w));
                    }
                    ctx.set_handled();
                } else if let Some(c) = self.pressed.take() {
                    if self.column_at(x) == Some(c) {
                        ctx.submit(HeaderMsg::Clicked(c));
                    }
                    ctx.set_handled();
                }
            }
            _ => {}
        }
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        if self.rows.is_empty() {
            for t in &self.titles {
                self.rows.push(ctx.add_child(HeaderCell(t.clone())));
            }
        }
        let style = ctx
            .theme()
            .text(tokens::TABLE_HEADER_TEXT, WidgetState::default());
        let widths = self.state.borrow().widths.clone();
        self.texts = self
            .titles
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let mark = match self.sort {
                    Some((c, true)) if c == i => " \u{25b2}",
                    Some((c, false)) if c == i => " \u{25bc}",
                    _ => "",
                };
                ctx.text_layout(&format!("{t}{mark}"), &style, None)
            })
            .collect();
        let mut left = 0.0;
        for (i, &cell) in self.rows.iter().enumerate() {
            let w = widths.get(i).copied().unwrap_or(0.0);
            ctx.place_child(cell, Rect::new(left, 0.0, w, size.h));
            left += w;
        }
        ctx.request_paint();
    }

    fn theme_changed(&mut self, ctx: &mut WidgetCtx) {
        // Laid-out text carries its colour; `layout` builds the titles again.
        ctx.request_layout();
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let s = WidgetState::default();
        let size = ctx.size();
        ctx.fill(ctx.bounds(), ctx.colour(tokens::TABLE_HEADER, s));
        let widths = self.state.borrow().widths.clone();
        let rule = ctx.colour(tokens::TABLE_RULE, s);
        let mut left = 0.0;
        for (i, t) in self.texts.iter().enumerate() {
            let w = widths.get(i).copied().unwrap_or(0.0);
            ctx.push_clip(Rect::new(left, 0.0, (w - 2.0).max(0.0), size.h), 0.0);
            ctx.text(
                t,
                Point::new(left + PAD, ((size.h - t.height()) / 2.0).round()),
            );
            ctx.pop_clip();
            left += w;
            ctx.fill(Rect::new(left - 1.0, 4.0, 1.0, size.h - 8.0), rule);
        }
        ctx.fill(Rect::new(0.0, size.h - 1.0, size.w, 1.0), rule);
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Row
    }
}

/// A column's title, for assistive technologies; the header draws it.
struct HeaderCell(String);

impl Widget for HeaderCell {
    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::ColumnHeader
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label(self.0.as_str());
    }
}

/// The columns' widths changed: the table's rows show their cells again.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RowsChanged;
