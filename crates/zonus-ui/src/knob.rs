//! `Knob`: a rotary value with its read-out above and its caption below, as one block (the C++
//! `DeviceKnob`), drawn after the person's reference of 2026-10-30.
//!
//! - **The knob is a fixed size** (48 px, the detent's margin included) and the block is centred in
//!   its cell: a knob is a thing you grab, not a thing that fills a space, and it never shrinks.
//! - **It turns by distance**, up and right increasing, 200 px for the whole travel; the rest is
//!   the shared gesture (`value.rs`).
//! - **The ring** is lit from the left stop to the value, or from 12 o'clock for a value that
//!   straddles zero (`bipolar`: a pan, a detune), on its unlit track; inside it a gap, the cap lit
//!   from the upper left, and a needle. The toolkit has no arcs: a ring is a run of round-ended
//!   lines.
//! - **The detent** marks the default with a dot just outside the ring (12 o'clock on a bipolar
//!   knob): lit while the knob is on it, dimmed off it; a drag near it catches on it, and a
//!   double-click returns there. Use `without_snap` to keep the dot without catching on it, or
//!   `without_detent` to also hide the dot.
//! - **The read-out is typeable**, in a well: it is a `NumberEntry`, so a click opens a field. What
//!   is offered for editing is the plain number, which the parser reads back; the formatter is
//!   one-way.
//!
//! **The compact knob** (`Knob::compact`, lane J, 2026-10-23) is the app's small one: a send's
//! level and pan, a track header's pan, 18–32 px, no caption, a read-out only when asked, its
//! drag travel the app's (the routing matrix's 160 px). It is drawn by `paint_knob` in
//! `KnobLook::COMPACT`, the look the person approved in the matrix: a round body, 15 dots over
//! ±2.30 rad on its edge, and a pointer of 4 dots. A grid that paints its cells itself (the
//! matrix) calls `paint_knob` for each.

use std::rc::Rc;

use crate::ctx::{Action, EventCtx, LayoutCtx, MeasureCtx, PaintCtx, WidgetCtx};
use crate::display::Colour;
use crate::event::{CursorIcon, PointerEvent};
use crate::geom::{Point, Rect, Size};
use crate::keys::KeyEvent;
use crate::number_entry::{NumberAction, NumberEntry};
use crate::text::TextLayout;
use crate::theme::{WidgetState, tokens};
use crate::timer::TimerId;
use crate::value::{ValueAction, ValueGesture, ValueRange};
use crate::widget::{Widget, WidgetId};

const KNOB: f32 = 48.0;
const CAPTION: f32 = 18.0;
const READ_OUT: f32 = 20.0;
const GAP: f32 = 4.0;
/// Pixels of drag for the whole travel.
const TURN: f64 = 200.0;
/// Either end of the large knob's travel, radians from 12 o'clock.
const HALF_TRAVEL: f32 = 0.75 * std::f32::consts::PI;
/// How near the default, as a fraction of the travel, a drag catches on it.
const DETENT: f64 = 0.02;

/// A point `r` from `c` at `a` radians clockwise from 12 o'clock.
fn polar(c: Point, r: f32, a: f32) -> Point {
    Point::new(c.x + r * a.sin(), c.y - r * a.cos())
}

/// An arc from `a0` to `a1` (radians from 12 o'clock) as round-ended lines, about 5 degrees each.
fn arc(ctx: &mut PaintCtx, c: Point, r: f32, (a0, a1): (f32, f32), width: f32, colour: Colour) {
    let (lo, hi) = (a0.min(a1), a0.max(a1));
    if hi - lo < 1e-3 {
        return;
    }
    let n = ((hi - lo) / 0.09).ceil().max(1.0) as usize;
    let points: Vec<Point> = (0..=n)
        .map(|i| polar(c, r, lo + (hi - lo) * i as f32 / n as f32))
        .collect();
    ctx.polyline(&points, width, colour);
}

