//! `ScrollView`: shows part of a bigger child, its first, and scrolls it.
//!
//! - **Scrolling moves, it does not repaint.** The content is placed at the negative offset; the
//!   geometry pass moves it and its descendants, and only the bars repaint.
//! - **Wheels and trackpads.** A mouse wheel scrolls `scroll.line` per notch, a trackpad (or a
//!   high-resolution wheel) by its pixels, the OS's momentum included; Shift turns a vertical wheel
//!   sideways. A view that cannot move further in that direction does not take the event, so it
//!   goes on to the scroll view around it.
//! - **Bars only where needed**, each taking `scroll.size` from the visible area. One bar can call
//!   for the other: a vertical bar narrows the view, which may then need a horizontal one.
//! - **Synced views** (`synced`) share one offset along an axis, and one range: the largest of
//!   theirs. A view with a bar sees less and has the larger range; without the shared range the
//!   others could not follow it to its end, and their content would slide apart. This is the
//!   arrangement's lanes and the track headers beside them.
//! - **Keys.** PageUp/PageDown, Home/End and the arrows scroll when nothing inside the view takes
//!   them. A scroll view accepts the focus, as a browser's scrollable region does.
//! - **Zoom.** `with_zoom_grips` gives the horizontal bar the zoom grips of `ScrollBar`; the view
//!   passes the `ScrollBarAction::Zoom` on to the app, which owns what zooming means.

use std::collections::HashMap;

use crate::ctx::{Action, EventCtx, LayoutCtx, WidgetCtx};
use crate::event::{Phase, PointerEvent, PointerKind, ScrollDelta};
use crate::geom::{Point, Rect, Size};
use crate::keys::{Key, KeyEvent, NamedKey};
use crate::scroll_bar::{Axis, ScrollBar, ScrollBarAction};
use crate::theme::tokens;
use crate::widget::{Widget, WidgetId};

/// What a scroll view reports: its new offset, after the user scrolled it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScrollAction {
    Scrolled(Point),
}

/// One group of synced views along one axis.
#[derive(Default)]
pub(crate) struct ScrollGroup {
    offset: f32,
    ranges: HashMap<WidgetId, f32>,
}

