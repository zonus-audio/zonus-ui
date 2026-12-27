//! A window's drawing state: which instances belong to which widget, kept in step with the `Ui`.

use std::collections::{HashMap, HashSet};

use zonus_ui::{
    FrameReport, GlyphRun, Paint, Point, Primitive, Radii, Rect, TextTurn, Ui, WidgetId, WindowKey,
};

use crate::Gpu;
use crate::atlas::{Atlas, SUBPIXEL_STEPS};
use crate::shapes::{
    Instance, KIND_IMAGE, KIND_LINE, KIND_RECT, KIND_SHADOW, KIND_SURFACE, ShapeList, ShapePipeline,
};
use crate::surface::{SurfaceFrame, Surfaces, physical};

/// Which part of a window a renderer draws: all of it, or its popups on a surface of their own
/// (over a native view, which covers the window's surface; lane G) and the rest on the window's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Part {
    Whole,
    /// Everything but the subtree of this node (the window's popup layer).
    Without(WidgetId),
    /// Only this node's subtree, moved so that `origin`, in window coordinates, is the surface's
    /// top left.
    Only(WidgetId, Point),
}

/// Whether `id` is `root` or under it.
fn under(ui: &Ui, mut id: WidgetId, root: WidgetId) -> bool {
    loop {
        if id == root {
            return true;
        }
        match ui.parent(id) {
            Some(p) => id = p,
            None => return false,
        }
    }
}

impl Part {
    fn wants(self, ui: &Ui, id: WidgetId) -> bool {
        match self {
            Part::Whole => true,
            Part::Without(root) => !under(ui, id, root),
            Part::Only(root, _) => under(ui, id, root),
        }
    }

    fn offset(self) -> Point {
        match self {
            Part::Only(_, origin) => origin,
            _ => Point::ZERO,
        }
    }
}

/// Draws one window of a `Ui`. Each widget's primitives sit at a fixed range of the window's
/// instance list, in paint order; a frame rewrites only the ranges of widgets that repainted or
/// moved.
///
/// A range has room to spare: its capacity is the widget's primitive count rounded up to a power
/// of two, and never shrinks. Slots it does not use hold an empty instance, which draws nothing. So
/// a widget whose count changes (a list of clip names while zooming) is rewritten in its own
/// range, and only a count past its room, or a widget added or removed, rebuilds the whole list.
pub struct WindowRenderer {
    shapes: ShapeList,
    atlas: Atlas,
    /// Each widget's range: its start, how many slots it uses, and how many it has.
    ranges: HashMap<WidgetId, Range>,
    built: bool,
    /// The surfaces of the last `prepare_surfaces`: where each marker is, and its frame.
    marks: Vec<(usize, SurfaceFrame)>,
    /// Whether the last `sync` had to rebuild the whole list.
    pub last_sync_rebuilt: bool,
    part: Part,
}

impl WindowRenderer {
    pub fn new(device: &wgpu::Device, pipeline: &ShapePipeline) -> Self {
        Self {
            shapes: ShapeList::new(device, pipeline),
            atlas: Atlas::new(device),
            ranges: HashMap::new(),
            built: false,
            marks: Vec::new(),
            last_sync_rebuilt: false,
            part: Part::Whole,
        }
    }

    /// Draws `part` of the window from the next `sync` on (which then rebuilds the list).
    pub fn set_part(&mut self, part: Part) {
        if part != self.part {
            self.part = part;
            self.built = false;
        }
    }

    pub fn shapes(&self) -> &ShapeList {
        &self.shapes
    }

    pub fn atlas(&self) -> &Atlas {
        &self.atlas
    }

