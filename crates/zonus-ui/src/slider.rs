//! `Slider`: a value along a groove, horizontal or vertical (a fader). The thumb follows the
//! pointer by the distance dragged, never jumping to where the press was, so grabbing it does not
//! change the value; the rest is the shared gesture (`value.rs`). A fader is a vertical slider with
//! a tapered range (`ValueRange::with_mid`). Disabled (`set_enabled`), it takes no pointer, key or
//! assistive technology's action, gives up the focus and draws its `:disabled` tokens.
//! `paint_slider` draws the same for a view that paints its cells itself. With a scale
//! (`with_scale`, `SliderLook`), marks run beside the groove and the default's mark is longer,
//! lit while the value is on it and dimmed off it, as a knob's default dot is.

use crate::ctx::{EventCtx, MeasureCtx, PaintCtx, WidgetCtx};
use crate::display::{Border, Colour};
use crate::event::{CursorIcon, PointerEvent};
use crate::geom::{Point, Rect, Size};
use crate::keys::KeyEvent;
use crate::scroll_bar::Axis;
use crate::theme::{WidgetState, tokens};
use crate::timer::TimerId;
use crate::value::{ValueGesture, ValueRange};
use crate::widget::Widget;

/// The thumb's length along the groove.
const THUMB: f32 = 8.0;
/// The groove's width across.
const GROOVE: f32 = 6.0;
/// The strip a scale takes beside the groove: a gap, then the marks.
const SCALE: f32 = 7.0;
const SCALE_GAP: f32 = 2.0;
/// A mark's length and width; the default's is longer and wider.
const MARK: (f32, f32) = (3.0, 1.0);
const DEFAULT_MARK: (f32, f32) = (5.0, 2.0);

/// What `paint_slider` draws beside the groove.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SliderLook<'a> {
    /// Scale marks at these proportions of the travel (0..1); empty for no scale.
    pub scale: &'a [f32],
    /// The default's proportion: a longer mark, in `slider.fill` while the value is on it and in
    /// `slider.detent.off` off it. It takes the scale's strip even with no other marks.
    pub default: Option<f32>,
    /// The scale above the groove (left of it on `Vertical`) rather than below (right of it): on
    /// the side a neighbouring knob's default dot is (a track header's fader).
    pub before: bool,
}

impl SliderLook<'_> {
    /// No scale and no default mark: the groove and the thumb only.
    pub const PLAIN: SliderLook<'static> = SliderLook {
        scale: &[],
        default: None,
        before: false,
    };

    fn has_scale(&self) -> bool {
        !self.scale.is_empty() || self.default.is_some()
    }
}

/// A slider's own colours, for what the app computes (the piano roll's Velocity slider tinted by
/// its value): the fill to the value and the thumb's face. A part left `None` is the theme's
/// (`slider.fill`, `slider.thumb`), in every state; a part set is drawn as given, disabled too
/// (the app dims what it passes). The groove, the thumb's edge and the scale stay the theme's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SliderColours {
    pub fill: Option<Colour>,
    pub thumb: Option<Colour>,
}

pub struct Slider {
    label: String,
    colours: SliderColours,
    axis: Axis,
    gesture: ValueGesture,
    enabled: bool,
    tip: Option<String>,
    /// The scale's marks as proportions; the range's default is marked when there are any.
    scale: Vec<f32>,
}

impl Slider {
    pub fn horizontal(label: impl Into<String>, range: ValueRange, value: f64) -> Self {
        Self {
            label: label.into(),
            colours: SliderColours::default(),
            axis: Axis::Horizontal,
            gesture: ValueGesture::new(range, value),
            enabled: true,
            tip: None,
            scale: Vec::new(),
        }
    }

    /// Scale marks at `values` (in the range's units) beside the groove, and the range's default
    /// marked longer: lit while the value is on it.
    pub fn with_scale(mut self, values: &[f64]) -> Self {
        let range = self.gesture.range;
        self.scale = values
            .iter()
            .map(|v| range.to_proportion(range.clamp(*v)) as f32)
            .collect();
        self
    }

    /// The fill and the thumb in colours of the app's, each falling back to the theme when `None`.
    pub fn with_colours(mut self, colours: SliderColours) -> Self {
        self.colours = colours;
        self
    }

    /// New colours (or `SliderColours::default()` for the theme's); repaints when they differ.
    pub fn set_colours(&mut self, ctx: &mut WidgetCtx, colours: SliderColours) {
        if self.colours != colours {
            self.colours = colours;
            ctx.request_paint();
        }
    }

