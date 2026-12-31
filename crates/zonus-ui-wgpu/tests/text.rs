//! Text on a real GPU: glyphs rasterised through the atlas, sharp at the window's scale, and
//! cached.

use std::time::Instant;

use zonus_ui::{
    Colour, Label, LayoutCtx, Rect, Size, TextStyle, Theme, Ui, Widget, WidgetId, WindowKey, tokens,
};
use zonus_ui_wgpu::{Gpu, ShapePipeline, Snapshot, WindowRenderer};

const BG: u32 = 0x000000;

/// Places its only child at a fixed rectangle.
struct Place(Rect);

impl Widget for Place {
    fn layout(&mut self, ctx: &mut LayoutCtx, _size: Size) {
        for c in ctx.children() {
            ctx.place_child(c, self.0);
        }
    }
}

fn label(text: &str, size: f32, scale: f32) -> (Ui, WindowKey, WidgetId) {
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(
        Place(Rect::new(10.0, 10.0, 180.0, 80.0)),
        Size::new(200.0, 100.0),
        scale,
    );
    let root = ui.root(win).unwrap();
    let style = TextStyle {
        size,
        colour: Colour::rgb(0xffffff),
        ..TextStyle::default()
    };
    ui.set_theme(Theme::neutral().with_text(tokens::TEXT_BODY, style));
    let id = ui.add_child(root, Label::new(text)).unwrap();
    (ui, win, id)
}

/// How much ink row `y` holds: the sum of its coverage (red, 0 to 1). For a vertical stem that is
/// its width in pixels, anti-aliased edges included.
fn ink(shot: &Snapshot, y: u32) -> f32 {
    (0..shot.width)
        .map(|x| (shot.pixel(x, y) >> 16) as f32 / 255.0)
        .sum()
}

#[test]
fn a_glyph_is_drawn_inside_its_label_in_the_text_colour() {
    let gpu = Gpu::headless().expect("a GPU");
    let (mut ui, win, _) = label("I", 40.0, 1.0);
    let shot = Snapshot::take(&gpu, &mut ui, win, Instant::now(), BG);
    let lit: Vec<(u32, u32)> = (0..shot.height)
        .flat_map(|y| (0..shot.width).map(move |x| (x, y)))
        .filter(|&(x, y)| shot.pixel(x, y) == 0xffffff)
        .collect();
    assert!(lit.len() > 40, "full-white pixels of the I: {}", lit.len());
    let (x0, x1) = (
        lit.iter().map(|p| p.0).min().unwrap(),
        lit.iter().map(|p| p.0).max().unwrap(),
    );
    let (y0, y1) = (
        lit.iter().map(|p| p.1).min().unwrap(),
        lit.iter().map(|p| p.1).max().unwrap(),
    );
    println!("the I covers x {x0}..={x1}, y {y0}..={y1}");
    assert!(
        x0 >= 10 && y0 >= 10 && y1 < 10 + 60,
        "inside the label's place: x {x0}..={x1}, y {y0}..={y1}"
    );
    assert!(
        y1 - y0 > 20,
        "a 40 px capital is more than 20 px tall: {}",
        y1 - y0
    );
}

#[test]
fn glyphs_are_rasterised_at_the_windows_scale() {
    let gpu = Gpu::headless().expect("a GPU");
    let (mut one, w1, _) = label("I", 20.0, 1.0);
    let (mut two, w2, _) = label("I", 20.0, 2.0);
    let s1 = Snapshot::take(&gpu, &mut one, w1, Instant::now(), BG);
    let s2 = Snapshot::take(&gpu, &mut two, w2, Instant::now(), BG);
    // Rows through the middle of the capital: label top 10, cap height about 15 of 20 px.
    let (a, b) = (ink(&s1, 22), ink(&s2, 44));
    println!(
        "stem at scale 1: {a:.2} px, at scale 2: {b:.2} px, ratio {:.3}",
        b / a
    );
    assert!(
        a > 1.0 && (b / a - 2.0).abs() < 0.1,
        "the stem's ink doubles: {a:.2} -> {b:.2}"
    );
}

