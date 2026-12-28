//! The screen overlay's windows (`zonus_ui::Ui::show_screen_overlay`): a layer per monitor,
//! borderless and transparent, above every ordinary window, never under the pointer and never
//! focused. They are made at the first `Show` and kept, hidden, between drags, so showing them
//! again costs a frame; a change of monitors makes them again.

use winit::event_loop::ActiveEventLoop;
use zonus_ui::{OverlayChange, Point, Rect, Ui};

use crate::runner::Runtime;

/// How a layer's surface composites: premultiplied as the shapes are, else what the platform
/// offers nearest it (post-multiplied darkens soft edges a little; opaque would hide the screen).
pub(crate) fn alpha_mode(modes: &[wgpu::CompositeAlphaMode]) -> wgpu::CompositeAlphaMode {
    use wgpu::CompositeAlphaMode as M;
    [M::PreMultiplied, M::PostMultiplied, M::Inherit]
        .into_iter()
        .find(|m| modes.contains(m))
        .unwrap_or(M::Opaque)
}

/// How an ordinary window's surface composites: opaque, or where that is not offered (Mesa from
/// 25.2 on, of a frameless window on X11, which has an alpha channel) as a layer's: the window
/// paints all of itself, so it looks the same.
pub(crate) fn opaque_mode(modes: &[wgpu::CompositeAlphaMode]) -> wgpu::CompositeAlphaMode {
    if modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
        return wgpu::CompositeAlphaMode::Opaque;
    }
    alpha_mode(modes)
}

/// winit's attributes for the layer over `monitor` (logical screen pixels), hidden until drawn.
pub(crate) fn layer_attributes(monitor: Rect) -> winit::window::WindowAttributes {
    winit::window::WindowAttributes::default()
        .with_title("")
        .with_position(winit::dpi::LogicalPosition::new(monitor.x, monitor.y))
        .with_surface_size(winit::dpi::LogicalSize::new(monitor.w, monitor.h))
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_active(false)
        .with_window_level(winit::window::WindowLevel::AlwaysOnTop)
        .with_visible(false)
}

impl Runtime {
    /// Does what the `Ui`'s overlay asks since the last call.
    pub(crate) fn sync_overlay(&mut self, el: &dyn ActiveEventLoop, ui: &mut Ui) {
        let Some(change) = ui.take_screen_overlay_change() else {
            return;
        };
        if self.trace {
            for w in self.overlay_windows() {
                eprintln!(
                    "zonus-ui screen overlay {change:?}: layer {:?} shown {} hidden {} occluded {}",
                    w.key, w.shown, w.hidden, w.occluded
                );
            }
        }
        match change {
            OverlayChange::Hide => {
                for w in self.overlay_windows() {
                    w.window.set_visible(false);
                    w.shown = false;
                    w.hidden = true;
                }
            }
            OverlayChange::Show => {
                let monitors: Vec<Rect> = crate::platform::monitors(el)
                    .iter()
                    .map(|m| m.rect)
                    .collect();
                if monitors != self.overlay {
                    self.close_overlay(ui);
                    self.open_overlay(el, ui, &monitors);
                } else {
                    // The `Ui` has marked them for painting; this orders them in for that frame.
                    for w in self.overlay_windows().filter(|w| w.hidden) {
                        w.hidden = false;
                        w.shown = false;
                        crate::platform::prepare_overlay(&*w.window);
                    }
                }
            }
        }
    }

    fn open_overlay(&mut self, el: &dyn ActiveEventLoop, ui: &mut Ui, monitors: &[Rect]) {
        let scale = ui.ui_scale();
        for &m in monitors {
            // The layer's top left in screen coordinates, which are the UI scale's.
            let origin = Point::new(m.x / scale, m.y / scale);
            let opened = self.open_layer(el, ui, layer_attributes(m), |ui, size, s| {
                ui.add_screen_layer(origin, size, s)
            });
            if let Err(e) = opened
                && self.trace
            {
                eprintln!("zonus-ui screen overlay on {m:?}: {e}");
            }
        }
        self.overlay = monitors.to_vec();
    }

    fn close_overlay(&mut self, ui: &mut Ui) {
        let keys: Vec<_> = self.overlay_windows().map(|w| w.key).collect();
        self.retain_windows(|w| !w.overlay);
        for key in keys {
            ui.remove_window(key);
        }
        self.overlay.clear();
    }
}

#[cfg(test)]
mod tests {
    use wgpu::CompositeAlphaMode as M;

    use super::{alpha_mode, opaque_mode};

    #[test]
    fn a_layer_composites_premultiplied_where_it_can() {
        assert_eq!(
            alpha_mode(&[M::Opaque, M::PostMultiplied, M::PreMultiplied]),
            M::PreMultiplied
        );
        assert_eq!(
            alpha_mode(&[M::Opaque, M::PostMultiplied]),
            M::PostMultiplied
        );
        assert_eq!(alpha_mode(&[M::Opaque]), M::Opaque);
    }

    #[test]
    fn a_window_composites_opaque_where_it_can() {
        assert_eq!(opaque_mode(&[M::PreMultiplied, M::Opaque]), M::Opaque);
        assert_eq!(
            opaque_mode(&[M::PreMultiplied, M::Inherit]),
            M::PreMultiplied
        );
    }
}