pub(crate) type ScrollGroups = HashMap<(&'static str, Axis), ScrollGroup>;

pub struct ScrollView {
    offset: Point,
    /// What can be scrolled along each axis: content minus visible size.
    range: Point,
    /// The visible part of the content, after the bars took theirs.
    visible: Size,
    zoom_grips: bool,
    sync: [Option<&'static str>; 2],
    /// Axes whose bar is never shown (`without_bar`).
    no_bar: [bool; 2],
    bars: Option<Bars>,
}

/// The view's own children after the content.
#[derive(Clone, Copy)]
struct Bars {
    h: WidgetId,
    v: WidgetId,
    /// Fills the square where the two bars meet, which the content would show through.
    corner: WidgetId,
}

struct Corner;

impl Widget for Corner {
    fn paint(&mut self, ctx: &mut crate::ctx::PaintCtx) {
        let c = ctx.colour(tokens::SCROLL_TRACK, ctx.state());
        ctx.fill(ctx.bounds(), c);
    }
}

impl Default for ScrollView {
    fn default() -> Self {
        Self::new()
    }
}

fn axis_index(axis: Axis) -> usize {
    match axis {
        Axis::Horizontal => 0,
        Axis::Vertical => 1,
    }
}

fn along(p: Point, axis: Axis) -> f32 {
    match axis {
        Axis::Horizontal => p.x,
        Axis::Vertical => p.y,
    }
}

fn set_along(p: &mut Point, axis: Axis, v: f32) {
    match axis {
        Axis::Horizontal => p.x = v,
        Axis::Vertical => p.y = v,
    }
}

const AXES: [Axis; 2] = [Axis::Horizontal, Axis::Vertical];

impl ScrollView {
    pub fn new() -> Self {
        Self {
            offset: Point::ZERO,
            range: Point::ZERO,
            visible: Size::ZERO,
            zoom_grips: false,
            sync: [None, None],
            no_bar: [false, false],
            bars: None,
        }
    }

    /// The horizontal bar's thumb ends zoom (`ScrollBar::with_zoom_grips`).
    pub fn with_zoom_grips(mut self) -> Self {
        self.zoom_grips = true;
        self
    }

    /// Scrolls along `axis` together with every other view synced under the same `group`.
    pub fn synced(mut self, group: &'static str, axis: Axis) -> Self {
        self.sync[axis_index(axis)] = Some(group);
        self
    }

    /// Never shows the bar along `axis`; the view still scrolls along it (by wheel, by keys, or
    /// with a synced view that has the bar: the arrangement's track headers).
    pub fn without_bar(mut self, axis: Axis) -> Self {
        self.no_bar[axis_index(axis)] = true;
        self
    }

    /// Where the visible part of the content starts.
    pub fn offset(&self) -> Point {
        self.offset
    }

    /// The visible part of the content, the bars excluded.
    pub fn visible_size(&self) -> Size {
        self.visible
    }

    /// The range along `axis`: this view's own, or its group's when synced.
    fn range_along(&self, ctx: &WidgetCtx, axis: Axis) -> f32 {
        let own = along(self.range, axis);
        match self.sync[axis_index(axis)] {
            Some(name) => ctx
                .shared
                .scroll_groups
                .get(&(name, axis))
                .map_or(own, |g| {
                    g.ranges
                        .iter()
                        .filter(|(id, _)| ctx.tree.contains(**id))
                        .map(|(_, r)| *r)
                        .fold(own, f32::max)
                }),
            None => own,
        }
    }

    /// Moves to `to` (clamped), lays the content out at the new offset, and reports it: what the
    /// user's scrolling does. Whether it moved.
    fn scroll_to(&mut self, ctx: &mut EventCtx, to: Point) -> bool {
        let mut next = self.offset;
        for axis in AXES {
            let range = self.range_along(ctx, axis);
            set_along(
                &mut next,
                axis,
                along(to, axis).clamp(0.0, range.max(0.0)).round(),
            );
        }
        if next == self.offset {
            return false;
        }
        self.apply(ctx, next);
        ctx.submit(ScrollAction::Scrolled(next));
        true
    }

    /// Scrolls to `to`, as the app asks (after a zoom, say): clamped by the next layout, which
    /// knows the content's new size, and not reported back.
    pub fn set_offset(&mut self, ctx: &mut WidgetCtx, to: Point) {
        let to = Point::new(to.x.max(0.0).round(), to.y.max(0.0).round());
        if to != self.offset {
            self.apply(ctx, to);
        }
    }

    /// Takes `next` as the offset, the synced views' too, and lays them out at it.
    fn apply(&mut self, ctx: &mut WidgetCtx, next: Point) {
        self.offset = next;
        for axis in AXES {
            let Some(name) = self.sync[axis_index(axis)] else {
                continue;
            };
            let Some(group) = ctx.shared.scroll_groups.get_mut(&(name, axis)) else {
                continue;
            };
            group.offset = along(next, axis);
            let members: Vec<WidgetId> = group.ranges.keys().copied().collect();
            for m in members {
                ctx.tree.mark(m, crate::tree::Need::Layout);
            }
        }
        ctx.request_arrange();
        ctx.request_access();
    }

    fn line(&self, ctx: &WidgetCtx) -> f32 {
        let l = ctx.theme().metric(tokens::SCROLL_LINE, Default::default());
        if l > 0.0 { l } else { 40.0 }
    }
}

impl Widget for ScrollView {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if ctx.phase() == Phase::Capture {
            return;
        }
        let PointerKind::Wheel { delta, .. } = e.kind else {
            return;
        };
        let (mut dx, mut dy) = match delta {
            ScrollDelta::Lines(x, y) => {
                let line = self.line(ctx);
                (x * line, y * line)
            }
            ScrollDelta::Pixels(x, y) => (x, y),
        };
        if e.modifiers.shift && dx == 0.0 {
            (dx, dy) = (dy, 0.0);
        }
        // A wheel turned down (negative) shows what is further down: the offset grows.
        let to = Point::new(self.offset.x - dx, self.offset.y - dy);
        if self.scroll_to(ctx, to) {
            ctx.set_handled();
        }
    }

    fn on_key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) {
        if ctx.phase() == Phase::Capture || !e.is_press() {
            return;
        }
        let (line, page) = (self.line(ctx), self.visible.h);
        let o = self.offset;
        let to = match &e.key {
            Key::Named(NamedKey::PageDown) => Point::new(o.x, o.y + page),
            Key::Named(NamedKey::PageUp) => Point::new(o.x, o.y - page),
            Key::Named(NamedKey::Home) => Point::new(o.x, 0.0),
            Key::Named(NamedKey::End) => Point::new(o.x, f32::MAX),
            Key::Named(NamedKey::ArrowDown) => Point::new(o.x, o.y + line),
            Key::Named(NamedKey::ArrowUp) => Point::new(o.x, o.y - line),
            Key::Named(NamedKey::ArrowRight) => Point::new(o.x + line, o.y),
            Key::Named(NamedKey::ArrowLeft) => Point::new(o.x - line, o.y),
            _ => return,
        };
        if self.scroll_to(ctx, to) {
            ctx.set_handled();
        }
    }

    fn on_child_action(&mut self, ctx: &mut EventCtx, action: &Action) -> bool {
        let Some(bars) = self.bars else { return false };
        match action.get::<ScrollBarAction>() {
            Some(ScrollBarAction::Scrolled(to)) if action.source == bars.h => {
                self.scroll_to(ctx, Point::new(*to, self.offset.y));
                true
            }
            Some(ScrollBarAction::Scrolled(to)) if action.source == bars.v => {
                self.scroll_to(ctx, Point::new(self.offset.x, *to));
                true
            }
            // A zoom is the app's.
            _ => false,
        }
    }

    fn accepts_focus(&self) -> bool {
        true
    }

    fn clips_children(&self) -> bool {
        true
    }

    fn sizes_from_children(&self) -> bool {
        true
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        let Some(&content) = ctx.children().first() else {
            return;
        };
        let bars = match self.bars {
            Some(b) => b,
            None => {
                let mut h = ScrollBar::new(Axis::Horizontal);
                if self.zoom_grips {
                    h = h.with_zoom_grips();
                }
                let b = Bars {
                    h: ctx.add_child(h),
                    v: ctx.add_child(ScrollBar::new(Axis::Vertical)),
                    corner: ctx.add_child(Corner),
                };
                self.bars = Some(b);
                b
            }
        };
        let max = taffy::AvailableSpace::MaxContent;
        let wanted = ctx.measure_child(
            content,
            taffy::Size {
                width: max,
                height: max,
            },
        );
        let thick = ctx.theme().metric(tokens::SCROLL_SIZE, Default::default());

        // A bar narrows the view, which can call for the other bar.
        let (mut need_h, mut need_v) = (false, false);
        for _ in 0..2 {
            let w = size.w - if need_v { thick } else { 0.0 };
            let h = size.h - if need_h { thick } else { 0.0 };
            need_h = wanted.w > w && !self.no_bar[0];
            need_v = wanted.h > h && !self.no_bar[1];
        }
        let visible = Size::new(
            (size.w - if need_v { thick } else { 0.0 }).max(0.0),
            (size.h - if need_h { thick } else { 0.0 }).max(0.0),
        );
        let content_size = Size::new(wanted.w.max(visible.w), wanted.h.max(visible.h));
        self.visible = visible;
        self.range = Point::new(content_size.w - visible.w, content_size.h - visible.h);

        let id = ctx.id();
        for axis in AXES {
            let Some(name) = self.sync[axis_index(axis)] else {
                continue;
            };
            let group = ctx.shared.scroll_groups.entry((name, axis)).or_default();
            group.ranges.insert(id, along(self.range, axis));
            let shared = group.offset;
            set_along(&mut self.offset, axis, shared);
        }
        let mut clamped = self.offset;
        for axis in AXES {
            let range = self.range_along(ctx, axis).max(0.0);
            set_along(&mut clamped, axis, along(self.offset, axis).min(range));
        }
        self.offset = clamped;

        let o = self.offset;
        ctx.show_child_area(content, Rect::new(o.x, o.y, visible.w, visible.h));
        ctx.place_child(
            content,
            Rect::new(-o.x, -o.y, content_size.w, content_size.h),
        );
        let h_area = if need_h {
            Rect::new(0.0, visible.h, visible.w, thick)
        } else {
            Rect::ZERO
        };
        let v_area = if need_v {
            Rect::new(visible.w, 0.0, thick, visible.h)
        } else {
            Rect::ZERO
        };
        let metrics = [
            (bars.h, content_size.w.max(o.x + visible.w), visible.w, o.x),
            (bars.v, content_size.h.max(o.y + visible.h), visible.h, o.y),
        ];
        for (bar, total, seen, at) in metrics {
            crate::passes::with::<ScrollBar, _>(&mut ctx.base, bar, |b, c| {
                b.set_metrics(c, total, seen, at)
            });
        }
        ctx.place_child(bars.h, h_area);
        ctx.place_child(bars.v, v_area);
        let corner = if need_h && need_v {
            Rect::new(visible.w, visible.h, thick, thick)
        } else {
            Rect::ZERO
        };
        ctx.place_child(bars.corner, corner);
        // Anything else is placed over the visible area.
        for extra in ctx
            .children()
            .into_iter()
            .skip(1)
            .filter(|c| ![bars.h, bars.v, bars.corner].contains(c))
        {
            ctx.place_child(extra, Rect::from_origin_size(Point::ZERO, visible));
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::ScrollView
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_scroll_x(f64::from(self.offset.x));
        node.set_scroll_x_min(0.0);
        node.set_scroll_x_max(f64::from(self.range.x));
        node.set_scroll_y(f64::from(self.offset.y));
        node.set_scroll_y_min(0.0);
        node.set_scroll_y_max(f64::from(self.range.y));
    }
}
