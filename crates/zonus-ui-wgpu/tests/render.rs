//! The renderer against a real GPU, headless: pixels land where the widgets are, and a frame
//! uploads only the quads of the widgets that changed.

use std::time::Instant;

use zonus_ui::{Colour, FrameReport, PaintCtx, Rect, Size, Ui, Widget, WidgetId, WindowKey};
use zonus_ui_wgpu::{Gpu, Instance, Part, ShapePipeline, Snapshot, WindowRenderer};

struct Fill(Colour);

impl Widget for Fill {
    fn paint(&mut self, ctx: &mut PaintCtx) {
        ctx.fill(ctx.bounds(), self.0);
    }
}

/// A container placing its children at fixed rectangles.
struct Fixed(Vec<Rect>);

impl Widget for Fixed {
    fn layout(&mut self, ctx: &mut zonus_ui::LayoutCtx, _size: Size) {
        for (child, r) in ctx.children().into_iter().zip(self.0.clone()) {
            ctx.place_child(child, r);
        }
    }
}

fn scene() -> (Ui, WindowKey, WidgetId, WidgetId) {
    let mut ui = Ui::new(Instant::now());
    let places = vec![
        Rect::new(10.0, 10.0, 40.0, 20.0),
        Rect::new(60.0, 10.0, 40.0, 20.0),
    ];
    let win = ui.add_window(Fixed(places), Size::new(120.0, 40.0), 2.0);
    let root = ui.root(win).unwrap();
    let a = ui.add_child(root, Fill(Colour::rgb(0xff0000))).unwrap();
    let b = ui.add_child(root, Fill(Colour::rgb(0x00ff00))).unwrap();
    (ui, win, a, b)
}

/// Uploads in an encoder of its own, submitted at once.
fn upload(gpu: &Gpu, renderer: &mut WindowRenderer) {
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    renderer.upload(&gpu.device, &gpu.queue, &mut encoder, [120.0, 40.0], 1.0);
    gpu.queue.submit([encoder.finish()]);
}

fn gpu() -> Gpu {
    Gpu::headless().expect("these tests need a GPU")
}

#[test]
fn a_snapshot_has_each_widget_at_its_place_in_physical_pixels() {
    let gpu = gpu();
    let (mut ui, win, _, _) = scene();
    let shot = Snapshot::take(&gpu, &mut ui, win, Instant::now(), 0x202020);
    assert_eq!(
        (shot.width, shot.height),
        (240, 80),
        "120x40 logical at scale 2"
    );
    let probes = [
        ((5, 5), 0x202020),
        ((30, 30), 0xff0000),
        ((99, 59), 0xff0000),
        ((100, 60), 0x202020),
        ((150, 40), 0x00ff00),
    ];
    for ((x, y), want) in probes {
        assert_eq!(
            shot.pixel(x, y),
            want,
            "pixel at {x},{y}: got {:06x}, want {want:06x}",
            shot.pixel(x, y)
        );
    }
}

#[test]
fn half_transparent_fills_blend_over_what_is_below() {
    let gpu = gpu();
    let (mut ui, win, a, _) = scene();
    let root = ui.root(win).unwrap();
    let _ = a;
    let over = ui.add_child(root, Fill(Colour::rgba(0x0000ff80))).unwrap();
    ui.with_widget::<Fixed, _>(root, |f, ctx| {
        f.0.push(Rect::new(10.0, 10.0, 40.0, 20.0));
        ctx.request_layout();
    });
    let shot = Snapshot::take(&gpu, &mut ui, win, Instant::now(), 0x000000);
    let got = shot.pixel(30, 30);
    let (r, g, b) = (got >> 16, (got >> 8) & 0xff, got & 0xff);
    assert!(ui.contains(over));
    assert!(
        (126..=128).contains(&r) && g == 0 && (127..=129).contains(&b),
        "red under half blue: got {got:06x}"
    );
}

