//! `Label`: a run of text that sizes itself to its content.

use crate::ctx::{LayoutCtx, MeasureCtx, PaintCtx, WidgetCtx};
use crate::display::TextTurn;
use crate::geom::{Point, Size};
use crate::text::{TextLayout, TextStyle};
use crate::theme::{Theme, WidgetState, tokens};
use crate::widget::Widget;

/// Text that wraps to the width its parent gives it. In a taffy layout it asks for the width of
/// its longest line, and for the height of its lines at the width it gets. A turned label
/// (`turned`) is one line on its side, as big as that line's box turned.
pub struct Label {
    text: String,
    turn: TextTurn,
    /// Every digit as wide (`tabular`).
    tabular: bool,
    /// The theme's text style token (`text.body` by default).
    token: &'static str,
    layout: Option<TextLayout>,
}

/// Taffy snaps a label's width to physical pixels, which can take up to a pixel off the width the
/// label measured; wrapping at exactly the snapped width would push its last word to a new line.
const WRAP_SLACK: f32 = 1.0;

impl Label {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            turn: TextTurn::Upright,
            tabular: false,
            token: tokens::TEXT_BODY,
            layout: None,
        }
    }

    /// Every digit as wide as every other, whatever its text style says: a read-out (a position,
    /// a tempo, a CPU load) that keeps its width as its digits change (lane A's transport).
    pub fn tabular(mut self) -> Self {
        self.tabular = true;
        self
    }

    /// The label turned a quarter turn, on one line (lane J: a mixer separator's caption).
    pub fn turned(mut self, turn: TextTurn) -> Self {
        self.turn = turn;
        self
    }

    /// The label in another of the theme's text styles: a heading, a caption.
    pub fn with_token(mut self, token: &'static str) -> Self {
        self.token = token;
        self
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn set_text(&mut self, ctx: &mut WidgetCtx, text: impl Into<String>) {
        let text = text.into();
        if text != self.text {
            self.text = text;
            self.changed(ctx);
        }
    }

    pub fn set_token(&mut self, ctx: &mut WidgetCtx, token: &'static str) {
        if token != self.token {
            self.token = token;
            self.changed(ctx);
        }
    }

    fn style(&self, theme: &Theme) -> TextStyle {
        let mut style = theme.text(self.token, WidgetState::default());
        style.tabular_figures |= self.tabular;
        style
    }

    fn changed(&mut self, ctx: &mut WidgetCtx) {
        self.layout = None;
        ctx.request_layout();
        ctx.request_paint();
        ctx.request_access();
    }
}

impl Widget for Label {
    fn measure(
        &mut self,
        ctx: &mut MeasureCtx,
        known: taffy::Size<Option<f32>>,
        available: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        let max_width = known.width.or(match available.width {
            taffy::AvailableSpace::Definite(w) => Some(w),
            // The narrowest a label can be: its longest word.
            taffy::AvailableSpace::MinContent => Some(0.0),
            taffy::AvailableSpace::MaxContent => None,
        });
        let style = self.style(ctx.theme());
        if self.turn != TextTurn::Upright {
            let layout = ctx.text_layout(&self.text, &style, None);
            let s = self
                .turn
                .turn_size(Size::new(layout.width(), layout.height()));
            return Size::new(known.width.unwrap_or(s.w), known.height.unwrap_or(s.h));
        }
        let layout = ctx.text_layout(&self.text, &style, max_width);
        Size::new(
            known.width.unwrap_or(layout.width()),
            known.height.unwrap_or(layout.height()),
        )
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        let style = self.style(ctx.theme());
        let wrap = (self.turn == TextTurn::Upright).then_some(size.w + WRAP_SLACK);
        self.layout = Some(ctx.text_layout(&self.text, &style, wrap));
        ctx.request_paint();
    }

    fn theme_changed(&mut self, ctx: &mut WidgetCtx) {
        // Laid-out text carries its colour.
        self.layout = None;
        ctx.request_layout();
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        if let Some(layout) = &self.layout {
            ctx.text_turned(layout, Point::ZERO, self.turn);
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Label
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_value(self.text.as_str());
    }
}
