//! The CPU renderer on its own, no GPU: where pixels land, in which byte order, at which stride,
//! what a clip cuts, and what a render costs and allocates. That it draws what the GPU draws is
//! `zonus-ui-gallery`'s test (`the_cpu_renderer_draws_the_gallery_as_the_gpu_does`).

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::time::Instant;

use zonus_ui::{Border, Colour, LayoutCtx, PaintCtx, Point, Rect, Size, Ui, Widget};
use zonus_ui_raster::{PixelOrder, Rasterizer, Target};

struct Counting;
thread_local! {
    static ALLOCATIONS: Cell<u64> = const { Cell::new(0) };
}
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = ALLOCATIONS.try_with(|n| n.set(n.get() + 1));
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}
#[global_allocator]
static GLOBAL: Counting = Counting;

/// A red square at (2, 2) 4 x 4 logical, a translucent green line across, and a blue square cut
/// by a rounded clip.
struct Scene;

impl Widget for Scene {
    fn layout(&mut self, _: &mut LayoutCtx, _: Size) {}
    fn paint(&mut self, ctx: &mut PaintCtx) {
        ctx.fill(Rect::new(2.0, 2.0, 4.0, 4.0), Colour::rgb(0xff0000));
        ctx.line(
            Point::new(0.0, 10.5),
            Point::new(20.0, 10.5),
            1.0,
            Colour::rgba(0x00ff0080),
        );
        ctx.push_clip(Rect::new(12.0, 2.0, 4.0, 4.0), 0.0);
        ctx.fill(Rect::new(10.0, 0.0, 10.0, 10.0), Colour::rgb(0x0000ff));
        ctx.pop_clip();
        ctx.bordered(
            Rect::new(2.0, 13.0, 8.0, 6.0),
            0.0,
            Colour::rgb(0x202020),
            Border {
                width: 1.0,
                colour: Colour::rgb(0xffffff),
            },
        );
    }
}

fn scene(scale: f32) -> (Ui, zonus_ui::WindowKey) {
    let now = Instant::now();
    let mut ui = Ui::new(now);
    let key = ui.add_window(Scene, Size::new(20.0, 20.0), scale);
    ui.layout(key, now);
    ui.frame(key, now);
    (ui, key)
}

fn px(buf: &[u8], stride: usize, x: usize, y: usize) -> [u8; 4] {
    buf[y * stride + x * 4..][..4].try_into().unwrap()
}

#[test]
fn shapes_land_on_their_pixels_crisp_on_the_grid() {
    let (ui, key) = scene(1.0);
    let mut r = Rasterizer::new();
    let (w, h, rgba) = r.render_rgba(&ui, key, Colour::rgb(0x000000)).unwrap();
    assert_eq!((w, h), (20, 20));
    let at = |x, y| px(&rgba, 80, x, y);
    println!(
        "inside the square {:?}, its edge outside {:?}, the line {:?}, clipped blue {:?} and cut {:?}, border {:?} fill {:?}",
        at(3, 3),
        at(6, 3),
        at(5, 10),
        at(13, 3),
        at(11, 3),
        at(2, 13),
        at(5, 15)
    );
    assert_eq!(
        at(3, 3),
        [255, 0, 0, 255],
        "a rectangle on the grid fills its pixels"
    );
    assert_eq!(at(2, 2), [255, 0, 0, 255]);
    assert_eq!(at(6, 3), [0, 0, 0, 255], "and not the next");
    assert_eq!(
        at(5, 10),
        [0, 128, 0, 255],
        "half-alpha green over black, a one-pixel line on its row"
    );
    assert_eq!(at(5, 9), [0, 0, 0, 255]);
    assert_eq!(at(13, 3), [0, 0, 255, 255], "inside the clip");
    assert_eq!(at(11, 3), [0, 0, 0, 255], "cut by it");
    assert_eq!(
        at(2, 13),
        [255, 255, 255, 255],
        "the border lies inside the rectangle"
    );
    assert_eq!(at(5, 15), [32, 32, 32, 255]);
}