    fn look(&self) -> SliderLook<'_> {
        if self.scale.is_empty() {
            return SliderLook::PLAIN;
        }
        let range = self.gesture.range;
        SliderLook {
            scale: &self.scale,
            default: Some(range.to_proportion(range.default) as f32),
            before: false,
        }
    }

    /// A fader: up is more.
    pub fn vertical(label: impl Into<String>, range: ValueRange, value: f64) -> Self {
        Self {
            axis: Axis::Vertical,
            ..Self::horizontal(label, range, value)
        }
    }

    pub fn value(&self) -> f64 {
        self.gesture.value
    }

    pub fn with_tooltip(mut self, tip: impl Into<String>) -> Self {
        self.tip = Some(tip.into());
        self
    }

    pub fn set_tooltip(&mut self, _: &mut WidgetCtx, tip: Option<String>) {
        self.tip = tip;
    }

    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Greyed and taking no input, or back (C++ `FxChainPanel` on a frozen track): disabled, it
    /// gives up the focus.
    pub fn set_enabled(&mut self, ctx: &mut WidgetCtx, enabled: bool) {
        if self.enabled != enabled {
            self.enabled = enabled;
            if !enabled {
                ctx.resign_focus();
            }
            self.changed(ctx);
        }
    }

    /// The app's value; ignored while the user drags, never reported back.
    pub fn set_value(&mut self, ctx: &mut WidgetCtx, value: f64) {
        if self.gesture.set(value) {
            ctx.request_paint();
            ctx.request_access();
        }
    }

    fn changed(&self, ctx: &mut WidgetCtx) {
        ctx.request_paint();
        ctx.request_access();
    }
}

impl Widget for Slider {
    fn accepts_focus(&self) -> bool {
        self.enabled
    }

    fn tooltip(&self) -> Option<String> {
        self.tip.clone()
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if !self.enabled {
            // Disabled mid-drag: the drag ends here.
            if self.gesture.dragging() {
                self.gesture.capture_lost(ctx);
            }
            return;
        }
        let size = ctx.size();
        let per = 1.0 / f64::from(travel(Rect::new(0.0, 0.0, size.w, size.h), self.axis));
        let per_px = match self.axis {
            Axis::Horizontal => (per, 0.0),
            Axis::Vertical => (0.0, per),
        };
        if self.gesture.pointer(ctx, e, per_px) {
            self.changed(ctx);
        }
        ctx.set_cursor(Some(match self.axis {
            Axis::Horizontal => CursorIcon::EwResize,
            Axis::Vertical => CursorIcon::NsResize,
        }));
        ctx.request_paint();
    }

    fn on_hover(&mut self, ctx: &mut EventCtx, _: bool) {
        ctx.request_paint();
    }

    fn on_capture_lost(&mut self, ctx: &mut EventCtx) {
        self.gesture.capture_lost(ctx);
    }

    fn on_key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) {
        if self.enabled && self.gesture.key(ctx, e) {
            self.changed(ctx);
        }
    }

    fn on_timer(&mut self, ctx: &mut EventCtx, timer: TimerId) {
        self.gesture.timer(ctx, timer);
    }

    fn on_access(&mut self, ctx: &mut EventCtx, r: &accesskit::ActionRequest) {
        if self.enabled && self.gesture.access(ctx, r) {
            self.changed(ctx);
        }
    }

    fn measure(
        &mut self,
        _: &mut MeasureCtx,
        known: taffy::Size<Option<f32>>,
        _: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        let across = 24.0 + if self.scale.is_empty() { 0.0 } else { SCALE };
        let (w, h) = match self.axis {
            Axis::Horizontal => (120.0, across),
            Axis::Vertical => (across, 120.0),
        };
        Size::new(known.width.unwrap_or(w), known.height.unwrap_or(h))
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let size = ctx.size();
        let base = ctx.state();
        let s = WidgetState {
            pressed: self.gesture.dragging() && self.enabled,
            hovered: base.hovered && self.enabled,
            disabled: !self.enabled,
            ..base
        };
        let rect = Rect::new(0.0, 0.0, size.w, size.h);
        let p = self.gesture.proportion() as f32;
        paint_slider_in(ctx, rect, self.axis, p, self.look(), s, &self.colours);
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Slider
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label(self.label.as_str());
        node.set_orientation(match self.axis {
            Axis::Horizontal => accesskit::Orientation::Horizontal,
            Axis::Vertical => accesskit::Orientation::Vertical,
        });
        self.gesture.accessibility(node);
        if !self.enabled {
            node.set_disabled();
        }
    }
}

/// Draws a slider in `rect` at `proportion` (0..1 along its travel, up is more on `Vertical`), in
/// the theme's `slider.*` tokens: the groove, its fill to the value, the thumb, and `look`'s scale
/// below the groove (right of it on `Vertical`), or above it (left) with `look.before`, in a strip
/// of its own; its marks start at the thumb and grow away from it. For a view that paints its
/// cells itself and does its own gesture (a track header's fader); `Slider` is the widget. The
/// thumb stays inside `rect`; `slider_proportion_at` reads a pointer back.
pub fn paint_slider(
    ctx: &mut PaintCtx,
    rect: Rect,
    axis: Axis,
    proportion: f32,
    look: SliderLook,
    state: WidgetState,
) {
    paint_slider_in(
        ctx,
        rect,
        axis,
        proportion,
        look,
        state,
        &SliderColours::default(),
    );
}

