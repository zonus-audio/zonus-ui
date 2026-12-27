//! `paint_slider` for a view that paints its cells itself (zonus' track header fader, which drew
//! its own until v0.61.0), the pointer read back with `slider_proportion_at`, and a slider's fill
//! in the same colour as a knob's lit ring in every shipped theme. Since v0.61.0 a scale beside
//! the groove, its default's mark lit on the value as a knob's default dot is.

use zonus_ui::{
    Axis, Colour, Paint, PaintCtx, Point, Primitive, Rect, Size, Slider, SliderLook, ValueRange,
    Widget, WidgetState, paint_slider, slider_proportion_at, tokens,
};
use zonus_ui_testkit::{Harness, fixed};

const AREA: Rect = Rect {
    x: 10.0,
    y: 4.0,
    w: 112.0,
    h: 20.0,
};

/// Paints a horizontal slider in `AREA` at `proportion` and returns what it drew.
fn painted(proportion: f32) -> Vec<Primitive> {
    painted_with(proportion, &[], None)
}

/// The same with a scale at `scale` and a default at `default`.
fn painted_with(proportion: f32, scale: &[f32], default: Option<f32>) -> Vec<Primitive> {
    painted_look(proportion, scale, default, false)
}

/// The same with the scale above the groove when `before`.
fn painted_look(
    proportion: f32,
    scale: &[f32],
    default: Option<f32>,
    before: bool,
) -> Vec<Primitive> {
    struct P(f32, Vec<f32>, Option<f32>, bool);
    impl Widget for P {
        fn paint(&mut self, ctx: &mut PaintCtx) {
            let look = SliderLook {
                scale: &self.1,
                default: self.2,
                before: self.3,
            };
            paint_slider(
                ctx,
                AREA,
                Axis::Horizontal,
                self.0,
                look,
                WidgetState::default(),
            );
        }
    }
    let p = P(proportion, scale.to_vec(), default, before);
    let (h, id) = Harness::single(p, Size::new(200.0, 40.0), fixed(140.0, 30.0));
    h.ui.display_list(id).unwrap().items().to_vec()
}

fn rects(items: &[Primitive]) -> Vec<(Rect, Colour)> {
    items
        .iter()
        .filter_map(|p| match p {
            Primitive::Rect {
                rect,
                fill: Paint::Solid(c),
                ..
            } => Some((*rect, *c)),
            _ => None,
        })
        .collect()
}

#[test]
fn paint_slider_draws_the_widgets_groove_fill_and_thumb_inside_its_rect() {
    let theme = zonus_ui::Theme::neutral();
    let colour = |t| theme.colour(t, WidgetState::default());
    let r = rects(&painted(0.5));
    let [groove, fill, thumb] = r.as_slice() else {
        panic!("a groove, a fill and a thumb: {r:?}");
    };
    assert_eq!(groove.1, colour(tokens::SLIDER_GROOVE), "groove {groove:?}");
    assert_eq!(fill.1, colour(tokens::SLIDER_FILL), "fill {fill:?}");
    assert_eq!(thumb.1, colour(tokens::SLIDER_THUMB), "thumb {thumb:?}");
    // The travel is 112 - 8 = 104 px: half of it puts the 8 px thumb's left edge 52 px in.
    assert_eq!(
        (thumb.0.x, thumb.0.w, thumb.0.y, thumb.0.h),
        (AREA.x + 52.0, 8.0, AREA.y, AREA.h),
        "thumb {:?}",
        thumb.0
    );
    assert_eq!(
        (fill.0.x, fill.0.w, fill.0.h),
        (AREA.x + 4.0, 52.0, 6.0),
        "a 6 px fill {:?}",
        fill.0
    );
    assert!(
        groove.0.x >= AREA.x && groove.0.x + groove.0.w <= AREA.x + AREA.w,
        "the groove stays inside {AREA:?}: {:?}",
        groove.0
    );
}

#[test]
fn a_pointer_on_the_thumbs_centre_reads_back_its_proportion() {
    for p in [0.0_f32, 0.25, 0.5, 1.0] {
        let thumb = *rects(&painted(p)).last().map(|(r, _)| r).unwrap();
        let centre = Point::new(thumb.x + thumb.w / 2.0, AREA.y + AREA.h / 2.0);
        let back = slider_proportion_at(AREA, Axis::Horizontal, centre);
        assert!((back - p).abs() < 1e-5, "painted {p}, read back {back}");
    }
    let out = slider_proportion_at(AREA, Axis::Horizontal, Point::new(AREA.x - 30.0, 0.0));
    assert_eq!(out, 0.0, "left of the travel clamps to 0");
    // Vertical: up is more.
    let tall = Rect::new(0.0, 0.0, 20.0, 112.0);
    let top = slider_proportion_at(tall, Axis::Vertical, Point::new(10.0, 4.0));
    let bottom = slider_proportion_at(tall, Axis::Vertical, Point::new(10.0, 108.0));
    assert_eq!((top, bottom), (1.0, 0.0), "top {top}, bottom {bottom}");
}

