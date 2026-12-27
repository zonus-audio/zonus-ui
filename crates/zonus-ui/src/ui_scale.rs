//! The global UI scale: the whole interface larger or smaller, a setting of the user's, and no
//! widget's concern.
//!
//! The platform keeps speaking its own logical pixels: window sizes, the pointer, window positions
//! come in in them, and the IME area and native views' places go out in them. The toolkit lays out
//! in its own pixels, `ui_scale` platform pixels each, and draws at the platform's scale times the
//! UI scale. So a widget 100 pixels wide is 150 platform pixels at 1.5, and a window keeps its
//! size on the screen while its content grows.

use crate::event::{PointerEvent, PointerKind, ScrollDelta};
use crate::geom::{Point, Rect, Size};
use crate::ui::{Ui, WindowKey};

/// The range a UI scale is held to.
pub const MIN_UI_SCALE: f32 = 0.5;
pub const MAX_UI_SCALE: f32 = 3.0;

pub(crate) fn scaled(r: Rect, by: f32) -> Rect {
    Rect::new(r.x * by, r.y * by, r.w * by, r.h * by)
}

impl Ui {
    pub fn ui_scale(&self) -> f32 {
        self.ui_scale
    }

    /// Sets the UI scale, held to 0.5 to 3; a value that is not a number is ignored. Every window
    /// lays out and paints again.
    pub fn set_ui_scale(&mut self, scale: f32) {
        if !scale.is_finite() {
            return;
        }
        let scale = scale.clamp(MIN_UI_SCALE, MAX_UI_SCALE);
        if scale == self.ui_scale {
            return;
        }
        let old = self.ui_scale;
        self.ui_scale = scale;
        let keys: Vec<(WindowKey, Size, f32)> = self
            .windows
            .iter()
            .enumerate()
            .filter_map(|(i, w)| {
                let w = w.as_ref()?;
                Some((WindowKey(i as u32), w.platform.0, w.platform.1))
            })
            .collect();
        for (key, size, platform_scale) in keys {
            if let Some(win) = self.window_mut(key) {
                // Positions known in the old toolkit pixels, in the new ones.
                let k = old / scale;
                win.pointer = win.pointer.map(|p| Point::new(p.x * k, p.y * k));
                if let Some(p) = self.shared.window_positions.get_mut(&key) {
                    *p = Point::new(p.x * k, p.y * k);
                }
            }
            self.resize_window(key, size, platform_scale);
        }
    }

    /// Where the pointer is in the window, in toolkit pixels, while it is over it.
    pub fn pointer_position(&self, key: WindowKey) -> Option<Point> {
        self.window(key)?.pointer
    }

    pub(crate) fn to_platform(&self, r: Rect) -> Rect {
        scaled(r, self.ui_scale)
    }

    /// A pointer event from the platform, in its pixels, in toolkit pixels.
    pub(crate) fn pointer_from_platform(&self, event: &mut PointerEvent) {
        let u = self.ui_scale;
        if u == 1.0 {
            return;
        }
        event.pos = Point::new(event.pos.x / u, event.pos.y / u);
        if let PointerKind::Wheel {
            delta: ScrollDelta::Pixels(x, y),
            ..
        } = &mut event.kind
        {
            *x /= u;
            *y /= u;
        }
    }
}
