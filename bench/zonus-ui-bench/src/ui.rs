//! What `cand-own` showed, from the toolkit's widgets: 64 track headers (a name, mute and solo,
//! a meter) beside the timeline, a splitter, and a mixer of 64 strips (a fader and a meter).

use std::sync::Arc;
use std::time::Duration;

use harness::engine::EngineReader;
use timeline_wgpu::layout::TimelineFrame;
use zonus_ui::taffy::{self, prelude::*};
use zonus_ui::{
    Button, Container, Label, Meter, MeterSource, Slider, SurfaceId, SurfaceView, Ui, ValueRange,
    WidgetId, WindowKey, tokens,
};

use crate::timeline::{Labels, Shared, View};

pub const HEADER_W: f32 = 180.0;
pub const MIXER_H: f32 = 240.0;
pub const SPLITTER_H: f32 = 5.0;
/// How long a meter keeps falling after its source stops: 60 dB at the toolkit's 24 dB/s, plus its
/// peak hold, plus a margin.
pub const METER_SETTLE: Duration = Duration::from_millis(4500);

/// The widgets the app talks to.
pub struct Ids {
    pub surface: SurfaceId,
    pub labels: WidgetId,
    /// Every meter (a header's and a strip's per track) and the track it shows.
    meters: Vec<(WidgetId, usize, Arc<MeterSource>)>,
}

fn style(f: impl FnOnce(&mut Style)) -> Style {
    let mut s = Style::DEFAULT;
    f(&mut s);
    s
}

fn fixed(w: f32, h: f32) -> Style {
    style(|s| {
        s.size = taffy::Size {
            width: length(w),
            height: length(h),
        };
        s.flex_shrink = 0.0;
    })
}

/// The timeline's cell: its children, the surface and the names over it, each cover all of it
/// (a widget that taffy does not lay out stacks its children), cut to its rectangle.
struct Stack;

impl zonus_ui::Widget for Stack {
    fn clips_children(&self) -> bool {
        true
    }
}

