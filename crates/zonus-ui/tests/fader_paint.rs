//! `paint_fader` (v0.62.0, asked from zonus' mixer, whose strips drew their own fader in other
//! colours than the pan knob above it): a console fader's geometry as the C++
//! `faderlook::drawVerticalFader` lays it out, read back with `fader_proportion_at`, its scale and
//! numbers, its default's mark lit on the value as a knob's default dot is, a second value's mark,
//! and its fill in the knob's lit ring in every shipped theme.

use zonus_ui::{
    Colour, FaderColours, FaderLook, FaderMark, MeasureCtx, PaintCtx, Primitive, Rect, Size,
    TextLayout, TextStyle, Widget, WidgetState, fader_layout, fader_proportion_at, fader_y,
    paint_fader, paint_fader_in, tokens,
};
use zonus_ui_testkit::{Harness, fixed};

/// A Modern mixer strip's fader: 104 wide, less 8, the 38 px meter and 2.
const F: Rect = Rect {
    x: 4.0,
    y: 160.0,
    w: 56.0,
    h: 300.0,
};

/// A fader in `F` with what the test asks for; the numbers are laid out in `measure`.
#[derive(Default)]
struct P {
    proportion: f32,
    marks: Vec<(f32, &'static str)>,
    default: Option<f32>,
    second: Option<f32>,
    fill: bool,
    colours: Option<FaderColours>,
    labels: Vec<TextLayout>,
}

impl Widget for P {
    fn measure(
        &mut self,
        ctx: &mut MeasureCtx,
        _: zonus_ui::taffy::Size<Option<f32>>,
        _: zonus_ui::taffy::Size<zonus_ui::taffy::AvailableSpace>,
    ) -> Size {
        let style = TextStyle {
            size: 11.0,
            ..TextStyle::default()
        };
        self.labels = self
            .marks
            .iter()
            .map(|(_, t)| ctx.text_layout(t, &style, None))
            .collect();
        Size::new(70.0, 480.0)
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let scale: Vec<FaderMark> = self
            .marks
            .iter()
            .zip(&self.labels)
            .map(|((p, _), l)| FaderMark {
                proportion: *p,
                label: Some(l),
            })
            .collect();
        let look = FaderLook {
            scale: &scale,
            default: self.default,
            second: self.second,
            fill: self.fill,
        };
        match &self.colours {
            Some(c) => paint_fader_in(ctx, F, self.proportion, look, c),
            None => paint_fader(ctx, F, self.proportion, look, WidgetState::default()),
        }
    }
}

fn painted(p: P) -> Vec<Primitive> {
    let (h, id) = Harness::single(p, Size::new(200.0, 500.0), fixed(70.0, 480.0));
    h.ui.display_list(id).unwrap().items().to_vec()
}

fn rects(items: &[Primitive]) -> Vec<(Rect, Colour)> {
    items
        .iter()
        .filter_map(|p| match p {
            Primitive::Rect {
                rect,
                fill: zonus_ui::Paint::Solid(c),
                ..
            } => Some((*rect, *c)),
            _ => None,
        })
        .collect()
}

fn colour(t: &str) -> Colour {
    zonus_ui::Theme::neutral().colour(t, WidgetState::default())
}

#[test]
fn the_travel_stops_the_v4_thumb_radius_short_of_each_end_and_reads_back() {
    // LookAndFeel_V4::getSliderThumbRadius: min(12, width / 2), taken off both ends.
    let (top, bottom) = (fader_y(F, 1.0), fader_y(F, 0.0));
    assert_eq!((top, bottom), (172.0, 448.0), "top {top}, bottom {bottom}");
    let narrow = Rect::new(0.0, 0.0, 20.0, 100.0);
    assert_eq!(
        (fader_y(narrow, 1.0), fader_y(narrow, 0.0)),
        (10.0, 90.0),
        "a narrow fader: half its width"
    );
    for p in [0.0_f32, 0.25, 0.5, 1.0] {
        let back = fader_proportion_at(F, fader_y(F, p));
        assert!((back - p).abs() < 1e-5, "{p} read back {back}");
    }
    assert_eq!(fader_proportion_at(F, 0.0), 1.0, "clamped above");
    assert_eq!(fader_proportion_at(F, 999.0), 0.0, "clamped below");
}

#[test]
fn the_groove_cap_and_second_mark_are_laid_out_as_drawverticalfader_does() {
    let l = fader_layout(F, 0.75, None);
    // The groove right of centre, 4 wide, over the travel.
    let cx = 4.0 + 56.0 * 0.66;
    assert_eq!(l.groove, Rect::new(cx - 2.0, 172.0, 4.0, 276.0), "{l:?}");
    // The cap: 0.34 of the width clamped to 20..30, 14 tall round the value.
    let cap_w = (56.0_f32 * 0.34).clamp(20.0, 30.0);
    let y = fader_y(F, 0.75);
    assert_eq!(l.cap, Rect::new(cx - cap_w / 2.0, y - 7.0, cap_w, 14.0));
    assert_eq!(l.scale_right, cx - cap_w / 2.0 - 2.0);
    assert!(l.second.is_none());
    let s = fader_layout(F, 0.75, Some(0.5)).second.expect("a mark");
    let heard = fader_y(F, 0.5);
    assert_eq!(s.tint, Rect::new(cx - 1.0, y, 2.0, heard - y), "{s:?}");
    assert_eq!(
        s.mark,
        Rect::new(l.cap.x - 4.0, heard - 1.5, cap_w + 8.0, 3.0)
    );
    let over = fader_layout(F, 0.75, Some(3.0)).second.unwrap();
    assert_eq!(over.mark.y, 172.0 - 1.5, "above the top sits at the top");
}

#[test]
fn the_scale_runs_left_of_the_cap_with_its_numbers_right_aligned() {
    let marks = vec![(1.0, "+6"), (0.75, "0"), (0.4, "-12")];
    let items = painted(P {
        proportion: 0.2,
        marks: marks.clone(),
        default: Some(0.75),
        ..P::default()
    });
    let l = fader_layout(F, 0.2, None);
    let tick = colour(tokens::FADER_TICK);
    let ticks: Vec<Rect> = rects(&items)
        .into_iter()
        .filter(|r| r.1 == tick)
        .map(|r| r.0)
        .collect();
    assert_eq!(
        ticks.len(),
        2,
        "two plain marks, the default's apart: {ticks:?}"
    );
    for (t, p) in ticks.iter().zip([1.0, 0.4]) {
        let y = fader_y(F, p);
        assert_eq!(
            *t,
            Rect::new(l.scale_right - 3.0, y - 0.5, 3.0, 1.0),
            "a 3 px mark at {p}"
        );
    }
    let texts: Vec<(Rect, f32)> = items
        .iter()
        .filter_map(|p| match p {
            Primitive::Text { rect, origin, .. } => Some((*rect, origin.y)),
            _ => None,
        })
        .collect();
    assert_eq!(texts.len(), 3, "a number per mark: {texts:?}");
    for ((r, _), (p, _)) in texts.iter().zip(&marks) {
        let y = fader_y(F, *p);
        assert!(
            (r.right() - (l.scale_right - 5.0)).abs() < 0.5 && (r.y + r.h / 2.0 - y).abs() < 1.0,
            "right-aligned 5 px short of the mark at {p} (y {y}): {r:?}"
        );
    }
}

#[test]
fn the_default_is_lit_on_the_value_and_flanked_right_of_the_cap() {
    let (fill, off) = (colour(tokens::FADER_FILL), colour(tokens::FADER_DETENT_OFF));
    for (value, ink) in [(0.75, fill), (0.3, off)] {
        let items = painted(P {
            proportion: value,
            marks: vec![(0.75, "0")],
            default: Some(0.75),
            ..P::default()
        });
        let l = fader_layout(F, value, None);
        let y = fader_y(F, 0.75);
        let r = rects(&items);
        let left = Rect::new(l.scale_right - 3.0, y - 0.75, 3.0, 1.5);
        let right = Rect::new(l.cap.right() + 2.0, y - 1.0, 3.0, 2.0);
        for want in [left, right] {
            assert!(
                r.contains(&(want, ink)),
                "value {value}: {want:?} in {ink:?} among {r:?}"
            );
        }
    }
}

#[test]
fn the_groove_fills_to_the_value_and_the_cap_carries_the_index() {
    let items = painted(P {
        proportion: 0.5,
        fill: true,
        ..P::default()
    });
    let r = rects(&items);
    let l = fader_layout(F, 0.5, None);
    let y = fader_y(F, 0.5);
    let g = l.groove;
    assert!(
        r.contains(&(
            Rect::new(g.x, y, g.w, g.bottom() - y),
            colour(tokens::FADER_FILL)
        )),
        "the groove lit from the value down: {r:?}"
    );
    let cap = l.cap;
    let mid = cap.y + cap.h / 2.0;
    assert_eq!(
        r.last().copied(),
        Some((
            Rect::new(cap.x + 2.0, mid - 1.0, cap.w - 4.0, 2.0),
            colour(tokens::FADER_INDEX)
        )),
        "the index line last, across the cap"
    );
    let unlit = rects(&painted(P {
        proportion: 0.5,
        ..P::default()
    }));
    // The index line is in the same blue: look for the fill's rect, not its colour.
    assert!(
        !unlit
            .iter()
            .any(|x| x.0.x == g.x && x.0.bottom() == g.bottom() && x.0.h < g.h),
        "no fill unless asked: {unlit:?}"
    );
}

#[test]
fn a_second_value_and_a_skins_own_colours() {
    let c = FaderColours {
        groove: Colour::rgb(0x101010),
        groove_edge: Colour::rgb(0x202020),
        fill: Colour::rgb(0x303030),
        tick: Colour::rgb(0x404040),
        detent_off: Colour::rgb(0x505050),
        cap: Colour::rgb(0x606060),
        cap_edge: Colour::rgb(0x707070),
        index: Colour::rgb(0xc04020),
    };
    let items = painted(P {
        proportion: 0.75,
        second: Some(0.5),
        colours: Some(c),
        ..P::default()
    });
    let r = rects(&items);
    let s = fader_layout(F, 0.75, Some(0.5)).second.unwrap();
    assert!(r.contains(&(s.tint, c.index.with_alpha(115))), "{r:?}");
    assert!(r.contains(&(s.mark, c.index)), "{r:?}");
    // Lit to the level heard, below the cap: the tint is not hidden under the fill.
    let lit = painted(P {
        proportion: 0.75,
        second: Some(0.5),
        fill: true,
        colours: Some(c),
        ..P::default()
    });
    let g = fader_layout(F, 0.75, None).groove;
    let heard = fader_y(F, 0.5);
    assert!(
        rects(&lit).contains(&(Rect::new(g.x, heard, g.w, g.bottom() - heard), c.fill)),
        "filled to the heard level: {:?}",
        rects(&lit)
    );
    assert_eq!(r[0].1, c.groove, "the groove first, in the skin's colour");
}

#[test]
fn nothing_is_drawn_in_a_rect_too_short_for_the_travel() {
    struct Short;
    impl Widget for Short {
        fn paint(&mut self, ctx: &mut PaintCtx) {
            let r = Rect::new(0.0, 0.0, 40.0, 24.0);
            paint_fader(ctx, r, 0.5, FaderLook::default(), WidgetState::default());
        }
    }
    let (h, id) = Harness::single(Short, Size::new(100.0, 40.0), fixed(40.0, 24.0));
    let items = h.ui.display_list(id).unwrap().items().to_vec();
    assert!(items.is_empty(), "{items:?}");
}

#[test]
fn a_faders_fill_is_a_knobs_lit_ring_in_every_shipped_theme() {
    let theme = zonus_ui::Theme::neutral();
    for state in [
        WidgetState::default(),
        WidgetState {
            disabled: true,
            ..WidgetState::default()
        },
    ] {
        for (a, b) in [
            (tokens::FADER_FILL, tokens::KNOB_RING_LIT),
            (tokens::FADER_DETENT_OFF, tokens::KNOB_DETENT_OFF),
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
            ("fader.fill", "knob.ring.lit"),
            ("fader.fill:disabled", "knob.ring.lit:disabled"),
            ("fader.detent.off", "knob.detent.off"),
        ] {
            assert_eq!(
                c[fill], c[lit],
                "{name}.json: {fill} {} vs {lit} {}",
                c[fill], c[lit]
            );
        }
    }
}
