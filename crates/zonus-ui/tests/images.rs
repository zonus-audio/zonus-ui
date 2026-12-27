//! Images on the CPU: PNG decoding into premultiplied RGBA, SVG rasterising, and the registry.

use std::time::Instant;

use zonus_ui::{ImageError, ImageSource, Raster, Rect, Size, Ui, Vector};

/// Encodes `pixels` (8-bit, of `color`) as a PNG with the `png` crate.
fn encode(width: u32, height: u32, color: png::ColorType, pixels: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(pixels)
        .unwrap();
    out
}

#[test]
fn a_png_decodes_to_premultiplied_rgba() {
    let bytes = encode(
        2,
        1,
        png::ColorType::Rgba,
        &[255, 0, 0, 255, 0, 0, 255, 128],
    );
    let r = Raster::from_png(&bytes).unwrap();
    assert_eq!((r.width, r.height), (2, 1));
    assert_eq!(r.pixel(0, 0), [255, 0, 0, 255], "opaque red");
    assert_eq!(
        r.pixel(1, 0),
        [0, 0, 128, 128],
        "half-transparent blue, premultiplied"
    );
}

#[test]
fn rgb_and_grey_pngs_become_opaque_rgba() {
    let rgb = Raster::from_png(&encode(1, 1, png::ColorType::Rgb, &[10, 20, 30])).unwrap();
    assert_eq!(rgb.pixel(0, 0), [10, 20, 30, 255]);
    let grey = Raster::from_png(&encode(1, 1, png::ColorType::Grayscale, &[77])).unwrap();
    assert_eq!(grey.pixel(0, 0), [77, 77, 77, 255]);
}

#[test]
fn broken_input_is_an_error_not_a_panic() {
    assert!(matches!(
        Raster::from_png(b"not a png"),
        Err(ImageError::Png(_))
    ));
    assert!(matches!(Vector::from_svg(b"<svg"), Err(ImageError::Svg(_))));
    let short = Raster::from_rgba(2, 2, vec![0; 15]);
    assert_eq!(
        short,
        Err(ImageError::Size {
            width: 2,
            height: 2,
            bytes: 15
        })
    );
}

const HALF_RED: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">
  <rect x="0" y="0" width="5" height="10" fill="red"/>
</svg>"#;

#[test]
fn an_svg_rasterises_at_the_size_asked_for() {
    let v = Vector::from_svg(HALF_RED).unwrap();
    assert_eq!(v.natural_size(), Size::new(10.0, 10.0));
    let r = v.rasterize(40, 20);
    assert_eq!((r.width, r.height), (40, 20));
    assert_eq!(r.pixel(5, 10), [255, 0, 0, 255], "inside the left half");
    assert_eq!(r.pixel(30, 10), [0, 0, 0, 0], "the right half is empty");
    assert_eq!(
        r.pixel(19, 10),
        [255, 0, 0, 255],
        "the edge at x = 20 is sharp: the last red column"
    );
    assert_eq!(r.pixel(20, 10), [0, 0, 0, 0], "and the first empty one");
}

#[test]
fn the_registry_hands_out_ids_that_are_never_reused() {
    let mut ui = Ui::new(Instant::now());
    let a = ui.add_image(Raster::from_rgba(1, 1, vec![1, 2, 3, 255]).unwrap());
    ui.remove_image(a);
    let b = ui.add_image(Vector::from_svg(HALF_RED).unwrap());
    assert_ne!(a, b);
    assert!(ui.image(a).is_none());
    assert!(matches!(ui.image(b), Some(ImageSource::Vector(_))));
}

#[test]
fn an_image_counts_in_a_display_lists_bounds() {
    let mut list = zonus_ui::DisplayList::default();
    let mut ui = Ui::new(Instant::now());
    let id = ui.add_image(Raster::from_rgba(1, 1, vec![0, 0, 0, 255]).unwrap());
    list.push(zonus_ui::Primitive::Image {
        rect: Rect::new(5.0, 5.0, 10.0, 10.0),
        image: id,
        radii: 0.0.into(),
        tint: None,
    });
    assert_eq!(list.bounds(), Some(Rect::new(5.0, 5.0, 10.0, 10.0)));
    assert_eq!(list.drawn_count(), 1);
}

#[test]
fn a_raster_gives_its_pixels_back_with_straight_alpha() {
    let straight = vec![255, 0, 0, 128, 10, 20, 30, 255, 99, 99, 99, 0];
    let r = Raster::from_rgba(3, 1, straight).unwrap();
    assert_eq!(r.pixel(0, 0), [128, 0, 0, 128], "stored premultiplied");
    assert_eq!(
        r.to_rgba(),
        vec![255, 0, 0, 128, 10, 20, 30, 255, 0, 0, 0, 0],
        "straight again; a clear pixel has no colour left to give back"
    );
}

