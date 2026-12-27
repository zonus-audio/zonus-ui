//! The compact knob (lane J, 2026-10-23: the app's small knobs belong in the toolkit): a send's
//! level and pan, a track header's pan, the mixer's, 18–34 px, no caption, a read-out only when
//! asked, and `paint_knob` for a view that paints its cells itself. Since v0.58.0 it has the large
//! knob's parts: a lit ring on its track, a gap, a shaded
//! cap, a needle and the default's dot.

use zonus_ui::{
    Colour, Knob, KnobLook, PaintCtx, Point, Primitive, Rect, Size, ValueAction, ValueRange,
    Widget, WidgetState, contrast_ratio, knob_rect_for_ring, paint_knob, tokens,
};
use zonus_ui_testkit::{Harness, fixed};

/// Its own size: not stretched across the root.
fn loose() -> zonus_ui::taffy::Style {
    zonus_ui::taffy::Style {
        align_self: Some(zonus_ui::taffy::AlignSelf::FLEX_START),
        ..zonus_ui::taffy::Style::DEFAULT
    }
}

fn committed(h: &mut Harness) -> Vec<f64> {
    h.actions::<ValueAction>()
        .into_iter()
        .filter_map(|a| match a {
            ValueAction::Committed(v) => Some(v),
            _ => None,
        })
        .collect()
}

/// The round shapes a knob painted (gap, cap, detent dot): (centre, diameter, colour or None for
/// a gradient), in paint order.
fn discs(items: &[Primitive]) -> Vec<(Point, f32, Option<Colour>)> {
    items
        .iter()
        .filter_map(|p| match p {
            Primitive::Rect { rect, fill, .. } => Some((
                Point::new(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0),
                rect.w,
                match fill {
                    zonus_ui::Paint::Solid(c) => Some(*c),
                    _ => None,
                },
            )),
            _ => None,
        })
        .collect()
}

/// The lines a knob painted: (from, to, width, colour), in paint order.
fn lines(items: &[Primitive]) -> Vec<(Point, Point, f32, Colour)> {
    items
        .iter()
        .filter_map(|p| match p {
            Primitive::Line {
                from,
                to,
                width,
                colour,
            } => Some((*from, *to, *width, *colour)),
            _ => None,
        })
        .collect()
}

/// The angle of `p` round the 24 px square's centre, radians clockwise from 12 o'clock.
fn angle(p: Point) -> f32 {
    (p.x - 12.0).atan2(12.0 - p.y)
}

#[test]
fn a_compact_knob_is_its_size_alone_and_a_read_out_only_when_asked() {
    let range = ValueRange::new(-60.0, 12.0, 0.0);
    let mut h = Harness::new(Size::new(200.0, 200.0));
    let plain = h.add_styled(Knob::compact(range, 0.0), loose());
    let small = h.add_styled(Knob::compact(range, 0.0).size(18.0), loose());
    let read = h.add_styled(Knob::compact(range, 0.0).with_read_out(), loose());
    h.frame();
    let size = |id| h.ui.rect(id).unwrap().size();
    assert_eq!(size(plain), Size::new(24.0, 24.0), "24 px by default");
    assert_eq!(size(small), Size::new(18.0, 18.0));
    assert!(h.ui.children(plain).is_empty(), "no read-out");
    let r = size(read);
    assert!(
        r.w >= 24.0 && r.h > 24.0 + 10.0 && h.ui.children(read).len() == 1,
        "a typeable read-out below: {r:?}"
    );
}

#[test]
fn a_compact_knob_turns_over_its_own_travel_and_resets_on_a_double_click() {
    // The matrix's travel: 160 px end to end.
    let knob = Knob::compact(ValueRange::new(0.0, 1.0, 0.5), 0.0).travel(160.0);
    let (mut h, id) = Harness::single(knob, Size::new(100.0, 100.0), fixed(24.0, 24.0));
    h.drag(Point::new(12.0, 12.0), Point::new(12.0, -28.0), 2);
    let v = committed(&mut h);
    assert!(
        v.len() == 1 && (v[0] - 0.25).abs() < 1e-6,
        "40 px of 160 is a quarter: {v:?}"
    );
    h.double_click(Point::new(12.0, 12.0));
    assert_eq!(committed(&mut h), [0.5], "the default");
    assert!((h.ui.widget::<Knob>(id).unwrap().value() - 0.5).abs() < 1e-9);
}

