//! What the list, the tree and the table share: rows in a scroll view over a virtual list (only
//! those in view exist, each its own AccessKit node), a selection and a cursor, and the keyboard.
//!
//! - **Choosing:** a click chooses one row; ⌘ (Ctrl elsewhere) adds or takes away one; Shift
//!   extends from the anchor. A list that takes one row at a time ignores both modifiers.
//! - **Keys:** Up and Down move the cursor and choose its row, Shift extending; Home, End and
//!   PageUp/PageDown jump; ⌘A chooses all; Return activates the cursor's row, as a double click
//!   does. The cursor is always scrolled into view.
//! - The owner widget turns `RowEvent`s into its own actions (`ListAction`, `TreeAction`, …).

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use crate::ctx::{EventCtx, LayoutCtx, PaintCtx, WidgetCtx};
use crate::event::{Modifiers, Phase, PointerButton, PointerEvent, PointerKind};
use crate::geom::{Point, Rect, Size};
use crate::image::ImageId;
use crate::keys::{Key, KeyEvent, NamedKey};
use crate::scroll_view::ScrollView;
use crate::text::TextLayout;
use crate::theme::{WidgetState, tokens};
use crate::virtual_list::VirtualList;
use crate::widget::{Widget, WidgetId};

pub(crate) const ROW: f32 = 24.0;
pub(crate) const INDENT: f32 = 16.0;
const PAD: f32 = 8.0;
/// A row's icon (`RowContent::icon`), and its gap to the text.
const ICON: f32 = 16.0;
const ICON_GAP: f32 = 6.0;

/// What a row shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct RowContent {
    pub cells: Vec<String>,
    /// A tree row's depth.
    pub depth: usize,
    /// A tree row's triangle: `Some(open)` when it has children.
    pub open: Option<bool>,
    /// An icon left of the first cell (a list's, `List::with_icons`), in the text's ink.
    pub icon: Option<ImageId>,
    /// The rows keep a gutter for icons, so every first cell starts in line, with an icon or not.
    pub gutter: bool,
    /// Cells drawn in the muted ink (a table's cells it does not edit); missing ones are not.
    pub muted: Vec<bool>,
}

pub(crate) type Content = Rc<dyn Fn(usize) -> RowContent>;

/// What the rows share with their owner.
pub(crate) struct RowState {
    pub selected: BTreeSet<usize>,
    pub cursor: Option<usize>,
    /// Column widths (a table); empty for one column across the row.
    pub widths: Vec<f32>,
    pub content: Content,
    pub role: accesskit::Role,
    /// Whether rows have a triangle column (a tree).
    pub tree: bool,
    /// The owner takes secondary presses on rows (a table's context click).
    pub context: bool,
}

/// A row pressed, as it tells its owner.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RowPress {
    pub index: usize,
    pub modifiers: Modifiers,
    pub clicks: u8,
    /// On a tree row's triangle.
    pub triangle: bool,
    /// The column under the press (0 with one column across the row).
    pub column: usize,
    /// A secondary press (`RowState::context`), and where it was, in the window.
    pub secondary: bool,
    pub at: Point,
}

/// What a press or a key did, for the owner to report.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RowEvent {
    Selected(Vec<usize>),
    Activated(usize),
    /// A tree row's triangle.
    Toggle(usize),
}

pub(crate) struct Rows {
    pub state: Rc<RefCell<RowState>>,
    pub count: usize,
    pub multi: bool,
    anchor: Option<usize>,
    scroll: Option<WidgetId>,
    list: Option<WidgetId>,
}

fn command(m: Modifiers) -> bool {
    m.command()
}

impl Rows {
    pub fn new(count: usize, content: Content, role: accesskit::Role, tree: bool) -> Self {
        Self {
            state: Rc::new(RefCell::new(RowState {
                selected: BTreeSet::new(),
                cursor: None,
                widths: Vec::new(),
                content,
                role,
                tree,
                context: false,
            })),
            count,
            multi: false,
            anchor: None,
            scroll: None,
            list: None,
        }
    }

    pub fn selected(&self) -> Vec<usize> {
        self.state.borrow().selected.iter().copied().collect()
    }

    pub fn cursor(&self) -> Option<usize> {
        self.state.borrow().cursor
    }