/// A square drawing, red to its edges.
fn square() -> Vector {
    Vector::from_svg(
        br##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="#ff0000"/></svg>"##,
    )
    .unwrap()
}

#[test]
fn an_app_icon_sits_on_apples_grid_at_every_size() {
    // 824 of 1024 px of art, centred, its margin clear: the Dock's icon at run time and the
    // bundle's .icns at build time are the same raster (the build session, 2026-10-23).
    for (size, art, first) in [(1024, 824, 100), (512, 412, 50), (32, 26, 3), (16, 13, 1)] {
        let r = zonus_ui::app_icon_raster(&square(), size);
        assert_eq!((r.width, r.height), (size, size));
        let mid = size / 2;
        let last = first + art - 1;
        for (x, y, alpha) in [
            (first - 1, mid, 0),
            (first, mid, 255),
            (last, mid, 255),
            (last + 1, mid, 0),
            (mid, first - 1, 0),
            (mid, last + 1, 0),
        ] {
            assert_eq!(r.pixel(x, y)[3], alpha, "{size} px: alpha at ({x}, {y})");
        }
    }
}

#[test]
fn an_app_icon_as_a_png_reads_back_as_its_raster() {
    let png = zonus_ui::macos_app_icon_png(&square(), 64);
    let back = Raster::from_png(&png).unwrap();
    assert_eq!(back, zonus_ui::app_icon_raster(&square(), 64));
    assert_eq!(
        zonus_ui::macos_app_icon_png(&square(), 64),
        png,
        "the same bytes every time"
    );
}

/// Paints `image` over its whole rectangle, or a plain fill without one.
struct Shows(Option<zonus_ui::ImageId>);

impl zonus_ui::Widget for Shows {
    fn paint(&mut self, ctx: &mut zonus_ui::PaintCtx) {
        let r = Rect::new(0.0, 0.0, ctx.size().w, ctx.size().h);
        match self.0 {
            Some(image) => ctx.image(r, image),
            None => ctx.fill(r, zonus_ui::Colour::rgb(0x808080)),
        }
    }
}

struct Halves;

impl zonus_ui::Widget for Halves {
    fn layout(&mut self, ctx: &mut zonus_ui::LayoutCtx, size: Size) {
        for (i, c) in ctx.children().into_iter().enumerate() {
            ctx.place_child(
                c,
                Rect::new(i as f32 * size.w / 2.0, 0.0, size.w / 2.0, size.h),
            );
        }
    }
}

#[test]
fn replacing_an_image_keeps_its_id_and_bumps_its_version() {
    let mut ui = Ui::new(Instant::now());
    let id = ui.add_image(Raster::from_rgba(1, 1, vec![255, 0, 0, 255]).unwrap());
    assert_eq!(ui.image_version(id), Some(0), "a new image is at version 0");
    assert!(ui.replace_image(
        id,
        Raster::from_rgba(2, 1, vec![0, 0, 255, 255, 0, 0, 255, 255]).unwrap()
    ));
    assert_eq!(ui.image_version(id), Some(1), "each replacement bumps it");
    assert!(matches!(ui.image(id), Some(ImageSource::Raster(r)) if r.width == 2));
    assert!(ui.replace_image(id, Vector::from_svg(HALF_RED).unwrap()));
    assert_eq!(ui.image_version(id), Some(2));
    assert!(matches!(ui.image(id), Some(ImageSource::Vector(_))));

    ui.remove_image(id);
    assert_eq!(ui.image_version(id), None, "a removed image has no version");
    assert!(
        !ui.replace_image(id, Raster::from_rgba(1, 1, vec![0; 4]).unwrap()),
        "a removed id is not brought back"
    );
    assert!(ui.image(id).is_none());
}

#[test]
fn replacing_an_image_repaints_the_widgets_that_draw_it() {
    let now = Instant::now();
    let mut ui = Ui::new(now);
    let id = ui.add_image(Raster::from_rgba(1, 1, vec![255, 0, 0, 255]).unwrap());
    let other = ui.add_image(Raster::from_rgba(1, 1, vec![0, 255, 0, 255]).unwrap());
    let key = ui.add_window(Halves, Size::new(40.0, 20.0), 1.0);
    let root = ui.root(key).unwrap();
    let drawing = ui.add_child(root, Shows(Some(id))).unwrap();
    let elsewhere = ui.add_child(root, Shows(Some(other))).unwrap();
    ui.frame(key, now);
    assert!(ui.frame(key, now).repainted.is_empty(), "settled");

    assert!(ui.replace_image(id, Raster::from_rgba(1, 1, vec![0, 0, 255, 255]).unwrap()));
    let report = ui.frame(key, now);
    assert!(
        report.repainted.contains(&drawing),
        "the widget drawing it repaints, so a renderer draws the new pixels"
    );
    assert!(
        !report.repainted.contains(&elsewhere),
        "one drawing another image does not"
    );
    assert!(
        !report.damage.is_empty(),
        "and its rectangle is presented again"
    );
}