    /// Brings the instances in step with a frame of the window. A changed widget count, or a
    /// widget whose primitive count changed, rebuilds the list; anything else rewrites ranges in
    /// place. Images drawn for the first time (or a vector image at a new size) are uploaded to
    /// the atlas through `queue`.
    pub fn sync(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        ui: &Ui,
        key: WindowKey,
        report: &FrameReport,
    ) {
        self.last_sync_rebuilt = false;
        let scale = ui.scale(key).unwrap_or(1.0);
        if report.structure_changed || !self.built {
            self.rebuild(device, queue, ui, key);
            return;
        }
        let mut seen = HashSet::new();
        let mut scratch = Vec::new();
        for &id in report.repainted.iter().chain(&report.moved) {
            if !seen.insert(id) || !self.part.wants(ui, id) {
                continue;
            }
            scratch.clear();
            let mut source = Source {
                ui,
                device,
                queue,
                atlas: &mut self.atlas,
                scale,
                offset: self.part.offset(),
            };
            source.instances(id, &mut scratch);
            match self.ranges.get_mut(&id) {
                Some(r) if scratch.len() <= r.cap => {
                    // The slots it used before and uses no more are emptied.
                    let used = scratch.len();
                    scratch.resize(used.max(r.len), EMPTY);
                    self.shapes.write(r.start, &scratch);
                    r.len = used;
                }
                _ => {
                    self.rebuild(device, queue, ui, key);
                    return;
                }
            }
        }
    }

    fn rebuild(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, ui: &Ui, key: WindowKey) {
        let mut all = Vec::new();
        let old = std::mem::take(&mut self.ranges);
        let scale = ui.scale(key).unwrap_or(1.0);
        let mut source = Source {
            ui,
            device,
            queue,
            atlas: &mut self.atlas,
            scale,
            offset: self.part.offset(),
        };
        for id in ui.paint_order(key) {
            if !self.part.wants(ui, id) {
                continue;
            }
            let start = all.len();
            source.instances(id, &mut all);
            let len = all.len() - start;
            let cap = room(len).max(old.get(&id).map_or(0, |r| r.cap));
            all.resize(start + cap, EMPTY);
            self.ranges.insert(id, Range { start, len, cap });
        }
        self.shapes.replace(all);
        self.built = true;
        self.last_sync_rebuilt = true;
    }

    /// Uploads what changed, the changed spans copied in `encoder` (the frame's: it must be
    /// submitted before the next upload); `logical_size` is the window size in logical pixels.
    pub fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        logical_size: [f32; 2],
        scale: f32,
    ) {
        self.shapes
            .upload(device, queue, encoder, logical_size, scale, &self.atlas);
    }

    /// After `upload`, before `encode`: finds the surfaces the window shows and lets each painter
    /// in `surfaces` prepare for a frame drawn in `format`, `target_size` physical pixels at
    /// `scale`.
    pub fn prepare_surfaces(
        &mut self,
        gpu: &Gpu,
        surfaces: &mut Surfaces,
        format: wgpu::TextureFormat,
        target_size: [u32; 2],
        scale: f32,
    ) {
        self.marks.clear();
        for (index, surface, rect, clip) in self.shapes.surface_marks() {
            let frame = SurfaceFrame {
                surface,
                rect,
                clip: clip.intersect(&rect),
                scale,
                format,
                target_size,
            };
            if let Some(p) = surfaces.get_mut(&surface) {
                p.prepare(gpu, &frame);
            }
            self.marks.push((index, frame));
        }
    }

    /// Encodes the window into `view`, cleared to `background` (0xRRGGBB) first. Each surface's
    /// painter in `surfaces` draws at its marker, between the shapes before and after it.
    pub fn encode(
        &self,
        pipeline: &ShapePipeline,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        background: u32,
        surfaces: &Surfaces,
    ) {
        let channel = |shift: u32| f64::from((background >> shift) & 0xff) / 255.0;
        let clear = wgpu::Color {
            r: channel(16),
            g: channel(8),
            b: channel(0),
            a: 1.0,
        };
        self.encode_cleared(pipeline, encoder, view, clear, surfaces);
    }

    /// `encode` onto a transparent background, for a window the desktop shows through (a layer of
    /// the screen overlay, on a surface whose alpha is premultiplied, as the shapes are).
    pub fn encode_transparent(
        &self,
        pipeline: &ShapePipeline,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        surfaces: &Surfaces,
    ) {
        self.encode_cleared(pipeline, encoder, view, wgpu::Color::TRANSPARENT, surfaces);
    }

    fn encode_cleared(
        &self,
        pipeline: &ShapePipeline,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        clear: wgpu::Color,
        surfaces: &Surfaces,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("zonus-ui window"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let mut start = 0;
        for (index, frame) in &self.marks {
            self.shapes.render_range(pipeline, &mut pass, start..*index);
            start = index + 1;
            let (Some(painter), Some(v), Some(s)) = (
                surfaces.get(&frame.surface),
                physical(frame.rect, frame.scale, [u32::MAX, u32::MAX]),
                physical(frame.clip, frame.scale, frame.target_size),
            ) else {
                continue;
            };
            pass.set_viewport(v[0] as f32, v[1] as f32, v[2] as f32, v[3] as f32, 0.0, 1.0);
            pass.set_scissor_rect(s[0], s[1], s[2], s[3]);
            painter.render(&mut pass, frame);
            let [w, h] = frame.target_size;
            pass.set_viewport(0.0, 0.0, w as f32, h as f32, 0.0, 1.0);
            pass.set_scissor_rect(0, 0, w, h);
        }
        self.shapes
            .render_range(pipeline, &mut pass, start..self.shapes.len());
    }
}