fn plain(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// How `paint_knob` draws a knob.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KnobLook {
    /// Lit from 12 o'clock to the value (a pan), not from the start of the travel.
    pub bipolar: bool,
    /// The colour token of the lit ring (and of the detent dot on the default).
    pub lit: &'static str,
    /// Where the default sits on the travel (0..1), marked by the detent dot; `None` for no dot.
    pub default: Option<f32>,
}

impl KnobLook {
    /// The app's small knob (the routing matrix, the send list, a track header's pan, the mixer).
    pub const COMPACT: KnobLook = KnobLook {
        bipolar: false,
        lit: tokens::KNOB_RING_LIT,
        default: None,
    };

    /// Lit from 12 o'clock, its default (the dot) there.
    pub const fn bipolar(mut self) -> Self {
        self.bipolar = true;
        self.default = Some(0.5);
        self
    }

    /// Lit in `token` (a level knob in its own colour beside a pan).
    pub const fn lit(mut self, token: &'static str) -> Self {
        self.lit = token;
        self
    }

    /// The default at `proportion` of the travel, marked by the detent dot.
    pub const fn default_at(mut self, proportion: f32) -> Self {
        self.default = Some(proportion);
        self
    }

    fn arc_start(self) -> f32 {
        if self.bipolar { 0.0 } else { -HALF_TRAVEL }
    }
}

/// The colours a knob is drawn in: the theme's `knob.*` tokens (`KnobColours::of`), or a mixer
/// skin's own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KnobColours {
    pub ring: Colour,
    pub lit: Colour,
    pub gap: Colour,
    pub cap: Colour,
    pub cap_shade: Colour,
    pub needle: Colour,
    pub detent_off: Colour,
}

impl KnobColours {
    /// The theme's knob tokens, the ring lit in `look.lit`.
    pub fn of(ctx: &PaintCtx, look: KnobLook, state: WidgetState) -> Self {
        Self {
            ring: ctx.colour(tokens::KNOB_RING, state),
            lit: ctx.colour(look.lit, state),
            gap: ctx.colour(tokens::KNOB_GAP, state),
            cap: ctx.colour(tokens::KNOB_CAP, state),
            cap_shade: ctx.colour(tokens::KNOB_CAP_SHADE, state),
            needle: ctx.colour(tokens::KNOB_NEEDLE, state),
            detent_off: ctx.colour(tokens::KNOB_DETENT_OFF, state),
        }
    }
}

/// A knob's parts in units of its box: the ring's radius and width, the gap, the cap, the needle
/// (from, to, width), the detent dot's distance and radius.
struct Parts {
    unit: f32,
    ring: (f32, f32),
    gap: f32,
    cap: f32,
    needle: (f32, f32, f32),
    detent: (f32, f32),
}

/// The large knob: the reference's view box with the detent's margin, 116 units.
const LARGE: Parts = Parts {
    unit: KNOB / 116.0,
    ring: (44.0, 7.0),
    gap: 35.0,
    cap: 32.0,
    needle: (12.0, 28.0, 4.0),
    detent: (54.0, 3.6),
};

/// The compact knob, 24 units: the same parts re-proportioned for a small box (a scaled ring would
/// be under 1.5 px wide at 24 px).
const COMPACT_BOX: f32 = 24.0;
const COMPACT_PARTS: Parts = Parts {
    unit: 1.0,
    ring: (8.6, 2.6),
    gap: 7.3,
    cap: 6.3,
    needle: (2.2, 5.6, 1.6),
    detent: (11.0, 1.0),
};