    /// Makes the scroll view and the virtual list, once, and places them in `area`.
    pub fn build(&mut self, ctx: &mut LayoutCtx, area: Rect) {
        if self.scroll.is_none() {
            let scroll = ctx.add_child(ScrollView::new());
            let state = self.state.clone();
            let make =
                Box::new(move |i| Box::new(RowWidget::new(i, state.clone())) as Box<dyn Widget>);
            let list = crate::passes::add_child_in_layout(
                ctx.base.tree,
                scroll,
                Box::new(VirtualList::new(self.count, ROW, make)),
            );
            (self.scroll, self.list) = (Some(scroll), Some(list));
        }
        if let Some(s) = self.scroll {
            ctx.place_child(s, area);
        }
    }

    /// The data changed: `count` rows now, all made again as they come into view.
    pub fn set_count(&mut self, ctx: &mut WidgetCtx, count: usize) {
        self.count = count;
        {
            let mut st = self.state.borrow_mut();
            st.selected.retain(|&i| i < count);
            st.cursor = st.cursor.filter(|&c| c < count);
        }
        if let Some(l) = self.list {
            crate::passes::with::<VirtualList, _>(ctx, l, |v, c| v.set_count(c, count));
        }
    }

    /// The app's choice: `rows` (those past the end dropped) chosen, the last of them the cursor
    /// and the anchor, scrolled into view. Nothing is reported.
    pub fn set_selected(&mut self, ctx: &mut WidgetCtx, rows: &[usize]) {
        let set: BTreeSet<usize> = rows.iter().copied().filter(|&i| i < self.count).collect();
        let cursor = rows.iter().rev().copied().find(|&i| i < self.count);
        {
            let mut st = self.state.borrow_mut();
            st.selected = set;
            st.cursor = cursor;
        }
        self.anchor = cursor;
        self.refresh(ctx);
        if let Some(c) = cursor {
            self.reveal(ctx, c);
        }
    }

    /// New content for every row, `count` of them, the choice kept where it still is.
    pub fn set_content(&mut self, ctx: &mut WidgetCtx, count: usize, content: Content) {
        self.state.borrow_mut().content = content;
        self.set_count(ctx, count);
        self.refresh(ctx);
    }

    /// The rows in view show the selection again.
    pub fn refresh(&self, ctx: &mut WidgetCtx) {
        let Some(l) = self.list else { return };
        let rows: Vec<WidgetId> =
            crate::passes::with::<VirtualList, _>(ctx, l, |v, _| v.rows().map(|r| r.1).collect())
                .unwrap_or_default();
        for r in rows {
            crate::passes::with::<RowWidget, _>(ctx, r, |w, c| {
                w.texts = None;
                c.request_layout();
                c.request_access();
            });
        }
    }

    /// Scrolls row `i` into view.
    pub fn reveal(&self, ctx: &mut WidgetCtx, i: usize) {
        let Some(s) = self.scroll else { return };
        crate::passes::with::<ScrollView, _>(ctx, s, |v, c| {
            let (o, h) = (v.offset(), v.visible_size().h);
            let (top, bottom) = (i as f32 * ROW, (i + 1) as f32 * ROW);
            let y = if top < o.y {
                top
            } else if bottom > o.y + h {
                bottom - h
            } else {
                return;
            };
            v.set_offset(c, Point::new(o.x, y));
        });
    }

    fn select(&mut self, ctx: &mut WidgetCtx, set: BTreeSet<usize>, cursor: usize) -> RowEvent {
        {
            let mut st = self.state.borrow_mut();
            st.selected = set;
            st.cursor = Some(cursor);
        }
        self.refresh(ctx);
        self.reveal(ctx, cursor);
        RowEvent::Selected(self.selected())
    }

    /// Where the rows are scrolled to.
    pub fn scroll_offset(&self, ctx: &mut WidgetCtx) -> Point {
        self.scroll
            .and_then(|s| crate::passes::with::<ScrollView, _>(ctx, s, |v, _| v.offset()))
            .unwrap_or(Point::ZERO)
    }

    /// A row pressed. `None` when nothing changed. A secondary press chooses its row unless the
    /// row is chosen already, so a context menu acts on the whole selection (a file
    /// manager's rule).
    pub fn press(&mut self, ctx: &mut WidgetCtx, p: RowPress) -> Option<RowEvent> {
        if p.secondary {
            if self.state.borrow().selected.contains(&p.index) {
                return None;
            }
            self.anchor = Some(p.index);
            return Some(self.select(ctx, BTreeSet::from([p.index]), p.index));
        }
        if p.triangle {
            return Some(RowEvent::Toggle(p.index));
        }
        if p.clicks >= 2 {
            return Some(RowEvent::Activated(p.index));
        }
        let i = p.index;
        let current: BTreeSet<usize> = self.state.borrow().selected.clone();
        let set = if self.multi && command(p.modifiers) {
            let mut s = current.clone();
            if !s.remove(&i) {
                s.insert(i);
            }
            self.anchor = Some(i);
            s
        } else if self.multi && p.modifiers.shift {
            let a = self.anchor.unwrap_or(i);
            (a.min(i)..=a.max(i)).collect()
        } else {
            self.anchor = Some(i);
            BTreeSet::from([i])
        };
        if set == current && self.cursor() == Some(i) {
            return None;
        }
        Some(self.select(ctx, set, i))
    }

