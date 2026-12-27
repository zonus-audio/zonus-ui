//! What a widget paints: a short list of primitives in the widget's own coordinates.
//!
//! Every widget keeps its list between frames and records it again only when it asked for a
//! repaint. Because the list is local, moving a widget (layout, scrolling) needs no repaint: the
//! renderer offsets the stored list.
//!
//! A widget may paint outside its own rectangle (a shadow, a focus ring). Its painting is cut only
//! by the window and by ancestors that clip their children (`Widget::clips_children`). To keep
//! content inside its own rectangle, a widget pushes a clip. The clip stack of one list does not
//! reach the children.

use std::sync::Arc;

use crate::geom::{Point, Rect};
use crate::image::ImageId;
use crate::text::GlyphRun;

/// Straight (not premultiplied) sRGB colour, 0xRRGGBBAA.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Colour(pub u32);

impl Colour {
    pub const TRANSPARENT: Colour = Colour(0);
    pub const BLACK: Colour = Colour::rgb(0x000000);

    pub const fn rgb(rgb: u32) -> Self {
        Self((rgb << 8) | 0xff)
    }

    pub const fn rgba(rgba: u32) -> Self {
        Self(rgba)
    }

    pub const fn alpha(self) -> u8 {
        (self.0 & 0xff) as u8
    }

    /// The same colour with alpha `a` (0 to 255).
    pub const fn with_alpha(self, a: u8) -> Self {
        Self((self.0 & 0xffff_ff00) | a as u32)
    }

    pub const fn r(self) -> u8 {
        (self.0 >> 24) as u8
    }

    pub const fn g(self) -> u8 {
        (self.0 >> 16) as u8
    }

    pub const fn b(self) -> u8 {
        (self.0 >> 8) as u8
    }

    /// The opaque colour of hue `h` (0 to 1, red at both ends), saturation `s` and value `v`.
    /// Each channel `amount` of the way towards white, as 1 / (1 + amount);
    /// the alpha kept.
    pub fn brighter(self, amount: f32) -> Self {
        let k = 1.0 / (1.0 + amount.max(0.0));
        let ch = |v: u8| (255.0 - k * (255.0 - f32::from(v))) as u32;
        Self::rgba(
            (ch(self.r()) << 24)
                | (ch(self.g()) << 16)
                | (ch(self.b()) << 8)
                | u32::from(self.alpha()),
        )
    }

    /// Each channel scaled by 1 / (1 + amount); the alpha kept.
    pub fn darker(self, amount: f32) -> Self {
        let k = 1.0 / (1.0 + amount.max(0.0));
        let ch = |v: u8| (k * f32::from(v)) as u32;
        Self::rgba(
            (ch(self.r()) << 24)
                | (ch(self.g()) << 16)
                | (ch(self.b()) << 8)
                | u32::from(self.alpha()),
        )
    }

    pub fn from_hsv(h: f32, s: f32, v: f32) -> Self {
        let h = h.rem_euclid(1.0) * 6.0;
        let (s, v) = (s.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
        let c = v * s;
        let x = c * (1.0 - (h % 2.0 - 1.0).abs());
        let (r, g, b) = match h as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = v - c;
        let to = |f: f32| ((f + m) * 255.0).round().clamp(0.0, 255.0) as u32;
        Self::rgb((to(r) << 16) | (to(g) << 8) | to(b))
    }

    /// Hue, saturation and value, each 0 to 1.
    pub fn to_hsv(self) -> (f32, f32, f32) {
        let (r, g, b) = (
            f32::from(self.r()) / 255.0,
            f32::from(self.g()) / 255.0,
            f32::from(self.b()) / 255.0,
        );
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let d = max - min;
        let h = if d == 0.0 {
            0.0
        } else if max == r {
            ((g - b) / d).rem_euclid(6.0) / 6.0
        } else if max == g {
            ((b - r) / d + 2.0) / 6.0
        } else {
            ((r - g) / d + 4.0) / 6.0
        };
        let s = if max == 0.0 { 0.0 } else { d / max };
        (h, s, max)
    }

    /// `#RRGGBB`.
    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r(), self.g(), self.b())
    }

    /// `#RRGGBB` or `RRGGBB`, any case; `None` otherwise.
    pub fn from_hex(text: &str) -> Option<Self> {
        let t = text.trim().trim_start_matches('#');
        if t.len() != 6 {
            return None;
        }
        u32::from_str_radix(t, 16).ok().map(Self::rgb)
    }
}