#[test]
fn a_repaint_rewrites_and_uploads_only_that_widgets_quads() {
    let gpu = gpu();
    let pipeline = ShapePipeline::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    let mut renderer = WindowRenderer::new(&gpu.device, &pipeline);
    let (mut ui, win, _, b) = scene();
    let now = Instant::now();
    let first = ui.frame(win, now);
    renderer.sync(&gpu.device, &gpu.queue, &ui, win, &first);
    upload(&gpu, &mut renderer);
    assert!(
        renderer.last_sync_rebuilt,
        "the first frame builds the list"
    );
    assert_eq!(
        renderer.shapes().len(),
        2,
        "one quad per fill; the containers paint nothing"
    );

    ui.with_widget::<Fill, _>(b, |f, ctx| {
        f.0 = Colour::rgb(0x0000ff);
        ctx.request_paint();
    });
    let report: FrameReport = ui.frame(win, now);
    renderer.sync(&gpu.device, &gpu.queue, &ui, win, &report);
    upload(&gpu, &mut renderer);
    assert!(
        !renderer.last_sync_rebuilt,
        "a repaint rewrites in place: {report:?}"
    );
    let quad = size_of::<Instance>();
    assert_eq!(
        renderer.shapes().last_upload_bytes,
        quad,
        "uploaded {} bytes, one instance is {quad}",
        renderer.shapes().last_upload_bytes
    );
    assert_eq!(renderer.shapes().instances()[1].colours[0], 0x0000ffff);

    let idle = ui.frame(win, now);
    renderer.sync(&gpu.device, &gpu.queue, &ui, win, &idle);
    upload(&gpu, &mut renderer);
    assert_eq!(
        renderer.shapes().last_upload_bytes,
        0,
        "an idle frame uploads nothing"
    );
}

/// A meter's bar: empty at level zero, but always one primitive.
struct Bar(f32);

impl Widget for Bar {
    fn paint(&mut self, ctx: &mut PaintCtx) {
        let s = ctx.size();
        ctx.fill(
            Rect::new(0.0, 0.0, s.w, s.h * self.0),
            Colour::rgb(0x4cc46a),
        );
    }
}

#[test]
fn a_bar_falling_to_zero_keeps_its_range() {
    let gpu = gpu();
    let pipeline = ShapePipeline::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    let mut renderer = WindowRenderer::new(&gpu.device, &pipeline);
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(
        Fixed(vec![Rect::new(0.0, 0.0, 10.0, 100.0)]),
        Size::new(10.0, 100.0),
        1.0,
    );
    let bar = ui.add_child(ui.root(win).unwrap(), Bar(0.5)).unwrap();
    let now = Instant::now();
    let report = ui.frame(win, now);
    renderer.sync(&gpu.device, &gpu.queue, &ui, win, &report);
    for level in [0.0, 0.7, 0.0] {
        ui.with_widget::<Bar, _>(bar, |b, ctx| {
            b.0 = level;
            ctx.request_paint();
        });
        let report = ui.frame(win, now);
        renderer.sync(&gpu.device, &gpu.queue, &ui, win, &report);
        assert!(
            !renderer.last_sync_rebuilt,
            "level {level}: the range was rewritten in place, not rebuilt"
        );
    }
}

/// `n` bars side by side: a widget whose primitive count changes, as a list of clip names does.
struct Bars(usize);

impl Widget for Bars {
    fn paint(&mut self, ctx: &mut PaintCtx) {
        for i in 0..self.0 {
            ctx.fill(
                Rect::new(i as f32 * 4.0, 0.0, 3.0, 10.0),
                Colour::rgb(0xff0000),
            );
        }
    }
}

#[test]
fn a_widget_whose_primitive_count_changes_is_rewritten_in_its_own_range() {
    let gpu = gpu();
    let pipeline = ShapePipeline::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    let mut renderer = WindowRenderer::new(&gpu.device, &pipeline);
    let mut ui = Ui::new(Instant::now());
    let places = vec![
        Rect::new(0.0, 0.0, 100.0, 10.0),
        Rect::new(0.0, 20.0, 10.0, 10.0),
    ];
    let win = ui.add_window(Fixed(places), Size::new(100.0, 40.0), 1.0);
    let root = ui.root(win).unwrap();
    let bars = ui.add_child(root, Bars(3)).unwrap();
    // A widget after it, whose instance must stay where it is.
    ui.add_child(root, Fill(Colour::rgb(0x00ff00))).unwrap();
    let now = Instant::now();
    let report = ui.frame(win, now);
    renderer.sync(&gpu.device, &gpu.queue, &ui, win, &report);
    let after = |r: &WindowRenderer| {
        r.shapes()
            .instances()
            .iter()
            .position(|i| i.colours[0] == 0x00ff_00ff)
            .expect("the fill")
    };
    let fill_at = after(&renderer);
    let mut set = |ui: &mut Ui, n: usize| {
        ui.with_widget::<Bars, _>(bars, |b, ctx| {
            b.0 = n;
            ctx.request_paint();
        });
        let report = ui.frame(win, now);
        renderer.sync(&gpu.device, &gpu.queue, ui, win, &report);
        let drawn = renderer
            .shapes()
            .instances()
            .iter()
            .filter(|i| i.colours[0] == 0xff00_00ff && i.bounds[2] > 0.0)
            .count();
        (renderer.last_sync_rebuilt, drawn, after(&renderer))
    };
    assert_eq!(
        set(&mut ui, 4),
        (false, 4, fill_at),
        "3 to 4: within the room it has"
    );
    assert_eq!(
        set(&mut ui, 1),
        (false, 1, fill_at),
        "4 to 1: the freed slots draw nothing"
    );
    let (rebuilt, drawn, fill_at) = set(&mut ui, 5);
    assert!(
        rebuilt && drawn == 5,
        "1 to 5: past its room, the list is rebuilt once"
    );
    assert_eq!(
        set(&mut ui, 7),
        (false, 7, fill_at),
        "5 to 7: the room grew with it"
    );
    assert_eq!(
        set(&mut ui, 2),
        (false, 2, fill_at),
        "and does not shrink back"
    );
}

