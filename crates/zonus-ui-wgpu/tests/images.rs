//! Images on a real GPU: stretched rasters, tinted icons, vector images rasterised at the drawn
//! pixel size, and an atlas that grows without moving what it holds.

use std::time::Instant;

use zonus_ui::{Colour, ImageId, LayoutCtx, PaintCtx, Raster, Rect, Size, Ui, Vector, Widget};
use zonus_ui_wgpu::{Gpu, ShapePipeline, Snapshot, WindowRenderer};

const BG: u32 = 0x000000;

struct Painter(Box<dyn Fn(&mut PaintCtx)>);

impl Widget for Painter {
    fn paint(&mut self, ctx: &mut PaintCtx) {
        (self.0)(ctx);
    }
}

struct Fill;

impl Widget for Fill {
    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        for c in ctx.children() {
            ctx.place_child(c, Rect::new(0.0, 0.0, size.w, size.h));
        }
    }
}

fn gpu() -> Gpu {
    Gpu::headless().expect("these tests need a GPU")
}

/// A 100x100 window at `scale` whose only widget paints with `paint`, given the image ids.
fn render(
    scale: f32,
    images: Vec<zonus_ui::ImageSource>,
    paint: impl Fn(&mut PaintCtx, &[ImageId]) + 'static,
) -> Snapshot {
    let mut ui = Ui::new(Instant::now());
    let ids: Vec<ImageId> = images.into_iter().map(|i| ui.add_image(i)).collect();
    let win = ui.add_window(Fill, Size::new(100.0, 100.0), scale);
    let root = ui.root(win).unwrap();
    ui.add_child(root, Painter(Box::new(move |ctx| paint(ctx, &ids))))
        .unwrap();
    Snapshot::take(&gpu(), &mut ui, win, Instant::now(), BG)
}

#[test]
fn a_raster_image_is_stretched_over_its_rectangle() {
    // Two texels, red and blue, stretched over 80 px: each covers 40.
    let image = Raster::from_rgba(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).unwrap();
    let shot = render(1.0, vec![image.into()], |ctx, ids| {
        ctx.image(Rect::new(10.0, 10.0, 80.0, 20.0), ids[0])
    });
    assert_eq!(
        shot.pixel(15, 20),
        0xff0000,
        "the left end is the red texel"
    );
    assert_eq!(
        shot.pixel(84, 20),
        0x0000ff,
        "the right end is the blue texel"
    );
    assert_eq!(shot.pixel(5, 20), BG, "outside the rectangle");
}

const DOT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16">
  <circle cx="8" cy="8" r="6" fill="black"/>
</svg>"#;

#[test]
fn an_icon_takes_its_colour_from_the_tint() {
    let icon = Vector::from_svg(DOT).unwrap();
    let shot = render(1.0, vec![icon.into()], |ctx, ids| {
        ctx.icon(
            Rect::new(20.0, 20.0, 32.0, 32.0),
            ids[0],
            Colour::rgb(0x00ff00),
        )
    });
    assert_eq!(
        shot.pixel(36, 36),
        0x00ff00,
        "the dot's centre is the tint, not the SVG's black"
    );
    assert_eq!(
        shot.pixel(21, 21),
        BG,
        "the corner of the icon's square is empty"
    );
}

#[test]
fn a_vector_image_is_rasterised_at_the_drawn_pixel_size() {
    let gpu = gpu();
    let pipeline = ShapePipeline::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    let mut renderer = WindowRenderer::new(&gpu.device, &pipeline);
    let mut ui = Ui::new(Instant::now());
    let dot = ui.add_image(Vector::from_svg(DOT).unwrap());
    let win = ui.add_window(Fill, Size::new(100.0, 100.0), 2.0);
    let root = ui.root(win).unwrap();
    ui.add_child(
        root,
        Painter(Box::new(move |ctx| {
            ctx.icon(Rect::new(0.0, 0.0, 24.0, 24.0), dot, Colour::rgb(0xffffff))
        })),
    )
    .unwrap();
    let report = ui.frame(win, Instant::now());
    renderer.sync(&gpu.device, &gpu.queue, &ui, win, &report);
    let uv = renderer
        .shapes()
        .instances()
        .iter()
        .find(|i| i.params[3] == zonus_ui_wgpu::KIND_IMAGE)
        .unwrap()
        .uv;
    assert_eq!(
        (uv[2], uv[3]),
        (48.0, 48.0),
        "24 logical px at scale 2 is 48 texels: {uv:?}"
    );
}

