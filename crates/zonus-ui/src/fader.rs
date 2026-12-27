//! `paint_fader`: a mixing console's channel fader, for a view that paints its strips itself and
//! does its own gesture (zonus' mixer). It is not `Slider::vertical`: its cap is a console cap
//! with grip lines and an index line, the scale runs left of the cap with numbers, the default's
//! mark (0 dB) is emphasised and flanked right of the cap, and a second value can be marked across
//! the cap with the groove tinted between (what a VCA makes of the level). Its geometry: the
//! travel stops a thumb's radius short of each end, the groove sits right of centre, the cap is
//! a third of the width.
//!
//! In the theme's `fader.*` tokens (`paint_fader`), or in colours of the caller's
//! (`paint_fader_in`, the app's analog mixer skins). The fill and the lit default are the knob's
//! lit ring, as a slider's fill is, so a fader beside a knob reads as one control family.
//! `fader_layout` gives its parts, `fader_y` a proportion's height and `fader_proportion_at` reads
//! a pointer back.

use crate::ctx::PaintCtx;
use crate::display::{Border, Colour};
use crate::geom::Rect;
use crate::text::TextLayout;
use crate::theme::{WidgetState, tokens};

/// The cap's height.
const CAP_H: f32 = 14.0;
/// The groove's width.
const GROOVE_W: f32 = 4.0;
/// The V4 thumb radius's ceiling: the travel stops this far (or half the width) short of each end.
const INDENT: f32 = 12.0;

/// One mark of a fader's scale: where, and its number, laid out by the caller (a paint cannot lay
/// text out; the layout carries its colour).
#[derive(Clone, Copy)]
pub struct FaderMark<'a> {
    /// On the travel, 0 (the bottom) to 1 (the top).
    pub proportion: f32,
    /// Right-aligned left of the mark, centred on it.
    pub label: Option<&'a TextLayout>,
}

/// What `paint_fader` draws besides the groove and the cap.
#[derive(Clone, Copy, Default)]
pub struct FaderLook<'a> {
    /// The scale, left of the cap.
    pub scale: &'a [FaderMark<'a>],
    /// The default's proportion (0 dB): its mark is wider and flanked right of the cap too, lit
    /// while the value is on it and dimmed off it, as a knob's default dot is. A scale mark at the
    /// same proportion is drawn as the default's.
    pub default: Option<f32>,
    /// A second value (the level a VCA makes of the fader's): a mark across the cap, and the
    /// groove tinted from the cap to it.
    pub second: Option<f32>,
    /// The groove lit from the bottom to the value, as a slider's (to `second` when there is
    /// one: the level heard, the rest tinted).
    pub fill: bool,
}

/// What `paint_fader_in` colours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaderColours {
    pub groove: Colour,
    pub groove_edge: Colour,
    /// The groove to the value, and the default's mark while the value is on it.
    pub fill: Colour,
    pub tick: Colour,
    /// The default's mark while the value is off it.
    pub detent_off: Colour,
    pub cap: Colour,
    pub cap_edge: Colour,
    /// The cap's index line and the second value's mark (its tint at 45 %).
    pub index: Colour,
}

impl FaderColours {
    /// The theme's fader tokens.
    pub fn of(ctx: &PaintCtx, state: WidgetState) -> Self {
        Self {
            groove: ctx.colour(tokens::FADER_GROOVE, state),
            groove_edge: ctx.colour(tokens::FADER_GROOVE_EDGE, state),
            fill: ctx.colour(tokens::FADER_FILL, state),
            tick: ctx.colour(tokens::FADER_TICK, state),
            detent_off: ctx.colour(tokens::FADER_DETENT_OFF, state),
            cap: ctx.colour(tokens::FADER_CAP, state),
            cap_edge: ctx.colour(tokens::FADER_CAP_EDGE, state),
            index: ctx.colour(tokens::FADER_INDEX, state),
        }
    }
}

/// The second value's parts: the groove's tint from the cap to it, and its mark across the cap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaderSecond {
    pub tint: Rect,
    pub mark: Rect,
}

/// Where a fader's parts go in its rect.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaderLayout {
    /// Over the travel.
    pub groove: Rect,
    /// Centred on the value.
    pub cap: Rect,
    /// The scale's column ends here: a mark is the 3 px left of it, its number 5 px short of it.
    pub scale_right: f32,
    pub second: Option<FaderSecond>,
}

/// The travel's top and length in `rect`.
fn travel(rect: Rect) -> (f32, f32) {
    let indent = INDENT.min((rect.w / 2.0).floor());
    (rect.y + indent, (rect.h - 2.0 * indent).max(1.0))
}

/// The height of `proportion` (0 the bottom, 1 the top) on a fader in `rect`, clamped to the
/// travel.
pub fn fader_y(rect: Rect, proportion: f32) -> f32 {
    let (top, len) = travel(rect);
    top + (1.0 - proportion.clamp(0.0, 1.0)) * len
}