#[test]
fn two_widgets_far_apart_upload_only_their_own_instances() {
    let gpu = gpu();
    let pipeline = ShapePipeline::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    let mut renderer = WindowRenderer::new(&gpu.device, &pipeline);
    let mut ui = Ui::new(Instant::now());
    // A meter at the top, many still widgets, a meter at the bottom: farther apart than the
    // renderer merges spans across.
    let places = (0..200)
        .map(|i| Rect::new(0.0, i as f32 * 2.0, 10.0, 2.0))
        .collect();
    let win = ui.add_window(Fixed(places), Size::new(10.0, 400.0), 1.0);
    let root = ui.root(win).unwrap();
    let ids: Vec<WidgetId> = (0..200)
        .map(|_| ui.add_child(root, Bar(0.5)).unwrap())
        .collect();
    let now = Instant::now();
    let upload = |renderer: &mut WindowRenderer, ui: &mut Ui| {
        let report = ui.frame(win, now);
        renderer.sync(&gpu.device, &gpu.queue, ui, win, &report);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        renderer.upload(&gpu.device, &gpu.queue, &mut encoder, [10.0, 400.0], 1.0);
        gpu.queue.submit([encoder.finish()]);
        renderer.shapes().last_upload_bytes
    };
    upload(&mut renderer, &mut ui);
    for &id in [ids[0], ids[199]].iter() {
        ui.with_widget::<Bar, _>(id, |b, ctx| {
            b.0 = 0.9;
            ctx.request_paint();
        });
    }
    let quad = size_of::<Instance>();
    assert_eq!(
        upload(&mut renderer, &mut ui),
        2 * quad,
        "two instances, not the 198 between them (more than spans merge across)"
    );
}

#[test]
fn a_window_draws_without_its_popups_and_its_popups_draw_alone_on_a_surface_of_their_own() {
    // Lane G: a popup over a plug-in's editor goes on a window of its own, above the editor.
    let gpu = gpu();
    let pipeline = ShapePipeline::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    let (mut ui, win, a, _) = scene();
    let anchor = Rect::new(10.0, 10.0, 40.0, 20.0);
    let popup = ui
        .open_popup(
            a,
            Sized(Colour::rgb(0x0000ff)),
            anchor,
            zonus_ui::Placement::Below,
        )
        .unwrap();
    let report = ui.frame(win, Instant::now());
    let layer = ui.popup_layer(win).unwrap();
    let place = ui.rect(popup).unwrap();

    let mut whole = WindowRenderer::new(&gpu.device, &pipeline);
    whole.sync(&gpu.device, &gpu.queue, &ui, win, &report);
    assert_eq!(whole.shapes().len(), 3, "both fills and the popup");

    let mut main = WindowRenderer::new(&gpu.device, &pipeline);
    main.set_part(Part::Without(layer));
    main.sync(&gpu.device, &gpu.queue, &ui, win, &report);
    let blue = |r: &WindowRenderer| {
        r.shapes()
            .instances()
            .iter()
            .filter(|i| i.colours[0] == 0x0000ffff)
            .count()
    };
    assert_eq!(
        (main.shapes().len(), blue(&main)),
        (2, 0),
        "the window without it"
    );

    let mut popups = WindowRenderer::new(&gpu.device, &pipeline);
    popups.set_part(Part::Only(layer, place.origin()));
    popups.sync(&gpu.device, &gpu.queue, &ui, win, &report);
    assert_eq!(
        (popups.shapes().len(), blue(&popups)),
        (1, 1),
        "the popup alone"
    );
    let shape = popups.shapes().instances()[0].shape;
    assert_eq!(
        [shape[0], shape[1]],
        [0.0, 0.0],
        "at the surface's top left: {shape:?}"
    );
}

/// A fill that measures itself: a popup is as big as its content.
struct Sized(Colour);

impl Widget for Sized {
    fn measure(
        &mut self,
        _: &mut zonus_ui::MeasureCtx,
        _: zonus_ui::taffy::Size<Option<f32>>,
        _: zonus_ui::taffy::Size<zonus_ui::taffy::AvailableSpace>,
    ) -> Size {
        Size::new(30.0, 10.0)
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        ctx.fill(ctx.bounds(), self.0);
    }
}
