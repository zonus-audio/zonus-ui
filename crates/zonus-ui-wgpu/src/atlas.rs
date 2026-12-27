//! One texture holding every image and glyph a window draws, packed in shelves.
//!
//! Glyphs are rasterised by swash as coverage masks and stored as white with that coverage as
//! alpha, so the shape shader's tinted-image path colours them. Each glyph is keyed by font, size,
//! variation coordinates and a quarter-pixel horizontal offset.
//!
//! Raster images are stored once, at their own size, and scaled by the sampler. Vector images are
//! rasterised per drawn pixel size, so an icon is sampled one texel per pixel and stays sharp.
//! Entries never move: when the texture is full it doubles, and the old contents are copied over on
//! the GPU. Positions are kept in texels and divided by the texture size in the shader, so a growth
//! does not touch any instance.
//!
//! An image replaced under its id (`Ui::replace_image`) is uploaded again when next drawn: into
//! the texels it had while its size is the same (a streamed view replaced every frame takes no new
//! room), into a new place when the size changed.
//!
//! Nothing is evicted yet: a removed image, a replaced image's place at its old size, or a glyph
//! no longer drawn keeps its texels until the window closes.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hash, Hasher};

use swash::scale::{Render, ScaleContext, Source};
use swash::zeno::{Format, Vector};
use zonus_ui::{GlyphRun, ImageId, ImageSource, Raster, Ui};

/// Horizontal glyph positions are rasterised in quarters of a physical pixel.
pub const SUBPIXEL_STEPS: u32 = 4;

const INITIAL: u32 = 512;
const MAX: u32 = 4096;
/// Empty texels around every entry, so linear filtering never reads a neighbour.
const GUTTER: u32 = 1;

/// The atlas's hasher: a multiply-rotate over the key's integers (FxHash's). Its keys come from
/// our own fonts and images, not from anyone who could choose collisions, and SipHash took half of
/// a glyph's lookup when a frame placed thousands of clip names.
#[derive(Default)]
struct FastHasher(u64);

impl Hasher for FastHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut b = [0u8; 8];
            b[..chunk.len()].copy_from_slice(chunk);
            self.write_u64(u64::from_le_bytes(b));
        }
    }

    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }

    fn write_u32(&mut self, n: u32) {
        self.write_u64(u64::from(n));
    }

    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Image {
        image: ImageId,
        /// The rasterised size for a vector image; zero for a raster image.
        width: u32,
        height: u32,
    },
    Glyph {
        font: u64,
        index: u32,
        glyph: u32,
        /// The size in physical pixels, in 1/64ths.
        size: u32,
        coords: u64,
        subpixel: u32,
    },
}

/// Where an entry sits in the texture, and for a glyph, where its mask sits relative to the
/// glyph's origin on the baseline (in physical pixels, y up).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Entry {
    pub uv: [f32; 4],
    pub left: i32,
    pub top: i32,
}

struct Shelf {
    y: u32,
    height: u32,
    x: u32,
}

pub struct Atlas {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    size: u32,
    shelves: Vec<Shelf>,
    entries: HashMap<Key, Entry, BuildHasherDefault<FastHasher>>,
    /// The `Ui::image_version` each image entry was uploaded at.
    versions: HashMap<Key, u64, BuildHasherDefault<FastHasher>>,
    scaler: ScaleContext,
    /// Bumped whenever the texture is replaced, so bind groups know to follow.
    pub generation: u64,
}

impl Atlas {
    pub fn new(device: &wgpu::Device) -> Self {
        let (texture, view) = Self::texture(device, INITIAL);
        Self {
            texture,
            view,
            size: INITIAL,
            shelves: Vec::new(),
            entries: HashMap::default(),
            versions: HashMap::default(),
            scaler: ScaleContext::new(),
            generation: 0,
        }
    }

    fn texture(device: &wgpu::Device, size: u32) -> (wgpu::Texture, wgpu::TextureView) {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("zonus-ui atlas"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // Not sRGB: colours are blended as they are written, like everything else.
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        (texture, view)
    }

    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    pub fn size(&self) -> u32 {
        self.size
    }

    /// How many images and glyphs the atlas holds.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The texel rectangle `[x, y, w, h]` of `image` drawn at `pixels` (physical) size, uploading
    /// it first if needed: when it is new to the atlas, or was replaced since it was uploaded
    /// (rewritten in place while its size is the same). `None` if the image is unknown or does
    /// not fit even the largest texture.
    pub fn get(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        ui: &Ui,
        image: ImageId,
        pixels: (u32, u32),
    ) -> Option<[f32; 4]> {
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
        let cached = self.entries.get(&key).map(|e| e.uv);
        if let Some(uv) = cached
            && self.versions.get(&key).copied().unwrap_or(0) == version
        {
            return Some(uv);
        }
        let rasterised;
        let raster: &Raster = match source {
            ImageSource::Raster(r) => r,
            ImageSource::Vector(v) => {
                rasterised = v.rasterize(width, height);
                &rasterised
            }
        };
        let uv = match cached {
            // Replaced at the same size: the same texels, no new room.
            Some(uv) if uv[2] as u32 == raster.width && uv[3] as u32 == raster.height => {
                self.write(queue, uv[0] as u32, uv[1] as u32, raster);
                uv
            }
            _ => self.store(device, queue, raster)?,
        };
        self.entries.insert(
            key,
            Entry {
                uv,
                left: 0,
                top: 0,
            },
        );
        if version == 0 {
            self.versions.remove(&key);
        } else {
            self.versions.insert(key, version);
        }
        Some(uv)
    }

    /// The mask of `glyph` of `run` at `size_px` physical pixels, offset right by `subpixel` steps
    /// of a quarter pixel, rasterising and uploading it first if needed. A glyph with no outline
    /// (a space) has an empty `uv`. `None` if the font cannot be read or the atlas is full.
    /// What a run's glyphs share in their key (its variation coordinates), worked out once for
    /// the run rather than for each glyph.
    pub fn run_key(run: &GlyphRun) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        run.coords.hash(&mut h);
        h.finish()
    }

