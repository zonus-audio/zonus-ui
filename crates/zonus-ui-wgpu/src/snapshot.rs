//! Rendering a window into memory: the seed of the snapshot tests, and a way to look at a change
//! without a screen.

use std::path::Path;

use zonus_ui::{Ui, WindowKey};

use crate::Gpu;
use crate::shapes::ShapePipeline;
use crate::surface::Surfaces;
use crate::window::WindowRenderer;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// An RGBA image of a window, `width` x `height` physical pixels.
pub struct Snapshot {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Snapshot {
    /// Runs a frame of the window (if one is due) and renders it at the window's scale.
    pub fn take(
        gpu: &Gpu,
        ui: &mut Ui,
        key: WindowKey,
        now: std::time::Instant,
        background: u32,
    ) -> Self {
        Self::take_with(gpu, ui, key, now, background, &mut Surfaces::new())
    }

    /// `take`, with the painters of the surfaces the window shows.
    pub fn take_with(
        gpu: &Gpu,
        ui: &mut Ui,
        key: WindowKey,
        now: std::time::Instant,
        background: u32,
        surfaces: &mut Surfaces,
    ) -> Self {
        let size = ui.window_size(key).expect("a live window");
        let scale = ui.scale(key).expect("a live window");
        let (width, height) = (
            ((size.w * scale).round() as u32).max(1),
            ((size.h * scale).round() as u32).max(1),
        );
        let pipeline = ShapePipeline::new(&gpu.device, FORMAT);
        let mut renderer = WindowRenderer::new(&gpu.device, &pipeline);
        let mut report = ui.frame(key, now);
        report.structure_changed = true;
        renderer.sync(&gpu.device, &gpu.queue, ui, key, &report);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        renderer.upload(
            &gpu.device,
            &gpu.queue,
            &mut encoder,
            [size.w, size.h],
            scale,
        );
        renderer.prepare_surfaces(gpu, surfaces, FORMAT, [width, height], scale);

        let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("zonus-ui snapshot"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        renderer.encode(&pipeline, &mut encoder, &view, background, surfaces);
        let row = (width * 4).div_ceil(256) * 256;
        let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("zonus-ui snapshot readback"),
            size: u64::from(row * height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        gpu.queue.submit([encoder.finish()]);
        readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.expect("map the snapshot"));
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll the GPU");
        let data = readback
            .slice(..)
            .get_mapped_range()
            .expect("mapped")
            .to_vec();
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            let start = (y * row) as usize;
            rgba.extend_from_slice(&data[start..start + (width * 4) as usize]);
        }
        Self {
            width,
            height,
            rgba,
        }
    }

    /// The pixel at physical (x, y) as 0xRRGGBB.
    pub fn pixel(&self, x: u32, y: u32) -> u32 {
        let i = ((y * self.width + x) * 4) as usize;
        let p = &self.rgba[i..i + 3];
        (u32::from(p[0]) << 16) | (u32::from(p[1]) << 8) | u32::from(p[2])
    }

    /// Writes a binary PPM (P6). `sips -s format png in.ppm --out out.png` converts it on macOS.
    pub fn write_ppm(&self, path: &Path) -> std::io::Result<()> {
        let mut out = format!("P6 {} {} 255\n", self.width, self.height).into_bytes();
        for p in self.rgba.as_chunks::<4>().0 {
            out.extend_from_slice(&p[..3]);
        }
        std::fs::write(path, out)
    }
}
