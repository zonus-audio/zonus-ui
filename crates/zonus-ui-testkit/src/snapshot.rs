//! Snapshots: what a test produced, compared with a reference committed beside the tests, in
//! `tests/snapshots/` of the crate whose test it is.
//!
//! A mismatch, or a missing reference, fails the test and writes what the test got beside the
//! reference as `<name>.new.<ext>` for a look. `ZONUS_UI_UPDATE_SNAPSHOTS=1` writes the
//! references instead: that is how one is accepted, and the diff then shows in review.

use std::path::{Path, PathBuf};

/// The environment variable that accepts what the tests produce as the new references.
pub const UPDATE: &str = "ZONUS_UI_UPDATE_SNAPSHOTS";

pub(crate) fn updating() -> bool {
    std::env::var_os(UPDATE).is_some_and(|v| v != "0")
}

/// `<dir>/tests/snapshots/<name>.<ext>`.
pub fn reference_path(manifest_dir: &str, name: &str, ext: &str) -> PathBuf {
    Path::new(manifest_dir)
        .join("tests")
        .join("snapshots")
        .join(format!("{name}.{ext}"))
}

/// Where a mismatching result is written: `<name>.new.<ext>` beside the reference.
pub fn new_path(reference: &Path) -> PathBuf {
    let ext = reference
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_default();
    reference.with_extension(format!("new.{ext}"))
}

pub(crate) fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// Compares `actual` with the text reference at `reference`. On a mismatch the error says where
/// the two first differ.
pub fn check_text(reference: &Path, actual: &str) -> Result<(), String> {
    check_text_as(reference, actual, updating())
}

/// `check_text`, accepting `actual` as the reference when `update`.
pub fn check_text_as(reference: &Path, actual: &str, update: bool) -> Result<(), String> {
    let fresh = new_path(reference);
    if update {
        let _ = std::fs::remove_file(&fresh);
        return write(reference, actual.as_bytes());
    }
    let Ok(expected) = std::fs::read_to_string(reference) else {
        write(&fresh, actual.as_bytes())?;
        return Err(format!(
            "no reference {}; what the test got is in {} (accept it with {UPDATE}=1)",
            reference.display(),
            fresh.display()
        ));
    };
    if expected == actual {
        let _ = std::fs::remove_file(&fresh);
        return Ok(());
    }
    write(&fresh, actual.as_bytes())?;
    let (e, a): (Vec<&str>, Vec<&str>) = (expected.lines().collect(), actual.lines().collect());
    let line = e
        .iter()
        .zip(&a)
        .position(|(x, y)| x != y)
        .unwrap_or(e.len().min(a.len()));
    Err(format!(
        "{} differs from what the test got ({}), first at line {}:\n  expected: {:?}\n  got:      {:?}\n(accept it with {UPDATE}=1)",
        reference.display(),
        fresh.display(),
        line + 1,
        e.get(line).copied().unwrap_or("<end>"),
        a.get(line).copied().unwrap_or("<end>"),
    ))
}

/// Compares text with the reference `tests/snapshots/<name>.txt` of the calling crate.
#[macro_export]
macro_rules! assert_text_snapshot {
    ($name:expr, $text:expr) => {{
        let path = $crate::snapshot::reference_path(env!("CARGO_MANIFEST_DIR"), $name, "txt");
        if let Err(e) = $crate::snapshot::check_text(&path, &$text) {
            panic!("{e}");
        }
    }};
}

/// How far a pixel's channel may differ from the reference's, out of 255: the GPUs, drivers and
/// font rasterisers of macOS and Linux (lavapipe) round differently, by 1 or 2.
pub const CHANNEL_TOLERANCE: u8 = 2;
/// The share of pixels that may differ by more than that.
pub const MAX_DIFFERING: f64 = 0.001;

/// How an image compared with its reference.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageDiff {
    pub worst: u8,
    pub differing: usize,
    pub pixels: usize,
}

impl ImageDiff {
    pub fn fraction(&self) -> f64 {
        self.differing as f64 / self.pixels.max(1) as f64
    }

    pub fn passes(&self) -> bool {
        self.fraction() <= MAX_DIFFERING
    }
}

/// Compares two RGBA images of one size: the worst channel difference and how many pixels
/// differ by more than the tolerance.
pub fn diff_rgba(a: &[u8], b: &[u8]) -> ImageDiff {
    let mut d = ImageDiff {
        worst: 0,
        differing: 0,
        pixels: a.len().min(b.len()) / 4,
    };
    for (p, q) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
        let w = p
            .iter()
            .zip(q)
            .map(|(x, y)| x.abs_diff(*y))
            .max()
            .unwrap_or(0);
        d.worst = d.worst.max(w);
        if w > CHANNEL_TOLERANCE {
            d.differing += 1;
        }
    }
    d
}

fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(rgba).map_err(|e| e.to_string())?;
    w.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

fn decode_png(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; reader.output_buffer_size().ok_or("too large")?];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 0xff])
            .collect(),
        other => return Err(format!("a {other:?} reference; expected RGB or RGBA")),
    };
    Ok((info.width, info.height, rgba))
}

/// Compares an RGBA image with the PNG reference at `reference`, within the tolerances above.
pub fn check_image(
    reference: &Path,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<ImageDiff, String> {
    check_image_as(reference, width, height, rgba, updating())
}

/// `check_image`, accepting the image as the reference when `update`.
pub fn check_image_as(
    reference: &Path,
    width: u32,
    height: u32,
    rgba: &[u8],
    update: bool,
) -> Result<ImageDiff, String> {
    let fresh = new_path(reference);
    let png = encode_png(width, height, rgba)?;
    let same = ImageDiff {
        worst: 0,
        differing: 0,
        pixels: (width * height) as usize,
    };
    if update {
        let _ = std::fs::remove_file(&fresh);
        write(reference, &png)?;
        return Ok(same);
    }
    let Ok(bytes) = std::fs::read(reference) else {
        write(&fresh, &png)?;
        return Err(format!(
            "no reference {}; what the test got is in {} (accept it with {UPDATE}=1)",
            reference.display(),
            fresh.display()
        ));
    };
    let (w, h, expected) =
        decode_png(&bytes).map_err(|e| format!("{}: {e}", reference.display()))?;
    if (w, h) != (width, height) {
        write(&fresh, &png)?;
        return Err(format!(
            "{} is {w}x{h}, the test drew {width}x{height} ({})",
            reference.display(),
            fresh.display()
        ));
    }
    let d = diff_rgba(&expected, rgba);
    if d.passes() {
        let _ = std::fs::remove_file(&fresh);
        return Ok(d);
    }
    write(&fresh, &png)?;
    Err(format!(
        "{} differs from what the test drew ({}): {} of {} pixels ({:.3} %) differ by more than {CHANNEL_TOLERANCE}, worst {}; allowed {:.1} % (accept it with {UPDATE}=1)",
        reference.display(),
        fresh.display(),
        d.differing,
        d.pixels,
        d.fraction() * 100.0,
        d.worst,
        MAX_DIFFERING * 100.0
    ))
}

/// Compares an RGBA image with the reference `tests/snapshots/<name>.png` of the calling crate.
#[macro_export]
macro_rules! assert_image_snapshot {
    ($name:expr, $width:expr, $height:expr, $rgba:expr) => {{
        let path = $crate::snapshot::reference_path(env!("CARGO_MANIFEST_DIR"), $name, "png");
        if let Err(e) = $crate::snapshot::check_image(&path, $width, $height, &$rgba) {
            panic!("{e}");
        }
    }};
}
