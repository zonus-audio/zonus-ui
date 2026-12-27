//! `Progress`: how far something has got, 0 to 1, or that it runs when nobody knows how far
//! (`None`), which is the only time it animates: a band sweeps along the bar, one animation frame
//! per frame, and stops asking the moment the progress is known again.

use std::time::Duration;

use crate::ctx::{EventCtx, MeasureCtx, PaintCtx, WidgetCtx};
use crate::geom::{Rect, Size};
use crate::theme::{WidgetState, tokens};
use crate::widget::Widget;

/// How long the band takes to cross the bar.
const SWEEP: f32 = 1.4;

pub struct Progress {
    value: Option<f64>,
    phase: f32,
}

impl Progress {
    pub fn new(value: Option<f64>) -> Self {
        Self {
            value: value.map(|v| v.clamp(0.0, 1.0)),
            phase: 0.0,
        }
    }

    pub fn value(&self) -> Option<f64> {
        self.value
    }

    pub fn set_progress(&mut self, ctx: &mut WidgetCtx, value: Option<f64>) {
        let value = value.map(|v| v.clamp(0.0, 1.0));
        if value != self.value {
            if self.value.is_some() && value.is_none() {
                ctx.request_anim_frame();
            }
            self.value = value;
            ctx.request_paint();
            ctx.request_access();
        }
    }
}

impl Widget for Progress {
    fn on_anim_frame(&mut self, ctx: &mut EventCtx, interval: Duration) {
        if self.value.is_some() {
            return;
        }
        self.phase = (self.phase + interval.as_secs_f32() / SWEEP).fract();
        ctx.request_paint();
        ctx.request_anim_frame();
    }

    fn measure(
        &mut self,
        _: &mut MeasureCtx,
        known: taffy::Size<Option<f32>>,
        _: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        Size::new(known.width.unwrap_or(120.0), known.height.unwrap_or(6.0))
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let s = WidgetState::default();
        let size = ctx.size();
        let r = size.h / 2.0;
        ctx.rounded(ctx.bounds(), r, ctx.colour(tokens::PROGRESS_TRACK, s));
        let bar = match self.value {
            Some(v) => Rect::new(0.0, 0.0, (v as f32 * size.w).round(), size.h),
            None => {
                let w = size.w * 0.3;
                let x = -w + self.phase * (size.w + w);
                Rect::new(x, 0.0, w, size.h).intersect(&ctx.bounds())
            }
        };
        ctx.rounded(bar, r, ctx.colour(tokens::PROGRESS_FILL, s));
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::ProgressIndicator
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        if let Some(v) = self.value {
            node.set_numeric_value(v);
            node.set_min_numeric_value(0.0);
            node.set_max_numeric_value(1.0);
        }
    }
}
