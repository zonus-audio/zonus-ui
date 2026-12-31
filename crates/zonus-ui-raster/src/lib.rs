//! A CPU renderer of the toolkit: a window's display lists drawn into a pixel buffer the caller
//! owns, with no GPU — for a picture a host shows as pixels (a device's mini view in a mixer slot),
//! a thumbnail, or a test without a graphics device.
//!
//! It draws what `zonus-ui-wgpu` draws: its shape shader is ported function for function
//! (`shade.rs`), glyphs come from swash as the atlas makes them, images are sampled as the atlas's
//! sampler reads them, and widgets are visited in the same paint order with the same clips. The
//! difference is the blending's precision: the GPU rounds to eight bits after every shape, this
//! keeps floats until the end, so an edge may differ by a few levels in 255. `Primitive::Surface`
//! (an app's own GPU drawing) has no meaning here and is left empty.
//!
//! `render` allocates only to grow its buffers and caches; a second render of the same size and
//! the same glyphs allocates nothing.

mod shade;
mod sources;

use zonus_ui::{
    Colour, GlyphRun, Paint, Point, Primitive, Radii, Rect, Size, TextTurn, Ui, WidgetId, WindowKey,
};

use shade::{Rgba, colour, coverage, erf, mix, over, premultiply, scaled, sd_box, sd_segment};
use sources::{SUBPIXEL_STEPS, Sources};

/// The order of a pixel's four bytes in the buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelOrder {
    Rgba,
    /// B, G, R, A: what `mini-view/1` and most platform bitmaps want.
    Bgra,
}

/// A buffer the caller owns: `height` rows of `stride` bytes, four bytes a pixel, straight
/// (not premultiplied) alpha.
pub struct Target<'a> {
    pub pixels: &'a mut [u8],
    pub width: u32,
    pub height: u32,
    pub stride: usize,
    pub order: PixelOrder,
}

/// The renderer: its pixel accumulator and its glyph and image caches, kept between renders.
#[derive(Default)]
pub struct Rasterizer {
    acc: Vec<Rgba>,
    sources: Sources,
    /// A widget's clip stack, kept so a render does not make one per widget.
    clips: Vec<(Rect, f32)>,
}

/// One pass over a target: its size, scale and accumulator.
struct Canvas<'a> {
    acc: &'a mut [Rgba],
    width: u32,
    height: u32,
    scale: f32,
}

impl Canvas<'_> {
    /// Every pixel whose centre lies in `bounds` (logical), `f` of the centre in logical
    /// coordinates blended over it. The GPU rasterises a quad the same way.
    fn fill(&mut self, bounds: Rect, mut f: impl FnMut([f32; 2]) -> Rgba) {
        if bounds.w <= 0.0 || bounds.h <= 0.0 {
            return;
        }
        let s = self.scale;
        let span = |a: f32, b: f32, max: u32| {
            let lo = (a * s - 0.5).ceil().max(0.0) as u32;
            let hi = ((b * s - 0.5).ceil().max(0.0) as u32).min(max);
            (lo, hi)
        };
        let (x0, x1) = span(bounds.x, bounds.x + bounds.w, self.width);
        let (y0, y1) = span(bounds.y, bounds.y + bounds.h, self.height);
        for y in y0..y1 {
            let py = (y as f32 + 0.5) / s;
            for x in x0..x1 {
                let src = f([(x as f32 + 0.5) / s, py]);
                if src[3] > 0.0 || src[0] > 0.0 || src[1] > 0.0 || src[2] > 0.0 {
                    over(&mut self.acc[(y * self.width + x) as usize], src);
                }
            }
        }
    }
}

fn rect4(r: Rect) -> [f32; 4] {
    [r.x, r.y, r.w, r.h]
}

fn radii4(r: Radii) -> [f32; 4] {
    [r.top_left, r.top_right, r.bottom_right, r.bottom_left]
}

