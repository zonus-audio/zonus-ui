//! Drawing a GPU surface: the app's painter, called where its `Primitive::Surface` is in the
//! window's paint order.
//!
//! The window's instances are drawn in one instanced call, in paint order; a surface splits it.
//! Its primitive becomes a marker instance that draws nothing (so the widget's range keeps its
//! length), and at render time the pass draws the instances before the marker, then the painter
//! with the viewport set to the surface's rectangle and the scissor to its clip, then the rest.
//! Before the pass, `prepare` gives each painter the rectangle, the clip, the scale and the target
//! format, so it can upload what changed and build its pipelines for that format.

use std::collections::HashMap;

use zonus_ui::{Rect, SurfaceId};

use crate::Gpu;

/// Where a surface is this frame, and what it draws into.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceFrame {
    pub surface: SurfaceId,
    /// The surface's rectangle, in the window's logical pixels; the viewport covers it.
    pub rect: Rect,
    /// What of it can be seen, in the same pixels; the scissor covers it.
    pub clip: Rect,
    /// Physical pixels per logical pixel.
    pub scale: f32,
    pub format: wgpu::TextureFormat,
    /// The render target, in physical pixels.
    pub target_size: [u32; 2],
}

/// The app's drawing of a surface, on the toolkit's device.
pub trait SurfacePainter {
    /// Before the window's pass: upload what changed. Called once a frame for each surface the
    /// window shows.
    fn prepare(&mut self, gpu: &Gpu, frame: &SurfaceFrame) {
        let _ = (gpu, frame);
    }

    /// Inside the window's pass, the viewport and scissor already set. It may set its own
    /// pipeline, bind groups and buffers; the toolkit sets its own again after it.
    fn render(&self, pass: &mut wgpu::RenderPass<'_>, frame: &SurfaceFrame);
}

/// The painters of the surfaces, by id; one map serves every window.
pub type Surfaces = HashMap<SurfaceId, Box<dyn SurfacePainter>>;

/// The physical rectangle of `r` at `scale`, cut to the target: `None` when nothing is left.
pub(crate) fn physical(r: Rect, scale: f32, target: [u32; 2]) -> Option<[u32; 4]> {
    let x0 = (r.x * scale).round().clamp(0.0, target[0] as f32) as u32;
    let y0 = (r.y * scale).round().clamp(0.0, target[1] as f32) as u32;
    let x1 = (r.right() * scale).round().clamp(0.0, target[0] as f32) as u32;
    let y1 = (r.bottom() * scale).round().clamp(0.0, target[1] as f32) as u32;
    (x1 > x0 && y1 > y0).then_some([x0, y0, x1 - x0, y1 - y0])
}