#[test]
fn a_second_frame_rasterises_nothing_new() {
    let gpu = Gpu::headless().expect("a GPU");
    let pipeline = ShapePipeline::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    let mut renderer = WindowRenderer::new(&gpu.device, &pipeline);
    let (mut ui, win, id) = label("Hello", 16.0, 2.0);
    let report = ui.frame(win, Instant::now());
    renderer.sync(&gpu.device, &gpu.queue, &ui, win, &report);
    let first = renderer.atlas().len();
    assert!(
        (4..=20).contains(&first),
        "H e l o, each at up to four quarter-pixel offsets: {first}"
    );
    ui.with_widget::<Label, _>(id, |_, ctx| ctx.request_paint());
    let report = ui.frame(win, Instant::now());
    renderer.sync(&gpu.device, &gpu.queue, &ui, win, &report);
    assert_eq!(
        renderer.atlas().len(),
        first,
        "repainting the same text reuses every glyph"
    );
    assert!(
        !renderer.last_sync_rebuilt,
        "same glyph count: the range is rewritten in place"
    );
}

/// The ink's bounding box in a snapshot, and its pixels inside it.
fn ink_box(shot: &Snapshot) -> (u32, u32, Vec<Vec<u32>>) {
    let lit = |x, y| shot.pixel(x, y) != BG;
    let xs: Vec<u32> = (0..shot.width)
        .filter(|&x| (0..shot.height).any(|y| lit(x, y)))
        .collect();
    let ys: Vec<u32> = (0..shot.height)
        .filter(|&y| (0..shot.width).any(|x| lit(x, y)))
        .collect();
    let (x0, x1, y0, y1) = (xs[0], *xs.last().unwrap(), ys[0], *ys.last().unwrap());
    let rows = (y0..=y1)
        .map(|y| (x0..=x1).map(|x| shot.pixel(x, y)).collect())
        .collect();
    (x1 - x0 + 1, y1 - y0 + 1, rows)
}

/// Text turned a quarter turn is the upright text's pixels turned, exactly: the glyphs are the
/// atlas's own, read along the other axis on whole pixels, never resampled (lane J's mixer
/// captions). At scale 1 and 2.
#[test]
fn turned_text_is_the_upright_text_turned_pixel_for_pixel() {
    let gpu = Gpu::headless().expect("a GPU");
    for scale in [1.0, 2.0] {
        let (mut ui, win, id) = label("Bus 12", 14.0, scale);
        let up = ink_box(&Snapshot::take(&gpu, &mut ui, win, Instant::now(), BG));
        for turn in [
            zonus_ui::TextTurn::Clockwise,
            zonus_ui::TextTurn::CounterClockwise,
        ] {
            let (mut ui, win, _) = label("Bus 12", 14.0, scale);
            let root = ui.root(win).unwrap();
            let old = ui.children(root)[0];
            ui.remove(old);
            ui.add_child(root, Label::new("Bus 12").turned(turn))
                .unwrap();
            let side = ink_box(&Snapshot::take(&gpu, &mut ui, win, Instant::now(), BG));
            let (w, h) = (up.0 as usize, up.1 as usize);
            assert_eq!(
                (side.0, side.1),
                (up.1, up.0),
                "{turn:?} at {scale}: the box turned"
            );
            for (y, row) in up.2.iter().enumerate() {
                for (x, &ink) in row.iter().enumerate() {
                    let (sx, sy) = match turn {
                        zonus_ui::TextTurn::Clockwise => (h - 1 - y, x),
                        _ => (y, w - 1 - x),
                    };
                    assert_eq!(
                        side.2[sy][sx], ink,
                        "{turn:?} at {scale}: upright ({x}, {y}) against turned ({sx}, {sy})"
                    );
                }
            }
        }
        let _ = id;
    }
}
