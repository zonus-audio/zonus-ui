//! Drag and drop in the gallery: the lanes' clips. A clip dragged moves to the lane and place it
//! is dropped on (⌥ or Ctrl copies it); a lane shows where it would land; the second window's bin
//! deletes what is dropped on it, across windows. The clips live in a small model the gallery
//! owns, as the arrangement's will live in the app's: the widgets only show and report.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use zonus_ui::{
    Border, DRAG_DISTANCE, DragData, DragOver, DragPreview, DropEffect, EventCtx, MeasureCtx,
    PaintCtx, Placement, Point, PointerButton, PointerEvent, PointerKind, Rect, Size, Widget,
    WidgetState, taffy,
};

use crate::theme as t;

/// A clip on a lane, as fractions of the lane's width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clip {
    pub start: f32,
    pub len: f32,
}

/// Every lane's clips, made on first use.
#[derive(Clone, Default)]
pub struct Model(Rc<RefCell<HashMap<usize, Vec<Clip>>>>);

impl Model {
    pub fn clips(&self, lane: usize) -> Vec<Clip> {
        self.0
            .borrow_mut()
            .entry(lane)
            .or_insert_with(|| {
                (0..8)
                    .map(|k| Clip {
                        start: k as f32 * 0.12 + (lane % 3) as f32 * 0.03,
                        len: 0.08,
                    })
                    .collect()
            })
            .clone()
    }

    fn edit(&self, lane: usize, f: impl FnOnce(&mut Vec<Clip>)) {
        self.clips(lane);
        if let Some(c) = self.0.borrow_mut().get_mut(&lane) {
            f(c);
        }
    }
}

/// What a dragged clip carries.
#[derive(Debug, Clone, Copy)]
struct Dragged {
    lane: usize,
    index: usize,
    clip: Clip,
    /// Where in the clip it was grabbed, as a fraction of the lane's width.
    grab: f32,
}

/// One lane: a stripe with its clips. Clips drag; a right press opens the lane's menu.
pub struct Lane {
    pub index: usize,
    model: Model,
    menu: fn() -> zonus_ui::Menu,
    press: Option<(Point, usize)>,
    drop_at: Option<Clip>,
}

impl Lane {
    pub fn new(index: usize, model: Model, menu: fn() -> zonus_ui::Menu) -> Self {
        Self {
            index,
            model,
            menu,
            press: None,
            drop_at: None,
        }
    }

    fn clip_at(&self, x: f32, width: f32) -> Option<(usize, Clip)> {
        let f = x / width.max(1.0);
        self.model
            .clips(self.index)
            .into_iter()
            .enumerate()
            .find(|(_, c)| f >= c.start && f < c.start + c.len)
    }
}

impl Widget for Lane {
    /// The clips are drawn, not widgets of their own: to an assistive technology a lane is one row
    /// that says how many clips it holds.
    fn accessibility_role(&self) -> zonus_ui::accesskit::Role {
        zonus_ui::accesskit::Role::ListItem
    }

    fn accessibility(&self, node: &mut zonus_ui::accesskit::Node) {
        let n = self.model.clips(self.index).len();
        node.set_label(format!(
            "Track {} lane, {n} clip{}",
            self.index + 1,
            if n == 1 { "" } else { "s" }
        ));
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        let local = ctx.local(e.pos);
        let width = ctx.size().w;
        match e.kind {
            PointerKind::Down(PointerButton::Secondary) => {
                let anchor = Rect::new(local.x, local.y, 0.0, 0.0);
                ctx.show_menu((self.menu)(), anchor, Placement::At);
                ctx.set_handled();
            }
            PointerKind::Down(PointerButton::Primary) => {
                if let Some((i, _)) = self.clip_at(local.x, width) {
                    self.press = Some((e.pos, i));
                    ctx.capture_pointer();
                    ctx.set_handled();
                }
            }
            PointerKind::Move => {
                if let Some((from, index)) = self.press
                    && from.distance(e.pos) >= DRAG_DISTANCE
                {
                    self.press = None;
                    let clip = self.model.clips(self.index)[index];
                    let grab = ctx.local(from).x / width.max(1.0) - clip.start;
                    let dragged = Dragged {
                        lane: self.index,
                        index,
                        clip,
                        grab,
                    };
                    let data = DragData::new(dragged).allow(&[DropEffect::Move, DropEffect::Copy]);
                    // The preview sits where the clip was, under the pointer as it was grabbed.
                    let ghost = Ghost(Size::new(clip.len * width, ctx.size().h - 6.0));
                    let top_left = Point::new(clip.start * width, 3.0);
                    let offset = top_left.minus(ctx.local(from));
                    ctx.start_drag(data, Some(DragPreview::new(ghost).offset(offset)));
                }
            }
            PointerKind::Up(_) => self.press = None,
            PointerKind::Down(_) | PointerKind::Wheel { .. } => {}
        }
    }

