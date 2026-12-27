//! GPU surfaces: part of a window given to the app's own GPU drawing, on the toolkit's device and
//! in the window's render pass. The timeline is one: thousands of clips with waveforms are drawn by
//! its own renderer, while the track names and whatever overlaps it are ordinary widgets.
//!
//! The core only reserves the rectangle: `SurfaceView` paints a `Primitive::Surface` there, in
//! paint order, so widgets painted after it draw over it. The renderer (`zonus-ui-wgpu`) hands the
//! rectangle and its clip to the surface's painter, which the app registers with the platform
//! adapter. When what the painter draws changes, the app says so (`Ui::invalidate_surface`) and the
//! window gets a frame; nothing else about the window is laid out or painted again.

use crate::ctx::PaintCtx;
use crate::ui::Ui;
use crate::widget::Widget;

/// A surface, as the app's painter and the views showing it know it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SurfaceId(pub u32);

/// Shows a surface over its whole rectangle. To assistive technologies it is a group, named by
/// `with_label`; what the app draws there has no nodes of its own unless the app adds widgets.
pub struct SurfaceView {
    surface: SurfaceId,
    label: Option<String>,
}

impl SurfaceView {
    pub fn new(surface: SurfaceId) -> Self {
        Self {
            surface,
            label: None,
        }
    }

    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn surface(&self) -> SurfaceId {
        self.surface
    }
}

impl Widget for SurfaceView {
    fn paint(&mut self, ctx: &mut PaintCtx) {
        ctx.surface(ctx.bounds(), self.surface);
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Group
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        if let Some(l) = &self.label {
            node.set_label(l.as_str());
        }
    }
}

impl Ui {
    /// A new surface id, for a `SurfaceView` and the painter the app registers for it.
    pub fn new_surface(&mut self) -> SurfaceId {
        self.next_surface += 1;
        SurfaceId(self.next_surface)
    }

    /// What the surface's painter draws changed: every window showing it gets a frame.
    pub fn invalidate_surface(&mut self, surface: SurfaceId) {
        let views: Vec<_> = self.tree.surface_views.iter().copied().collect();
        for id in views {
            let shows = self
                .widget::<SurfaceView>(id)
                .is_some_and(|v| v.surface == surface);
            if shows {
                self.tree.mark(id, crate::tree::Need::Paint);
            }
        }
    }
}
