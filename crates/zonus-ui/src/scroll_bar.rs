//! `ScrollBar`: a track and a thumb along one axis, whose thumb ends can zoom.
//!
//! The thumb's middle scrolls, a click on the track pages, and **with zoom grips** (horizontal
//! only), grabbing within `GRIP` of either thumb end and dragging moves that edge of the visible
//! range while the other stays put: a zoom, the way REAPER's scrollbar does it (the C++ app's
//! `ZoomScrollBar`). The rules come from there:
//!
//! - **The bar reports, it does not apply.** Scrolling and zooming go out as `ScrollBarAction`s;
//!   what a zoom means belongs to whatever owns the content.
//! - **Incremental and clamped.** Each drag event asks for the factor that would put the dragged
//!   edge under the pointer now, from the thumb as it now is, clamped to `0.75..=1.35`, so the
//!   gesture eases to the pointer and a flick cannot ask for a zoom of ten thousand.
//! - **A thumb narrower than three grips is all scroll**, and **a bar with nothing to scroll has no
//!   thumb and no grip.**

use crate::ctx::{EventCtx, PaintCtx, WidgetCtx};
use crate::event::{CursorIcon, Phase, PointerButton, PointerEvent, PointerKind};
use crate::geom::{Point, Rect, Size};
use crate::theme::{WidgetState, tokens};
use crate::widget::Widget;