/// Corner radii, clockwise from the top left.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Radii {
    pub top_left: f32,
    pub top_right: f32,
    pub bottom_right: f32,
    pub bottom_left: f32,
}

impl Radii {
    pub const ZERO: Radii = Radii::all(0.0);

    pub const fn all(r: f32) -> Self {
        Self {
            top_left: r,
            top_right: r,
            bottom_right: r,
            bottom_left: r,
        }
    }

    pub fn max(&self) -> f32 {
        self.top_left
            .max(self.top_right)
            .max(self.bottom_right)
            .max(self.bottom_left)
    }
}

impl From<f32> for Radii {
    fn from(r: f32) -> Self {
        Radii::all(r)
    }
}

/// What fills a shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Paint {
    Solid(Colour),
    /// From `start` at `from` to `end` at `to`, in the widget's coordinates; clamped beyond.
    Linear {
        from: Point,
        to: Point,
        start: Colour,
        end: Colour,
    },
}

impl From<Colour> for Paint {
    fn from(c: Colour) -> Self {
        Paint::Solid(c)
    }
}

/// A line drawn inside a shape's edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Border {
    pub width: f32,
    pub colour: Colour,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Primitive {
    /// A rounded rectangle, filled and optionally bordered (the border lies inside `rect`).
    Rect {
        rect: Rect,
        radii: Radii,
        fill: Paint,
        border: Option<Border>,
    },
    /// A straight line from `from` to `to`, `width` across, its ends round: a curve is a run of
    /// them (an envelope, a tempo ramp), and a joint is the round ends overlapping.
    Line {
        from: Point,
        to: Point,
        width: f32,
        colour: Colour,
    },
    /// The soft shadow of a rounded rectangle: a Gaussian blur with standard deviation `blur`.
    /// It reaches about `3 * blur` beyond `rect`. Draw it before the shape that casts it.
    Shadow {
        rect: Rect,
        radii: Radii,
        blur: f32,
        colour: Colour,
    },
    /// A registered image stretched over `rect`, its corners rounded by `radii`. With a `tint`,
    /// only the image's alpha counts and the tint colours it: how monochrome icons follow the
    /// theme. A vector image is rasterised at the exact pixel size of `rect`.
    Image {
        rect: Rect,
        image: ImageId,
        radii: Radii,
        tint: Option<Colour>,
    },
    /// Laid-out text: glyph runs positioned relative to `origin`, the layout's top left in the
    /// widget's coordinates. `rect` is the layout's box; glyphs may overhang it a little. The runs
    /// are the layout's own, shared: a paint does not rebuild them. Turned a quarter turn
    /// (`turn`), `origin` and `rect` are the turned box's: the layout's width is its height.
    Text {
        rect: Rect,
        origin: Point,
        runs: Arc<[GlyphRun]>,
        turn: TextTurn,
    },
    /// A rectangle given to the app's own GPU drawing (`SurfaceView`): the renderer stops its own
    /// drawing here, lets the surface's painter draw into the rectangle, cut to the clip, and goes
    /// on with what is painted after it, on top.
    Surface {
        rect: Rect,
        surface: crate::surface::SurfaceId,
    },
    /// Cuts everything after it, up to the matching `PopClip`, to a rounded rectangle.
    PushClip {
        rect: Rect,
        radius: f32,
    },
    PopClip,
}

/// Which way text reads: upright, or turned a quarter turn (a mixer strip's caption, lane J). A
/// quarter turn keeps the glyphs on whole pixels: the renderer reads the atlas along the other
/// axis, never resamples it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum TextTurn {
    #[default]
    Upright,
    /// Reads top to bottom, the tops of the letters to the right.
    Clockwise,
    /// Reads bottom to top, the tops of the letters to the left.
    CounterClockwise,
}