pub fn build(ui: &mut Ui, window: WindowKey, surface: SurfaceId, shared: &Shared) -> Ids {
    let root = ui.root(window).expect("open");
    ui.set_style(
        root,
        style(|s| {
            s.display = Display::Flex;
            s.flex_direction = FlexDirection::Column;
            s.size = taffy::Size {
                width: percent(1.0),
                height: percent(1.0),
            };
        }),
    );
    let (tracks, names) = {
        let state = shared.borrow();
        let session = state.session.as_ref().expect("a session");
        let body = ui.theme().text(tokens::TEXT_BODY, Default::default());
        let style = zonus_ui::TextStyle { size: 11.0, ..body };
        let names: Vec<_> = session
            .model
            .graph
            .clips()
            .iter()
            .map(|c| ui.text_layout(&c.name, &style, None))
            .collect();
        let tracks: Vec<String> = session
            .project
            .tracks
            .iter()
            .map(|t| t.name.clone())
            .collect();
        (tracks, names)
    };
    let mut meters = Vec::new();

    let top = add(
        ui,
        root,
        Container::new(),
        style(|s| {
            s.display = Display::Flex;
            s.flex_direction = FlexDirection::Row;
            s.flex_grow = 1.0;
            s.flex_basis = length(0.0);
            s.min_size.height = length(0.0);
        }),
    );
    let panel = add(
        ui,
        top,
        Container::with_background(tokens::DOCK_HEADER).clipped(),
        style(|s| {
            s.display = Display::Flex;
            s.flex_direction = FlexDirection::Column;
            s.size.width = length(HEADER_W);
            s.flex_shrink = 0.0;
        }),
    );
    for (i, name) in tracks.iter().enumerate() {
        let header = add(
            ui,
            panel,
            Container::with_background(tokens::PANEL),
            style(|s| {
                s.display = Display::Flex;
                s.flex_direction = FlexDirection::Row;
                s.align_items = AlignItems::CENTER;
                s.gap.width = length(4.0);
                s.padding = taffy::Rect {
                    left: length(8.0),
                    right: length(4.0),
                    top: length(0.0),
                    bottom: length(1.0),
                };
                s.size.height = length(TimelineFrame::DEFAULT_TRACK_HEIGHT);
                s.flex_shrink = 0.0;
            }),
        );
        add(
            ui,
            header,
            Label::new(name.as_str()),
            style(|s| s.flex_grow = 1.0),
        );
        add(ui, header, Button::new("M"), fixed(18.0, 18.0));
        add(ui, header, Button::new("S"), fixed(18.0, 18.0));
        let source = MeterSource::new();
        let m = add(ui, header, Meter::new(source.clone()), fixed(6.0, 36.0));
        meters.push((m, i, source));
    }
    let timeline = add(
        ui,
        top,
        Stack,
        style(|s| {
            s.flex_grow = 1.0;
            s.flex_basis = length(0.0);
        }),
    );
    add(
        ui,
        timeline,
        SurfaceView::new(surface).with_label("Timeline"),
        Style::DEFAULT,
    );
    let labels = add(
        ui,
        timeline,
        Labels::new(shared.clone(), names),
        Style::DEFAULT,
    );

    add(
        ui,
        root,
        Container::with_background(tokens::DOCK_DIVIDER),
        style(|s| {
            s.size.height = length(SPLITTER_H);
            s.flex_shrink = 0.0;
        }),
    );
    let mixer = add(
        ui,
        root,
        Container::with_background(tokens::PANEL),
        style(|s| {
            s.display = Display::Flex;
            s.flex_direction = FlexDirection::Row;
            s.gap.width = length(1.0);
            s.size.height = length(MIXER_H);
            s.flex_shrink = 0.0;
        }),
    );
    for (i, name) in tracks.iter().enumerate() {
        let strip = add(
            ui,
            mixer,
            Container::with_background(tokens::DOCK_TAB),
            style(|s| {
                s.display = Display::Flex;
                s.flex_direction = FlexDirection::Row;
                s.justify_content = JustifyContent::CENTER;
                s.gap.width = length(2.0);
                s.padding = taffy::Rect::length(6.0);
                s.flex_grow = 1.0;
                s.flex_basis = length(0.0);
                s.min_size.width = length(0.0);
            }),
        );
        let fader = Slider::vertical(format!("{name} gain"), ValueRange::new(0.0, 1.0, 0.8), 0.8);
        add(
            ui,
            strip,
            fader,
            style(|s| {
                s.size.width = length(14.0);
                s.flex_shrink = 0.0;
            }),
        );
        let source = MeterSource::new();
        let m = add(
            ui,
            strip,
            Meter::new(source.clone()),
            style(|s| {
                s.size.width = length(6.0);
                s.flex_shrink = 0.0;
            }),
        );
        meters.push((m, i, source));
    }
    Ids {
        surface,
        labels,
        meters,
    }
}

fn add(ui: &mut Ui, parent: WidgetId, widget: impl zonus_ui::Widget, style: Style) -> WidgetId {
    ui.add_child_styled(parent, widget, style).expect("alive")
}

impl Ids {
    /// The view or the graph moved: the clip names follow (the playhead alone moves none).
    pub fn labels_moved(&self, ui: &mut Ui, view: View, graph_changed: bool) {
        ui.with_widget::<Labels, _>(self.labels, |l, ctx| {
            if graph_changed {
                l.invalidate();
            }
            if l.stale(view) {
                ctx.request_paint();
            }
        });
    }

    /// Hands the engine's levels to the meters, or stops them reading (`active` false).
    pub fn feed(&self, ui: &mut Ui, engine: &EngineReader, active: bool) {
        for (id, track, source) in &self.meters {
            if active {
                source.push(engine.meter(*track));
            }
            ui.with_widget::<Meter, _>(*id, |m, ctx| m.set_active(ctx, active));
        }
    }
}