#[test]
fn the_atlas_grows_and_keeps_what_it_holds() {
    // Twelve 200x200 images do not fit the first 512x512 texture.
    let colours: Vec<[u8; 4]> = (0..12)
        .map(|i| [20 * i as u8, 255 - 20 * i as u8, 7, 255])
        .collect();
    let images = colours
        .iter()
        .map(|c| {
            Raster::from_rgba(200, 200, c.repeat(200 * 200))
                .unwrap()
                .into()
        })
        .collect();
    let shot = render(1.0, images, |ctx, ids| {
        for (i, &id) in ids.iter().enumerate() {
            let (x, y) = ((i % 4) as f32 * 25.0, (i / 4) as f32 * 25.0);
            ctx.image(Rect::new(x, y, 20.0, 20.0), id);
        }
    });
    for (i, c) in colours.iter().enumerate() {
        let (x, y) = ((i % 4) as u32 * 25 + 10, (i / 4) as u32 * 25 + 10);
        let want = (u32::from(c[0]) << 16) | (u32::from(c[1]) << 8) | u32::from(c[2]);
        assert_eq!(
            shot.pixel(x, y),
            want,
            "image {i} at {x},{y}: got {:06x}, want {want:06x}",
            shot.pixel(x, y)
        );
    }
}

#[test]
fn a_removed_image_draws_nothing() {
    let gpu = gpu();
    let mut ui = Ui::new(Instant::now());
    let id = ui.add_image(Raster::from_rgba(1, 1, vec![255, 255, 255, 255]).unwrap());
    ui.remove_image(id);
    let win = ui.add_window(Fill, Size::new(100.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    ui.add_child(
        root,
        Painter(Box::new(move |ctx| {
            ctx.image(Rect::new(0.0, 0.0, 50.0, 50.0), id)
        })),
    )
    .unwrap();
    let shot = Snapshot::take(&gpu, &mut ui, win, Instant::now(), BG);
    assert_eq!(shot.pixel(25, 25), BG);
}

/// An image registered to keep its own colours is drawn in them wherever a widget draws it as an
/// icon (lane I: a user's imported toolbar icon, which C++ never tinted), while the same picture
/// registered plainly takes the tint.
#[test]
fn an_image_that_keeps_its_colours_ignores_the_tint() {
    const RED_DOT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16">
  <circle cx="8" cy="8" r="6" fill="#ff0000"/>
</svg>"##;
    let mut ui = Ui::new(Instant::now());
    let own = ui.add_image(Vector::from_svg(RED_DOT).unwrap());
    ui.set_image_keeps_colours(own, true);
    let plain = ui.add_image(Vector::from_svg(RED_DOT).unwrap());
    let win = ui.add_window(Fill, Size::new(100.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    ui.add_child(
        root,
        Painter(Box::new(move |ctx| {
            ctx.icon(Rect::new(0.0, 0.0, 32.0, 32.0), own, Colour::rgb(0x00ff00));
            ctx.icon(
                Rect::new(50.0, 0.0, 32.0, 32.0),
                plain,
                Colour::rgb(0x00ff00),
            );
        })),
    )
    .unwrap();
    let shot = Snapshot::take(&gpu(), &mut ui, win, Instant::now(), BG);
    assert_eq!(shot.pixel(16, 16), 0xff0000, "its own red");
    assert_eq!(shot.pixel(66, 16), 0x00ff00, "the plain one tinted");
}