/// Draws a knob's parts around `c` at `proportion`, `scale` times its units.
fn paint_parts(
    ctx: &mut PaintCtx,
    c: Point,
    parts: &Parts,
    scale: f32,
    (start, proportion): (f32, f32),
    default: Option<f32>,
    colours: &KnobColours,
) {
    let u = parts.unit * scale;
    let angle = -HALF_TRAVEL + proportion.clamp(0.0, 1.0) * 2.0 * HALF_TRAVEL;
    // The ring: its track, then the lit part from the origin to the value.
    let (ring_r, ring_w) = (parts.ring.0 * u, parts.ring.1 * u);
    arc(
        ctx,
        c,
        ring_r,
        (-HALF_TRAVEL, HALF_TRAVEL),
        ring_w,
        colours.ring,
    );
    arc(ctx, c, ring_r, (start, angle), ring_w, colours.lit);
    // The gap, and the cap lit from the upper left.
    let disc = |r: f32| Rect::new(c.x - r, c.y - r, 2.0 * r, 2.0 * r);
    let (gap, cap) = (parts.gap * u, parts.cap * u);
    ctx.rounded(disc(gap), gap, colours.gap);
    ctx.rounded(
        disc(cap),
        cap,
        crate::display::Paint::Linear {
            from: Point::new(c.x - cap * 0.5, c.y - cap * 0.7),
            to: Point::new(c.x + cap * 0.6, c.y + cap * 0.9),
            start: colours.cap,
            end: colours.cap_shade,
        },
    );
    let (n0, n1, nw) = parts.needle;
    ctx.line(
        polar(c, n0 * u, angle),
        polar(c, n1 * u, angle),
        nw * u,
        colours.needle,
    );
    if let Some(home) = default {
        let at = polar(
            c,
            parts.detent.0 * u,
            -HALF_TRAVEL + home * 2.0 * HALF_TRAVEL,
        );
        let dot = parts.detent.1 * u;
        let colour = if (proportion - home).abs() < 1e-4 {
            colours.lit
        } else {
            colours.detent_off
        };
        ctx.rounded(
            Rect::new(at.x - dot, at.y - dot, 2.0 * dot, 2.0 * dot),
            dot,
            colour,
        );
    }
}

/// Draws a compact knob in `rect` at `proportion` (0..1 along its travel) in `look`, in the
/// theme's `knob.*` tokens: a lit ring on its track, a gap, a shaded cap, a needle, and the
/// default's dot when `look.default` names one. For a view that paints its cells itself and does
/// its own gesture; `Knob::compact` is the widget.
pub fn paint_knob(
    ctx: &mut PaintCtx,
    rect: Rect,
    proportion: f32,
    look: KnobLook,
    state: WidgetState,
) {
    let colours = KnobColours::of(ctx, look, state);
    paint_knob_in(ctx, rect, proportion, look, &colours);
}

/// The square to give `paint_knob` so the compact knob's ring fills `ring` (its outer edge on the
/// smaller side's ends, centred): for a knob sized to sit level with its neighbours (a track
/// header's pan beside its fader). The default's dot lands just inside the square's edge, outside
/// `ring`.
pub fn knob_rect_for_ring(ring: Rect) -> Rect {
    let outer = COMPACT_PARTS.ring.0 + COMPACT_PARTS.ring.1 / 2.0;
    let side = ring.w.min(ring.h) * COMPACT_BOX / (2.0 * outer);
    let c = Point::new(ring.x + ring.w / 2.0, ring.y + ring.h / 2.0);
    Rect::new(c.x - side / 2.0, c.y - side / 2.0, side, side)
}

