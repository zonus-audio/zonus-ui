//! `VirtualList`: rows of one height, of which only those in view exist.
//!
//! Inside a `ScrollView` the list is as tall as all its rows, but it makes a row widget only when
//! the row comes into view (`Widget::visible_area_changed`) and removes it when it leaves, keeping
//! one row of spare on each side. Ten thousand rows cost what a screenful does.

use std::collections::BTreeMap;

use crate::ctx::{LayoutCtx, MeasureCtx, WidgetCtx};
use crate::geom::{Rect, Size};
use crate::widget::{Widget, WidgetId};

/// Makes the widget of row `index`.
pub type RowMaker = Box<dyn FnMut(usize) -> Box<dyn Widget>>;

pub struct VirtualList {
    count: usize,
    row_height: f32,
    make: RowMaker,
    rows: BTreeMap<usize, WidgetId>,
    width: f32,
    label: Option<String>,
}

/// Rows made beyond each edge of the visible area.
const SPARE: usize = 1;

impl VirtualList {
    pub fn new(count: usize, row_height: f32, make: RowMaker) -> Self {
        Self {
            count,
            row_height: row_height.max(1.0),
            make,
            rows: BTreeMap::new(),
            width: 0.0,
            label: None,
        }
    }

    /// What assistive technologies call the list ("Track names").
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// How wide the rows are, for a list that scrolls sideways too (an arrangement's lanes). By
    /// default they are as wide as the view.
    pub fn with_width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn set_width(&mut self, ctx: &mut WidgetCtx, width: f32) {
        if width != self.width {
            self.width = width;
            ctx.request_layout();
        }
    }

    pub fn count(&self) -> usize {
        self.count
    }

    /// The data changed: `count` rows now. Every row is made again as it comes into view.
    pub fn set_count(&mut self, ctx: &mut WidgetCtx, count: usize) {
        self.count = count;
        for (_, id) in std::mem::take(&mut self.rows) {
            ctx.remove_child(id);
        }
        ctx.request_layout();
    }

    /// The row widgets that exist now, by index.
    pub fn rows(&self) -> impl Iterator<Item = (usize, WidgetId)> + '_ {
        self.rows.iter().map(|(&i, &id)| (i, id))
    }
}

impl Widget for VirtualList {
    fn visible_area_changed(&mut self, ctx: &mut WidgetCtx, area: Rect) {
        if self.count == 0 {
            return;
        }
        let first = ((area.y / self.row_height).floor().max(0.0) as usize).saturating_sub(SPARE);
        let last = (((area.bottom() / self.row_height).ceil().max(0.0) as usize) + SPARE)
            .min(self.count)
            .max(first);
        let gone: Vec<usize> = self
            .rows
            .keys()
            .copied()
            .filter(|&i| i < first || i >= last)
            .collect();
        for i in gone {
            if let Some(id) = self.rows.remove(&i) {
                ctx.remove_child(id);
            }
        }
        for i in first..last {
            if !self.rows.contains_key(&i) {
                let id = ctx.add_boxed_child((self.make)(i));
                self.rows.insert(i, id);
            }
        }
    }

    fn measure(
        &mut self,
        _: &mut MeasureCtx,
        known: taffy::Size<Option<f32>>,
        _: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        Size::new(
            known.width.unwrap_or(self.width),
            self.count as f32 * self.row_height,
        )
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        for (&i, &id) in &self.rows {
            ctx.place_child(
                id,
                Rect::new(0.0, i as f32 * self.row_height, size.w, self.row_height),
            );
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::List
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_size_of_set(self.count);
        if let Some(l) = &self.label {
            node.set_label(l.as_str());
        }
    }
}