    /// Moves the cursor to `to`, choosing it (extending with Shift in a multi list).
    pub fn go(&mut self, ctx: &mut WidgetCtx, to: usize, extend: bool) -> Option<RowEvent> {
        if self.count == 0 {
            return None;
        }
        let to = to.min(self.count - 1);
        let set = if self.multi && extend {
            let a = *self.anchor.get_or_insert(self.cursor().unwrap_or(to));
            (a.min(to)..=a.max(to)).collect()
        } else {
            self.anchor = Some(to);
            BTreeSet::from([to])
        };
        if set == self.state.borrow().selected && self.cursor() == Some(to) {
            return None;
        }
        Some(self.select(ctx, set, to))
    }

    /// A key. `Some` with what it did; the key is taken whenever it was one of the list's.
    pub fn key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) -> Option<RowEvent> {
        if ctx.phase() != Phase::Target || !e.is_press() || self.count == 0 {
            return None;
        }
        let page = self.page(ctx);
        let cur = self.cursor();
        let extend = e.modifiers.shift;
        let event = match &e.key {
            Key::Named(NamedKey::ArrowDown) => self.go(ctx, cur.map_or(0, |c| c + 1), extend),
            Key::Named(NamedKey::ArrowUp) => {
                self.go(ctx, cur.map_or(0, |c| c.saturating_sub(1)), extend)
            }
            Key::Named(NamedKey::Home) => self.go(ctx, 0, extend),
            Key::Named(NamedKey::End) => self.go(ctx, self.count - 1, extend),
            Key::Named(NamedKey::PageDown) => self.go(ctx, cur.map_or(0, |c| c + page), extend),
            Key::Named(NamedKey::PageUp) => {
                self.go(ctx, cur.map_or(0, |c| c.saturating_sub(page)), extend)
            }
            Key::Named(NamedKey::Enter) => cur.map(RowEvent::Activated),
            Key::Character(c)
                if c.eq_ignore_ascii_case("a") && e.modifiers.command() && self.multi =>
            {
                let all: BTreeSet<usize> = (0..self.count).collect();
                Some(self.select(ctx, all, cur.unwrap_or(0)))
            }
            _ => return None,
        };
        ctx.set_handled();
        event
    }

    /// Rows a page holds.
    fn page(&self, ctx: &mut WidgetCtx) -> usize {
        self.scroll
            .and_then(|s| crate::passes::with::<ScrollView, _>(ctx, s, |v, _| v.visible_size().h))
            .map_or(1, |h| ((h / ROW) as usize).max(1))
    }
}

/// One row, made by the virtual list when it comes into view.
pub(crate) struct RowWidget {
    index: usize,
    state: Rc<RefCell<RowState>>,
    texts: Option<(RowContent, Vec<TextLayout>, Option<TextLayout>)>,
}

impl RowWidget {
    fn new(index: usize, state: Rc<RefCell<RowState>>) -> Self {
        Self {
            index,
            state,
            texts: None,
        }
    }

    fn text_x(&self, c: &RowContent) -> f32 {
        let icon = if c.gutter || c.icon.is_some() {
            ICON + ICON_GAP
        } else {
            0.0
        };
        if self.state.borrow().tree {
            c.depth as f32 * INDENT + INDENT + 4.0 + icon
        } else {
            PAD + icon
        }
    }
}

