//! Every shape the toolkit draws, as instances of one quad and one fragment shader that evaluates
//! a signed distance: rounded rectangles (per-corner radii) with a solid or gradient fill and an
//! inner border, soft shadows, and a rounded clip per instance. Edges are anti-aliased by the
//! distance in physical pixels, so a rectangle on the pixel grid stays crisp.
//!
//! Images come from the window's atlas: an instance of kind image samples its texel rectangle,
//! cut to the shape's rounded corners, and with a tint keeps only the alpha.
//!
//! Every widget owns a fixed range of instances in one buffer (from the GUI spike's
//! `cand-own/src/quad.rs`). Repainting or moving a widget rewrites only its range, and a frame
//! uploads only the span between the first and the last changed instance.

use bytemuck::{Pod, Zeroable};

use crate::atlas::Atlas;

/// Instance kinds, in `Instance::params[3]`.
pub const KIND_RECT: f32 = 0.0;
pub const KIND_SHADOW: f32 = 1.0;
pub const KIND_IMAGE: f32 = 2.0;
/// A surface's marker: no area, so it draws nothing; its id is in `colours[0]`.
pub const KIND_SURFACE: f32 = 3.0;
/// A line: `shape` holds its two ends, `params.x` its half width.
pub const KIND_LINE: f32 = 4.0;

/// The staging belt's chunk: a frame's changed spans fit one in the common case.
const BELT_CHUNK: u64 = 256 * 1024;

/// Changed spans this close (in instances) are uploaded as one. Each copy costs its validation
/// when the encoder finishes, more than a few kilobytes of unchanged instances cost to copy: the
/// bench's 128 meters as 128 copies took about 0.15 ms a frame in `CommandEncoder::finish`.
const MERGE_GAP: usize = 64;

/// One shape as the shaders read it. All rectangles are `[x, y, w, h]` in window logical pixels.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Pod, Zeroable)]
pub struct Instance {
    /// The quad drawn: the shape plus its anti-aliasing or blur, cut to the clip.
    pub bounds: [f32; 4],
    pub shape: [f32; 4],
    /// Top left, top right, bottom right, bottom left.
    pub radii: [f32; 4],
    pub clip: [f32; 4],
    /// Gradient start and end points; equal points mean a solid fill.
    pub gradient: [f32; 4],
    /// Fill start, fill end and border colours, 0xRRGGBBAA, straight alpha. For an image: the tint
    /// first, used when the border width is 1.
    pub colours: [u32; 3],
    /// Border width (for an image: 1 when tinted), clip radius, shadow blur (standard deviation;
    /// for an image: how a turned glyph's texels are read, 0 upright, 1 and 2 a quarter turn),
    /// kind.
    pub params: [f32; 4],
    /// For an image: its texel rectangle in the atlas.
    pub uv: [f32; 4],
}

const SHADER: &str = r#"
struct Screen { size: vec2<f32>, scale: f32, atlas: f32 };
@group(0) @binding(0) var<uniform> screen: Screen;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;

struct In {
    @location(0) bounds: vec4<f32>,
    @location(1) shape: vec4<f32>,
    @location(2) radii: vec4<f32>,
    @location(3) clip: vec4<f32>,
    @location(4) gradient: vec4<f32>,
    @location(5) colours: vec3<u32>,
    @location(6) params: vec4<f32>,
    @location(7) uv: vec4<f32>,
};

struct Out {
    @builtin(position) pos: vec4<f32>,
    @location(0) p: vec2<f32>,
    @location(1) @interpolate(flat) shape: vec4<f32>,
    @location(2) @interpolate(flat) radii: vec4<f32>,
    @location(3) @interpolate(flat) clip: vec4<f32>,
    @location(4) @interpolate(flat) gradient: vec4<f32>,
    @location(5) @interpolate(flat) colours: vec3<u32>,
    @location(6) @interpolate(flat) params: vec4<f32>,
    @location(7) @interpolate(flat) uv: vec4<f32>,
};

