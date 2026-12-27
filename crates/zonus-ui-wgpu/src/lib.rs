//! The wgpu renderer of the Zonus GUI toolkit.
//!
//! One `Gpu` (instance, adapter, device, queue) serves every window, the timeline renderer and the
//! device editors: they must share one wgpu device. A `WindowRenderer` per window draws the
//! window's display lists and uploads only what a frame changed. `Snapshot` renders a window into
//! memory, for tests and for looking at a change without a screen.
//!
//! Colours are written to a non-sRGB target as they are, so
//! a token's hex value is the pixel on screen.

mod atlas;
mod shapes;
mod snapshot;
mod surface;
mod window;

pub use atlas::Atlas;
pub use shapes::{
    Instance, KIND_IMAGE, KIND_LINE, KIND_RECT, KIND_SHADOW, KIND_SURFACE, ShapeList, ShapePipeline,
};
pub use snapshot::Snapshot;
pub use surface::{SurfaceFrame, SurfacePainter, Surfaces};
pub use window::{Part, WindowRenderer};

pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

impl Gpu {
    /// Opens the GPU, choosing an adapter that can present to `compatible` when given.
    pub fn new(
        instance: wgpu::Instance,
        compatible: Option<&wgpu::Surface<'_>>,
    ) -> Result<Self, String> {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: compatible,
            ..Default::default()
        }))
        .map_err(|e| format!("no GPU adapter: {e}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("zonus-ui"),
            ..Default::default()
        }))
        .map_err(|e| format!("no GPU device: {e}"))?;
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
        })
    }

    /// A GPU without any window, for snapshots and tests.
    pub fn headless() -> Result<Self, String> {
        Self::new(
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle()),
            None,
        )
    }
}

/// The surface format to draw into: the first non-sRGB 8-bit format the surface offers.
pub fn surface_format(caps: &wgpu::SurfaceCapabilities) -> wgpu::TextureFormat {
    [
        wgpu::TextureFormat::Bgra8Unorm,
        wgpu::TextureFormat::Rgba8Unorm,
    ]
    .into_iter()
    .find(|f| caps.formats.contains(f))
    .unwrap_or(caps.formats[0])
}