/// A widget's slots in the instance list.
#[derive(Debug, Clone, Copy)]
struct Range {
    start: usize,
    len: usize,
    cap: usize,
}

/// The room a range of `len` primitives gets: the next power of two, none for none.
fn room(len: usize) -> usize {
    if len == 0 { 0 } else { len.next_power_of_two() }
}

/// What an unused slot holds: no area, fully transparent; it draws nothing.
const EMPTY: Instance = Instance {
    bounds: [0.0; 4],
    shape: [0.0; 4],
    radii: [0.0; 4],
    clip: [0.0; 4],
    gradient: [0.0; 4],
    colours: [0; 3],
    params: [0.0, 0.0, 0.0, KIND_RECT],
    uv: [0.0; 4],
};

fn rect4(r: Rect) -> [f32; 4] {
    [r.x, r.y, r.w, r.h]
}

fn radii4(r: Radii) -> [f32; 4] {
    [r.top_left, r.top_right, r.bottom_right, r.bottom_left]
}

/// A widget's primitives as instances in window coordinates. The clip starts as the parent's clip
/// and follows the list's pushes and pops. Every drawing primitive becomes exactly one instance,
/// even when it is clipped away, so the widget's range keeps its length.
/// What building a widget's instances reads: the `Ui`, and the atlas with the GPU to upload
/// images to.
struct Source<'a> {
    ui: &'a Ui,
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    atlas: &'a mut Atlas,
    scale: f32,
    /// What the window coordinates lose: a surface showing part of the window starts there.
    offset: Point,
}

