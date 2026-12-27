//! The catalog's value controls: sliders, knobs, number entries, meters and progress.

use std::time::{Duration, Instant};

use zonus_ui::{
    Colour, FaderLook, FaderMark, Knob, MeasureCtx, Meter, MeterSource, NumberEntry, PaintCtx,
    Progress, Rect, Size, Slider, SliderColours, TextLayout, TextStyle, Ui, ValueRange, Widget,
    WidgetId, WidgetState, WindowKey, paint_fader, tokens,
};

use super::{Entry, add, focus, hover, press, rest, st};

/// A few frames for what animates (a meter falling, a bar running).
fn frames(ui: &mut Ui, win: WindowKey, _: WidgetId, now: &mut Instant) {
    for _ in 0..6 {
        *now += Duration::from_millis(16);
        ui.frame(win, *now);
    }
}

fn meter(ui: &mut Ui, root: WidgetId, peak: f32) -> WidgetId {
    let source = MeterSource::new();
    let id = add(ui, root, Meter::new(source.clone()), (24.0, 120.0));
    ui.with_widget::<Meter, _>(id, |m, ctx| m.set_active(ctx, true));
    // After it is active: activating drops what piled up before.
    source.push(peak);
    id
}

/// `paint_fader` has no widget of its own (a mixer paints its strips itself): this one paints it
/// over its whole size, with a mixer's dB marks.
struct FaderDemo {
    proportion: f32,
    second: Option<f32>,
    labels: Vec<TextLayout>,
}

/// The marks' proportions and numbers: a tapered fader's +6, 0 (the default), -6 … -48 dB.
const FADER_MARKS: [(f32, &str); 6] = [
    (1.0, "+6"),
    (0.8, "0"),
    (0.6, "-6"),
    (0.42, "-12"),
    (0.24, "-24"),
    (0.08, "-48"),
];

fn fader(ui: &mut Ui, root: WidgetId, proportion: f32, second: Option<f32>) -> WidgetId {
    let demo = FaderDemo {
        proportion,
        second,
        labels: Vec::new(),
    };
    add(ui, root, demo, (64.0, 200.0))
}

impl Widget for FaderDemo {
    fn measure(
        &mut self,
        ctx: &mut MeasureCtx,
        known: zonus_ui::taffy::Size<Option<f32>>,
        _: zonus_ui::taffy::Size<zonus_ui::taffy::AvailableSpace>,
    ) -> Size {
        let style = TextStyle {
            size: 10.0,
            ..ctx
                .theme()
                .text(tokens::CONTROL_TEXT, WidgetState::default())
        };
        self.labels = FADER_MARKS
            .iter()
            .map(|(_, t)| ctx.text_layout(t, &style, None))
            .collect();
        Size::new(known.width.unwrap_or(64.0), known.height.unwrap_or(200.0))
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let size = ctx.size();
        let scale: Vec<FaderMark> = FADER_MARKS
            .iter()
            .zip(&self.labels)
            .map(|((p, _), l)| FaderMark {
                proportion: *p,
                label: Some(l),
            })
            .collect();
        let look = FaderLook {
            scale: &scale,
            default: Some(0.8),
            second: self.second,
            fill: true,
        };
        let rect = Rect::new(0.0, 0.0, size.w, size.h);
        paint_fader(ctx, rect, self.proportion, look, WidgetState::default());
    }
}

