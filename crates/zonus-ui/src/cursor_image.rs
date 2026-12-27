//! Cursors the toolkit draws itself, where the platforms have no shape for them: the point tool's
//! (lane A, C++ `EditToolCursors`). A platform adapter asks `CursorIcon::image` at the screen's
//! scale and hands the pixels to the platform as a custom cursor.

use crate::event::CursorIcon;

/// A cursor's picture: `width` x `height` RGBA pixels (not premultiplied), rows from the top, and
/// the hot spot in pixels from the top left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorImage {
    pub width: u16,
    pub height: u16,
    pub hotspot: (u16, u16),
    pub rgba: Vec<u8>,
}

/// The point tool's cursor is this many points square.
const SIDE: f32 = 20.0;
/// Samples per pixel along each axis, for the edges' coverage.
const SAMPLES: usize = 4;

impl CursorIcon {
    /// The picture of a cursor the toolkit draws, at `scale` pixels a point; `None` for one the
    /// platform has.
    pub fn image(self, scale: f32) -> Option<CursorImage> {
        let plus = match self {
            CursorIcon::AddPoint => true,
            CursorIcon::RemovePoint => false,
            _ => return None,
        };
        Some(point_tool(plus, scale.max(1.0)))
    }
}

/// C++ `EditToolCursors`: a white diamond of half-diagonal 0.30 of the side with a black outline
/// 1.25 pt wide, a black bar 1.5 pt thick and 0.42 of the half-diagonal either side of the centre,
/// and for "add" a second, upright one. The hot spot is the centre.
fn point_tool(plus: bool, scale: f32) -> CursorImage {
    let n = (SIDE * scale).round().max(1.0) as usize;
    let c = n as f32 / 2.0;
    let r = 0.30 * n as f32;
    let (outline, bar_half, bar_long) = (0.625 * scale, 0.75 * scale, 0.42 * r);
    let ink = |x: f32, y: f32| -> Option<bool> {
        let (dx, dy) = ((x - c).abs(), (y - c).abs());
        let horizontal = dx <= bar_long && dy <= bar_half;
        let upright = plus && dy <= bar_long && dx <= bar_half;
        // The distance from the diamond's edge, across it; negative inside.
        let edge = (dx + dy - r) / std::f32::consts::SQRT_2;
        if horizontal || upright || edge.abs() <= outline {
            Some(false)
        } else if edge < 0.0 {
            Some(true)
        } else {
            None
        }
    };
    let mut rgba = vec![0; n * n * 4];
    let step = 1.0 / SAMPLES as f32;
    for y in 0..n {
        for x in 0..n {
            let (mut white, mut covered) = (0usize, 0usize);
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let px = x as f32 + (sx as f32 + 0.5) * step;
                    let py = y as f32 + (sy as f32 + 0.5) * step;
                    if let Some(is_white) = ink(px, py) {
                        covered += 1;
                        white += usize::from(is_white);
                    }
                }
            }
            if covered == 0 {
                continue;
            }
            let grey = (white * 255 / covered) as u8;
            let i = (y * n + x) * 4;
            rgba[i..i + 4].copy_from_slice(&[
                grey,
                grey,
                grey,
                (covered * 255 / (SAMPLES * SAMPLES)) as u8,
            ]);
        }
    }
    let hot = (n / 2) as u16;
    CursorImage {
        width: n as u16,
        height: n as u16,
        hotspot: (hot, hot),
        rgba,
    }
}
