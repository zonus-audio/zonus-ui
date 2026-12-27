//! A bar's grip: what a toolbar in the dock is picked up by, as a panel is by its tab. A header
//! would cost more height than the bar's buttons, so a bar has this instead; without it a toolbar
//! would be the one panel that could not be moved.

use crate::ctx::{EventCtx, PaintCtx};
use crate::dock::DockDrag;
use crate::dock_header::TabGhost;
use crate::drag::{DRAG_DISTANCE, DragData, DragPreview, DropEffect};
use crate::event::{CursorIcon, Phase, PointerButton, PointerEvent, PointerKind};
use crate::geom::{Point, Rect, Size};
use crate::theme::{WidgetState, tokens};
use crate::widget::Widget;

pub(crate) struct BarGrip {
    pub panel: String,
    pub title: String,
    press: Option<Point>,
}

impl BarGrip {
    pub fn new(panel: String, title: String) -> Self {
        Self {
            panel,
            title,
            press: None,
        }
    }
}

impl Widget for BarGrip {
    fn tooltip(&self) -> Option<String> {
        Some(format!("Drag to move {}", self.title))
    }

    fn on_hover(&mut self, ctx: &mut EventCtx, hovered: bool) {
        ctx.set_cursor(hovered.then_some(CursorIcon::Grab));
        ctx.request_paint();
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if ctx.phase() != Phase::Target {
            return;
        }
        match e.kind {
            PointerKind::Down(PointerButton::Primary) => {
                self.press = Some(e.pos);
                ctx.capture_pointer();
                ctx.set_handled();
            }
            PointerKind::Move => {
                if let Some(from) = self.press
                    && from.distance(e.pos) >= DRAG_DISTANCE
                {
                    self.press = None;
                    let data = DragData::new(DockDrag {
                        panel: self.panel.clone(),
                    })
                    .allow(&[DropEffect::Move]);
                    let ghost = TabGhost(Size::new(120.0, ctx.size().h));
                    let offset = Point::ZERO.minus(ctx.local(from));
                    ctx.start_drag(data, Some(DragPreview::new(ghost).offset(offset)));
                }
            }
            PointerKind::Up(PointerButton::Primary) => {
                self.press = None;
                ctx.set_handled();
            }
            _ => {}
        }
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        // Two lines of dots along the middle: the usual sign of something that can be picked up.
        // Down a row's bar, across a standing one's top.
        let b = ctx.bounds();
        let s = WidgetState {
            hovered: ctx.is_hovered(),
            ..WidgetState::default()
        };
        let c = ctx.colour(tokens::DOCK_GRIP, s);
        let across = b.w > b.h;
        let long = if across { b.w } else { b.h };
        let n = ((long - 8.0) / 4.0).floor().max(1.0) as usize;
        let start = ((long - n as f32 * 4.0) / 2.0).round();
        for k in 0..n {
            let along = start + k as f32 * 4.0 + 1.0;
            for side in [3.0, 6.0] {
                let r = if across {
                    Rect::new(along, side, 2.0, 2.0)
                } else {
                    Rect::new(side, along, 2.0, 2.0)
                };
                ctx.rounded(r, 1.0, c);
            }
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Splitter
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label(format!("Move {}", self.title));
    }
}