    /// A glyph of `run`, `run_key` its `Atlas::run_key`.
    #[allow(clippy::too_many_arguments)]
    pub fn glyph(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        run: &GlyphRun,
        run_key: u64,
        glyph: u32,
        size_px: f32,
        subpixel: u32,
    ) -> Option<Entry> {
        let key = Key::Glyph {
            font: run.font.data.id(),
            index: run.font.index,
            glyph,
            size: (size_px * 64.0).round() as u32,
            coords: run_key,
            subpixel,
        };
        if let Some(&e) = self.entries.get(&key) {
            return Some(e);
        }
        let font = swash::FontRef::from_index(run.font.data.data(), run.font.index as usize)?;
        let mut scaler = self
            .scaler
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
        let uv = if p.width == 0 || p.height == 0 {
            [0.0; 4]
        } else {
            // White, with the coverage as alpha: premultiplied, every channel is the coverage.
            let pixels = image.data.iter().flat_map(|&a| [a, a, a, a]).collect();
            let mask = Raster {
                width: p.width,
                height: p.height,
                pixels,
            };
            self.store(device, queue, &mask)?
        };
        let entry = Entry {
            uv,
            left: p.left,
            top: p.top,
        };
        self.entries.insert(key, entry);
        Some(entry)
    }

    /// Uploads premultiplied pixels into a free place and returns their texel rectangle.
    fn store(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        raster: &Raster,
    ) -> Option<[f32; 4]> {
        let (x, y) = self.allocate(device, queue, raster.width, raster.height)?;
        self.write(queue, x, y, raster);
        Some([
            x as f32,
            y as f32,
            raster.width as f32,
            raster.height as f32,
        ])
    }