/// `paint_knob` in colours of the caller's (a mixer skin's).
pub fn paint_knob_in(
    ctx: &mut PaintCtx,
    rect: Rect,
    proportion: f32,
    look: KnobLook,
    colours: &KnobColours,
) {
    let c = Point::new(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
    let scale = rect.w.min(rect.h) / COMPACT_BOX;
    paint_parts(
        ctx,
        c,
        &COMPACT_PARTS,
        scale,
        (look.arc_start(), proportion),
        look.default,
        colours,
    );
}

/// What makes a knob compact.
struct Compact {
    size: f32,
    look: KnobLook,
    read_out: bool,
}

pub struct Knob {
    caption: String,
    /// Whether the default is marked by a dot.
    mark_default: bool,
    gesture: ValueGesture,
    bipolar: bool,
    fill_from_end: bool,
    compact: Option<Compact>,
    /// Pixels of drag for the whole travel.
    travel: f64,
    format: Rc<dyn Fn(f64) -> String>,
    parse: Option<fn(&str) -> Option<f64>>,
    read_out: Option<WidgetId>,
    /// Off: no drag, no keys, no typing, drawn in the disabled state.
    enabled: bool,
    text: Option<TextLayout>,
    tooltip: Option<String>,
}

impl Knob {
    pub fn new(caption: impl Into<String>, range: ValueRange, value: f64) -> Self {
        let mut gesture = ValueGesture::new(range, value);
        gesture.detent = DETENT;
        Self {
            caption: caption.into(),
            mark_default: true,
            gesture,
            bipolar: false,
            fill_from_end: false,
            compact: None,
            travel: TURN,
            format: Rc::new(plain),
            parse: None,
            read_out: None,
            enabled: true,
            text: None,
            tooltip: None,
        }
    }

    /// The app's small knob, 24 px: no caption (`with_label` names it for assistive
    /// technologies), no read-out unless `with_read_out`, drawn in `KnobLook::COMPACT`.
    pub fn compact(range: ValueRange, value: f64) -> Self {
        let mut k = Self::new("", range, value);
        k.compact = Some(Compact {
            size: 24.0,
            look: KnobLook::COMPACT,
            read_out: false,
        });
        k
    }

    /// A compact knob's side, in pixels.
    pub fn size(mut self, px: f32) -> Self {
        if let Some(c) = &mut self.compact {
            c.size = px;
        }
        self
    }

    /// A compact knob's read-out below it, typeable as the large knob's.
    pub fn with_read_out(mut self) -> Self {
        if let Some(c) = &mut self.compact {
            c.read_out = true;
        }
        self
    }

    /// A compact knob lit in `token` (a level knob beside a pan).
    pub fn lit(mut self, token: &'static str) -> Self {
        if let Some(c) = &mut self.compact {
            c.look = c.look.lit(token);
        }
        self
    }

    /// The name assistive technologies hear; a large knob's caption.
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.caption = label.into();
        self
    }

    /// Pixels of drag for the whole travel (200 by default).
    pub fn travel(mut self, px: f64) -> Self {
        self.travel = px.max(1.0);
        self
    }

    /// No detent: the default is neither marked nor caught (a double-click still returns there).
    pub fn without_detent(mut self) -> Self {
        self.mark_default = false;
        self.without_snap()
    }

    /// Drag smoothly through the default while keeping its visual marker.
    pub fn without_snap(mut self) -> Self {
        self.gesture.detent = 0.0;
        self
    }

    /// Whether the value is on the default, as the detent shows it.
    pub fn at_default(&self) -> bool {
        let r = self.gesture.range;
        (self.gesture.value - r.default).abs() <= (r.max - r.min).abs() * 1e-9
    }

    /// The arc grows out from 12 o'clock.
    pub fn bipolar(mut self) -> Self {
        self.bipolar = true;
        if let Some(c) = &mut self.compact {
            c.look = c.look.bipolar();
        }
        self
    }

    /// Draw the lit arc from the right stop to the value, without changing the gesture.
    pub fn fill_from_end(mut self) -> Self {
        self.fill_from_end = true;
        self
    }

    /// How it is drawn: bipolar or not, its lit token, and its default's dot when it has a detent.
    fn look(&self) -> KnobLook {
        let mut look = match &self.compact {
            Some(c) => c.look,
            None => KnobLook::COMPACT,
        };
        look.bipolar = self.bipolar;
        let r = self.gesture.range;
        look.default = self.mark_default.then(|| r.to_proportion(r.default) as f32);
        look
    }

    fn has_read_out(&self) -> bool {
        self.compact.as_ref().is_none_or(|c| c.read_out)
    }

    /// The text shown when the pointer rests on the knob: what the caption abbreviates.
    pub fn with_tooltip(mut self, tip: impl Into<String>) -> Self {
        self.tooltip = Some(tip.into());
        self
    }

    /// A new tooltip, when what the knob edits changed: an editor that points one knob at another
    /// operator's parameter says which one it edits now.
    pub fn set_tooltip(&mut self, ctx: &mut WidgetCtx, tip: impl Into<String>) {
        let tip = Some(tip.into());
        if tip != self.tooltip {
            self.tooltip = tip;
            ctx.request_access();
        }
    }

    /// The read-out: "4.0:1", "10.0 ms". Typing still offers the plain number.
    /// A read-out that depends on more than the value: any closure.
    pub fn with_format_fn(mut self, format: impl Fn(f64) -> String + 'static) -> Self {
        self.format = Rc::new(format);
        self
    }

    /// Replaces the read-out's formatter (a synced rate that now runs at another period).
    pub fn set_format(&mut self, ctx: &mut WidgetCtx, format: impl Fn(f64) -> String + 'static) {
        self.format = Rc::new(format);
        if let Some(r) = self.read_out {
            let f = self.format.clone();
            crate::passes::with::<NumberEntry, _>(ctx, r, |n, c| n.set_format(c, f));
        }
        ctx.request_paint();
        ctx.request_access();
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// The value as the read-out writes it now.
    pub fn shown(&self) -> String {
        (self.format)(self.gesture.value)
    }

    /// Off, the knob shows its value and takes no gesture (a rate a tempo sync overrides), and
    /// neither does its read-out: it is made again disabled, so it cannot be clicked open and
    /// typed into, and a field open in it closes unread.
    pub fn set_enabled(&mut self, ctx: &mut WidgetCtx, enabled: bool) {
        if self.enabled != enabled {
            self.enabled = enabled;
            if let Some(r) = self.read_out.take() {
                ctx.remove_child(r);
                ctx.request_layout();
            }
            ctx.request_paint();
            ctx.request_access();
        }
    }

    pub fn with_format(mut self, format: fn(f64) -> String) -> Self {
        self.format = Rc::new(format);
        self
    }

    /// How a typed read-out is read; a plain number by default.
    pub fn with_parse(mut self, parse: fn(&str) -> Option<f64>) -> Self {
        self.parse = Some(parse);
        self
    }

    pub fn value(&self) -> f64 {
        self.gesture.value
    }

    /// The app's value; ignored while the user drags, never reported back.
    pub fn set_value(&mut self, ctx: &mut WidgetCtx, value: f64) {
        if self.gesture.set(value) {
            self.show(ctx);
        }
    }

    fn show(&self, ctx: &mut WidgetCtx) {
        let v = self.gesture.value;
        if let Some(r) = self.read_out {
            crate::passes::with::<NumberEntry, _>(ctx, r, |n, c| n.set_value(c, v));
        }
        ctx.request_paint();
        ctx.request_access();
    }

    /// The knob's square in the block.
    fn knob_rect(&self, size: Size) -> Rect {
        if let Some(c) = &self.compact {
            let top = if c.read_out {
                0.0
            } else {
                ((size.h - c.size) / 2.0).max(0.0).round()
            };
            return Rect::new(((size.w - c.size) / 2.0).round(), top, c.size, c.size);
        }
        let block = READ_OUT + GAP + KNOB + GAP + CAPTION;
        let top = ((size.h - block) / 2.0).max(0.0).round() + READ_OUT + GAP;
        Rect::new(((size.w - KNOB) / 2.0).round(), top, KNOB, KNOB)
    }
}

impl Widget for Knob {
    fn accepts_focus(&self) -> bool {
        self.enabled
    }

    fn tooltip(&self) -> Option<String> {
        self.tooltip.clone()
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if !self.enabled {
            return;
        }
        let per = 1.0 / self.travel;
        if self.gesture.pointer(ctx, e, (per, per)) {
            self.show(ctx);
        }
        ctx.set_cursor(Some(CursorIcon::NsResize));
        ctx.request_paint();
    }

    fn on_capture_lost(&mut self, ctx: &mut EventCtx) {
        self.gesture.capture_lost(ctx);
    }

    fn on_key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) {
        if self.enabled && self.gesture.key(ctx, e) {
            self.show(ctx);
        }
    }

    fn on_timer(&mut self, ctx: &mut EventCtx, timer: TimerId) {
        self.gesture.timer(ctx, timer);
    }

    fn on_access(&mut self, ctx: &mut EventCtx, r: &accesskit::ActionRequest) {
        if self.enabled && self.gesture.access(ctx, r) {
            self.show(ctx);
        }
    }

    /// The read-out's own drag and typing, as the knob's.
    fn on_child_action(&mut self, ctx: &mut EventCtx, action: &Action) -> bool {
        let Some(&n) = action.get::<NumberAction>() else {
            return false;
        };
        if !self.enabled {
            // The read-out's drag or typing is the knob's, and the knob is off.
            return true;
        }
        let (NumberAction::Changed(v) | NumberAction::Committed(v)) = n;
        self.gesture.value = self.gesture.range.clamp(v);
        let v = self.gesture.value;
        ctx.submit(match n {
            NumberAction::Changed(_) => ValueAction::Changed(v),
            NumberAction::Committed(_) => ValueAction::Committed(v),
        });
        ctx.request_paint();
        ctx.request_access();
        true
    }

    fn measure(
        &mut self,
        _: &mut MeasureCtx,
        known: taffy::Size<Option<f32>>,
        _: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        if let Some(c) = &self.compact {
            let (w, h) = if c.read_out {
                (c.size.max(44.0), c.size + GAP + READ_OUT)
            } else {
                (c.size, c.size)
            };
            return Size::new(known.width.unwrap_or(w), known.height.unwrap_or(h));
        }
        let h = CAPTION + GAP + KNOB + GAP + READ_OUT;
        Size::new(
            known.width.unwrap_or(KNOB + 16.0),
            known.height.unwrap_or(h),
        )
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        if self.read_out.is_none() && self.has_read_out() {
            let r = self.gesture.range;
            let mut entry =
                NumberEntry::new(self.gesture.value, r.min.min(r.max), r.max.max(r.min))
                    .with_format_fn(self.format.clone())
                    .with_drag_step((r.max - r.min).abs() / self.travel);
            if self.compact.is_none() {
                entry = entry.in_well(tokens::KNOB_WELL);
            }
            if let Some(p) = self.parse {
                entry = entry.with_parse(p);
            }
            if !self.enabled {
                entry = entry.disabled();
            }
            self.read_out = Some(ctx.add_child(entry));
        }
        let k = self.knob_rect(size);
        if let Some(r) = self.read_out {
            // A large knob's value sits in its well above; a compact knob's below it.
            let y = if self.compact.is_some() {
                k.bottom() + GAP
            } else {
                k.y - GAP - READ_OUT
            };
            ctx.place_child(r, Rect::new(0.0, y, size.w, READ_OUT));
        }
        let style = ctx
            .theme()
            .text(tokens::CONTROL_DETAIL, WidgetState::default());
        self.text = Some(ctx.text_layout(&self.caption, &style, None));
        ctx.request_paint();
    }

    fn theme_changed(&mut self, ctx: &mut WidgetCtx) {
        self.text = None;
        ctx.request_layout();
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let size = ctx.size();
        let s = WidgetState {
            pressed: self.gesture.dragging(),
            disabled: !self.enabled,
            ..ctx.state()
        };
        let k = self.knob_rect(size);
        if self.compact.is_none()
            && let Some(t) = &self.text
        {
            let x = ((size.w - t.width()) / 2.0).round();
            let y = k.bottom() + GAP + ((CAPTION - t.height()) / 2.0).round();
            ctx.text(t, Point::new(x, y));
        }
        let c = Point::new(k.x + k.w / 2.0, k.y + k.h / 2.0);
        let (parts, scale) = if self.compact.is_some() {
            (&COMPACT_PARTS, k.w / COMPACT_BOX)
        } else {
            (&LARGE, 1.0)
        };
        let look = self.look();
        let start = if self.fill_from_end {
            HALF_TRAVEL
        } else {
            look.arc_start()
        };
        paint_parts(
            ctx,
            c,
            parts,
            scale,
            (start, self.gesture.proportion() as f32),
            look.default,
            &KnobColours::of(ctx, look, s),
        );
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Slider
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label(self.caption.as_str());
        node.set_value((self.format)(self.gesture.value));
        self.gesture.accessibility(node);
    }
}
