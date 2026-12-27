//! GPU surfaces on a real GPU: the app's painter draws into the window's pass at the surface's
//! rectangle, cut to its clip, between what is painted below and above it, on the shared device.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use zonus_ui::{Colour, LayoutCtx, PaintCtx, Rect, Size, SurfaceView, Ui, Widget};
use zonus_ui_wgpu::{Gpu, Snapshot, SurfaceFrame, SurfacePainter, Surfaces};

/// Fills whatever viewport it is given with one colour, through its own pipeline.
struct Solid {
    colour: [f32; 3],
    pipeline: Option<wgpu::RenderPipeline>,
    seen: Rc<RefCell<Vec<SurfaceFrame>>>,
}

impl SurfacePainter for Solid {
    fn prepare(&mut self, gpu: &Gpu, frame: &SurfaceFrame) {
        self.seen.borrow_mut().push(*frame);
        if self.pipeline.is_some() {
            return;
        }
        let [r, g, b] = self.colour;
        let code = format!(
            "@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {{
                var p = array(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
                return vec4(p[i], 0.0, 1.0);
            }}
            @fragment fn fs() -> @location(0) vec4<f32> {{ return vec4({r:?}, {g:?}, {b:?}, 1.0); }}"
        );
        let module = gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("solid"),
                source: wgpu::ShaderSource::Wgsl(code.into()),
            });
        self.pipeline = Some(
            gpu.device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("solid"),
                    layout: None,
                    vertex: wgpu::VertexState {
                        module: &module,
                        entry_point: Some("vs"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    primitive: Default::default(),
                    depth_stencil: None,
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &module,
                        entry_point: Some("fs"),
                        compilation_options: Default::default(),
                        targets: &[Some(frame.format.into())],
                    }),
                    multiview_mask: None,
                    cache: None,
                }),
        );
    }

    fn render(&self, pass: &mut wgpu::RenderPass<'_>, _frame: &SurfaceFrame) {
        if let Some(p) = &self.pipeline {
            pass.set_pipeline(p);
            pass.draw(0..3, 0..1);
        }
    }
}

struct Fill(Colour);

impl Widget for Fill {
    fn paint(&mut self, ctx: &mut PaintCtx) {
        ctx.fill(ctx.bounds(), self.0);
    }
}

/// Places its children at fixed rectangles, and cuts them to its own bounds when `clips`.
struct Fixed(Vec<Rect>, bool);

impl Widget for Fixed {
    fn layout(&mut self, ctx: &mut LayoutCtx, _size: Size) {
        for (child, r) in ctx.children().into_iter().zip(self.0.clone()) {
            ctx.place_child(child, r);
        }
    }

    fn clips_children(&self) -> bool {
        self.1
    }
}

#[test]
fn the_painter_draws_at_its_rectangle_between_what_is_below_and_above() {
    let gpu = Gpu::headless().expect("these tests need a GPU");
    let mut ui = Ui::new(Instant::now());
    let id = ui.new_surface();
    // The surface at 10..60 x 10..30; a green bar painted after it, over its right half.
    let places = vec![
        Rect::new(10.0, 10.0, 50.0, 20.0),
        Rect::new(40.0, 0.0, 10.0, 40.0),
    ];
    let win = ui.add_window(Fixed(places, false), Size::new(120.0, 40.0), 2.0);
    let root = ui.root(win).unwrap();
    ui.add_child(root, SurfaceView::new(id)).unwrap();
    ui.add_child(root, Fill(Colour::rgb(0x00ff00))).unwrap();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let mut surfaces = Surfaces::new();
    surfaces.insert(
        id,
        Box::new(Solid {
            colour: [1.0, 0.0, 0.0],
            pipeline: None,
            seen: seen.clone(),
        }),
    );
    let shot = Snapshot::take_with(&gpu, &mut ui, win, Instant::now(), 0x202020, &mut surfaces);
    let probes = [
        ((5, 5), 0x202020, "outside"),
        ((30, 30), 0xff0000, "the surface"),
        ((119, 59), 0xff0000, "its last physical pixel"),
        ((120, 60), 0x202020, "past it"),
        ((90, 30), 0x00ff00, "the bar painted after it, on top"),
        ((90, 5), 0x00ff00, "the bar, outside the surface"),
    ];
    for ((x, y), want, what) in probes {
        assert_eq!(shot.pixel(x, y), want, "{what} at ({x}, {y})");
    }
    let frames = seen.borrow();
    assert_eq!(frames.len(), 1, "prepared once a frame");
    assert_eq!(frames[0].rect, Rect::new(10.0, 10.0, 50.0, 20.0));
    assert_eq!(frames[0].scale, 2.0);
    assert_eq!(frames[0].target_size, [240, 80]);
}

#[test]
fn the_painter_is_cut_to_the_surfaces_clip() {
    let gpu = Gpu::headless().expect("these tests need a GPU");
    let mut ui = Ui::new(Instant::now());
    let id = ui.new_surface();
    // The surface spans 0..120, but its parent shows only 20..60.
    let win = ui.add_window(
        Fixed(vec![Rect::new(20.0, 0.0, 40.0, 40.0)], false),
        Size::new(120.0, 40.0),
        1.0,
    );
    let root = ui.root(win).unwrap();
    let clipper = ui
        .add_child(root, Fixed(vec![Rect::new(-20.0, 0.0, 120.0, 40.0)], true))
        .unwrap();
    ui.add_child(clipper, SurfaceView::new(id)).unwrap();
    let mut surfaces = Surfaces::new();
    surfaces.insert(
        id,
        Box::new(Solid {
            colour: [0.0, 0.0, 1.0],
            pipeline: None,
            seen: Default::default(),
        }),
    );
    let shot = Snapshot::take_with(&gpu, &mut ui, win, Instant::now(), 0x202020, &mut surfaces);
    assert_eq!(shot.pixel(10, 20), 0x202020, "clipped away on the left");
    assert_eq!(shot.pixel(30, 20), 0x0000ff, "shown");
    assert_eq!(shot.pixel(70, 20), 0x202020, "clipped away on the right");
}

#[test]
fn a_surface_without_a_painter_draws_nothing_and_the_rest_still_draws() {
    let gpu = Gpu::headless().expect("these tests need a GPU");
    let mut ui = Ui::new(Instant::now());
    let id = ui.new_surface();
    let places = vec![
        Rect::new(0.0, 0.0, 60.0, 40.0),
        Rect::new(60.0, 0.0, 60.0, 40.0),
    ];
    let win = ui.add_window(Fixed(places, false), Size::new(120.0, 40.0), 1.0);
    let root = ui.root(win).unwrap();
    ui.add_child(root, SurfaceView::new(id)).unwrap();
    ui.add_child(root, Fill(Colour::rgb(0x00ff00))).unwrap();
    let shot = Snapshot::take(&gpu, &mut ui, win, Instant::now(), 0x202020);
    assert_eq!(shot.pixel(30, 20), 0x202020);
    assert_eq!(shot.pixel(90, 20), 0x00ff00);
}