impl Widget for RowWidget {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if ctx.phase() != Phase::Target {
            return;
        }
        let secondary = match e.kind {
            PointerKind::Down(PointerButton::Primary) => false,
            PointerKind::Down(PointerButton::Secondary) if self.state.borrow().context => true,
            _ => return,
        };
        let x = ctx.local(e.pos).x;
        let (content, widths) = {
            let st = self.state.borrow();
            ((st.content)(self.index), st.widths.clone())
        };
        let start = content.depth as f32 * INDENT;
        let triangle = !secondary && content.open.is_some() && x >= start && x < start + INDENT;
        let mut right = 0.0;
        let column = widths
            .iter()
            .position(|w| {
                right += w;
                x < right
            })
            .unwrap_or(widths.len().saturating_sub(1));
        ctx.set_handled();
        ctx.submit(RowPress {
            index: self.index,
            modifiers: e.modifiers,
            clicks: e.click_count,
            triangle,
            column,
            secondary,
            at: e.pos,
        });
    }

    fn on_access(&mut self, ctx: &mut EventCtx, request: &accesskit::ActionRequest) {
        let press = |triangle| RowPress {
            index: self.index,
            modifiers: Modifiers::default(),
            clicks: 1,
            triangle,
            column: 0,
            secondary: false,
            at: Point::ZERO,
        };
        match request.action {
            accesskit::Action::Click => ctx.submit(press(false)),
            accesskit::Action::Expand | accesskit::Action::Collapse => ctx.submit(press(true)),
            _ => {}
        }
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, _: Size) {
        let content = (self.state.borrow().content)(self.index);
        let selected = self.state.borrow().selected.contains(&self.index);
        let s = WidgetState {
            selected,
            ..WidgetState::default()
        };
        let style = ctx.theme().text(tokens::ROW_TEXT, s);
        // A muted cell: the disabled ink, or the chosen row's ink dimmed on its selection.
        let muted = {
            let mut m = if selected {
                style.clone()
            } else {
                ctx.theme().text(
                    tokens::ROW_TEXT,
                    WidgetState {
                        disabled: true,
                        ..WidgetState::default()
                    },
                )
            };
            if selected {
                m.colour = m.colour.with_alpha(0xa0);
            }
            m
        };
        let texts = content
            .cells
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let quiet = content.muted.get(i).copied().unwrap_or(false);
                ctx.text_layout(c, if quiet { &muted } else { &style }, None)
            })
            .collect();
        // The bundled font has only the large triangles; drawn small, they read as the small ones.
        let small = crate::text::TextStyle {
            size: style.size * 0.6,
            ..style.clone()
        };
        let triangle = content.open.map(|open| {
            let glyph = if open { "\u{25bc}" } else { "\u{25b6}" };
            ctx.text_layout(glyph, &small, None)
        });
        self.texts = Some((content, texts, triangle));
        ctx.request_paint();
    }

    fn theme_changed(&mut self, ctx: &mut WidgetCtx) {
        self.texts = None;
        ctx.request_layout();
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let size = ctx.size();
        let st = self.state.borrow();
        let s = WidgetState {
            selected: st.selected.contains(&self.index),
            ..ctx.state()
        };
        let bg = if s.selected {
            ctx.colour(tokens::ROW_SELECTED, s)
        } else if self.index % 2 == 1 {
            ctx.colour(tokens::ROW_ALT, s)
        } else {
            crate::display::Colour::TRANSPARENT
        };
        ctx.fill(ctx.bounds(), bg);
        let widths = st.widths.clone();
        drop(st);
        let Some((content, texts, triangle)) = &self.texts else {
            return;
        };
        let mid = |l: &TextLayout| ((size.h - l.height()) / 2.0).round();
        if let Some(icon) = content.icon {
            let x = self.text_x(content) - ICON - ICON_GAP;
            let ink = ctx.theme().text(tokens::ROW_TEXT, s).colour;
            let y = ((size.h - ICON) / 2.0).round();
            ctx.icon(Rect::new(x, y, ICON, ICON), icon, ink);
        }
        if let Some(t) = triangle {
            let x = content.depth as f32 * INDENT + ((INDENT - t.width()) / 2.0).round();
            ctx.text(t, Point::new(x, mid(t)));
        }
        for (i, t) in texts.iter().enumerate() {
            // Cell `i` starts where the columns before it end; one column takes the row.
            let left: f32 = widths.iter().take(i).sum();
            let w = widths.get(i).copied().unwrap_or(size.w);
            let x = if i == 0 {
                self.text_x(content)
            } else {
                left + PAD
            };
            ctx.push_clip(Rect::new(left, 0.0, (w - 2.0).max(0.0), size.h), 0.0);
            ctx.text(t, Point::new(x, mid(t)));
            ctx.pop_clip();
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        self.state.borrow().role
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        let st = self.state.borrow();
        let content = (st.content)(self.index);
        node.set_label(content.cells.join(", "));
        node.set_selected(st.selected.contains(&self.index));
        node.add_action(accesskit::Action::Click);
        if st.tree {
            node.set_level(content.depth + 1);
            if let Some(open) = content.open {
                node.set_expanded(open);
                node.add_action(if open {
                    accesskit::Action::Collapse
                } else {
                    accesskit::Action::Expand
                });
            }
        }
    }
}