pub(super) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "Slider",
            purpose: "A value along a groove, dragged, stepped by keys, or typed.",
            api: &[
                "Slider::horizontal(label, ValueRange::new(min, max, default), value)",
                "Slider::vertical(...)",
                ".with_tooltip(text)",
                ".disabled() / set_enabled(ctx, on)",
                ".with_scale(&[values])",
                ".with_colours(SliderColours { fill, thumb })  // the app's tint, None = the theme's",
                "slider.set_colours(ctx, SliderColours { .. })",
                "paint_slider_in(ctx, rect, Axis, proportion, SliderLook, state, &SliderColours)",
                "paint_slider(ctx, rect, Axis, proportion, SliderLook, state)",
                "slider_proportion_at(rect, Axis, point)",
            ],
            actions: "`ValueAction::Touch(bool)`, `Changed(value)`, `Committed(value)`.",
            tokens: &[
                "slider.groove",
                "slider.fill",
                "slider.thumb",
                "slider.thumb.edge",
                "slider.scale",
                "slider.detent.off",
                "focus.ring",
            ],
            size: Size::new(232.0, 56.0),
            states: vec![
                st(
                    "normal",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Slider::horizontal("Level", ValueRange::new(0.0, 1.0, 0.5), 0.35),
                            (200.0, 24.0),
                        )
                    },
                    rest,
                ),
                st(
                    "disabled",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Slider::horizontal("Level", ValueRange::new(0.0, 1.0, 0.5), 0.35)
                                .disabled(),
                            (200.0, 24.0),
                        )
                    },
                    rest,
                ),
                st(
                    "hover",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Slider::horizontal("Level", ValueRange::new(0.0, 1.0, 0.5), 0.35),
                            (200.0, 24.0),
                        )
                    },
                    hover,
                ),
                st(
                    "pressed",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Slider::horizontal("Level", ValueRange::new(0.0, 1.0, 0.5), 0.5),
                            (200.0, 24.0),
                        )
                    },
                    press,
                ),
                st(
                    "focused",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Slider::horizontal("Level", ValueRange::new(0.0, 1.0, 0.5), 0.35),
                            (200.0, 24.0),
                        )
                    },
                    focus,
                ),
                st(
                    // An app's own computed colour (not a theme's), as the catalog shows it.
                    "tinted",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Slider::horizontal(
                                "Velocity",
                                ValueRange::new(0.0, 127.0, 100.0),
                                90.0,
                            )
                            .with_colours(SliderColours {
                                fill: Some(Colour(0x4a9e5c8c)),
                                thumb: Some(Colour(0x4a9e5cff)),
                            }),
                            (200.0, 24.0),
                        )
                    },
                    rest,
                ),
                st(
                    "scale-on-default",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Slider::horizontal("Level", ValueRange::new(0.0, 1.0, 0.5), 0.5)
                                .with_scale(&[0.0, 0.25, 0.5, 0.75, 1.0]),
                            (200.0, 31.0),
                        )
                    },
                    rest,
                ),
                st(
                    "scale-off-default",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Slider::horizontal("Level", ValueRange::new(0.0, 1.0, 0.5), 0.35)
                                .with_scale(&[0.0, 0.25, 0.5, 0.75, 1.0]),
                            (200.0, 31.0),
                        )
                    },
                    rest,
                ),
            ],
        },
        Entry {
            name: "Fader",
            purpose: "A mixing console's channel fader, painted by a view that paints its strips \
                      itself and does its own gesture (no widget): a groove lit to the value, a \
                      console cap, a scale with numbers whose default's mark is lit on the value, \
                      and a second value's mark (what a VCA makes of the level).",
            api: &[
                "paint_fader(ctx, rect, proportion, FaderLook, state)",
                "paint_fader_in(ctx, rect, proportion, FaderLook, &FaderColours)",
                "FaderLook { scale: &[FaderMark { proportion, label }], default, second, fill }",
                "fader_layout(rect, proportion, second)",
                "fader_y(rect, proportion) / fader_proportion_at(rect, y)",
            ],
            actions: "nothing: the view does its own gesture.",
            tokens: &[
                "fader.groove",
                "fader.groove.edge",
                "fader.fill",
                "fader.tick",
                "fader.detent.off",
                "fader.cap",
                "fader.cap.edge",
                "fader.index",
            ],
            size: Size::new(96.0, 232.0),
            states: vec![
                st("on-default", |ui, r| fader(ui, r, 0.8, None), rest),
                st("off-default", |ui, r| fader(ui, r, 0.55, None), rest),
                st("second-value", |ui, r| fader(ui, r, 0.8, Some(0.5)), rest),
            ],
        },
        Entry {
            name: "Knob",
            purpose: "A rotary value: an arc from the minimum (or the centre, bipolar) to the value, a caption \
                      and its read-out; compact, the app's small one (a send's level and pan), its \
                      size alone with dots on its edge, a read-out only when asked.",
            api: &[
                "Knob::new(caption, ValueRange, value)",
                ".bipolar()",
                ".with_format(f)",
                ".with_format_fn(closure)",
                "set_format(ctx, closure)",
                ".with_parse(f)",
                "set_enabled(ctx, on)",
                "Knob::compact(ValueRange, value)",
                ".size(px)",
                ".with_read_out()",
                ".lit(token)",
                ".travel(px)",
                ".with_label(name)",
                "paint_knob(ctx, rect, proportion, KnobLook, state)",
                "paint_knob_in(ctx, rect, proportion, KnobLook, &KnobColours)",
                "knob_rect_for_ring(ring)",
            ],
            actions: "`ValueAction::Touch(bool)`, `Changed(value)`, `Committed(value)`.",
            tokens: &[
                "knob.well",
                "knob.ring",
                "knob.ring.lit",
                "knob.gap",
                "knob.cap",
                "knob.cap.shade",
                "knob.needle",
                "knob.detent.off",
                "control.text",
                "focus.ring",
            ],
            size: Size::new(112.0, 112.0),
            states: vec![
                st(
                    "normal",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Knob::new("Drive", ValueRange::new(0.0, 10.0, 0.0), 6.5),
                            (64.0, 80.0),
                        )
                    },
                    rest,
                ),
                st(
                    "bipolar",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Knob::new("Pan", ValueRange::new(-1.0, 1.0, 0.0), -0.4).bipolar(),
                            (64.0, 80.0),
                        )
                    },
                    rest,
                ),
                st(
                    "hover",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Knob::new("Drive", ValueRange::new(0.0, 10.0, 0.0), 6.5),
                            (64.0, 80.0),
                        )
                    },
                    hover,
                ),
                st(
                    "pressed",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Knob::new("Drive", ValueRange::new(0.0, 10.0, 0.0), 6.5),
                            (64.0, 80.0),
                        )
                    },
                    press,
                ),
                st(
                    "focused",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Knob::new("Drive", ValueRange::new(0.0, 10.0, 0.0), 6.5),
                            (64.0, 80.0),
                        )
                    },
                    focus,
                ),
                st(
                    "disabled",
                    |ui, r| {
                        let id = add(
                            ui,
                            r,
                            Knob::new("Rate", ValueRange::new(0.0, 10.0, 0.0), 6.5)
                                .with_format_fn(|_| "250 ms".to_owned()),
                            (64.0, 80.0),
                        );
                        ui.with_widget::<Knob, _>(id, |k, ctx| k.set_enabled(ctx, false));
                        id
                    },
                    rest,
                ),
                st(
                    "compact",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Knob::compact(ValueRange::new(0.0, 1.0, 0.75), 0.6),
                            (24.0, 24.0),
                        )
                    },
                    rest,
                ),
                st(
                    "compact-bipolar",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Knob::compact(ValueRange::new(-1.0, 1.0, 0.0), -0.4).bipolar(),
                            (24.0, 24.0),
                        )
                    },
                    rest,
                ),
                st(
                    "compact-read-out",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Knob::compact(ValueRange::new(-60.0, 12.0, 0.0), -6.0)
                                .with_read_out()
                                .with_format(|v| format!("{v:.1} dB")),
                            (64.0, 48.0),
                        )
                    },
                    rest,
                ),
                st(
                    "compact-18",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Knob::compact(ValueRange::new(0.0, 1.0, 0.75), 0.3).size(18.0),
                            (18.0, 18.0),
                        )
                    },
                    rest,
                ),
            ],
        },
        Entry {
            name: "NumberEntry",
            purpose: "A number, dragged up and down or typed in place.",
            api: &[
                "NumberEntry::new(value, min, max)",
                ".with_drag_step(per_pixel)",
                ".with_key_step(step)",
                ".with_format(f)",
                ".with_parse(f)",
                ".with_text_token(token)",
                ".with_label(text)  // what assistive technologies hear",
                ".disabled() / set_enabled(ctx, on)  // shows its value, takes nothing",
            ],
            actions: "`NumberAction::Changed(value)` while dragged, `NumberAction::Committed(value)`.",
            tokens: &[
                "number.background",
                "number.border",
                "number.text",
                "field.radius",
                "field.*",
                "focus.ring",
            ],
            size: Size::new(128.0, 60.0),
            states: vec![
                st(
                    "normal",
                    |ui, r| add(ui, r, NumberEntry::new(120.0, 20.0, 300.0), (80.0, 28.0)),
                    rest,
                ),
                st(
                    "hover",
                    |ui, r| add(ui, r, NumberEntry::new(120.0, 20.0, 300.0), (80.0, 28.0)),
                    hover,
                ),
                st(
                    "focused",
                    |ui, r| add(ui, r, NumberEntry::new(120.0, 20.0, 300.0), (80.0, 28.0)),
                    focus,
                ),
                st(
                    "disabled",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            NumberEntry::new(120.0, 20.0, 300.0).disabled(),
                            (80.0, 28.0),
                        )
                    },
                    rest,
                ),
            ],
        },
        Entry {
            name: "Progress",
            purpose: "How far a job is: a bar filled to its fraction, or running when the fraction is unknown.",
            api: &["Progress::new(Some(fraction) | None)"],
            actions: "nothing.",
            tokens: &["progress.track", "progress.fill"],
            size: Size::new(232.0, 44.0),
            states: vec![
                st(
                    "fraction",
                    |ui, r| add(ui, r, Progress::new(Some(0.4)), (200.0, 8.0)),
                    rest,
                ),
                st(
                    "indeterminate",
                    |ui, r| add(ui, r, Progress::new(None), (200.0, 8.0)),
                    frames,
                ),
            ],
        },
        Entry {
            name: "Meter",
            purpose: "A level meter fed from another thread (`MeterSource::push`, lock-free): the level, its \
                      held peak, and a clip light.",
            api: &[
                "Meter::new(MeterSource::new())",
                ".with_label(text)  // what assistive technologies hear",
                "meter.set_active(ctx, on)",
            ],
            actions: "nothing.",
            tokens: &[
                "meter.background",
                "meter.low",
                "meter.high",
                "meter.hold",
                "meter.clip",
            ],
            size: Size::new(56.0, 152.0),
            states: vec![
                st("level", |ui, r| meter(ui, r, 0.4), frames),
                st("loud", |ui, r| meter(ui, r, 0.95), frames),
                st("clipped", |ui, r| meter(ui, r, 1.5), frames),
            ],
        },
    ]
}