#[test]
fn a_right_filling_knob_marks_its_default_without_snapping() {
    let knob = Knob::new("High Cut", ValueRange::new(0.0, 1.0, 1.0), 1.0)
        .without_snap()
        .fill_from_end();
    let (mut h, id) = Harness::single(knob, Size::new(64.0, 94.0), fixed(64.0, 94.0));
    let centre = Point::new(32.0, 48.0);
    let ends = |h: &Harness| {
        let lit =
            h.ui.theme()
                .colour(tokens::KNOB_RING_LIT, WidgetState::default());
        let items = h.ui.display_list(id).unwrap().items();
        let dot = *discs(items).last().unwrap();
        assert!(
            dot.0.x > centre.x && dot.0.y > centre.y,
            "right stop: {dot:?}"
        );
        let arc = lines(items)
            .into_iter()
            .filter(|line| line.3 == lit)
            .flat_map(|(from, to, _, _)| [from, to])
            .map(|p| (p.x - centre.x).atan2(centre.y - p.y))
            .reduce(f32::min);
        (arc, dot.2 == Some(lit))
    };

    assert_eq!(ends(&h), (None, true), "empty arc, lit default dot");
    h.drag(centre, Point::new(32.0, 50.0), 2);
    assert_eq!(committed(&mut h), [0.99], "no snap near the default");
    let (near_end, dot_lit) = ends(&h);
    assert!(!dot_lit);
    h.advance(zonus_ui::MULTI_CLICK_INTERVAL);
    h.drag(centre, Point::new(32.0, 98.0), 2);
    let (further_left, _) = ends(&h);
    let near_end = near_end.unwrap();
    let further_left = further_left.unwrap();
    assert!(near_end > 2.0 && further_left > 0.0 && further_left < near_end);
}

/// Paints `look` at `proportion` in a 24 px square and returns what it drew.
fn painted(look: KnobLook, proportion: f32) -> Vec<Primitive> {
    struct P(KnobLook, f32);
    impl Widget for P {
        fn paint(&mut self, ctx: &mut PaintCtx) {
            paint_knob(
                ctx,
                Rect::new(0.0, 0.0, 24.0, 24.0),
                self.1,
                self.0,
                WidgetState::default(),
            );
        }
    }
    let (h, id) = Harness::single(
        P(look, proportion),
        Size::new(50.0, 50.0),
        fixed(24.0, 24.0),
    );
    h.ui.display_list(id).unwrap().items().to_vec()
}

#[test]
fn the_compact_look_is_a_lit_ring_a_gap_a_shaded_cap_and_a_needle() {
    let theme = zonus_ui::Theme::neutral();
    let colour = |t| theme.colour(t, WidgetState::default());
    let (ring, lit, gap, needle) = (
        colour(tokens::KNOB_RING),
        colour(tokens::KNOB_RING_LIT),
        colour(tokens::KNOB_GAP),
        colour(tokens::KNOB_NEEDLE),
    );
    let items = painted(KnobLook::COMPACT, 0.5);
    let l = lines(&items);
    let track: Vec<_> = l.iter().filter(|x| x.3 == ring).collect();
    let arc: Vec<_> = l.iter().filter(|x| x.3 == lit).collect();
    assert!(
        !track.is_empty() && !arc.is_empty(),
        "a track and a lit arc"
    );
    assert!(
        l.iter()
            .filter(|x| x.3 != needle)
            .all(|x| (x.2 - 2.6).abs() < 1e-4),
        "a 2.6 px ring"
    );
    // The track runs ±135°; lit from the start of the travel to the value (the middle: 12 o'clock).
    let ends = |v: &[&(Point, Point, f32, Colour)]| {
        v.iter()
            .flat_map(|x| [angle(x.0), angle(x.1)])
            .fold((f32::MAX, f32::MIN), |(lo, hi), a| (lo.min(a), hi.max(a)))
    };
    let (lo, hi) = ends(&track);
    let half = 0.75 * std::f32::consts::PI;
    assert!(
        (lo + half).abs() < 1e-3 && (hi - half).abs() < 1e-3,
        "the track from {lo} to {hi}, ±{half}"
    );
    let (lo, hi) = ends(&arc);
    assert!(
        (lo + half).abs() < 1e-3 && hi.abs() < 1e-3,
        "lit from {lo} to {hi}"
    );
    // The gap, then the cap shaded (a gradient), concentric, the cap inside the gap.
    let d = discs(&items);
    assert_eq!(d.len(), 2, "gap and cap, no dot without a default: {d:?}");
    assert_eq!(d[0].2, Some(gap));
    assert!(
        d[1].2.is_none() && d[1].1 < d[0].1,
        "a shaded cap inside the gap"
    );
    // The needle points at the value, standing off the cap.
    let n = l.iter().find(|x| x.3 == needle).expect("a needle");
    assert!(angle(n.1).abs() < 1e-3, "at 12 o'clock: {}", angle(n.1));
    let cap = colour(tokens::KNOB_CAP);
    assert!(contrast_ratio(needle, cap) >= 3.0);
}