@vertex
fn vs(@builtin(vertex_index) vi: u32, i: In) -> Out {
    let corner = vec2<f32>(f32(vi & 1u), f32(vi >> 1u));
    let p = i.bounds.xy + corner * i.bounds.zw;
    var out: Out;
    out.pos = vec4<f32>(p.x / screen.size.x * 2.0 - 1.0, 1.0 - p.y / screen.size.y * 2.0, 0.0, 1.0);
    out.p = p;
    out.shape = i.shape;
    out.radii = i.radii;
    out.clip = i.clip;
    out.gradient = i.gradient;
    out.colours = i.colours;
    out.params = i.params;
    out.uv = i.uv;
    return out;
}

// Signed distance from p to a rounded rectangle [x, y, w, h], radii clockwise from the top left;
// negative inside. In logical pixels.
fn sd_box(p: vec2<f32>, rect: vec4<f32>, r: vec4<f32>) -> f32 {
    let half = rect.zw * 0.5;
    let q0 = p - (rect.xy + half);
    // y grows downwards: q0.y < 0 is the top half.
    var radius = select(select(r.w, r.z, q0.x > 0.0), select(r.x, r.y, q0.x > 0.0), q0.y < 0.0);
    radius = min(radius, min(half.x, half.y));
    let q = abs(q0) - half + radius;
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - radius;
}

// How much of a physical pixel a distance covers: crisp on the pixel grid, smooth elsewhere.
fn coverage(d: f32) -> f32 {
    return clamp(0.5 - d * screen.scale, 0.0, 1.0);
}

// 0xRRGGBBAA, straight alpha.
fn colour(c: u32) -> vec4<f32> {
    return unpack4x8unorm(c).wzyx;
}

fn premultiply(c: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(c.rgb * c.a, c.a);
}

// Abramowitz and Stegun 7.1.26; error below 1.5e-7.
fn erf(x: f32) -> f32 {
    let a = abs(x);
    let t = 1.0 / (1.0 + 0.3275911 * a);
    let y = 1.0 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * exp(-a * a);
    return sign(x) * y;
}

// Signed distance from p to the segment a..b, less `half`: a capsule.
fn sd_segment(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>, half: f32) -> f32 {
    let ab = b - a;
    let t = clamp(dot(p - a, ab) / max(dot(ab, ab), 0.000001), 0.0, 1.0);
    return length(p - (a + ab * t)) - half;
}

@fragment
fn fs(i: Out) -> @location(0) vec4<f32> {
    let clip = coverage(sd_box(i.p, i.clip, vec4<f32>(i.params.y)));
    if (i.params.w == 4.0) {
        let d = sd_segment(i.p, i.shape.xy, i.shape.zw, i.params.x);
        return premultiply(colour(i.colours.x)) * (coverage(d) * clip);
    }
    let d = sd_box(i.p, i.shape, i.radii);
    if (i.params.w == 2.0) {
        // The shape's place maps onto the texel rectangle; half a texel in from its edges, so
        // linear filtering never reads the gutter.
        var f = (i.p - i.shape.xy) / max(i.shape.zw, vec2<f32>(0.0001));
        // A glyph of turned text: its quad is the glyph on its side, read along the other axis.
        if (i.params.z == 1.0) {
            f = vec2<f32>(f.y, 1.0 - f.x);
        } else if (i.params.z == 2.0) {
            f = vec2<f32>(1.0 - f.y, f.x);
        }
        let t = clamp(i.uv.xy + f * i.uv.zw, i.uv.xy + 0.5, i.uv.xy + i.uv.zw - 0.5);
        let texel = textureSampleLevel(atlas, atlas_sampler, t / screen.atlas, 0.0);
        let cover = coverage(d) * clip;
        if (i.params.x == 1.0) {
            return premultiply(colour(i.colours.x)) * (texel.a * cover);
        }
        return texel * cover;
    }
    if (i.params.w == 1.0) {
        // A Gaussian-blurred shape, approximated through its distance field.
        let sigma = max(i.params.z, 0.001);
        let a = 0.5 * (1.0 - erf(d / (sigma * 1.41421356)));
        return premultiply(colour(i.colours.x)) * (a * clip);
    }
    var fill = colour(i.colours.x);
    let g = i.gradient.zw - i.gradient.xy;
    let len2 = dot(g, g);
    if (len2 > 0.0) {
        let t = clamp(dot(i.p - i.gradient.xy, g) / len2, 0.0, 1.0);
        fill = mix(colour(i.colours.x), colour(i.colours.y), t);
    }
    let outer = coverage(d);
    var inner = outer;
    let bw = i.params.x;
    if (bw > 0.0) {
        let inset = vec4<f32>(i.shape.xy + bw, max(i.shape.zw - 2.0 * bw, vec2<f32>(0.0)));
        inner = min(coverage(sd_box(i.p, inset, max(i.radii - bw, vec4<f32>(0.0)))), outer);
    }
    let border = premultiply(colour(i.colours.z));
    return (premultiply(fill) * inner + border * (outer - inner)) * clip;
}
"#;