#[test]
fn a_sliders_fill_is_a_knobs_lit_ring_in_every_shipped_theme() {
    let theme = zonus_ui::Theme::neutral();
    for state in [
        WidgetState::default(),
        WidgetState {
            disabled: true,
            ..WidgetState::default()
        },
    ] {
        for (a, b) in [
            (tokens::SLIDER_FILL, tokens::KNOB_RING_LIT),
            (tokens::SLIDER_DETENT_OFF, tokens::KNOB_DETENT_OFF),
        ] {
            let (x, y) = (theme.colour(a, state), theme.colour(b, state));
            assert_eq!(x, y, "neutral, {state:?}: {a} {x:?}, {b} {y:?}");
        }
    }
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../zonus-ui-gallery/themes");
    for name in ["dark", "light", "high-contrast"] {
        let text = std::fs::read_to_string(format!("{dir}/{name}.json")).unwrap();
        let json: serde_json::Value = serde_json::from_str(&text).unwrap();
        let c = &json["colours"];
        for (fill, lit) in [
            ("slider.fill", "knob.ring.lit"),
            ("slider.fill:disabled", "knob.ring.lit:disabled"),
            ("slider.detent.off", "knob.detent.off"),
        ] {
            assert_eq!(
                c[fill], c[lit],
                "{name}.json: {fill} {} vs {lit} {}",
                c[fill], c[lit]
            );
        }
    }
}

#[test]
fn a_scale_runs_under_the_groove_and_its_default_is_lit_only_on_the_value() {
    let theme = zonus_ui::Theme::neutral();
    let colour = |t| theme.colour(t, WidgetState::default());
    let (tick, fill, off) = (
        colour(tokens::SLIDER_SCALE),
        colour(tokens::SLIDER_FILL),
        colour(tokens::SLIDER_DETENT_OFF),
    );
    let scale = [0.0, 0.25, 0.75, 1.0];
    let at = |p: f32| AREA.x + 4.0 + p * 104.0;
    for (value, default_colour) in [(0.75, fill), (0.4, off)] {
        let r = rects(&painted_with(value, &scale, Some(0.75)));
        let thumb = r.last().unwrap().0;
        // The scale takes 7 px: the thumb is what is left, and the marks start 2 px under it.
        assert_eq!(thumb.h, AREA.h - 7.0, "thumb {thumb:?}");
        let ticks: Vec<Rect> = r.iter().filter(|x| x.1 == tick).map(|x| x.0).collect();
        // 0.75 is the default: its mark is drawn once, as the default's.
        assert_eq!(ticks.len(), 3, "three plain marks: {ticks:?}");
        for (t, p) in ticks.iter().zip([0.0, 0.25, 1.0]) {
            assert!(
                (t.x + t.w / 2.0 - at(p)).abs() <= 0.5 && t.y == thumb.bottom() + 2.0 && t.h == 3.0,
                "a 3 px mark at {p} ({}), under the thumb: {t:?}",
                at(p)
            );
        }
        let d = r
            .iter()
            .find(|x| x.0.h == 5.0)
            .unwrap_or_else(|| panic!("a 5 px default mark: {r:?}"));
        assert_eq!(d.1, default_colour, "value {value}: default mark {d:?}");
        assert!(
            (d.0.x + d.0.w / 2.0 - at(0.75)).abs() <= 0.5,
            "at 0.75: {d:?}"
        );
    }
    let plain = rects(&painted(0.5));
    assert_eq!(plain.len(), 3, "no scale, no marks: {plain:?}");
}

#[test]
fn a_slider_with_a_scale_marks_its_ranges_default() {
    let range = ValueRange::new(0.0, 10.0, 5.0);
    let slider = Slider::horizontal("Level", range, 5.0).with_scale(&[0.0, 2.5, 10.0]);
    let (h, id) = Harness::single(slider, Size::new(200.0, 60.0), fixed(112.0, 31.0));
    let items = h.ui.display_list(id).unwrap().items().to_vec();
    let lit = zonus_ui::Theme::neutral().colour(tokens::SLIDER_FILL, WidgetState::default());
    let r = rects(&items);
    assert!(
        r.iter().any(|x| x.0.h == 5.0 && x.1 == lit),
        "the default (5 of 10) marked and lit at the value: {r:?}"
    );
    assert_eq!(
        r.iter().filter(|x| x.0.h == 3.0).count(),
        3,
        "three plain marks: {r:?}"
    );
}

#[test]
fn a_scale_before_the_groove_runs_above_it_and_the_thumb_moves_down() {
    let r = rects(&painted_look(0.4, &[0.0, 1.0], Some(0.75), true));
    let thumb = r.last().unwrap().0;
    assert_eq!(
        (thumb.y, thumb.h),
        (AREA.y + 7.0, AREA.h - 7.0),
        "the thumb under the 7 px strip: {thumb:?}"
    );
    let marks: Vec<Rect> = r
        .iter()
        .map(|x| x.0)
        .filter(|m| m.h == 3.0 || m.h == 5.0)
        .collect();
    assert_eq!(marks.len(), 3, "two marks and the default's: {marks:?}");
    for m in &marks {
        assert!(
            m.bottom() == thumb.y - 2.0 && m.y >= AREA.y,
            "ends 2 px above the thumb, inside the area: {m:?} (thumb {thumb:?})"
        );
    }
    // A pointer reads back the same along the travel, wherever the scale is.
    let back = slider_proportion_at(AREA, Axis::Horizontal, Point::new(thumb.x + 4.0, 0.0));
    assert!((back - 0.4).abs() < 1e-5, "read back {back}");
}
