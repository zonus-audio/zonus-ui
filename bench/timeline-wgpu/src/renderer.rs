// Included once per wgpu major by lib.rs; `wgpu` and `compat` resolve to that module's.
// (An included file cannot carry inner doc comments, hence plain comments here.)

use std::sync::Arc;

use wgpu::util::DeviceExt;

use crate::layout::{ClipInstance, ClipsKey, FrameUniform, PeakAtlas, TimelineFrame, clip_instances};
use harness::model::SpikeModel;
use harness::project::Project;

/// The adapter as the harness records it in `RunInfo::gpu`.
pub fn gpu_info(info: &wgpu::AdapterInfo) -> harness::recorder::GpuInfo {
    harness::recorder::GpuInfo {
        name: info.name.clone(),
        backend: format!("{:?}", info.backend),
        device_type: format!("{:?}", info.device_type),
        driver: format!("{} {}", info.driver, info.driver_info).trim().to_string(),
    }
}

/// GPU state for one timeline. Create once per device; call [`prepare`](Self::prepare) before
/// the frame's render pass and [`render`](Self::render) inside it.
pub struct TimelineRenderer {
    background: wgpu::RenderPipeline,
    clips: wgpu::RenderPipeline,
    playhead: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    instances: wgpu::Buffer,
    instance_count: u32,
    clips_key: Option<ClipsKey>,
    atlas_width: u32,
    table_width: u32,
    gpu_bytes: u64,
    project: Arc<Project>,
}

impl TimelineRenderer {
    /// Uploads every source's peaks once. `format` and `sample_count` must match the render pass
    /// the toolkit will hand to [`render`](Self::render); the pass must have no depth attachment.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat, sample_count: u32, project: Arc<Project>) -> Self {
        let atlas = PeakAtlas::build(&project, device.limits().max_texture_dimension_2d);
        let (table_width, table_height, table) = atlas.level_table();

