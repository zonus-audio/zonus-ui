//! A menu taller than its room scrolls (the user, 2026-10-24: a menu taller than the screen was
//! cut). It moves a whole row at a time, so no row is ever cut, between an arrow strip at its top
//! and one at its bottom: by the wheel, by the keyboard (the highlighted row is kept in view), and
//! by resting the pointer on a strip, as a macOS menu does. Rows out of view are hidden: neither
//! drawn nor hit, but still read by assistive technologies.

use std::time::Duration;

use super::MenuPopup;
use crate::ctx::{EventCtx, LayoutCtx, PaintCtx, WidgetCtx};
use crate::event::{Phase, PointerEvent, PointerKind, ScrollDelta};
use crate::geom::{Point, Rect, Size};
use crate::text::TextLayout;
use crate::theme::{WidgetState, tokens};
use crate::timer::TimerId;

/// An arrow strip's height.
const ARROW: f32 = 16.0;
/// How often a strip under the pointer moves the menu by a row.
const STEP: Duration = Duration::from_millis(60);

#[derive(Default)]
pub(super) struct Scroll {
    /// The rows do not fit: the menu scrolls.
    active: bool,
    /// The first row in view.
    first: usize,
    /// More rows below the last in view.
    more_below: bool,
    /// The row to bring into view at the next layout (the highlighted one).
    pub want: Option<usize>,
    /// The strip under the pointer: -1 the top one, 1 the bottom one.
    dir: i32,
    timer: Option<TimerId>,
    /// A trackpad's pixels not yet a whole row.
    pixels: f32,
    /// The strips' arrows, up and down, each as it shows with more rows that way and without.
    arrows: Option<[TextLayout; 4]>,
    /// The number of rows the last layout placed, and the room they had.
    heights: Vec<f32>,
    room: f32,
}

impl Scroll {
    /// The theme changed: the arrows carry the old one's ink, and the next layout builds them anew.
    pub(super) fn drop_arrows(&mut self) {
        self.arrows = None;
    }
}

/// The first row that shows row `last` as the last one in `room`.
fn first_ending_at(heights: &[f32], last: usize, room: f32) -> usize {
    let mut used = 0.0;
    let mut first = last + 1;
    while first > 0 && used + heights[first - 1] <= room + 0.5 {
        first -= 1;
        used += heights[first];
    }
    first.min(last)
}

impl MenuPopup {
    /// Places the rows: all of them when they fit, else those from the first in view that fit
    /// between the arrow strips, the others hidden.
    pub(super) fn place_rows(
        &mut self,
        ctx: &mut LayoutCtx,
        size: Size,
        pad: f32,
        heights: &[f32],
    ) {
        let total: f32 = heights.iter().sum();
        let w = size.w - 2.0 * pad;
        let s = &mut self.scroll;
        s.active = total + 2.0 * pad > size.h + 0.5 && !heights.is_empty();
        let (top, bottom) = if s.active {
            (pad + ARROW, (size.h - pad - ARROW).max(pad + ARROW))
        } else {
            (pad, size.h - pad)
        };
        let room = bottom - top;
        if s.active {
            if let Some(i) = s.want.take().filter(|&i| i < heights.len()) {
                if i < s.first {
                    s.first = i;
                } else {
                    s.first = s.first.max(first_ending_at(heights, i, room));
                }
            }
            s.first = s
                .first
                .min(first_ending_at(heights, heights.len() - 1, room));
        } else {
            s.first = 0;
            s.want = None;
        }
        s.heights = heights.to_vec();
        s.room = room;
        let first = s.first;
        let mut y = top;
        let mut last = None;
        self.places.clear();
        for (i, &h) in heights.iter().enumerate() {
            let shown = i >= first && y + h <= bottom + 0.5;
            let row = self.rows[i];
            let r = if shown {
                let r = Rect::new(pad, y, w, h);
                y += h;
                last = Some(i);
                r
            } else {
                // No size: neither drawn nor hit; still the menu's item for assistive tools.
                Rect::new(pad, top, w, 0.0)
            };
            ctx.hide_child(row, !shown);
            ctx.hide_child_from_access(row, false);
            ctx.place_child(row, r);
            self.places.push(r);
        }
        self.scroll.more_below = last.is_some_and(|l| l + 1 < heights.len());
        if self.scroll.active && self.scroll.arrows.is_none() {
            let style = |disabled: bool| {
                let s = WidgetState {
                    disabled,
                    ..WidgetState::default()
                };
                let mut t = ctx.theme().text(tokens::MENU_TEXT, s);
                // The bundled font has the large triangles; drawn small, they read as arrows.
                t.size *= 0.6;
                t
            };
            let (on, off) = (style(false), style(true));
            self.scroll.arrows = Some([
                ctx.text_layout("\u{25b2}", &on, None),
                ctx.text_layout("\u{25b2}", &off, None),
                ctx.text_layout("\u{25bc}", &on, None),
                ctx.text_layout("\u{25bc}", &off, None),
            ]);
        }
    }

