//! The drawing primitives, checked pixel by pixel on a real GPU at scale 1: rounded corners,
//! borders, gradients, clips, shadows and anti-aliased edges.

use std::time::Instant;

use zonus_ui::{Border, Colour, LayoutCtx, Paint, PaintCtx, Point, Rect, Size, Ui, Widget};
use zonus_ui_wgpu::{Gpu, Snapshot};

const BG: u32 = 0x000000;
const RED: Colour = Colour::rgb(0xff0000);
const WHITE: Colour = Colour::rgb(0xffffff);

/// A widget that paints whatever its closure records.
struct Painter(Box<dyn Fn(&mut PaintCtx)>);

impl Widget for Painter {
    fn paint(&mut self, ctx: &mut PaintCtx) {
        (self.0)(ctx);
    }
}

/// A root that places its single child at a fixed rectangle.
struct Place(Rect);

impl Widget for Place {
    fn layout(&mut self, ctx: &mut LayoutCtx, _size: Size) {
        for c in ctx.children() {
            ctx.place_child(c, self.0);
        }
    }
}

/// Renders a 100x100 window at scale 1 whose child, at `at`, paints with `paint`.
fn render(at: Rect, paint: impl Fn(&mut PaintCtx) + 'static) -> Snapshot {
    let gpu = Gpu::headless().expect("these tests need a GPU");
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Place(at), Size::new(100.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    ui.add_child(root, Painter(Box::new(paint))).unwrap();
    Snapshot::take(&gpu, &mut ui, win, Instant::now(), BG)
}

fn red(p: u32) -> u32 {
    p >> 16
}

#[test]
fn rounded_corners_are_cut_and_anti_aliased() {
    let shot = render(Rect::new(0.0, 0.0, 100.0, 100.0), |ctx| {
        ctx.rounded(Rect::new(10.0, 10.0, 40.0, 40.0), 10.0, RED)
    });
    assert_eq!(
        shot.pixel(10, 10),
        BG,
        "the corner pixel is outside the arc"
    );
    assert_eq!(shot.pixel(30, 30), 0xff0000, "the middle is filled");
    assert_eq!(
        shot.pixel(10, 30),
        0xff0000,
        "a straight edge is crisp on the pixel grid"
    );
    // The 10x10 corner square holds the arc: some of its pixels are partly covered.
    let partial: Vec<u32> = (10..20)
        .flat_map(|y| (10..20).map(move |x| (x, y)))
        .map(|(x, y)| red(shot.pixel(x, y)))
        .filter(|&r| r > 0 && r < 255)
        .collect();
    assert!(
        partial.len() >= 8,
        "partly covered pixels on the arc: {partial:?}"
    );
}

#[test]
fn a_border_lies_inside_the_edge() {
    let border = Border {
        width: 2.0,
        colour: WHITE,
    };
    let shot = render(Rect::new(0.0, 0.0, 100.0, 100.0), move |ctx| {
        ctx.bordered(Rect::new(10.0, 10.0, 40.0, 20.0), 0.0, RED, border)
    });
    let row: Vec<u32> = (8..14).map(|x| shot.pixel(x, 20)).collect();
    assert_eq!(
        row,
        [BG, BG, 0xffffff, 0xffffff, 0xff0000, 0xff0000],
        "pixels 8 to 13 across the left edge: {row:06x?}"
    );
}

#[test]
fn a_linear_gradient_runs_from_start_to_end() {
    let fill = Paint::Linear {
        from: Point::new(0.0, 0.0),
        to: Point::new(100.0, 0.0),
        start: Colour::rgb(0x000000),
        end: WHITE,
    };
    let shot = render(Rect::new(0.0, 0.0, 100.0, 100.0), move |ctx| {
        ctx.rounded(Rect::new(0.0, 0.0, 100.0, 100.0), 0.0, fill)
    });
    let samples: Vec<u32> = [0, 25, 50, 99]
        .iter()
        .map(|&x| red(shot.pixel(x, 50)))
        .collect();
    // Pixel centres sit at x + 0.5: 0.5 %, 25.5 %, 50.5 % and 99.5 % of the way.
    let want = [1, 65, 129, 254];
    for (got, want) in samples.iter().zip(want) {
        assert!(
            got.abs_diff(want) <= 2,
            "gradient samples {samples:?}, want about {want:?}"
        );
    }
}

#[test]
fn a_clip_cuts_what_follows_and_pops() {
    let shot = render(Rect::new(0.0, 0.0, 100.0, 100.0), |ctx| {
        ctx.push_clip(Rect::new(0.0, 0.0, 20.0, 100.0), 0.0);
        ctx.fill(Rect::new(0.0, 0.0, 40.0, 10.0), RED);
        ctx.pop_clip();
        ctx.fill(Rect::new(0.0, 20.0, 40.0, 10.0), WHITE);
    });
    assert_eq!(
        (shot.pixel(19, 5), shot.pixel(20, 5)),
        (0xff0000, BG),
        "cut at x = 20"
    );
    assert_eq!(shot.pixel(39, 25), 0xffffff, "after the pop nothing is cut");
}

#[test]
fn a_rounded_clip_cuts_corners() {
    let shot = render(Rect::new(0.0, 0.0, 100.0, 100.0), |ctx| {
        ctx.push_clip(Rect::new(10.0, 10.0, 40.0, 40.0), 12.0);
        ctx.fill(Rect::new(0.0, 0.0, 100.0, 100.0), RED);
        ctx.pop_clip();
    });
    assert_eq!(shot.pixel(10, 10), BG, "the clip's corner");
    assert_eq!(shot.pixel(30, 10), 0xff0000, "the clip's straight edge");
    assert_eq!(shot.pixel(60, 30), BG, "outside the clip");
}

#[test]
fn a_shadow_reaches_outside_its_widget() {
    // The widget is 20x20 at (40, 40); its shadow, blur 4, spreads about 12 px around it.
    let shadow = Colour::rgb(0xffffff);
    let shot = render(Rect::new(40.0, 40.0, 20.0, 20.0), move |ctx| {
        ctx.shadow(Rect::new(0.0, 0.0, 20.0, 20.0), 0.0, 4.0, shadow)
    });
    let inside = red(shot.pixel(50, 50));
    let edge = red(shot.pixel(40, 50));
    let outside = red(shot.pixel(36, 50));
    let far = red(shot.pixel(20, 50));
    assert!(inside > 240, "the middle is nearly full: {inside}");
    assert!((110..=145).contains(&edge), "half at the edge: {edge}");
    assert!(
        outside > 10 && outside < edge,
        "4 px outside the widget, still some shadow: {outside}"
    );
    assert_eq!(far, 0, "20 px away, none");
}

#[test]
fn an_edge_between_pixels_covers_both_halfway() {
    let shot = render(Rect::new(0.0, 0.0, 100.0, 100.0), |ctx| {
        ctx.fill(Rect::new(10.5, 0.0, 10.0, 10.0), WHITE)
    });
    let row: Vec<u32> = (9..13).map(|x| red(shot.pixel(x, 5))).collect();
    assert_eq!(row[0], 0, "left of the edge: {row:?}");
    assert!(
        row[1].abs_diff(128) <= 2,
        "pixel 10 is half covered: {row:?}"
    );
    assert_eq!(row[2], 255, "pixel 11 is inside: {row:?}");
}

#[test]
fn a_line_runs_between_its_ends_its_width_across_with_round_ends() {
    // A 4 px line along y = 50 from x 20 to 80, and a diagonal one from (20, 20) to (40, 40).
    let shot = render(Rect::new(0.0, 0.0, 100.0, 100.0), |ctx| {
        ctx.line(Point::new(20.0, 50.0), Point::new(80.0, 50.0), 4.0, RED);
        ctx.polyline(
            &[Point::new(20.0, 20.0), Point::new(40.0, 40.0)],
            2.0,
            WHITE,
        );
    });
    assert_eq!(shot.pixel(50, 49), 0xff0000, "on the line");
    assert_eq!(shot.pixel(50, 51), 0xff0000, "its width either side");
    assert_eq!(shot.pixel(50, 46), BG, "and nothing past it");
    assert!(
        red(shot.pixel(81, 50)) > 0x80,
        "a round end past the end point"
    );
    assert_eq!(shot.pixel(86, 50), BG, "but no further than its half width");
    assert_eq!(shot.pixel(30, 30), 0xffffff, "the diagonal's middle");
    assert_eq!(shot.pixel(30, 36), BG, "and off it");
    let edge = shot.pixel(31, 30) & 0xff;
    assert!(
        edge > 0 && edge < 0xff,
        "anti-aliased along its edge: {edge:#x}"
    );
}
