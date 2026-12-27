//! `Container`: a widget that only lays out its children with taffy and paints a background.

use crate::ctx::PaintCtx;
use crate::widget::Widget;

/// Lays out its children by its taffy style (`Ui::set_style` / `Ui::add_child_styled`): a flex
/// row or column, a grid, or block flow. Paints the theme's `background` token under them, if
/// given one.
#[derive(Debug, Clone, Default)]
pub struct Container {
    pub background: Option<&'static str>,
    /// Cut the children's painting to the container (see `Widget::clips_children`).
    pub clip: bool,
}

impl Container {
    pub fn new() -> Self {
        Self::default()
    }

    /// A container painting the theme's colour `token` behind its children.
    pub fn with_background(token: &'static str) -> Self {
        Self {
            background: Some(token),
            clip: false,
        }
    }

    /// Cuts its children's painting to its rectangle.
    pub fn clipped(mut self) -> Self {
        self.clip = true;
        self
    }
}

impl Widget for Container {
    fn layout_with_taffy(&self) -> bool {
        true
    }

    fn clips_children(&self) -> bool {
        self.clip
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        if let Some(token) = self.background {
            let colour = ctx.colour(token, ctx.state());
            ctx.fill(ctx.bounds(), colour);
        }
    }
}