#[test]
fn the_buffer_takes_any_stride_and_either_byte_order() {
    let (ui, key) = scene(2.0);
    let mut r = Rasterizer::new();
    let (w, h) = (40u32, 40u32);
    let stride = 40 * 4 + 12;
    let mut buf = vec![0xAAu8; stride * 40];
    assert!(r.render(
        &ui,
        key,
        Colour::rgba(0x10203040),
        Target {
            pixels: &mut buf,
            width: w,
            height: h,
            stride,
            order: PixelOrder::Bgra
        }
    ));
    println!(
        "red in B, G, R, A: {:?}; the background {:?}; padding {:?}",
        px(&buf, stride, 6, 6),
        px(&buf, stride, 0, 0),
        &buf[160..172]
    );
    assert_eq!(px(&buf, stride, 6, 6), [0, 0, 255, 255]);
    assert_eq!(
        px(&buf, stride, 0, 0),
        [0x30, 0x20, 0x10, 0x40],
        "straight alpha, B G R A"
    );
    assert!(
        buf[160..172].iter().all(|b| *b == 0xAA),
        "the padding past each row is not touched"
    );
    let mut small = vec![0u8; 100];
    assert!(
        !r.render(
            &ui,
            key,
            Colour::BLACK,
            Target {
                pixels: &mut small,
                width: w,
                height: h,
                stride,
                order: PixelOrder::Rgba
            }
        ),
        "a buffer too small is refused"
    );
}

#[test]
fn a_second_render_allocates_nothing_and_its_cost_is_printed() {
    let (ui, key) = scene(2.0);
    let mut r = Rasterizer::new();
    let mut buf = vec![0u8; 40 * 40 * 4];
    let go = |r: &mut Rasterizer, buf: &mut Vec<u8>| {
        r.render(
            &ui,
            key,
            Colour::BLACK,
            Target {
                pixels: buf,
                width: 40,
                height: 40,
                stride: 160,
                order: PixelOrder::Bgra,
            },
        )
    };
    go(&mut r, &mut buf);
    let before = ALLOCATIONS.with(Cell::get);
    let t = Instant::now();
    for _ in 0..100 {
        go(&mut r, &mut buf);
    }
    let each = t.elapsed().as_secs_f64() * 1e4;
    let made = ALLOCATIONS.with(Cell::get) - before;
    // `Ui::paint_order` hands back a new list: one allocation a render, the toolkit's.
    println!(
        "100 renders of 40 x 40: {each:.1} us each; {made} allocations ({} a render)",
        made / 100
    );
    assert!(
        made <= 100,
        "at most the paint order's list, {made} in 100 renders"
    );
}

/// Draws an image over the whole window.
struct Picture(zonus_ui::ImageId);

impl Widget for Picture {
    fn layout(&mut self, _: &mut LayoutCtx, _: Size) {}
    fn paint(&mut self, ctx: &mut PaintCtx) {
        ctx.image(Rect::new(0.0, 0.0, 4.0, 4.0), self.0);
    }
}

#[test]
fn a_replaced_image_is_drawn_with_its_new_pixels() {
    let now = Instant::now();
    let mut ui = Ui::new(now);
    let solid = |rgba: [u8; 4]| zonus_ui::Raster::from_rgba(1, 1, rgba.to_vec()).unwrap();
    let id = ui.add_image(solid([255, 0, 0, 255]));
    let key = ui.add_window(Picture(id), Size::new(4.0, 4.0), 1.0);
    ui.frame(key, now);
    let mut r = Rasterizer::new();
    let bg = Colour::rgba(0x000000ff);
    let (_, _, first) = r.render_rgba(&ui, key, bg).unwrap();
    assert_eq!(px(&first, 16, 1, 1), [255, 0, 0, 255]);

    // The same size, then another size: the cache follows the image's version either way.
    ui.replace_image(id, solid([0, 0, 255, 255]));
    ui.frame(key, now);
    let (_, _, second) = r.render_rgba(&ui, key, bg).unwrap();
    assert_eq!(
        px(&second, 16, 1, 1),
        [0, 0, 255, 255],
        "the new pixels, not the cached ones"
    );

    ui.replace_image(
        id,
        zonus_ui::Raster::from_rgba(2, 1, [[0, 255, 0, 255]; 2].concat()).unwrap(),
    );
    ui.frame(key, now);
    let (_, _, third) = r.render_rgba(&ui, key, bg).unwrap();
    assert_eq!(px(&third, 16, 1, 1), [0, 255, 0, 255]);
}