    fn on_drag_over(&mut self, ctx: &mut EventCtx, over: &DragOver) -> DropEffect {
        let Some(d) = over.data.get::<Dragged>() else {
            return DropEffect::None;
        };
        let start = (over.pos.x / ctx.size().w.max(1.0) - d.grab).clamp(0.0, 1.0 - d.clip.len);
        let at = Clip {
            start,
            len: d.clip.len,
        };
        if self.drop_at != Some(at) {
            self.drop_at = Some(at);
            ctx.request_paint();
        }
        over.proposed
    }

    fn on_drag_leave(&mut self, ctx: &mut EventCtx) {
        self.drop_at = None;
        ctx.request_paint();
    }

    fn on_drop(
        &mut self,
        ctx: &mut EventCtx,
        data: &DragData,
        _: Point,
        effect: DropEffect,
    ) -> bool {
        let (Some(d), Some(at)) = (data.get::<Dragged>(), self.drop_at.take()) else {
            return false;
        };
        if effect == DropEffect::Move {
            self.model.edit(d.lane, |c| {
                if d.index < c.len() {
                    c.remove(d.index);
                }
            });
        }
        self.model.edit(self.index, |c| c.push(at));
        println!(
            "clip of lane {} {} to lane {}",
            d.lane + 1,
            if effect == DropEffect::Copy {
                "copied"
            } else {
                "moved"
            },
            self.index + 1
        );
        ctx.request_paint();
        // Its name counts the clips.
        ctx.request_access();
        true
    }

    fn on_drag_end(&mut self, ctx: &mut EventCtx, _: DropEffect) {
        // The clip may have left this lane.
        ctx.request_paint();
        ctx.request_access();
    }

    fn tooltip(&self) -> Option<String> {
        Some(format!(
            "Lane {}: drag a clip (with ⌥ or Ctrl to copy), right-click for the menu",
            self.index + 1
        ))
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let size = ctx.size();
        let stripe = if self.index.is_multiple_of(2) {
            t::LANE
        } else {
            t::LANE_ALT
        };
        let s = WidgetState::default();
        let c = ctx.colour(stripe, s);
        ctx.fill(ctx.bounds(), c);
        let clip = ctx.colour(t::CLIP, s);
        let rect = |c: Clip| Rect::new(c.start * size.w, 3.0, c.len * size.w, size.h - 6.0);
        for c in self.model.clips(self.index) {
            ctx.rounded(rect(c), 3.0, clip);
        }
        if let Some(at) = self.drop_at {
            let border = Border {
                width: 2.0,
                colour: ctx.colour(t::CLIP_DROP, s),
            };
            ctx.stroke(rect(at), 3.0, border);
        }
    }
}

/// What follows the pointer while a clip is dragged.
struct Ghost(Size);

impl Widget for Ghost {
    fn measure(
        &mut self,
        _: &mut MeasureCtx,
        _: taffy::Size<Option<f32>>,
        _: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        self.0
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let s = WidgetState::default();
        let border = Border {
            width: 1.0,
            colour: ctx.colour(t::CLIP_DROP, s).with_alpha(0xc0),
        };
        let fill = ctx.colour(t::CLIP, s).with_alpha(0xa0);
        ctx.bordered(ctx.bounds(), 3.0, fill, border);
    }
}

/// The second window's bin: clips dropped on it are deleted.
pub struct Bin {
    model: Model,
    over: bool,
}

impl Bin {
    pub fn new(model: Model) -> Self {
        Self { model, over: false }
    }
}

impl Widget for Bin {
    fn on_drag_over(&mut self, ctx: &mut EventCtx, over: &DragOver) -> DropEffect {
        if over.data.get::<Dragged>().is_none() {
            return DropEffect::None;
        }
        if !self.over {
            self.over = true;
            ctx.request_paint();
        }
        DropEffect::Move
    }

    fn on_drag_leave(&mut self, ctx: &mut EventCtx) {
        self.over = false;
        ctx.request_paint();
    }

    fn on_drop(&mut self, ctx: &mut EventCtx, data: &DragData, _: Point, _: DropEffect) -> bool {
        self.over = false;
        ctx.request_paint();
        let Some(d) = data.get::<Dragged>() else {
            return false;
        };
        self.model.edit(d.lane, |c| {
            if d.index < c.len() {
                c.remove(d.index);
            }
        });
        println!("bin deleted a clip of lane {}", d.lane + 1);
        true
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let s = WidgetState {
            hovered: self.over,
            ..WidgetState::default()
        };
        let border = Border {
            width: 2.0,
            colour: ctx.colour(t::BIN_EDGE, s),
        };
        let bg = ctx.colour(t::BIN, s);
        ctx.bordered(ctx.bounds(), 6.0, bg, border);
    }
}