/// `paint_slider` with the fill and the thumb in `colours` where set (`SliderColours`).
pub fn paint_slider_in(
    ctx: &mut PaintCtx,
    rect: Rect,
    axis: Axis,
    proportion: f32,
    look: SliderLook,
    state: WidgetState,
    colours: &SliderColours,
) {
    let proportion = proportion.clamp(0.0, 1.0);
    let len = travel(rect, axis);
    let at = proportion * len;
    let strip = if look.has_scale() { SCALE } else { 0.0 };
    // The strip before the groove and the thumb when the scale goes first.
    let lead = if look.before { strip } else { 0.0 };
    // The groove and the thumb in what the scale leaves; the marks in the strip beside it.
    let (groove, fill, thumb) = match axis {
        Axis::Horizontal => {
            let h = (rect.h - strip).max(GROOVE);
            let y = rect.y + lead + ((h - GROOVE) / 2.0).round();
            let x = rect.x + THUMB / 2.0;
            (
                Rect::new(x, y, rect.w - THUMB, GROOVE),
                Rect::new(x, y, at, GROOVE),
                Rect::new(rect.x + at, rect.y + lead, THUMB, h),
            )
        }
        Axis::Vertical => {
            let w = (rect.w - strip).max(GROOVE);
            let x = rect.x + lead + ((w - GROOVE) / 2.0).round();
            let top = rect.y + rect.h - THUMB - at;
            (
                Rect::new(x, rect.y + THUMB / 2.0, GROOVE, rect.h - THUMB),
                Rect::new(x, top + THUMB / 2.0, GROOVE, at),
                Rect::new(rect.x + lead, top, w, THUMB),
            )
        }
    };
    let radius = GROOVE / 2.0;
    ctx.rounded(groove, radius, ctx.colour(tokens::SLIDER_GROOVE, state));
    let fill_colour = colours
        .fill
        .unwrap_or_else(|| ctx.colour(tokens::SLIDER_FILL, state));
    ctx.rounded(fill, radius, fill_colour);
    if look.has_scale() {
        // A mark at `p`, `(length, width)`, starting the gap off the thumb's side and growing
        // away from it.
        let mark = |p: f32, (l, w): (f32, f32)| match axis {
            Axis::Horizontal => {
                let x = rect.x + THUMB / 2.0 + p.clamp(0.0, 1.0) * len;
                let y = if look.before {
                    thumb.y - SCALE_GAP - l
                } else {
                    thumb.bottom() + SCALE_GAP
                };
                Rect::new((x - w / 2.0).round(), y, w, l)
            }
            Axis::Vertical => {
                let y = rect.y + rect.h - THUMB / 2.0 - p.clamp(0.0, 1.0) * len;
                let x = if look.before {
                    thumb.x - SCALE_GAP - l
                } else {
                    thumb.right() + SCALE_GAP
                };
                Rect::new(x, (y - w / 2.0).round(), l, w)
            }
        };
        let tick = ctx.colour(tokens::SLIDER_SCALE, state);
        for &p in look.scale {
            if look.default.is_none_or(|d| (p - d).abs() >= 1e-4) {
                ctx.fill(mark(p, MARK), tick);
            }
        }
        if let Some(d) = look.default {
            let on = (proportion - d).abs() < 1e-4;
            let token = if on {
                tokens::SLIDER_FILL
            } else {
                tokens::SLIDER_DETENT_OFF
            };
            ctx.rounded(mark(d, DEFAULT_MARK), 1.0, ctx.colour(token, state));
        }
    }
    let border = Border {
        width: 1.0,
        colour: ctx.colour(tokens::SLIDER_THUMB_EDGE, state),
    };
    let thumb_colour = colours
        .thumb
        .unwrap_or_else(|| ctx.colour(tokens::SLIDER_THUMB, state));
    ctx.bordered(thumb, 3.0, thumb_colour, border);
}

/// The proportion (0..1) a pointer at `at` points to on a slider `paint_slider` drew in `rect`:
/// the thumb's centre lands under it, clamped to the travel.
pub fn slider_proportion_at(rect: Rect, axis: Axis, at: Point) -> f32 {
    let along = match axis {
        Axis::Horizontal => at.x - rect.x - THUMB / 2.0,
        Axis::Vertical => rect.y + rect.h - THUMB / 2.0 - at.y,
    };
    (along / travel(rect, axis)).clamp(0.0, 1.0)
}

/// The thumb's travel: the slider's length less the thumb.
fn travel(rect: Rect, axis: Axis) -> f32 {
    let len = match axis {
        Axis::Horizontal => rect.w,
        Axis::Vertical => rect.h,
    };
    (len - THUMB).max(1.0)
}