impl Rasterizer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Draws window `key` of `ui`, as of its last frame, at the window's scale into `target`, over
    /// `background` (straight, 0xRRGGBBAA). The target's size is in physical pixels; what lies
    /// outside it is cut. False, and nothing written, when the window is unknown or the buffer is
    /// too small for its size and stride.
    pub fn render(&mut self, ui: &Ui, key: WindowKey, background: Colour, target: Target) -> bool {
        let (w, h) = (target.width, target.height);
        let Some(scale) = ui.scale(key) else {
            return false;
        };
        if w == 0
            || h == 0
            || target.stride < w as usize * 4
            || target.pixels.len() < target.stride * (h as usize - 1) + w as usize * 4
        {
            return false;
        }
        let bg = premultiply(colour(background.0));
        self.acc.clear();
        self.acc.resize((w * h) as usize, bg);
        let mut canvas = Canvas {
            acc: &mut self.acc,
            width: w,
            height: h,
            scale,
        };
        for id in ui.paint_order(key) {
            draw_widget(ui, id, &mut canvas, &mut self.sources, &mut self.clips);
        }
        for y in 0..h {
            let row = &mut target.pixels[y as usize * target.stride..][..w as usize * 4];
            for (px, a) in row
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(&self.acc[(y * w) as usize..][..w as usize])
            {
                // Back to straight alpha.
                let alpha = a[3].clamp(0.0, 1.0);
                let un = |c: f32| {
                    let v = if alpha > 0.0 { c / alpha } else { 0.0 };
                    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
                };
                let (r, g, b) = (un(a[0]), un(a[1]), un(a[2]));
                let a8 = (alpha * 255.0 + 0.5) as u8;
                px.copy_from_slice(&match target.order {
                    PixelOrder::Rgba => [r, g, b, a8],
                    PixelOrder::Bgra => [b, g, r, a8],
                });
            }
        }
        true
    }

    /// `render` into a new RGBA buffer the window's size at its scale, for a test or a thumbnail.
    pub fn render_rgba(
        &mut self,
        ui: &Ui,
        key: WindowKey,
        background: Colour,
    ) -> Option<(u32, u32, Vec<u8>)> {
        let size: Size = ui.window_size(key)?;
        let scale = ui.scale(key)?;
        let (w, h) = (
            ((size.w * scale).round() as u32).max(1),
            ((size.h * scale).round() as u32).max(1),
        );
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let target = Target {
            pixels: &mut pixels,
            width: w,
            height: h,
            stride: w as usize * 4,
            order: PixelOrder::Rgba,
        };
        self.render(ui, key, background, target)
            .then_some((w, h, pixels))
    }
}

