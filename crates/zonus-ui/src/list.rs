//! `List`: rows of text from the app, one line each, of which only those in view exist. What the
//! rows share with the tree and the table (choosing, the keyboard, the cursor in view) is in
//! `rows.rs`. A new choice reports `ListAction::Selected` with every chosen row; Return or a
//! double click reports `ListAction::Activated`.

use std::rc::Rc;

use crate::ctx::{Action, EventCtx, LayoutCtx, WidgetCtx};
use crate::geom::{Point, Rect, Size};
use crate::image::ImageId;
use crate::keys::KeyEvent;
use crate::rows::{RowContent, RowEvent, RowPress, Rows};
use crate::widget::Widget;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListAction {
    /// The chosen rows, in order.
    Selected(Vec<usize>),
    Activated(usize),
}

/// Row `i`'s icon, if it has one.
type Icons = Rc<dyn Fn(usize) -> Option<ImageId>>;

pub struct List {
    rows: Rows,
    label: Rc<dyn Fn(usize) -> String>,
    icons: Option<Icons>,
}

impl List {
    /// `count` rows, row `i` showing `label(i)`.
    pub fn new(count: usize, label: impl Fn(usize) -> String + 'static) -> Self {
        let (label, content) = contents(label, None);
        Self {
            rows: Rows::new(count, content, accesskit::Role::ListBoxOption, false),
            label,
            icons: None,
        }
    }

    /// Row `i` shows `icon(i)` left of its text, in the text's ink (an image that keeps its
    /// colours, `Ui::set_image_keeps_colours`, in its own): lane I's command list. The rows keep
    /// a gutter for them, so a row whose icon is `None` still has its text in line.
    pub fn with_icons(mut self, icon: impl Fn(usize) -> Option<ImageId> + 'static) -> Self {
        let icons: Icons = Rc::new(icon);
        let label = self.label.clone();
        let (_, content) = contents(move |i| label(i), Some(icons.clone()));
        self.rows.state.borrow_mut().content = content;
        self.icons = Some(icons);
        self
    }

    /// New icons in place, as `with_icons`; `None` takes them away.
    pub fn set_icons(
        &mut self,
        ctx: &mut WidgetCtx,
        icon: Option<Box<dyn Fn(usize) -> Option<ImageId>>>,
    ) {
        self.icons = icon.map(|f| Rc::from(f) as Icons);
        let label = self.label.clone();
        let (_, content) = contents(move |i| label(i), self.icons.clone());
        let count = self.rows.count;
        self.rows.set_content(ctx, count, content);
    }

    /// Several rows may be chosen at once.
    pub fn multi(mut self) -> Self {
        self.rows.multi = true;
        self
    }

    pub fn selected(&self) -> Vec<usize> {
        self.rows.selected()
    }

    pub fn label(&self, i: usize) -> String {
        (self.label)(i)
    }

    /// The app chooses `rows` (a new row after Add, a moved one after Up), the last of them
    /// scrolled into view and the keyboard's cursor. No `ListAction` is reported.
    pub fn set_selected(&mut self, ctx: &mut WidgetCtx, rows: &[usize]) {
        self.rows.set_selected(ctx, rows);
    }

    /// New rows in place, `count` of them, row `i` showing `label(i)`: the list, its focus and
    /// its scroll stay, and so does the choice of rows that still exist.
    pub fn set_labels(
        &mut self,
        ctx: &mut WidgetCtx,
        count: usize,
        label: impl Fn(usize) -> String + 'static,
    ) {
        let (label, content) = contents(label, self.icons.clone());
        self.label = label;
        self.rows.set_content(ctx, count, content);
    }

    /// The app's data changed: `count` rows now.
    pub fn set_count(&mut self, ctx: &mut WidgetCtx, count: usize) {
        self.rows.set_count(ctx, count);
    }

    fn report(ctx: &mut WidgetCtx, e: RowEvent) {
        match e {
            RowEvent::Selected(s) => ctx.submit(ListAction::Selected(s)),
            RowEvent::Activated(i) => ctx.submit(ListAction::Activated(i)),
            RowEvent::Toggle(_) => {}
        }
    }
}

/// The label, and the rows' content made from it and the icons.
fn contents(
    label: impl Fn(usize) -> String + 'static,
    icons: Option<Icons>,
) -> (Rc<dyn Fn(usize) -> String>, crate::rows::Content) {
    let label: Rc<dyn Fn(usize) -> String> = Rc::new(label);
    let l = label.clone();
    let content = Rc::new(move |i| RowContent {
        cells: vec![l(i)],
        icon: icons.as_ref().and_then(|f| f(i)),
        gutter: icons.is_some(),
        ..RowContent::default()
    });
    (label, content)
}

impl Widget for List {
    fn accepts_focus(&self) -> bool {
        true
    }

    fn on_child_action(&mut self, ctx: &mut EventCtx, action: &Action) -> bool {
        let Some(&p) = action.get::<RowPress>() else {
            return false;
        };
        ctx.request_focus();
        if let Some(e) = self.rows.press(ctx, p) {
            Self::report(ctx, e);
        }
        true
    }

    fn on_key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) {
        if let Some(ev) = self.rows.key(ctx, e) {
            Self::report(ctx, ev);
        }
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        self.rows
            .build(ctx, Rect::from_origin_size(Point::ZERO, size));
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::ListBox
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        if self.rows.multi {
            node.set_multiselectable();
        }
    }
}