    /// The arrow strips, while the menu scrolls; an end with nothing more is dimmed.
    pub(super) fn paint_arrows(&self, ctx: &mut PaintCtx) {
        let Some([up, up_off, down, down_off]) =
            self.scroll.arrows.as_ref().filter(|_| self.scroll.active)
        else {
            return;
        };
        let pad = ctx
            .theme()
            .metric(tokens::MENU_PADDING, WidgetState::default());
        let size = ctx.size();
        let up = if self.scroll.first > 0 { up } else { up_off };
        let down = if self.scroll.more_below {
            down
        } else {
            down_off
        };
        for (glyph, y) in [(up, pad), (down, size.h - pad - ARROW)] {
            let at = Point::new(
                ((size.w - glyph.width()) / 2.0).round(),
                (y + (ARROW - glyph.height()) / 2.0).round(),
            );
            ctx.text(glyph, at);
        }
    }

    /// Moves the rows by `rows` (down when positive), within the ends. Whether they moved.
    fn scroll_by(&mut self, ctx: &mut WidgetCtx, rows: i32) -> bool {
        let s = &mut self.scroll;
        if !s.active || rows == 0 || s.heights.is_empty() {
            return false;
        }
        let max = first_ending_at(&s.heights, s.heights.len() - 1, s.room) as i64;
        let to = (s.first as i64 + i64::from(rows)).clamp(0, max) as usize;
        if to == s.first {
            return false;
        }
        s.first = to;
        ctx.request_layout();
        ctx.request_paint();
        true
    }

    /// The wheel moves the rows; resting on a strip starts moving them, and leaving it stops them.
    pub(super) fn scroll_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if !self.scroll.active {
            return;
        }
        match e.kind {
            PointerKind::Wheel { .. } if ctx.phase() == Phase::Capture => {}
            PointerKind::Wheel { delta, .. } => {
                let rows = match delta {
                    ScrollDelta::Lines(_, y) => -y.round() as i32,
                    ScrollDelta::Pixels(_, y) => {
                        let row = ctx.theme().metric(tokens::MENU_ROW, WidgetState::default());
                        self.scroll.pixels -= y;
                        let n = (self.scroll.pixels / row.max(1.0)).trunc();
                        self.scroll.pixels -= n * row;
                        n as i32
                    }
                };
                self.scroll_by(ctx, rows);
                ctx.set_handled();
            }
            // On the way down to a row, which takes the move and stops it there, and on a strip,
            // where the menu is the target: heard after a row, the menu kept scrolling under a
            // pointer back on its rows until it left the menu (the person, 2026-12-21).
            PointerKind::Move if ctx.phase() != Phase::Bubble => {
                let y = ctx.local(e.pos).y;
                let pad = ctx
                    .theme()
                    .metric(tokens::MENU_PADDING, WidgetState::default());
                let h = ctx.size().h;
                self.scroll.dir = if y < pad + ARROW {
                    -1
                } else if y > h - pad - ARROW {
                    1
                } else {
                    0
                };
                if self.scroll.dir != 0 && self.scroll.timer.is_none() {
                    self.scroll.timer = Some(ctx.start_timer(STEP));
                }
            }
            _ => {}
        }
    }

    /// A strip's step: a row, and the next step while the pointer stays on it.
    pub(super) fn scroll_timer(&mut self, ctx: &mut EventCtx, timer: TimerId) -> bool {
        if self.scroll.timer != Some(timer) {
            return false;
        }
        self.scroll.timer = None;
        let dir = self.scroll.dir;
        if dir != 0 && self.scroll_by(ctx, dir) {
            self.scroll.timer = Some(ctx.start_timer(STEP));
        }
        true
    }

    /// The pointer left the menu: the strips stop.
    pub(super) fn scroll_left(&mut self, ctx: &mut EventCtx) {
        self.scroll.dir = 0;
        if let Some(t) = self.scroll.timer.take() {
            ctx.cancel_timer(t);
        }
    }

    /// Row `i` is to be in view (the keyboard's highlight): laid out again if it is not.
    pub(super) fn keep_in_view(&mut self, ctx: &mut WidgetCtx, i: usize) {
        self.scroll.want = Some(i);
        let shown = self.places.get(i).is_some_and(|r| r.h > 0.0);
        if self.scroll.active && !shown {
            ctx.request_layout();
        }
    }
}