/// A widget's primitives, its clip starting as what its ancestors cut it to and following the
/// list's pushes and pops (`zonus-ui-wgpu`'s `Source::instances`).
fn draw_widget(
    ui: &Ui,
    id: WidgetId,
    canvas: &mut Canvas,
    sources: &mut Sources,
    clips: &mut Vec<(Rect, f32)>,
) {
    let (Some(rect), Some(base), Some(list)) =
        (ui.rect(id), ui.paint_clip(id), ui.display_list(id))
    else {
        return;
    };
    let origin = rect.origin();
    let scale = canvas.scale;
    clips.clear();
    clips.push((base, 0.0));
    for item in list.items() {
        let (clip, clip_radius) = *clips.last().expect("never empty");
        let clip4 = rect4(clip);
        let clip_cover = |p: [f32; 2]| coverage(sd_box(p, clip4, [clip_radius; 4]), scale);
        match item {
            Primitive::PushClip { rect: r, radius } => {
                let r = r.translate(origin);
                let cut = r.intersect(&clip);
                // One rounded rectangle: the radius of whichever clip is inside the other, none
                // when neither is.
                let radius = if clip.contains_rect(&r) {
                    *radius
                } else if r.contains_rect(&clip) {
                    clip_radius
                } else {
                    0.0
                };
                clips.push((cut, radius));
            }
            Primitive::PopClip => {
                if clips.len() > 1 {
                    clips.pop();
                }
            }
            Primitive::Rect {
                rect: r,
                radii,
                fill,
                border,
            } => {
                let shape = r.translate(origin);
                let (s4, r4) = (rect4(shape), radii4(*radii));
                let (c0, c1, gradient) = match fill {
                    Paint::Solid(c) => (colour(c.0), colour(c.0), None),
                    Paint::Linear {
                        from,
                        to,
                        start,
                        end,
                    } => {
                        let (f, t) = (from.offset(origin), to.offset(origin));
                        (colour(start.0), colour(end.0), Some((f, t)))
                    }
                };
                let (bw, bc) = border.map_or((0.0, premultiply([0.0; 4])), |b| {
                    (b.width, premultiply(colour(b.colour.0)))
                });
                let bounds = shape.inset(-1.0).intersect(&clip.inset(-1.0));
                canvas.fill(bounds, |p| {
                    let mut fill = c0;
                    if let Some((f, t)) = gradient {
                        let g = [t.x - f.x, t.y - f.y];
                        let len2 = g[0] * g[0] + g[1] * g[1];
                        if len2 > 0.0 {
                            let k = (((p[0] - f.x) * g[0] + (p[1] - f.y) * g[1]) / len2)
                                .clamp(0.0, 1.0);
                            fill = mix(c0, c1, k);
                        }
                    }
                    let d = sd_box(p, s4, r4);
                    let outer = coverage(d, scale);
                    let mut inner = outer;
                    if bw > 0.0 {
                        let inset = [
                            s4[0] + bw,
                            s4[1] + bw,
                            (s4[2] - 2.0 * bw).max(0.0),
                            (s4[3] - 2.0 * bw).max(0.0),
                        ];
                        let ir = r4.map(|v| (v - bw).max(0.0));
                        inner = coverage(sd_box(p, inset, ir), scale).min(outer);
                    }
                    let f = scaled(premultiply(fill), inner);
                    let b = scaled(bc, outer - inner);
                    scaled(
                        [f[0] + b[0], f[1] + b[1], f[2] + b[2], f[3] + b[3]],
                        clip_cover(p),
                    )
                });
            }
            Primitive::Shadow {
                rect: r,
                radii,
                blur,
                colour: c,
            } => {
                let shape = r.translate(origin);
                let (s4, r4) = (rect4(shape), radii4(*radii));
                let sigma = blur.max(0.001);
                let col = premultiply(colour(c.0));
                let bounds = shape
                    .inset(-(3.0 * blur + 1.0))
                    .intersect(&clip.inset(-1.0));
                canvas.fill(bounds, |p| {
                    let d = sd_box(p, s4, r4);
                    let a = 0.5 * (1.0 - erf(d / (sigma * std::f32::consts::SQRT_2)));
                    scaled(col, a * clip_cover(p))
                });
            }
            Primitive::Line {
                from,
                to,
                width,
                colour: c,
            } => {
                let (a, b) = (from.offset(origin), to.offset(origin));
                let col = premultiply(colour(c.0));
                let half = width / 2.0;
                let bounds = zonus_ui::display_line_bounds(a, b, *width)
                    .inset(-1.0)
                    .intersect(&clip.inset(-1.0));
                canvas.fill(bounds, |p| {
                    let d = sd_segment(p, [a.x, a.y], [b.x, b.y], half);
                    scaled(col, coverage(d, scale) * clip_cover(p))
                });
            }
            Primitive::Image {
                rect: r,
                image,
                radii,
                tint,
            } => {
                let tint = tint.filter(|_| !ui.image_keeps_colours(*image));
                let shape = r.translate(origin);
                let pixels = (
                    (shape.w * scale).round() as u32,
                    (shape.h * scale).round() as u32,
                );
                let Some(tex) = sources.image(ui, *image, pixels) else {
                    continue;
                };
                let (s4, r4) = (rect4(shape), radii4(*radii));
                let tint = tint.map(|t| premultiply(colour(t.0)));
                let bounds = shape.inset(-1.0).intersect(&clip.inset(-1.0));
                canvas.fill(bounds, |p| {
                    let f = [
                        (p[0] - s4[0]) / s4[2].max(1e-4),
                        (p[1] - s4[1]) / s4[3].max(1e-4),
                    ];
                    let texel = tex.sample(f[0] * tex.width as f32, f[1] * tex.height as f32);
                    let cover = coverage(sd_box(p, s4, r4), scale) * clip_cover(p);
                    match tint {
                        Some(t) => scaled(t, texel[3] * cover),
                        None => scaled(texel, cover),
                    }
                });
            }
            Primitive::Text {
                rect: r,
                origin: at,
                runs,
                turn,
            } => {
                let text_origin = origin.offset(*at);
                draw_text(
                    canvas,
                    sources,
                    text_origin,
                    r.size(),
                    *turn,
                    runs,
                    clip,
                    clip_radius,
                );
            }
            Primitive::Surface { .. } => {}
        }
    }
}

