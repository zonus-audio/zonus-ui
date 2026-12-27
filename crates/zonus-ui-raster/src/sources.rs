//! What text and images are made of, on the CPU: glyph coverage masks from swash (as
//! `zonus-ui-wgpu`'s atlas rasterises them, unhinted, a quarter pixel apart horizontally) and image
//! pixels (a raster as it is, a vector image rasterised at the pixel size it is drawn), cached.

use std::collections::HashMap;

use swash::scale::{Render, ScaleContext, Source};
use swash::zeno::{Format, Vector};
use zonus_ui::{GlyphRun, ImageId, ImageSource, Ui};

/// Horizontal glyph positions are rasterised in quarters of a physical pixel (the atlas's steps).
pub const SUBPIXEL_STEPS: u32 = 4;

/// Premultiplied RGBA8 texels, rows top to bottom; for a glyph, every channel its coverage.
pub struct Texels {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    /// A glyph's mask relative to its origin on the baseline (physical pixels, y up).
    pub left: i32,
    pub top: i32,
}

impl Texels {
    /// The texel at (u, v) in texel space (a texel's centre at i + 0.5), bilinear and clamped half
    /// a texel inside, as the GPU's sampler reads the atlas: 0..1 premultiplied channels.
    pub fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let (w, h) = (self.width as f32, self.height as f32);
        let u = u.clamp(0.5, (w - 0.5).max(0.5)) - 0.5;
        let v = v.clamp(0.5, (h - 0.5).max(0.5)) - 0.5;
        let (x0, y0) = (u.floor() as u32, v.floor() as u32);
        let (fx, fy) = (u - x0 as f32, v - y0 as f32);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let at = |x: u32, y: u32, c: usize| {
            f32::from(self.pixels[((y * self.width + x) * 4) as usize + c]) / 255.0
        };
        let mut out = [0.0; 4];
        for (c, o) in out.iter_mut().enumerate() {
            let top = at(x0, y0, c) * (1.0 - fx) + at(x1, y0, c) * fx;
            let bottom = at(x0, y1, c) * (1.0 - fx) + at(x1, y1, c) * fx;
            *o = top * (1.0 - fy) + bottom * fy;
        }
        out
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Image {
        image: ImageId,
        width: u32,
        height: u32,
    },
    Glyph {
        font: u64,
        index: u32,
        glyph: u32,
        size: u32,
        coords: u64,
        subpixel: u32,
    },
}

#[derive(Default)]
pub struct Sources {
    scaler: ScaleContext,
    /// `None`: tried, and there is nothing to draw (a space, an unknown image).
    entries: HashMap<Key, Option<Texels>>,
    /// The `Ui::image_version` each image entry was made at, when not 0.
    versions: HashMap<Key, u64>,
}

impl Sources {
    /// What a run's glyphs share in their key: its variation coordinates.
    pub fn run_key(run: &GlyphRun) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        run.coords.hash(&mut h);
        h.finish()
    }

    /// The mask of `glyph` of `run` at `size_px` physical pixels, offset right by `subpixel`
    /// quarters of a pixel.
    pub fn glyph(
        &mut self,
        run: &GlyphRun,
        run_key: u64,
        glyph: u32,
        size_px: f32,
        subpixel: u32,
    ) -> Option<&Texels> {
        let key = Key::Glyph {
            font: run.font.data.id(),
            index: run.font.index,
            glyph,
            size: (size_px * 64.0).round() as u32,
            coords: run_key,
            subpixel,
        };
        if !self.entries.contains_key(&key) {
            let made = Self::render_glyph(&mut self.scaler, run, glyph, size_px, subpixel);
            self.entries.insert(key, made);
        }
        self.entries.get(&key).and_then(Option::as_ref)
    }

    fn render_glyph(
        scaler: &mut ScaleContext,
        run: &GlyphRun,
        glyph: u32,
        size_px: f32,
        subpixel: u32,
    ) -> Option<Texels> {
        let font = swash::FontRef::from_index(run.font.data.data(), run.font.index as usize)?;
        let mut scaler = scaler
            .builder(font)
            .size(size_px)
            .hint(false)
            .normalized_coords(run.coords.iter())
            .build();
        let offset = subpixel as f32 / SUBPIXEL_STEPS as f32;
        let image = Render::new(&[Source::Outline])
            .format(Format::Alpha)
            .offset(Vector::new(offset, 0.0))
            .render(&mut scaler, u16::try_from(glyph).ok()?)?;
        let p = image.placement;
        if p.width == 0 || p.height == 0 {
            return None;
        }
        Some(Texels {
            width: p.width,
            height: p.height,
            pixels: image.data.iter().flat_map(|&a| [a, a, a, a]).collect(),
            left: p.left,
            top: p.top,
        })
    }

    /// `image` drawn at `pixels` (physical) size: a raster as it is, a vector image rasterised
    /// at that size. Made again when the image was replaced (`Ui::replace_image`) since.
    pub fn image(&mut self, ui: &Ui, image: ImageId, pixels: (u32, u32)) -> Option<&Texels> {
        let source = ui.image(image)?;
        let (width, height) = match source {
            ImageSource::Raster(_) => (0, 0),
            ImageSource::Vector(_) => (pixels.0.max(1), pixels.1.max(1)),
        };
        let key = Key::Image {
            image,
            width,
            height,
        };
        let version = ui.image_version(image).unwrap_or(0);
        if self.versions.get(&key).copied().unwrap_or(0) != version {
            self.entries.remove(&key);
        }
        if version == 0 {
            self.versions.remove(&key);
        } else {
            self.versions.insert(key, version);
        }
        self.entries
            .entry(key)
            .or_insert_with(|| {
                let raster = match source {
                    ImageSource::Raster(r) => r.clone(),
                    ImageSource::Vector(v) => v.rasterize(width, height),
                };
                (raster.width > 0 && raster.height > 0).then_some(Texels {
                    width: raster.width,
                    height: raster.height,
                    pixels: raster.pixels,
                    left: 0,
                    top: 0,
                })
            })
            .as_ref()
    }
}