/// The proportion a pointer at height `y` points to on a fader in `rect`: `fader_y`'s inverse,
/// clamped to the travel.
pub fn fader_proportion_at(rect: Rect, y: f32) -> f32 {
    let (top, len) = travel(rect);
    (1.0 - (y - top) / len).clamp(0.0, 1.0)
}

/// The groove, the cap at `proportion` and `second`'s mark of a fader in `rect`.
pub fn fader_layout(rect: Rect, proportion: f32, second: Option<f32>) -> FaderLayout {
    // The groove sits right of centre: a wide scale on its left, and the cap hugs what is right
    // of it (a mixer's meter).
    let cx = rect.x + rect.w * 0.66;
    let (top, len) = travel(rect);
    let groove = Rect::new(cx - GROOVE_W / 2.0, top, GROOVE_W, len);
    let cap_w = (rect.w * 0.34).clamp(20.0, 30.0);
    let y = fader_y(rect, proportion);
    let cap = Rect::new(cx - cap_w / 2.0, y - CAP_H / 2.0, cap_w, CAP_H);
    let second = second.map(|s| {
        let my = fader_y(rect, s);
        FaderSecond {
            tint: Rect::new(cx - 1.0, my.min(y), 2.0, (my - y).abs()),
            mark: Rect::new(cap.x - 4.0, my - 1.5, cap_w + 8.0, 3.0),
        }
    });
    FaderLayout {
        groove,
        cap,
        scale_right: cx - cap_w / 2.0 - 2.0,
        second,
    }
}

/// Draws a fader in `rect` at `proportion` (0..1, up is more) in the theme's `fader.*` tokens:
/// the groove (lit to the value with `look.fill`), `look`'s scale and default, its second value,
/// and the cap. Nothing is drawn in a rect too short for the travel.
pub fn paint_fader(
    ctx: &mut PaintCtx,
    rect: Rect,
    proportion: f32,
    look: FaderLook,
    state: WidgetState,
) {
    let colours = FaderColours::of(ctx, state);
    paint_fader_in(ctx, rect, proportion, look, &colours);
}

/// A horizontal line `w` thick from x0 to x1 at y, square-ended.
fn hline(ctx: &mut PaintCtx, x0: f32, x1: f32, y: f32, w: f32, c: Colour) {
    ctx.fill(Rect::new(x0, y - w / 2.0, x1 - x0, w), c);
}

/// `paint_fader` in colours of the caller's (a mixer skin's).
pub fn paint_fader_in(
    ctx: &mut PaintCtx,
    rect: Rect,
    proportion: f32,
    look: FaderLook,
    c: &FaderColours,
) {
    if rect.h <= 2.0 * INDENT {
        return;
    }
    let proportion = proportion.clamp(0.0, 1.0);
    let l = fader_layout(rect, proportion, look.second);
    let g = l.groove;
    let radius = g.w / 2.0;
    ctx.rounded(g, radius, c.groove);
    // Lit to what is heard: a second value's level when there is one, the cap's tint over the
    // rest (a fill to the cap would hide it).
    let y = fader_y(rect, look.second.unwrap_or(proportion));
    if look.fill && g.bottom() > y {
        ctx.rounded(Rect::new(g.x, y, g.w, g.bottom() - y), radius, c.fill);
    }
    ctx.stroke(
        g,
        radius,
        Border {
            width: 1.0,
            colour: c.groove_edge,
        },
    );
    let is_default = |p: f32| look.default.is_some_and(|d| (p - d).abs() < 1e-4);
    let right = l.scale_right;
    for m in look.scale {
        let my = fader_y(rect, m.proportion);
        if !is_default(m.proportion) {
            hline(ctx, right - 3.0, right, my, 1.0, c.tick);
        }
        if let Some(t) = m.label {
            // Right-aligned 5 px short of the mark, centred on it; never clipped (numbers fit).
            let x = right - 5.0 - t.width();
            ctx.text(t, crate::geom::Point::new(x, my - t.height() / 2.0));
        }
    }
    if let Some(d) = look.default {
        let my = fader_y(rect, d);
        let ink = if is_default(proportion) {
            c.fill
        } else {
            c.detent_off
        };
        hline(ctx, right - 3.0, right, my, 1.5, ink);
        // Flanked on the cap's right too.
        let x = l.cap.right() + 2.0;
        hline(ctx, x, x + 3.0, my, 2.0, ink);
    }
    if let Some(s) = l.second {
        ctx.fill(s.tint, c.index.with_alpha(115));
        ctx.fill(s.mark, c.index);
    }
    let cap = l.cap;
    ctx.bordered(
        cap,
        3.0,
        c.cap,
        Border {
            width: 1.0,
            colour: c.cap_edge,
        },
    );
    let mid = cap.y + cap.h / 2.0;
    let grip = c.cap_edge.with_alpha(128);
    hline(ctx, cap.x + 3.0, cap.right() - 3.0, mid - 3.5, 1.0, grip);
    hline(ctx, cap.x + 3.0, cap.right() - 3.0, mid + 3.5, 1.0, grip);
    hline(ctx, cap.x + 2.0, cap.right() - 2.0, mid, 2.0, c.index);
}