impl Source<'_> {
    fn instances(&mut self, id: WidgetId, out: &mut Vec<Instance>) {
        let ui = self.ui;
        let (Some(rect), Some(base), Some(list)) =
            (ui.rect(id), ui.paint_clip(id), ui.display_list(id))
        else {
            return;
        };
        let back = Point::new(-self.offset.x, -self.offset.y);
        let origin = rect.origin().offset(back);
        let mut clips: Vec<(Rect, f32)> = vec![(base.translate(back), 0.0)];
        for item in list.items() {
            let (clip, clip_radius) = *clips.last().expect("never empty");
            // Cloning is cheap: a text's glyph runs are shared.
            match item.clone() {
                Primitive::PushClip { rect: r, radius } => {
                    let r = r.translate(origin);
                    let cut = r.intersect(&clip);
                    // One rounded rectangle per instance: keep the radius of whichever clip is inside
                    // the other, and none when neither is.
                    let radius = if clip.contains_rect(&r) {
                        radius
                    } else if r.contains_rect(&clip) {
                        clip_radius
                    } else {
                        0.0
                    };
                    clips.push((cut, radius));
                }
                Primitive::PopClip => {
                    if clips.len() > 1 {
                        clips.pop();
                    }
                }
                Primitive::Rect {
                    rect: r,
                    radii,
                    fill,
                    border,
                } => {
                    let shape = r.translate(origin);
                    let (c0, c1, gradient) = match fill {
                        Paint::Solid(c) => (c, c, [0.0; 4]),
                        Paint::Linear {
                            from,
                            to,
                            start,
                            end,
                        } => {
                            let (f, t) = (from.offset(origin), to.offset(origin));
                            (start, end, [f.x, f.y, t.x, t.y])
                        }
                    };
                    let (bw, bc) = border.map_or((0.0, 0), |b| (b.width, b.colour.0));
                    out.push(Instance {
                        bounds: rect4(shape.inset(-1.0).intersect(&clip.inset(-1.0))),
                        shape: rect4(shape),
                        radii: radii4(radii),
                        clip: rect4(clip),
                        gradient,
                        colours: [c0.0, c1.0, bc],
                        params: [bw, clip_radius, 0.0, KIND_RECT],
                        uv: [0.0; 4],
                    });
                }
                Primitive::Shadow {
                    rect: r,
                    radii,
                    blur,
                    colour,
                } => {
                    let shape = r.translate(origin);
                    out.push(Instance {
                        bounds: rect4(
                            shape
                                .inset(-(3.0 * blur + 1.0))
                                .intersect(&clip.inset(-1.0)),
                        ),
                        shape: rect4(shape),
                        radii: radii4(radii),
                        clip: rect4(clip),
                        gradient: [0.0; 4],
                        colours: [colour.0, colour.0, 0],
                        params: [0.0, clip_radius, blur, KIND_SHADOW],
                        uv: [0.0; 4],
                    });
                }
                Primitive::Line {
                    from,
                    to,
                    width,
                    colour,
                } => {
                    let (a, b) = (from.offset(origin), to.offset(origin));
                    let area = zonus_ui::display_line_bounds(a, b, width);
                    out.push(Instance {
                        bounds: rect4(area.inset(-1.0).intersect(&clip.inset(-1.0))),
                        shape: [a.x, a.y, b.x, b.y],
                        radii: [0.0; 4],
                        clip: rect4(clip),
                        gradient: [0.0; 4],
                        colours: [colour.0, colour.0, 0],
                        params: [width / 2.0, clip_radius, 0.0, KIND_LINE],
                        uv: [0.0; 4],
                    });
                }
                Primitive::Text {
                    origin: at,
                    runs,
                    rect: r,
                    turn,
                } => {
                    let text = Turned {
                        origin: origin.offset(at),
                        size: r.size(),
                        turn,
                    };
                    self.text_instances(text, &runs, clip, clip_radius, out)
                }
                Primitive::Surface { rect: r, surface } => out.push(Instance {
                    bounds: [0.0; 4],
                    shape: rect4(r.translate(origin)),
                    radii: [0.0; 4],
                    clip: rect4(clip),
                    gradient: [0.0; 4],
                    colours: [surface.0, 0, 0],
                    params: [0.0, 0.0, 0.0, KIND_SURFACE],
                    uv: [0.0; 4],
                }),
                Primitive::Image {
                    rect: r,
                    image,
                    radii,
                    tint,
                } => {
                    // A picture in its own colours is never tinted (`Ui::set_image_keeps_colours`).
                    let tint = tint.filter(|_| !ui.image_keeps_colours(image));
                    let shape = r.translate(origin);
                    // A vector image is rasterised at the pixel size it covers; an unknown image
                    // still takes its instance, empty, so the range keeps its length.
                    let pixels = (
                        (shape.w * self.scale).round() as u32,
                        (shape.h * self.scale).round() as u32,
                    );
                    let uv = self.atlas.get(self.device, self.queue, ui, image, pixels);
                    let bounds = match uv {
                        Some(_) => shape.inset(-1.0).intersect(&clip.inset(-1.0)),
                        None => Rect::ZERO,
                    };
                    out.push(Instance {
                        bounds: rect4(bounds),
                        shape: rect4(shape),
                        radii: radii4(radii),
                        clip: rect4(clip),
                        gradient: [0.0; 4],
                        colours: [tint.map_or(0, |t| t.0), 0, 0],
                        params: [
                            if tint.is_some() { 1.0 } else { 0.0 },
                            clip_radius,
                            0.0,
                            KIND_IMAGE,
                        ],
                        uv: uv.unwrap_or([0.0; 4]),
                    });
                }
            }
        }
    }

    /// One instance per glyph, a tinted image of its mask. The baseline is snapped to the
    /// physical pixel grid; horizontally a glyph is snapped to a quarter pixel, and the quarter is
    /// part of its atlas key.
    fn text_instances(
        &mut self,
        text: Turned,
        runs: &[GlyphRun],
        clip: Rect,
        clip_radius: f32,
        out: &mut Vec<Instance>,
    ) {
        let scale = self.scale;
        let origin = text.origin;
        // Turned: every place in whole physical pixels from the turned box's top left, so the
        // atlas's texels land on pixels (the shader reads them along the other axis).
        let (ox, oy) = ((origin.x * scale).round(), (origin.y * scale).round());
        let (box_w, box_h) = ((text.size.w * scale).round(), (text.size.h * scale).round());
        let sideways = text.turn != TextTurn::Upright;
        for run in runs {
            let run_key = Atlas::run_key(run);
            let size_px = run.size * scale;
            for g in &run.glyphs {
                let (x, y) = if sideways {
                    (g.x * scale, (g.y * scale).round())
                } else {
                    ((origin.x + g.x) * scale, ((origin.y + g.y) * scale).round())
                };
                let whole = x.floor();
                let subpixel =
                    (((x - whole) * SUBPIXEL_STEPS as f32).floor() as u32).min(SUBPIXEL_STEPS - 1);
                let entry = self.atlas.glyph(
                    self.device,
                    self.queue,
                    run,
                    run_key,
                    g.id,
                    size_px,
                    subpixel,
                );
                let (bounds, shape, uv) = match entry {
                    Some(e) if e.uv[2] > 0.0 => {
                        let (gx, gy, gw, gh) =
                            (whole + e.left as f32, y - e.top as f32, e.uv[2], e.uv[3]);
                        let shape = match text.turn {
                            TextTurn::Upright => Rect::new(gx, gy, gw, gh),
                            // Upright (x, y) goes to (box_w - y, x) in the turned box, whose
                            // width is the text's height.
                            TextTurn::Clockwise => Rect::new(ox + box_w - gy - gh, oy + gx, gh, gw),
                            TextTurn::CounterClockwise => {
                                Rect::new(ox + gy, oy + box_h - gx - gw, gh, gw)
                            }
                        };
                        let shape = Rect::new(
                            shape.x / scale,
                            shape.y / scale,
                            shape.w / scale,
                            shape.h / scale,
                        );
                        (shape.intersect(&clip), shape, e.uv)
                    }
                    // A space, or a glyph that could not be rasterised: an empty instance keeps
                    // the count.
                    _ => (Rect::ZERO, Rect::ZERO, [0.0; 4]),
                };
                out.push(Instance {
                    bounds: rect4(bounds),
                    shape: rect4(shape),
                    radii: [0.0; 4],
                    clip: rect4(clip),
                    gradient: [0.0; 4],
                    colours: [run.colour.0, 0, 0],
                    params: [1.0, clip_radius, turn_code(text.turn), KIND_IMAGE],
                    uv,
                });
            }
        }
    }
}

/// Text as a frame draws it: its top left in the window, its (turned) box's size, its turn.
struct Turned {
    origin: zonus_ui::Point,
    size: zonus_ui::Size,
    turn: TextTurn,
}

/// How the shader reads a glyph's texels (`params.z` of an image): 0 upright, 1 and 2 turned.
fn turn_code(turn: TextTurn) -> f32 {
    match turn {
        TextTurn::Upright => 0.0,
        TextTurn::Clockwise => 1.0,
        TextTurn::CounterClockwise => 2.0,
    }
}