/// Each glyph a tinted image of its mask, placed as `zonus-ui-wgpu` places it: the baseline on the
/// physical pixel grid, horizontally a quarter pixel, turned text in whole pixels of the turned box.
#[allow(clippy::too_many_arguments)]
fn draw_text(
    canvas: &mut Canvas,
    sources: &mut Sources,
    origin: Point,
    size: Size,
    turn: TextTurn,
    runs: &[GlyphRun],
    clip: Rect,
    clip_radius: f32,
) {
    let scale = canvas.scale;
    let (ox, oy) = ((origin.x * scale).round(), (origin.y * scale).round());
    let (box_w, box_h) = ((size.w * scale).round(), (size.h * scale).round());
    let sideways = turn != TextTurn::Upright;
    let clip4 = rect4(clip);
    for run in runs {
        let run_key = Sources::run_key(run);
        let size_px = run.size * scale;
        let col = premultiply(colour(run.colour.0));
        for g in &run.glyphs {
            let (x, y) = if sideways {
                (g.x * scale, (g.y * scale).round())
            } else {
                ((origin.x + g.x) * scale, ((origin.y + g.y) * scale).round())
            };
            let whole = x.floor();
            let subpixel =
                (((x - whole) * SUBPIXEL_STEPS as f32).floor() as u32).min(SUBPIXEL_STEPS - 1);
            let Some(tex) = sources.glyph(run, run_key, g.id, size_px, subpixel) else {
                continue;
            };
            let (gx, gy, gw, gh) = (
                whole + tex.left as f32,
                y - tex.top as f32,
                tex.width as f32,
                tex.height as f32,
            );
            let quad = match turn {
                TextTurn::Upright => [gx, gy, gw, gh],
                // Upright (x, y) goes to (box_w - y, x) in the turned box.
                TextTurn::Clockwise => [ox + box_w - gy - gh, oy + gx, gh, gw],
                TextTurn::CounterClockwise => [ox + gy, oy + box_h - gx - gw, gh, gw],
            };
            let shape = Rect::new(
                quad[0] / scale,
                quad[1] / scale,
                quad[2] / scale,
                quad[3] / scale,
            );
            let s4 = rect4(shape);
            canvas.fill(shape.intersect(&clip), |p| {
                let mut f = [
                    (p[0] - s4[0]) / s4[2].max(1e-4),
                    (p[1] - s4[1]) / s4[3].max(1e-4),
                ];
                match turn {
                    TextTurn::Clockwise => f = [f[1], 1.0 - f[0]],
                    TextTurn::CounterClockwise => f = [1.0 - f[1], f[0]],
                    TextTurn::Upright => {}
                }
                let texel = tex.sample(f[0] * tex.width as f32, f[1] * tex.height as f32);
                let cover = coverage(sd_box(p, s4, [0.0; 4]), scale)
                    * coverage(sd_box(p, clip4, [clip_radius; 4]), scale);
                scaled(col, texel[3] * cover)
            });
        }
    }
}