        let u32_texture = |label, width, height, format, data: &[u8]| {
            device.create_texture_with_data(
                queue,
                &wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                },
                wgpu::util::TextureDataOrder::LayerMajor,
                data,
            )
        };
        let atlas_tex = u32_texture("peak atlas", atlas.width, atlas.height, wgpu::TextureFormat::R32Uint, bytemuck::cast_slice(&atlas.texels));
        let table_tex = u32_texture("peak levels", table_width, table_height, wgpu::TextureFormat::Rgba32Uint, bytemuck::cast_slice(&table));

        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("timeline frame"),
            size: size_of::<FrameUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("clip instances"),
            size: (project.clips.len().max(1) * size_of::<ClipInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let texture_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Uint,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("timeline"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                texture_entry(1),
                texture_entry(2),
            ],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("timeline"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&atlas_tex.create_view(&Default::default())) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&table_tex.create_view(&Default::default())) },
            ],
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("timeline"),
            source: wgpu::ShaderSource::Wgsl(include_str!("timeline.wgsl").into()),
        });
        let pipeline_layout = compat::pipeline_layout(device, &layout);

        let instance_attributes = wgpu::vertex_attr_array![
            0 => Float32, 1 => Float32, 2 => Float32, 3 => Uint32, 4 => Uint32, 5 => Uint32, 6 => Uint32
        ];
        let instance_layout = wgpu::VertexBufferLayout {
            array_stride: size_of::<ClipInstance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &instance_attributes,
        };
        let targets = [Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })];
        let pipeline = |label, vs, fs, buffers: &compat::VertexBuffers<'_>| {
            compat::render_pipeline(
                device,
                label,
                &pipeline_layout,
                wgpu::VertexState { module: &shader, entry_point: Some(vs), compilation_options: Default::default(), buffers },
                wgpu::FragmentState { module: &shader, entry_point: Some(fs), compilation_options: Default::default(), targets: &targets },
                sample_count,
            )
        };
        let background = pipeline("timeline background", "bg_vs", "bg_fs", &compat::vertex_buffers(None));
        let clips = pipeline("timeline clips", "clip_vs", "clip_fs", &compat::vertex_buffers(Some(instance_layout)));
        let playhead = pipeline("timeline playhead", "playhead_vs", "playhead_fs", &compat::vertex_buffers(None));

        let gpu_bytes = (atlas.texels.len() * 4 + table.len() * 16 + project.clips.len() * size_of::<ClipInstance>()) as u64;
        Self {
            background,
            clips,
            playhead,
            bind_group,
            uniform,
            instances,
            instance_count: 0,
            clips_key: None,
            atlas_width: atlas.width,
            table_width,
            gpu_bytes,
            project,
        }
    }

    /// Writes this frame's uniform, and the clip instances when the graph or the drag preview
    /// changed since the last call. Returns whether the instances were re-uploaded.
    pub fn prepare(&mut self, queue: &wgpu::Queue, frame: &TimelineFrame, model: &SpikeModel) -> bool {
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&FrameUniform::new(frame, self.atlas_width, self.table_width)));
        let key = ClipsKey::of(model);
        if self.clips_key == Some(key) {
            return false;
        }
        let instances = clip_instances(&self.project, model);
        queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&instances));
        self.instance_count = instances.len() as u32;
        self.clips_key = Some(key);
        true
    }

    /// Draws into `pass`, whose viewport must already be the timeline's rectangle.
    pub fn render(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_pipeline(&self.background);
        pass.draw(0..6, 0..1);
        pass.set_pipeline(&self.clips);
        pass.set_vertex_buffer(0, self.instances.slice(..));
        pass.draw(0..6, 0..self.instance_count);
        pass.set_pipeline(&self.playhead);
        pass.draw(0..6, 0..1);
    }

    /// GPU memory this renderer allocated, in bytes.
    pub fn gpu_bytes(&self) -> u64 {
        self.gpu_bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use harness::project::{SpikeConfig, TrackId};

    const W: u32 = 640;
    const H: u32 = 384;

    fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()
    }

    /// Renders one frame offscreen and returns RGBA8 pixels.
    fn render(frame: &TimelineFrame, model: &SpikeModel, project: Arc<Project>) -> Option<Vec<u8>> {
        let (device, queue) = device()?;
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let mut renderer = TimelineRenderer::new(&device, &queue, format, 1, project);
        renderer.prepare(&queue, frame, model);

        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("target"),
            size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (W * H * 4) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("timeline test"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            pass.set_viewport(0.0, 0.0, W as f32, H as f32, 0.0, 1.0);
            renderer.render(&mut pass);
        }
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(W * 4), rows_per_image: Some(H) },
            },
            wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
        );
        queue.submit([encoder.finish()]);
        readback.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map readback"));
        compat::wait(&device);
        let pixels = compat::read_mapped(readback.slice(..));
        Some(pixels)
    }

    fn px(pixels: &[u8], x: f32, y: f32) -> [u8; 3] {
        let i = ((y as u32 * W + x as u32) * 4) as usize;
        [pixels[i], pixels[i + 1], pixels[i + 2]]
    }

    fn rgb8(c: u32, k: f32) -> [u8; 3] {
        let ch = |s: u32| ((((c >> s) & 255) as f32 / 255.0 * k) * 255.0).round() as u8;
        [ch(16), ch(8), ch(0)]
    }

    fn close(a: [u8; 3], b: [u8; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 2)
    }

    #[test]
    fn draws_lanes_clips_waveforms_and_the_playhead() {
        let project = Arc::new(Project::generate(SpikeConfig { sources: 16, ..SpikeConfig::default() }));
        let model = SpikeModel::new(&project);
        let frame = TimelineFrame {
            width: W as f32,
            height: H as f32,
            scale: 1.0,
            left_secs: 0.0,
            visible_secs: 30.0,
            top_track: 0.0,
            track_height: TimelineFrame::DEFAULT_TRACK_HEIGHT,
            playhead_secs: 10.0,
        };
        let Some(pixels) = render(&frame, &model, Arc::clone(&project)) else {
            eprintln!("no wgpu adapter available; skipping");
            return;
        };
        // TIMELINE_DUMP=dir writes the frame as a PPM, to look at.
        if let Ok(dir) = std::env::var("TIMELINE_DUMP") {
            let path = std::path::Path::new(&dir).join(format!("timeline-{}.ppm", module_path!().replace("::", "-")));
            let mut ppm = format!("P6 {W} {H} 255\n").into_bytes();
            ppm.extend(pixels.chunks(4).flat_map(|p| [p[0], p[1], p[2]]));
            std::fs::write(&path, ppm).expect("write dump");
            eprintln!("wrote {}", path.display());
        }

        // The first clip on track 0, and a point in its middle.
        let clip = model.graph.clip(model.graph.track_clips(TrackId(0))[0]);
        let colour = project.tracks[0].colour;
        let mid_x = (frame.x_of(clip.start_secs) + frame.x_of(clip.end_secs())) / 2.0;

        let strip = px(&pixels, mid_x, 1.0 + TimelineFrame::NAME_STRIP / 2.0);
        assert!(close(strip, rgb8(colour, 0.8)), "name strip at x {mid_x}: {strip:?}, expected {:?}", rgb8(colour, 0.8));

        // Channel 0's centre row: every synthetic bucket has min < 0 < max, so it is waveform.
        let wave_h = frame.track_height - 2.0 - TimelineFrame::NAME_STRIP;
        let centre_y = 1.0 + TimelineFrame::NAME_STRIP + wave_h * 0.25;
        let wave = px(&pixels, mid_x, centre_y);
        assert!(wave[0] > rgb8(colour, 0.45)[0], "waveform centre at ({mid_x}, {centre_y}): {wave:?} is not lighter than the body");

        // Before the first clip on track 0, the lane background shows.
        if clip.start_secs > 0.2 {
            let lane = px(&pixels, frame.x_of(clip.start_secs / 2.0), 30.0);
            assert!(lane.iter().all(|&c| c < 50), "lane before the first clip: {lane:?}");
        }

        let head = px(&pixels, frame.x_of(10.0), H as f32 - 2.0);
        assert!(head.iter().all(|&c| c > 220), "playhead column at x {}: {head:?}", frame.x_of(10.0));
    }

    #[test]
    fn instances_are_uploaded_only_when_the_model_changed() {
        let Some((device, queue)) = device() else { return };
        let project = Arc::new(Project::generate(SpikeConfig { sources: 4, ..SpikeConfig::default() }));
        let mut model = SpikeModel::new(&project);
        let mut renderer = TimelineRenderer::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, 1, Arc::clone(&project));
        let frame = TimelineFrame {
            width: 100.0,
            height: 100.0,
            scale: 1.0,
            left_secs: 0.0,
            visible_secs: 10.0,
            top_track: 0.0,
            track_height: 48.0,
            playhead_secs: 0.0,
        };
        assert!(renderer.prepare(&queue, &frame, &model), "first prepare uploads");
        assert!(!renderer.prepare(&queue, &TimelineFrame { playhead_secs: 3.0, ..frame }, &model), "a playhead move must not re-upload clips");
        model.graph.move_clip(harness::project::ClipId(0), 1.0);
        assert!(renderer.prepare(&queue, &frame, &model), "a graph change re-uploads");
    }
}