    /// Uploads premultiplied pixels to the texels at (`x`, `y`).
    fn write(&self, queue: &wgpu::Queue, x: u32, y: u32, raster: &Raster) {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            &raster.pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(raster.width * 4),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: raster.width,
                height: raster.height,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Finds room for `w` x `h` texels, growing the texture as needed.
    fn allocate(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        w: u32,
        h: u32,
    ) -> Option<(u32, u32)> {
        let (w, h) = (w + GUTTER, h + GUTTER);
        if w > MAX || h > MAX {
            return None;
        }
        loop {
            // The lowest shelf that is tall enough and has room, so small glyphs do not fill the
            // shelves of large images; shelves are not reshaped.
            let size = self.size;
            if let Some(shelf) = self
                .shelves
                .iter_mut()
                .filter(|s| s.height >= h && s.x + w <= size)
                .min_by_key(|s| s.height)
            {
                let at = (shelf.x, shelf.y);
                shelf.x += w;
                return Some(at);
            }
            let top = self.shelves.last().map_or(0, |s| s.y + s.height);
            if top + h <= self.size && w <= self.size {
                self.shelves.push(Shelf {
                    y: top,
                    height: h,
                    x: w,
                });
                return Some((0, top));
            }
            if self.size >= MAX {
                return None;
            }
            self.grow(device, queue);
        }
    }

    /// Doubles the texture and copies the old contents to the same texels.
    fn grow(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let size = (self.size * 2).min(MAX);
        let (texture, view) = Self::texture(device, size);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("zonus-ui atlas growth"),
        });
        encoder.copy_texture_to_texture(
            self.texture.as_image_copy(),
            texture.as_image_copy(),
            wgpu::Extent3d {
                width: self.size,
                height: self.size,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([encoder.finish()]);
        self.texture = texture;
        self.view = view;
        self.size = size;
        self.generation += 1;
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::Gpu;

    /// The texels of `rect` (`[x, y, w, h]`, as `Atlas::get` gives it), read back from the GPU.
    fn read(gpu: &Gpu, atlas: &Atlas, rect: [f32; 4]) -> Raster {
        let [x, y, w, h] = rect.map(|v| v as u32);
        let row = (w * 4).div_ceil(256) * 256;
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("atlas readback"),
            size: u64::from(row * h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &atlas.texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        gpu.queue.submit([encoder.finish()]);
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.expect("map the readback"));
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll the GPU");
        let data = buffer
            .slice(..)
            .get_mapped_range()
            .expect("mapped")
            .to_vec();
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        for r in 0..h {
            pixels.extend_from_slice(&data[(r * row) as usize..][..(w * 4) as usize]);
        }
        Raster {
            width: w,
            height: h,
            pixels,
        }
    }

    /// Frame `n` of a stream: one colour of its own, its first and last texels marked apart.
    fn frame(width: u32, height: u32, n: u32) -> Raster {
        let mut pixels =
            [n as u8, 255 - n as u8, (n * 7) as u8, 255].repeat((width * height) as usize);
        pixels[..4].copy_from_slice(&[255, 255, 255, 255]);
        let end = pixels.len();
        pixels[end - 4..].copy_from_slice(&[0, 0, 0, 255]);
        Raster {
            width,
            height,
            pixels,
        }
    }

    fn pixel(r: &Raster, x: u32, y: u32) -> [u8; 4] {
        r.pixels[((y * r.width + x) * 4) as usize..][..4]
            .try_into()
            .unwrap()
    }

    #[test]
    fn a_streamed_image_replaced_each_frame_is_rewritten_in_place() {
        // A JSFX software view on a Retina screen: 1200 x 800, a frame replaced 200 times. Added
        // anew each frame it filled the atlas by frame 15 and drew nothing after.
        let gpu = Gpu::headless().expect("these tests need a GPU");
        let mut ui = Ui::new(Instant::now());
        let (w, h) = (1200, 800);
        let id = ui.add_image(frame(w, h, 0));
        let mut atlas = Atlas::new(&gpu.device);
        let first = atlas
            .get(&gpu.device, &gpu.queue, &ui, id, (w, h))
            .expect("the first frame fits");
        let (size, held, shelves) = (atlas.size(), atlas.len(), atlas.shelves.len());
        let generation = atlas.generation;
        for n in 1..200 {
            assert!(ui.replace_image(id, frame(w, h, n)));
            let uv = atlas.get(&gpu.device, &gpu.queue, &ui, id, (w, h));
            assert_eq!(uv, Some(first), "frame {n} is drawn, from the same texels");
            assert_eq!(
                (
                    atlas.size(),
                    atlas.len(),
                    atlas.shelves.len(),
                    atlas.generation
                ),
                (size, held, shelves, generation),
                "frame {n} took no new room"
            );
            if n % 50 == 49 {
                let back = read(&gpu, &atlas, first);
                let want = frame(w, h, n);
                for (x, y) in [(0, 0), (1, 0), (600, 400), (w - 2, h - 1), (w - 1, h - 1)] {
                    assert_eq!(
                        pixel(&back, x, y),
                        pixel(&want, x, y),
                        "frame {n} at ({x}, {y})"
                    );
                }
            }
        }
    }

    #[test]
    fn a_replaced_image_of_another_size_gets_a_new_place() {
        let gpu = Gpu::headless().expect("these tests need a GPU");
        let mut ui = Ui::new(Instant::now());
        let id = ui.add_image(frame(30, 20, 1));
        let mut atlas = Atlas::new(&gpu.device);
        let a = atlas
            .get(&gpu.device, &gpu.queue, &ui, id, (30, 20))
            .unwrap();
        ui.replace_image(id, frame(40, 10, 2));
        let b = atlas
            .get(&gpu.device, &gpu.queue, &ui, id, (40, 10))
            .unwrap();
        assert_eq!((b[2], b[3]), (40.0, 10.0), "the new size");
        assert_ne!(
            (a[0], a[1]),
            (b[0], b[1]),
            "elsewhere: the old place is too small"
        );
        let back = read(&gpu, &atlas, b);
        assert_eq!(pixel(&back, 5, 5), pixel(&frame(40, 10, 2), 5, 5));
        assert_eq!(
            atlas.get(&gpu.device, &gpu.queue, &ui, id, (40, 10)),
            Some(b),
            "and found there again without another upload"
        );
        assert_eq!(
            atlas.len(),
            1,
            "one entry for the image, not one per size it had"
        );
    }

    #[test]
    fn a_replaced_vector_image_is_rasterised_again_where_it_was() {
        let svg = |colour: &str| {
            zonus_ui::Vector::from_svg(
                format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="{colour}"/></svg>"#
                )
                .as_bytes(),
            )
            .unwrap()
        };
        let gpu = Gpu::headless().expect("these tests need a GPU");
        let mut ui = Ui::new(Instant::now());
        let id = ui.add_image(svg("red"));
        let mut atlas = Atlas::new(&gpu.device);
        let a = atlas
            .get(&gpu.device, &gpu.queue, &ui, id, (16, 16))
            .unwrap();
        ui.replace_image(id, svg("blue"));
        let b = atlas
            .get(&gpu.device, &gpu.queue, &ui, id, (16, 16))
            .unwrap();
        assert_eq!(a, b, "the same pixel size: the same texels");
        assert_eq!(pixel(&read(&gpu, &atlas, b), 8, 8), [0, 0, 255, 255]);
    }
}
