//! `Meter`: a peak meter fed from the audio side without locks.
//!
//! - **The source is lock-free** (`MeterSource`): the audio thread `push`es peaks (linear, 1.0 is
//!   0 dBFS), which keeps the loudest since the last read in one atomic. The meter takes it once
//!   per frame, so nothing allocates, waits or locks on either side.
//! - **It reads only while active** (`set_active`): an inactive meter asks for no frames, and a
//!   stopped transport costs nothing.
//! - **Ballistics:** it rises at once and falls at `RELEASE` dB per second; the peak is held for
//!   `HOLD`, then falls at the same rate; anything over 0 dBFS lights the clip mark until a click.
//! - **It repaints only when what it shows moved**, and tells assistive technologies the level in
//!   whole dB steps rather than every frame.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use crate::ctx::{EventCtx, MeasureCtx, PaintCtx, WidgetCtx};
use crate::display::Paint;
use crate::event::{Phase, PointerButton, PointerEvent, PointerKind};
use crate::geom::{Point, Rect, Size};
use crate::theme::{WidgetState, tokens};
use crate::widget::Widget;

const FLOOR: f32 = -60.0;
const TOP: f32 = 6.0;
const RELEASE: f32 = 24.0;
const HOLD: Duration = Duration::from_millis(1500);
const CLIP: f32 = 6.0;

/// Where the audio side leaves its peaks for a meter.
#[derive(Debug, Default)]
pub struct MeterSource {
    /// The loudest peak since the last `take`, as `f32` bits (non-negative floats order as their
    /// bits do).
    peak: AtomicU32,
}

impl MeterSource {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// A peak, linear (1.0 is 0 dBFS). Real-time safe: one atomic `fetch_max`, no allocation.
    pub fn push(&self, peak: f32) {
        let bits = peak.abs().to_bits();
        self.peak.fetch_max(bits, Ordering::Relaxed);
    }

    /// The loudest peak since the last call, and zero after it.
    fn take(&self) -> f32 {
        f32::from_bits(self.peak.swap(0, Ordering::Relaxed))
    }
}

fn to_db(linear: f32) -> f32 {
    if linear <= 0.0 {
        FLOOR
    } else {
        (20.0 * linear.log10()).max(FLOOR)
    }
}

pub struct Meter {
    source: Arc<MeterSource>,
    active: bool,
    level: f32,
    hold: f32,
    hold_until: Option<Instant>,
    clipped: bool,
    /// The level assistive technologies last heard, in whole dB.
    told: i32,
    label: Option<String>,
}

impl Meter {
    pub fn new(source: Arc<MeterSource>) -> Self {
        Self {
            source,
            active: false,
            level: FLOOR,
            hold: FLOOR,
            hold_until: None,
            clipped: false,
            told: FLOOR as i32,
            label: None,
        }
    }

    /// What assistive technologies call it, beside its value ("Tempo", "Track 1 level").
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn level_db(&self) -> f32 {
        self.level
    }

    pub fn hold_db(&self) -> f32 {
        self.hold
    }

    pub fn clipped(&self) -> bool {
        self.clipped
    }

    /// Starts or stops reading the source (the transport runs, the track is shown).
    pub fn set_active(&mut self, ctx: &mut WidgetCtx, active: bool) {
        if self.active != active {
            self.active = active;
            if active {
                // Whatever piled up while inactive is old news.
                self.source.take();
                ctx.request_anim_frame();
            }
        }
    }

    fn proportion(db: f32) -> f32 {
        ((db - FLOOR) / (TOP - FLOOR)).clamp(0.0, 1.0)
    }
}

impl Widget for Meter {
    fn on_anim_frame(&mut self, ctx: &mut EventCtx, interval: Duration) {
        if !self.active {
            return;
        }
        let now = ctx.now();
        let peak = self.source.take();
        let db = to_db(peak);
        let fall = RELEASE * interval.as_secs_f32();
        let before = (self.level, self.hold, self.clipped);
        self.level = db.max(self.level - fall).max(FLOOR);
        if db >= self.hold {
            self.hold = db;
            self.hold_until = Some(now + HOLD);
        } else if self.hold_until.is_none_or(|t| now >= t) {
            self.hold = (self.hold - fall).max(self.level);
        }
        self.clipped |= peak > 1.0;
        if (self.level, self.hold, self.clipped) != before {
            ctx.request_paint();
        }
        if self.level.round() as i32 != self.told {
            self.told = self.level.round() as i32;
            ctx.request_access();
        }
        ctx.request_anim_frame();
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if ctx.phase() == Phase::Target
            && e.kind == PointerKind::Down(PointerButton::Primary)
            && self.clipped
        {
            self.clipped = false;
            ctx.request_paint();
            ctx.set_handled();
        }
    }

    fn measure(
        &mut self,
        _: &mut MeasureCtx,
        known: taffy::Size<Option<f32>>,
        _: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        Size::new(known.width.unwrap_or(8.0), known.height.unwrap_or(120.0))
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let size = ctx.size();
        let s = WidgetState::default();
        ctx.rounded(ctx.bounds(), 2.0, ctx.colour(tokens::METER_BACKGROUND, s));
        let bar = Rect::new(0.0, CLIP + 1.0, size.w, (size.h - CLIP - 1.0).max(0.0));
        let h = Self::proportion(self.level) * bar.h;
        let fill = Paint::Linear {
            from: Point::new(0.0, bar.bottom()),
            to: Point::new(0.0, bar.y),
            start: ctx.colour(tokens::METER_LOW, s),
            end: ctx.colour(tokens::METER_HIGH, s),
        };
        ctx.rounded(Rect::new(0.0, bar.bottom() - h, size.w, h), 2.0, fill);
        let hy = bar.bottom() - Self::proportion(self.hold) * bar.h;
        ctx.fill(
            Rect::new(0.0, hy.min(bar.bottom() - 1.0), size.w, 1.0),
            ctx.colour(tokens::METER_HOLD, s),
        );
        let clip = if self.clipped {
            ctx.colour(tokens::METER_CLIP, s)
        } else {
            ctx.colour(tokens::METER_BACKGROUND, s)
        };
        ctx.rounded(Rect::new(0.0, 0.0, size.w, CLIP), 2.0, clip);
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Meter
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_numeric_value(f64::from(self.level));
        node.set_min_numeric_value(f64::from(FLOOR));
        node.set_max_numeric_value(f64::from(TOP));
        node.set_value(format!("{:.0} dB", self.level));
        if let Some(l) = &self.label {
            node.set_label(l.as_str());
        }
    }
}