#[test]
fn a_bipolar_knob_lights_from_twelve_marks_its_default_and_a_level_knob_takes_its_own_colour() {
    let theme = zonus_ui::Theme::neutral();
    let colour = |t| theme.colour(t, WidgetState::default());
    let (lit, off) = (
        colour(tokens::KNOB_RING_LIT),
        colour(tokens::KNOB_DETENT_OFF),
    );
    let centred = painted(KnobLook::COMPACT.bipolar(), 0.5);
    assert!(
        lines(&centred).iter().all(|x| x.3 != lit),
        "at the centre, nothing lit on the ring"
    );
    // The default's dot at 12 o'clock, outside the ring: lit on the default, dimmed off it.
    let dot = |items: &[Primitive]| *discs(items).last().unwrap();
    let on = dot(&centred);
    assert!(
        on.2 == Some(lit) && angle(on.0).abs() < 1e-3 && (12.0 - on.0.y - 11.0).abs() < 1e-3,
        "the dot lit at 12 o'clock: {on:?}"
    );
    let right = painted(KnobLook::COMPACT.bipolar(), 1.0);
    assert_eq!(dot(&right).2, Some(off), "dimmed off the default");
    let arc: Vec<f32> = lines(&right)
        .iter()
        .filter(|x| x.3 == lit)
        .flat_map(|x| [angle(x.0), angle(x.1)])
        .collect();
    let lo = arc.iter().cloned().fold(f32::MAX, f32::min);
    assert!(lo.abs() < 1e-3, "lit from 12 o'clock: {lo}");
    // Another token lights it (lane J's level knob is green), its default where the caller says.
    let level = painted(
        KnobLook::COMPACT.lit(tokens::FOCUS_RING).default_at(0.8),
        0.8,
    );
    let accent = colour(tokens::FOCUS_RING);
    assert!(lines(&level).iter().any(|x| x.3 == accent));
    assert_eq!(dot(&level).2, Some(accent), "on its default");
}

#[test]
fn a_knobs_tooltip_can_be_changed_when_what_it_edits_changes() {
    let mut h = Harness::new(Size::new(200.0, 120.0));
    let k = h.add_styled(
        Knob::new("LEVEL", ValueRange::new(0.0, 99.0, 99.0), 99.0).with_tooltip("OP1 Level"),
        loose(),
    );
    h.frame();
    assert_eq!(
        h.ui.widget::<Knob>(k).and_then(Widget::tooltip).as_deref(),
        Some("OP1 Level")
    );
    h.ui.with_widget::<Knob, _>(k, |w, ctx| w.set_tooltip(ctx, "OP2 Level"));
    h.frame();
    assert_eq!(
        h.ui.widget::<Knob>(k).and_then(Widget::tooltip).as_deref(),
        Some("OP2 Level")
    );
}

#[test]
fn a_knob_sized_for_a_ring_has_its_rings_outer_edge_on_that_rect() {
    // A 25 px ring centred at (20, 16): a track header's pan, level with the fader beside it.
    let ring = Rect::new(7.5, 3.5, 25.0, 25.0);
    let square = knob_rect_for_ring(ring);
    assert!(
        (square.x + square.w / 2.0 - 20.0).abs() < 1e-4
            && (square.y + square.h / 2.0 - 16.0).abs() < 1e-4
            && square.w == square.h
            && square.w > ring.w,
        "a centred square larger than the ring: {square:?}"
    );
    struct P(Rect);
    impl Widget for P {
        fn paint(&mut self, ctx: &mut PaintCtx) {
            paint_knob(ctx, self.0, 0.5, KnobLook::COMPACT, WidgetState::default());
        }
    }
    let (h, id) = Harness::single(P(square), Size::new(60.0, 60.0), fixed(40.0, 40.0));
    let items = h.ui.display_list(id).unwrap().items().to_vec();
    let track = zonus_ui::Theme::neutral().colour(tokens::KNOB_RING, WidgetState::default());
    let outer = lines(&items)
        .iter()
        .filter(|l| l.3 == track)
        .flat_map(|l| [l.0, l.1].map(|p| (p.x - 20.0).hypot(p.y - 16.0) + l.2 / 2.0))
        .fold(0.0_f32, f32::max);
    assert!(
        (outer - 12.5).abs() < 0.05,
        "the ring's outer edge at the 25 px ring's radius: {outer}"
    );
}
