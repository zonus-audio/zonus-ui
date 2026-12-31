//! Images the toolkit draws: decoded raster pixels (PNG) and vector drawings (SVG icons), the
//! latter rasterised at the exact pixel size they are drawn at so they stay sharp at every scale.
//!
//! Decoding and rasterising happen here, on the CPU; the renderer only uploads the pixels. The
//! app registers an image once with `Ui::add_image` and draws it by its `ImageId`.

use std::io::Cursor;

use resvg::{tiny_skia, usvg};

use crate::geom::Size;

/// A registered image. Ids are never reused, so a stale id draws nothing rather than another
/// image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ImageId(pub(crate) u64);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageError {
    Png(String),
    Svg(String),
    /// The pixel buffer does not hold `width * height` RGBA pixels, or a size is zero.
    Size {
        width: u32,
        height: u32,
        bytes: usize,
    },
}

impl std::fmt::Display for ImageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImageError::Png(e) => write!(f, "PNG: {e}"),
            ImageError::Svg(e) => write!(f, "SVG: {e}"),
            ImageError::Size {
                width,
                height,
                bytes,
            } => {
                write!(f, "{bytes} bytes cannot be a {width}x{height} RGBA image")
            }
        }
    }
}

impl std::error::Error for ImageError {}

/// RGBA8 pixels, premultiplied by alpha, rows top to bottom.
#[derive(Clone, PartialEq, Eq)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl std::fmt::Debug for Raster {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Raster({}x{})", self.width, self.height)
    }
}

impl Raster {
    /// From straight-alpha RGBA8 pixels.
    pub fn from_rgba(width: u32, height: u32, mut pixels: Vec<u8>) -> Result<Self, ImageError> {
        if width == 0 || height == 0 || pixels.len() != width as usize * height as usize * 4 {
            return Err(ImageError::Size {
                width,
                height,
                bytes: pixels.len(),
            });
        }
        for p in pixels.as_chunks_mut::<4>().0 {
            let a = u16::from(p[3]);
            for c in &mut p[..3] {
                *c = ((u16::from(*c) * a + 127) / 255) as u8;
            }
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    /// Decodes a PNG of any colour type and bit depth into 8-bit RGBA.
    pub fn from_png(bytes: &[u8]) -> Result<Self, ImageError> {
        let err = |e: png::DecodingError| ImageError::Png(e.to_string());
        let mut decoder = png::Decoder::new(Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().map_err(err)?;
        let size = reader
            .output_buffer_size()
            .ok_or_else(|| ImageError::Png("image too large".into()))?;
        let mut buf = vec![0; size];
        let info = reader.next_frame(&mut buf).map_err(err)?;
        buf.truncate(info.buffer_size());
        let rgba: Vec<u8> = match info.color_type {
            png::ColorType::Rgba => buf,
            png::ColorType::Rgb => buf
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect(),
            png::ColorType::GrayscaleAlpha => buf
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[0], p[0], p[1]])
                .collect(),
            png::ColorType::Grayscale => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
            // `normalize_to_color8` expands palettes; anything else is a decoder change.
            png::ColorType::Indexed => {
                return Err(ImageError::Png("palette was not expanded".into()));
            }
        };
        Self::from_rgba(info.width, info.height, rgba)
    }

    /// The pixels as straight-alpha RGBA8, as `from_rgba` takes them and as PNGs and the
    /// platforms' icons want them. A clear pixel comes back black.
    pub fn to_rgba(&self) -> Vec<u8> {
        let mut out = self.pixels.clone();
        for p in out.as_chunks_mut::<4>().0 {
            let a = u16::from(p[3]);
            for c in &mut p[..3] {
                *c = (u16::from(*c) * 255 + a / 2)
                    .checked_div(a)
                    .map_or(0, |v| v.min(255) as u8);
            }
        }
        out
    }

    /// The raster as a PNG, straight-alpha RGBA, 8 bits a channel.
    pub fn to_png(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, self.width, self.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .and_then(|mut w| w.write_image_data(&self.to_rgba()))
            .expect("encoding into memory");
        out
    }

    /// The pixel at (x, y), premultiplied RGBA.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = (y as usize * self.width as usize + x as usize) * 4;
        [
            self.pixels[i],
            self.pixels[i + 1],
            self.pixels[i + 2],
            self.pixels[i + 3],
        ]
    }
}

/// A parsed SVG drawing. Text in SVGs is not supported: icons carry none, and fonts would pull in
/// a font database.
pub struct Vector {
    // Boxed: a parsed tree is hundreds of bytes, a raster a few dozen.
    tree: Box<usvg::Tree>,
}

impl std::fmt::Debug for Vector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = self.natural_size();
        write!(f, "Vector({}x{})", s.w, s.h)
    }
}

impl Vector {
    pub fn from_svg(bytes: &[u8]) -> Result<Self, ImageError> {
        let tree = usvg::Tree::from_data(bytes, &usvg::Options::default())
            .map_err(|e| ImageError::Svg(e.to_string()))?;
        Ok(Self {
            tree: Box::new(tree),
        })
    }

    /// The size the SVG declares, in its own units.
    pub fn natural_size(&self) -> Size {
        let s = self.tree.size();
        Size::new(s.width(), s.height())
    }

    /// Renders the drawing stretched to exactly `width` x `height` pixels.
    pub fn rasterize(&self, width: u32, height: u32) -> Raster {
        let (width, height) = (width.max(1), height.max(1));
        let mut pixmap = tiny_skia::Pixmap::new(width, height).expect("a non-zero size");
        let natural = self.tree.size();
        let transform = tiny_skia::Transform::from_scale(
            width as f32 / natural.width(),
            height as f32 / natural.height(),
        );
        resvg::render(&self.tree, transform, &mut pixmap.as_mut());
        // tiny-skia's pixels are premultiplied RGBA8 already.
        Raster {
            width,
            height,
            pixels: pixmap.take(),
        }
    }
}

#[derive(Debug)]
pub enum ImageSource {
    Raster(Raster),
    Vector(Vector),
}

impl From<Raster> for ImageSource {
    fn from(r: Raster) -> Self {
        ImageSource::Raster(r)
    }
}

impl From<Vector> for ImageSource {
    fn from(v: Vector) -> Self {
        ImageSource::Vector(v)
    }
}

/// An app's icon, `icon` a square drawing to its edges, on Apple's grid `size` px square: the
/// artwork 824/1024 of it (rounded), rasterised at that size, centred, the margin clear, as every
/// icon in the Dock leaves it. The Dock's icon at run time (`Shell::set_app_icon`, 1024 px) and a
/// bundle's `.icns` at build time (16 to 1024 px) are this, so they match.
pub fn app_icon_raster(icon: &Vector, size: u32) -> Raster {
    let size = size.max(1);
    let art = ((size * 824 + 512) / 1024).max(1);
    let at = ((size - art) / 2) as usize;
    let drawn = icon.rasterize(art, art);
    let mut pixels = vec![0; (size * size * 4) as usize];
    let row = art as usize * 4;
    for (y, src) in drawn.pixels.chunks_exact(row).enumerate() {
        let start = ((at + y) * size as usize + at) * 4;
        pixels[start..start + row].copy_from_slice(src);
    }
    Raster {
        width: size,
        height: size,
        pixels,
    }
}

/// `app_icon_raster` as a PNG: what the Dock is given, and an `.iconset`'s files.
pub fn macos_app_icon_png(icon: &Vector, size: u32) -> Vec<u8> {
    app_icon_raster(icon, size).to_png()
}