/// The pipeline, shared by every window with the same surface format.
pub struct ShapePipeline {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}

impl ShapePipeline {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("zonus-ui shapes"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("zonus-ui shapes"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("zonus-ui shapes"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4,
            5 => Uint32x3, 6 => Float32x4, 7 => Float32x4
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("zonus-ui shapes"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attributes,
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self { pipeline, layout }
    }
}

/// One window's instances: a CPU mirror, the GPU buffer, and the changed spans between them.
///
/// Changed spans are uploaded apart, not as the one span covering them all: a frame that changes
/// the meters of the track headers and of the mixer sends those, not everything between (which
/// was 300 kB a frame in the step 15 bench). Spans that nearly touch go as one (`MERGE_GAP`). The
/// spans go through a staging belt, copied in the frame's own encoder, so a span costs a copy
/// rather than a staging buffer of its own.
pub struct ShapeList {
    instances: Vec<Instance>,
    /// Changed spans, `start..end` in instances, in the order they were written.
    dirty: Vec<(usize, usize)>,
    /// Everything must go up (the list was replaced or the buffer grew).
    all_dirty: bool,
    belt: wgpu::util::StagingBelt,
    buffer: wgpu::Buffer,
    capacity: usize,
    uniform: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// Rebuilt when the atlas texture is replaced (it grew); keyed by the atlas generation.
    bind_group: Option<(u64, wgpu::BindGroup)>,
    screen: [f32; 4],
    /// Bytes written to the GPU by the last `upload`, for the tests and the frame trace.
    pub last_upload_bytes: usize,
}

impl ShapeList {
    pub fn new(device: &wgpu::Device, pipeline: &ShapePipeline) -> Self {
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("zonus-ui screen"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("zonus-ui atlas"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            instances: Vec::new(),
            dirty: Vec::new(),
            all_dirty: false,
            belt: wgpu::util::StagingBelt::new(device.clone(), BELT_CHUNK),
            buffer: Self::alloc(device, 1),
            capacity: 1,
            uniform,
            layout: pipeline.layout.clone(),
            sampler,
            bind_group: None,
            screen: [0.0; 4],
            last_upload_bytes: 0,
        }
    }

    fn alloc(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("zonus-ui shapes"),
            size: (capacity * size_of::<Instance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    pub fn len(&self) -> usize {
        self.instances.len()
    }

    pub fn is_empty(&self) -> bool {
        self.instances.is_empty()
    }

    pub fn instances(&self) -> &[Instance] {
        &self.instances
    }

    /// Replaces everything; the next upload sends the whole list.
    pub fn replace(&mut self, instances: Vec<Instance>) {
        self.instances = instances;
        self.dirty.clear();
        self.all_dirty = !self.instances.is_empty();
    }

    /// Overwrites instances `start..start + q.len()`. Equal bytes are not marked for upload.
    pub fn write(&mut self, start: usize, q: &[Instance]) {
        let end = start + q.len();
        if self.instances[start..end] == *q {
            return;
        }
        self.instances[start..end].copy_from_slice(q);
        match self.dirty.last_mut() {
            Some((_, b)) if *b == start => *b = end,
            _ => self.dirty.push((start, end)),
        }
    }

    /// Uploads the changed span (everything, if the buffer had to grow) and the screen: its size
    /// in logical pixels and its scale.
    ///
    /// The changed spans are copied in `encoder`, which must be submitted before the next upload.
    pub fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        size: [f32; 2],
        scale: f32,
        atlas: &Atlas,
    ) {
        self.last_upload_bytes = 0;
        let screen = [size[0], size[1], scale, atlas.size() as f32];
        if screen != self.screen {
            self.screen = screen;
            queue.write_buffer(&self.uniform, 0, bytemuck::cast_slice(&screen));
        }
        if self.bind_group.as_ref().map(|(g, _)| *g) != Some(atlas.generation) {
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("zonus-ui shapes"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(atlas.view()),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            self.bind_group = Some((atlas.generation, group));
        }
        if self.instances.len() > self.capacity {
            self.capacity = self.instances.len().next_power_of_two();
            self.buffer = Self::alloc(device, self.capacity);
            self.all_dirty = !self.instances.is_empty();
        }
        let quad = size_of::<Instance>();
        if std::mem::take(&mut self.all_dirty) {
            self.dirty.clear();
            let bytes: &[u8] = bytemuck::cast_slice(&self.instances);
            queue.write_buffer(&self.buffer, 0, bytes);
            self.last_upload_bytes = bytes.len();
            return;
        }
        if self.dirty.is_empty() {
            return;
        }
        // In order, spans that overlap or nearly touch merged: each is one copy.
        let mut spans = std::mem::take(&mut self.dirty);
        spans.sort_unstable();
        let mut merged: Vec<(usize, usize)> = Vec::with_capacity(spans.len());
        for (a, b) in spans {
            match merged.last_mut() {
                Some((_, e)) if a <= *e + MERGE_GAP => *e = (*e).max(b),
                _ => merged.push((a, b)),
            }
        }
        for (a, b) in merged {
            let bytes: &[u8] = bytemuck::cast_slice(&self.instances[a..b]);
            let Some(size) = wgpu::BufferSize::new(bytes.len() as u64) else {
                continue;
            };
            self.belt
                .write_buffer(encoder, &self.buffer, (a * quad) as u64, size)
                .copy_from_slice(bytes);
            self.last_upload_bytes += bytes.len();
        }
        self.belt.finish_and_recall_on_submit(encoder);
    }

    pub fn render(&self, pipeline: &ShapePipeline, pass: &mut wgpu::RenderPass<'_>) {
        self.render_range(pipeline, pass, 0..self.instances.len());
    }

    /// Draws the instances of `range`, in order.
    pub fn render_range(
        &self,
        pipeline: &ShapePipeline,
        pass: &mut wgpu::RenderPass<'_>,
        range: std::ops::Range<usize>,
    ) {
        if range.is_empty() {
            return;
        }
        pass.set_pipeline(&pipeline.pipeline);
        let Some((_, group)) = &self.bind_group else {
            return;
        };
        pass.set_bind_group(0, group, &[]);
        pass.set_vertex_buffer(0, self.buffer.slice(..));
        pass.draw(0..4, range.start as u32..range.end as u32);
    }

    /// The surfaces' markers, in order: their index, surface, rectangle and clip.
    pub fn surface_marks(
        &self,
    ) -> Vec<(usize, zonus_ui::SurfaceId, zonus_ui::Rect, zonus_ui::Rect)> {
        let rect = |r: [f32; 4]| zonus_ui::Rect::new(r[0], r[1], r[2], r[3]);
        self.instances
            .iter()
            .enumerate()
            .filter(|(_, i)| i.params[3] == KIND_SURFACE)
            .map(|(n, i)| {
                (
                    n,
                    zonus_ui::SurfaceId(i.colours[0]),
                    rect(i.shape),
                    rect(i.clip),
                )
            })
            .collect()
    }
}