impl TextTurn {
    /// The box text of `size` takes, turned this way.
    pub fn turn_size(self, size: crate::geom::Size) -> crate::geom::Size {
        match self {
            TextTurn::Upright => size,
            TextTurn::Clockwise | TextTurn::CounterClockwise => {
                crate::geom::Size::new(size.h, size.w)
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DisplayList {
    items: Vec<Primitive>,
}

impl DisplayList {
    /// Adds a primitive. Empty and transparent ones are kept: a widget whose primitive count stays
    /// the same from frame to frame keeps its range in the renderer's buffer, while a count that
    /// changes (a meter falling to zero) would rebuild the whole window's list.
    pub fn push(&mut self, p: Primitive) {
        self.items.push(p);
    }

    pub fn fill(&mut self, rect: Rect, colour: Colour) {
        self.push(Primitive::Rect {
            rect,
            radii: Radii::ZERO,
            fill: Paint::Solid(colour),
            border: None,
        });
    }

    pub fn items(&self) -> &[Primitive] {
        &self.items
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// How many shapes the list draws: one per rectangle, shadow, image and surface (the renderer's
    /// marker where the surface's painter draws), one per glyph of a text; clip pushes and pops
    /// draw none.
    pub fn drawn_count(&self) -> usize {
        self.items
            .iter()
            .map(|p| match p {
                Primitive::Rect { .. }
                | Primitive::Line { .. }
                | Primitive::Shadow { .. }
                | Primitive::Image { .. }
                | Primitive::Surface { .. } => 1,
                Primitive::Text { runs, .. } => runs.iter().map(|r| r.glyphs.len()).sum(),
                Primitive::PushClip { .. } | Primitive::PopClip => 0,
            })
            .sum()
    }

    /// The area the list can touch, in the widget's coordinates. `None` when it draws nothing.
    ///
    /// Anti-aliasing reaches at most half a physical pixel past a shape's edge, into a pixel that a
    /// damage rectangle rounded out to whole pixels already holds, so shapes are not widened here.
    pub fn bounds(&self) -> Option<Rect> {
        let mut out: Option<Rect> = None;
        for p in &self.items {
            let r = match p {
                Primitive::Rect { rect, .. }
                | Primitive::Image { rect, .. }
                | Primitive::Surface { rect, .. } => *rect,
                Primitive::Shadow { rect, blur, .. } => rect.inset(-(3.0 * blur + 1.0)),
                Primitive::Line {
                    from, to, width, ..
                } => line_bounds(*from, *to, *width),
                // Accents and descenders can reach past the line box.
                Primitive::Text { rect, runs, .. } => {
                    let size = runs.iter().map(|r| r.size).fold(0.0, f32::max);
                    rect.inset(-0.3 * size)
                }
                Primitive::PushClip { .. } | Primitive::PopClip => continue,
            };
            out = Some(out.map_or(r, |o| o.union(&r)));
        }
        out
    }

    pub(crate) fn clear(&mut self) {
        self.items.clear();
    }

    pub(crate) fn len(&self) -> usize {
        self.items.len()
    }

    /// Moves every primitive from index `start` on by `by`.
    pub(crate) fn translate_from(&mut self, start: usize, by: Point) {
        for p in self.items.iter_mut().skip(start) {
            match p {
                Primitive::Rect { rect, .. }
                | Primitive::Shadow { rect, .. }
                | Primitive::Image { rect, .. }
                | Primitive::Surface { rect, .. }
                | Primitive::PushClip { rect, .. } => *rect = rect.translate(by),
                Primitive::Line { from, to, .. } => {
                    *from = from.offset(by);
                    *to = to.offset(by);
                }
                Primitive::Text { rect, origin, .. } => {
                    *rect = rect.translate(by);
                    *origin = origin.offset(by);
                }
                Primitive::PopClip => {}
            }
        }
    }
}

/// The rectangle a line of `width` from `from` to `to` can touch, its round ends included.
pub fn line_bounds(from: Point, to: Point, width: f32) -> Rect {
    let h = width.max(0.0) / 2.0;
    let (x0, x1) = (from.x.min(to.x) - h, from.x.max(to.x) + h);
    let (y0, y1) = (from.y.min(to.y) - h, from.y.max(to.y) + h);
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}