/// The grab zone at each end of the thumb, in logical pixels.
pub const GRIP: f32 = 9.0;
/// The shortest a thumb is drawn, so it can always be grabbed.
const MIN_THUMB: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Axis {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grip {
    None,
    Start,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScrollBarAction {
    /// The offset the thumb was dragged or paged to, in content pixels.
    Scrolled(f32),
    /// `factor` > 1 zooms in. `anchor_start`: the start of the visible range holds still (the end
    /// grip was dragged).
    Zoom { factor: f64, anchor_start: bool },
}

enum Drag {
    Thumb { from: f32, offset: f32 },
    Grip(Grip),
}

pub struct ScrollBar {
    axis: Axis,
    zoom_grips: bool,
    content: f32,
    visible: f32,
    offset: f32,
    drag: Option<Drag>,
    hover: Grip,
}

impl ScrollBar {
    pub fn new(axis: Axis) -> Self {
        Self {
            axis,
            zoom_grips: false,
            content: 0.0,
            visible: 0.0,
            offset: 0.0,
            drag: None,
            hover: Grip::None,
        }
    }

    /// Thumb ends that zoom (horizontal bars only).
    pub fn with_zoom_grips(mut self) -> Self {
        self.zoom_grips = true;
        self
    }

    pub fn with_metrics(mut self, content: f32, visible: f32, offset: f32) -> Self {
        (self.content, self.visible, self.offset) = (content, visible, offset);
        self
    }

    pub fn axis(&self) -> Axis {
        self.axis
    }

    /// The content's length, how much of it is visible, and where the visible part starts.
    pub fn set_metrics(&mut self, ctx: &mut WidgetCtx, content: f32, visible: f32, offset: f32) {
        if (content, visible, offset) != (self.content, self.visible, self.offset) {
            (self.content, self.visible, self.offset) = (content, visible, offset);
            ctx.request_paint();
            ctx.request_access();
        }
    }

    fn along(&self, p: Point) -> f32 {
        match self.axis {
            Axis::Horizontal => p.x,
            Axis::Vertical => p.y,
        }
    }

    fn length(&self, size: Size) -> f32 {
        match self.axis {
            Axis::Horizontal => size.w,
            Axis::Vertical => size.h,
        }
    }

    /// Where the thumb is, in the bar's coordinates; `None` when there is nothing to scroll.
    pub fn thumb_area(&self, size: Size) -> Option<Rect> {
        let len = self.length(size);
        if self.content <= 0.0 || self.visible >= self.content || len <= 0.0 {
            return None;
        }
        let x0 = (self.offset / self.content * len).round();
        let x1 = ((self.offset + self.visible) / self.content * len).round();
        let w = (x1 - x0).max(MIN_THUMB.min(len));
        let x0 = x0.min(len - w);
        Some(match self.axis {
            Axis::Horizontal => Rect::new(x0, 0.0, w, size.h),
            Axis::Vertical => Rect::new(0.0, x0, size.w, w),
        })
    }

    /// Which end of the thumb, if any, a point would grab.
    pub fn grip_at(&self, size: Size, p: Point) -> Grip {
        if !self.zoom_grips || self.axis != Axis::Horizontal {
            return Grip::None;
        }
        let Some(t) = self.thumb_area(size) else {
            return Grip::None;
        };
        // Below three grips there is no middle left to scroll with.
        if t.w < GRIP * 3.0 {
            return Grip::None;
        }
        if p.x >= t.x && p.x < t.x + GRIP {
            Grip::Start
        } else if p.x <= t.right() && p.x > t.right() - GRIP {
            Grip::End
        } else {
            Grip::None
        }
    }

    fn range(&self) -> f32 {
        (self.content - self.visible).max(0.0)
    }

    fn scroll_to(&mut self, ctx: &mut EventCtx, offset: f32) {
        let offset = offset.clamp(0.0, self.range());
        if offset != self.offset {
            ctx.submit(ScrollBarAction::Scrolled(offset));
        }
    }
}

impl Widget for ScrollBar {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if ctx.phase() != Phase::Target {
            return;
        }
        let size = ctx.size();
        let p = ctx.local(e.pos);
        match e.kind {
            PointerKind::Down(PointerButton::Primary) => {
                ctx.set_handled();
                let grip = self.grip_at(size, p);
                if grip != Grip::None {
                    self.drag = Some(Drag::Grip(grip));
                    ctx.capture_pointer();
                } else if let Some(t) = self.thumb_area(size) {
                    if t.contains(p) {
                        self.drag = Some(Drag::Thumb {
                            from: self.along(p),
                            offset: self.offset,
                        });
                        ctx.capture_pointer();
                    } else {
                        // A click on the track pages towards it.
                        let before = self.along(p) < self.along(t.origin());
                        let page = if before { -self.visible } else { self.visible };
                        self.scroll_to(ctx, self.offset + page);
                    }
                }
                ctx.request_paint();
            }
            PointerKind::Move => {
                match self.drag {
                    Some(Drag::Thumb { from, offset }) => {
                        let len = self.length(size).max(1.0);
                        self.scroll_to(ctx, offset + (self.along(p) - from) * self.content / len);
                    }
                    Some(Drag::Grip(grip)) => {
                        let Some(t) = self.thumb_area(size) else {
                            return;
                        };
                        // The thumb's width if the dragged edge were under the pointer: narrower
                        // shows less, which is zooming in, so the factor is the ratio of widths.
                        let wanted = if grip == Grip::End {
                            p.x - t.x
                        } else {
                            t.right() - p.x
                        };
                        if wanted <= 0.0 {
                            return;
                        }
                        let factor = f64::from(t.w) / f64::from(wanted.max(4.0));
                        let eased = factor.clamp(0.75, 1.35);
                        if (eased - 1.0).abs() >= 1.0e-4 {
                            ctx.submit(ScrollBarAction::Zoom {
                                factor: eased,
                                anchor_start: grip == Grip::End,
                            });
                        }
                    }
                    None => {
                        let hover = self.grip_at(size, p);
                        if hover != self.hover {
                            self.hover = hover;
                            ctx.request_paint();
                        }
                    }
                }
                let resize = self.hover != Grip::None || matches!(self.drag, Some(Drag::Grip(_)));
                ctx.set_cursor(resize.then_some(CursorIcon::EwResize));
            }
            PointerKind::Up(PointerButton::Primary) => {
                self.drag = None;
                ctx.request_paint();
            }
            _ => {}
        }
    }

    fn on_hover(&mut self, ctx: &mut EventCtx, hovered: bool) {
        if !hovered {
            self.hover = Grip::None;
        }
        ctx.request_paint();
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let size = ctx.size();
        let state = WidgetState {
            pressed: self.drag.is_some(),
            ..ctx.state()
        };
        ctx.fill(ctx.bounds(), ctx.colour(tokens::SCROLL_TRACK, state));
        // Always the same primitives, so a moving thumb rewrites in place.
        let thumb = self.thumb_area(size).unwrap_or(Rect::ZERO);
        let inner = thumb.inset(2.0);
        let radius = inner.w.min(inner.h) / 2.0;
        ctx.rounded(inner, radius, ctx.colour(tokens::SCROLL_THUMB, state));
        let grips = self.zoom_grips && self.axis == Axis::Horizontal && thumb.w >= GRIP * 3.0;
        for (end, x) in [
            (Grip::Start, thumb.x + 4.0),
            (Grip::Start, thumb.x + 6.0),
            (Grip::End, thumb.right() - 5.0),
            (Grip::End, thumb.right() - 7.0),
        ] {
            let lit = self.hover == end || matches!(self.drag, Some(Drag::Grip(g)) if g == end);
            let s = WidgetState {
                hovered: lit,
                ..WidgetState::default()
            };
            let colour = if grips {
                ctx.colour(tokens::SCROLL_GRIP, s)
            } else {
                crate::display::Colour::TRANSPARENT
            };
            ctx.fill(
                Rect::new(x, thumb.y + 3.0, 1.0, (thumb.h - 6.0).max(0.0)),
                colour,
            );
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::ScrollBar
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_numeric_value(f64::from(self.offset));
        node.set_min_numeric_value(0.0);
        node.set_max_numeric_value(f64::from(self.range()));
    }
}
