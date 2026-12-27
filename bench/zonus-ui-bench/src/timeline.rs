//! The timeline: the spike's renderer as a GPU surface, and the clip names as a widget over it.

use std::cell::RefCell;
use std::rc::Rc;

use harness::Session;
use harness::project::TrackId;
use timeline_wgpu::layout::{MIN_LABEL_WIDTH, TimelineFrame};
use timeline_wgpu::v30::TimelineRenderer;
use zonus_ui::{LayoutCtx, PaintCtx, Point, Rect, Size, TextLayout, Widget};
use zonus_ui_wgpu::{Gpu, SurfaceFrame, SurfacePainter};

/// What the timeline shows, written by the app each tick and read by the painter and the labels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub left_secs: f64,
    pub visible_secs: f64,
    pub playhead_secs: f64,
}

/// The scenario's session (taken when the run finishes) and the view, shared by the app, the
/// painter and the labels.
pub struct State {
    pub session: Option<Session>,
    pub view: View,
}

pub type Shared = Rc<RefCell<State>>;

fn frame(rect: Rect, scale: f32, view: View) -> TimelineFrame {
    TimelineFrame {
        width: rect.w.max(1.0),
        height: rect.h.max(1.0),
        scale,
        left_secs: view.left_secs,
        visible_secs: view.visible_secs,
        top_track: 0.0,
        track_height: TimelineFrame::DEFAULT_TRACK_HEIGHT,
        playhead_secs: view.playhead_secs,
    }
}

/// The spike's `TimelineRenderer`, made on the toolkit's device for the window's format the first
/// time it is prepared.
pub struct Painter {
    pub shared: Shared,
    renderer: Option<(wgpu::TextureFormat, TimelineRenderer)>,
}

impl Painter {
    pub fn new(shared: Shared) -> Self {
        Self {
            shared,
            renderer: None,
        }
    }
}

impl SurfacePainter for Painter {
    fn prepare(&mut self, gpu: &Gpu, f: &SurfaceFrame) {
        let state = self.shared.borrow();
        let Some(session) = &state.session else {
            return;
        };
        let view = &state.view;
        if self
            .renderer
            .as_ref()
            .is_none_or(|(fmt, _)| *fmt != f.format)
        {
            let r = TimelineRenderer::new(
                &gpu.device,
                &gpu.queue,
                f.format,
                1,
                session.project.clone(),
            );
            self.renderer = Some((f.format, r));
        }
        if let Some((_, r)) = self.renderer.as_mut() {
            r.prepare(&gpu.queue, &frame(f.rect, f.scale, *view), &session.model);
        }
    }

    fn render(&self, pass: &mut wgpu::RenderPass<'_>, _: &SurfaceFrame) {
        if let Some((_, r)) = &self.renderer {
            r.render(pass);
        }
    }
}

/// The names of the visible clips, over the surface: laid out once, placed every paint.
pub struct Labels {
    shared: Shared,
    /// Each clip's name, by clip id, laid out before the scenario starts.
    names: Vec<TextLayout>,
    size: Size,
    /// The view the last paint showed, and whether the graph changed since.
    painted: Option<View>,
}

impl Labels {
    pub fn new(shared: Shared, names: Vec<TextLayout>) -> Self {
        Self {
            shared,
            names,
            size: Size::ZERO,
            painted: None,
        }
    }

    /// Whether the labels must move: the view changed (the playhead does not move them).
    pub fn stale(&self, view: View) -> bool {
        self.painted
            .is_none_or(|p| p.left_secs != view.left_secs || p.visible_secs != view.visible_secs)
    }

    pub fn invalidate(&mut self) {
        self.painted = None;
    }
}

impl Widget for Labels {
    fn layout(&mut self, _ctx: &mut LayoutCtx, size: Size) {
        self.size = size;
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        // `timeline_wgpu::layout::labels`, keeping the clip's id to find its laid-out name.
        let state = self.shared.borrow();
        let Some(session) = &state.session else {
            return;
        };
        let view = &state.view;
        let f = frame(Rect::from_origin_size(Point::ZERO, self.size), 1.0, *view);
        let graph = &session.model.graph;
        let t1 = f.left_secs + f.visible_secs;
        for track in f.visible_tracks(graph.track_count()) {
            let y = f.y_of_track(track);
            for &id in graph.track_clips(TrackId(track)) {
                let start = session.model.shown_start(id);
                let end = start + graph.clip(id).length_secs;
                if end <= f.left_secs || start >= t1 {
                    continue;
                }
                let x0 = f.x_of(start).max(0.0);
                let x1 = f.x_of(end).min(f.width);
                if x1 - x0 < MIN_LABEL_WIDTH {
                    continue;
                }
                let at = Point::new(x0 + 3.0, y + 1.0);
                ctx.push_clip(
                    Rect::new(at.x, at.y, x1 - x0 - 6.0, TimelineFrame::NAME_STRIP),
                    0.0,
                );
                ctx.text(&self.names[id.0 as usize], at);
                ctx.pop_clip();
            }
        }
        self.painted = Some(*view);
    }
}
