//! Popups past their window's edge (the user, 2026-10-24: a menu taller than a small window was cut
//! at its edge) or over a native view, on a window of their own (lane G, 2026-10-23, the user's
//! decision):
//! a plug-in's editor covers the window's surface, so a menu opened over it was drawn under it.
//! While a window's open popups cross a native view it shows, the adapter puts its popup layer on
//! a winit popup window (`WindowType::Popup`: borderless, non-activating, a child of the window,
//! so it moves with it) over exactly where they are, and the window's own surface leaves the
//! layer out (`zonus_ui_wgpu::Part`). The popups stay the window's in the `Ui`: their actions,
//! the keyboard (the window keeps the focus) and their closing work as before; the popup window's
//! pointer events go to the window, moved by its place. Popups under another of the app's windows
//! (a pinned one) go there too (`platform::POPUPS_ABOVE_APP_WINDOWS`). X11's popup windows are
//! ones no window manager places (`platform::popup_attributes`); native Wayland has none, and the
//! popups stay in their window there.

use std::sync::Arc;

use winit::event_loop::ActiveEventLoop;
use winit::raw_window_handle::HasWindowHandle;
use winit::window::{Window, WindowId};
use zonus_ui::{Point, Rect, Ui, WindowKey};
use zonus_ui_wgpu::{Part, WindowRenderer};

use crate::platform::DialogPlace;
use crate::runner::Runtime;

/// A window's popups on a window of their own.
pub(crate) struct PopupHost {
    pub window: Arc<dyn Window>,
    pub surface: wgpu::Surface<'static>,
    pub config: wgpu::SurfaceConfiguration,
    pub renderer: WindowRenderer,
    /// Its surface cannot let the windows under it through.
    pub opaque: bool,
    /// Where it is in its window, in the `Ui`'s coordinates.
    pub place: Rect,
    /// It has presented a frame: until then the window may draw the popups itself (`redraw`).
    pub shown: bool,
}

/// `r` grown to whole points, so the popup window's pixels line up with the window's.
pub(crate) fn snapped(r: Rect) -> Rect {
    let (x, y) = (r.x.floor(), r.y.floor());
    Rect::new(
        x,
        y,
        (r.right().ceil() - x).max(1.0),
        (r.bottom().ceil() - y).max(1.0),
    )
}

impl Runtime {
    /// After a window's frame: whether its popups now cross a native view it shows, and their
    /// window made, moved or closed to match.
    pub(crate) fn sync_popup_windows(&mut self, el: &dyn ActiveEventLoop, ui: &mut Ui) {
        let ids: Vec<WindowId> = self
            .wins
            .iter()
            .filter(|(_, w)| !w.overlay)
            .map(|(&id, _)| id)
            .collect();
        for id in ids {
            let Some(key) = self.wins.get(&id).map(|w| w.key) else {
                continue;
            };
            let over_native = self.popups_leave_window(ui, id, key);
            // Once made, the popup window stays while any popup is open, those inside the window
            // included: closed and made again as the menu bar moved between a short menu and a
            // long one, each new window showed nothing for ~50 ms (the user's trace, 2026-10-25).
            let kept = self.wins.get(&id).is_some_and(|w| w.popups.is_some());
            let kept = kept && !self.dialog_stays_inside(ui, key);
            match over_native.or_else(|| ui.popup_bounds(key).filter(|_| kept)) {
                Some(bounds) => {
                    if self.wins.get(&id).is_some_and(|w| w.popups_failed) {
                        continue;
                    }
                    self.show_popup_window(el, ui, id, key, snapped(bounds));
                    if let Some(win) = self.wins.get_mut(&id)
                        && win.popups.is_none()
                    {
                        // Drawn in the window after all (`redraw`), and not tried again at every
                        // turn of the loop while they are open.
                        win.popups_failed = true;
                        win.window.request_redraw();
                    }
                }
                None => {
                    self.close_popup_window(id);
                    if let Some(win) = self.wins.get_mut(&id) {
                        win.popups_failed = false;
                    }
                }
            }
        }
        self.modal.sync(ui, &self.wins);
    }

    fn show_popup_window(
        &mut self,
        el: &dyn ActiveEventLoop,
        ui: &Ui,
        id: WindowId,
        key: WindowKey,
        place: Rect,
    ) {
        let Some(layer) = ui.popup_layer(key) else {
            return;
        };
        let (at, size) = logical(ui, place);
        let Some(win) = self.wins.get_mut(&id) else {
            return;
        };
        if let Some(host) = &mut win.popups {
            // Moved with the frame drawn for its new place (`redraw`), never before it: as a
            // submenu that reached above its menu closed, the open menu jumped for a frame.
            if host.shown {
                if host.place != place {
                    win.window.request_redraw();
                }
                return;
            }
            if let Some(gpu) = self.gpu.as_ref()
                && host.follow(&*win.window, ui, key, gpu)
            {
                win.window.request_redraw();
            }
            return;
        }
        let Ok(parent) = win.window.window_handle().map(|h| h.as_raw()) else {
            return;
        };
        // SAFETY: the parent is the window's own, alive while its popup window is (`Win` holds
        // both, the popup window dropped first).
        let attrs = unsafe {
            winit::window::WindowAttributes::default()
                .with_window_type(winit::window::WindowType::Popup)
                .with_parent_window(Some(parent))
        }
        .with_title("")
        .with_position(at)
        .with_surface_size(size)
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_window_level(crate::platform::POPUP_LEVEL)
        .with_active(false)
        // Shown once cloaked, below (`platform::cloak_popup_window`).
        .with_visible(!crate::platform::CLOAKS_NEW_POPUP_WINDOWS);
        let Some(attrs) = crate::platform::popup_attributes(
            attrs,
            &*win.window,
            (f64::from(at.x), f64::from(at.y)),
        ) else {
            return;
        };
        let window: Arc<dyn Window> = match el.create_window(attrs) {
            Ok(w) => Arc::from(w),
            Err(e) => {
                if self.trace {
                    eprintln!("zonus-ui popup window: {e}");
                }
                return;
            }
        };
        let (Some(gpu), Some(pipeline)) = (self.gpu.as_ref(), self.pipeline.as_ref()) else {
            return;
        };
        crate::platform::never_activate(&*window);
        // Before its surface, as a frameless window's (`Runtime::open`): an OpenGL drawable is
        // placed by the window's frame styles.
        if gpu.adapter.get_info().backend == wgpu::Backend::Gl {
            crate::platform::drop_frame_styles(&*window);
        }
        let Ok(surface) = gpu.instance.create_surface(window.clone()) else {
            return;
        };
        let physical =
            size.to_physical::<u32>(crate::platform::popup_scale(&*window, &*win.window));
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: self.format,
            width: physical.width.max(1),
            height: physical.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: crate::overlay::alpha_mode(
                &surface.get_capabilities(&gpu.adapter).alpha_modes,
            ),
            view_formats: vec![],
            desired_maximum_frame_latency: self.frame_latency,
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&gpu.device, &config);
        let mut renderer = WindowRenderer::new(&gpu.device, pipeline);
        renderer.set_part(Part::Only(layer, place.origin()));
        crate::platform::place_popup_window(
            &*window,
            &*win.window,
            (f64::from(at.x), f64::from(at.y)),
            (f64::from(size.width), f64::from(size.height)),
        );
        // Its last frame kept where it was while a new one comes, never stretched to a new size.
        crate::platform::anchor_drawing_top_left(&*window);
        // Out of sight until its first frame is presented (`redraw`).
        if crate::platform::CLOAKS_NEW_POPUP_WINDOWS {
            crate::platform::cloak_popup_window(&*window, true);
        }
        let popup_id = window.id();
        // Whether the window draws its popups until the popup window has presented is `redraw`'s.
        win.popups = Some(PopupHost {
            opaque: config.alpha_mode == wgpu::CompositeAlphaMode::Opaque,
            window,
            surface,
            config,
            renderer,
            place,
            shown: false,
        });
        win.window.request_redraw();
        self.popup_windows.insert(popup_id, id);
        if self.trace {
            eprintln!("zonus-ui popups of {key:?} on a window of their own at {place:?}");
        }
    }

    pub(crate) fn close_popup_window(&mut self, id: WindowId) {
        let Some(win) = self.wins.get_mut(&id) else {
            return;
        };
        // Made anew for the next popups: kept hidden and shown again instead, the OpenGL driver
        // of an Intel HD 5500 never showed what was drawn in it after (the user, 2026-12-21).
        if let Some(host) = win.popups.take() {
            self.popup_windows.remove(&host.window.id());
            win.renderer.set_part(Part::Whole);
            win.window.request_redraw();
        }
    }

    /// Where a window's popups are, if they go on a window of their own: over a native view the
    /// window shows, past the window's edge (`Ui::set_popup_room`), or under another window. A
    /// menu clear of that other window goes there too (`platform::POPUP_WINDOWS_AHEAD`), drawn in
    /// its window meanwhile: with the popup window made only for a submenu under the other window,
    /// the submenu came late or the open menu vanished until then. Tooltips do not.
    pub(crate) fn popups_leave_window(
        &self,
        ui: &Ui,
        id: WindowId,
        key: WindowKey,
    ) -> Option<Rect> {
        let window = ui.window_size(key).map_or(Rect::ZERO, |s| {
            Rect::from_origin_size(zonus_ui::Point::ZERO, s)
        });
        if self.dialog_stays_inside(ui, key) {
            return None;
        }
        ui.popup_bounds(key).filter(|b| {
            self.dialog_place(ui, key) == Some(DialogPlace::Own)
                || !window.contains_rect(b)
                || self.covered_by_another(ui, id, b)
                || (crate::platform::POPUP_WINDOWS_AHEAD
                    // Not before its first layout: the window was made a point big, then resized.
                    && !b.is_empty()
                    && !ui.popups(key).is_empty()
                    && self.covered_by_another(ui, id, &window))
                || ui.native_places().iter().any(|p| {
                    p.window == key
                        && self.natives.contains_key(&p.host)
                        && !p.visible.intersect(b).is_empty()
                })
        })
    }

    /// Where `key`'s dialog is drawn, while the window has one.
    fn dialog_place(&self, ui: &Ui, key: WindowKey) -> Option<DialogPlace> {
        (crate::platform::modal_owner(ui) == Some(key)).then(|| self.modal.place(&self.wins))
    }

    fn dialog_stays_inside(&self, ui: &Ui, key: WindowKey) -> bool {
        self.dialog_place(ui, key) == Some(DialogPlace::Inside)
    }

    /// Whether another of the app's windows, in front, covers any of `bounds` (a window's popups,
    /// in its `Ui` coordinates) on the screen: a pinned FX window hid the menus and the dialogs
    /// drawn in the main window under it (the user, 2026-12-20).
    /// Never where popups stay in their window (`platform::POPUPS_ABOVE_APP_WINDOWS`).
    pub(crate) fn covered_by_another(&self, ui: &Ui, id: WindowId, bounds: &Rect) -> bool {
        if !crate::platform::POPUPS_ABOVE_APP_WINDOWS {
            return false;
        }
        let Some(win) = self.wins.get(&id) else {
            return false;
        };
        let Some((left, top)) = crate::platform::surface_origin(&*win.window) else {
            return false;
        };
        let unit = crate::platform::screen_unit(&*win.window);
        let px = ui.ui_scale() as f64 * win.window.scale_factor() / unit;
        let (x, y) = (
            f64::from(left) / unit + f64::from(bounds.x) * px,
            f64::from(top) / unit + f64::from(bounds.y) * px,
        );
        let (r, b) = (x + f64::from(bounds.w) * px, y + f64::from(bounds.h) * px);
        self.wins.iter().any(|(&other, w)| {
            if other == id || w.overlay || w.hidden || !w.window.is_visible().unwrap_or(true) {
                return false;
            }
            let Ok(o) = w.window.outer_position() else {
                return false;
            };
            let s = w.window.outer_size();
            let unit = crate::platform::screen_unit(&*w.window);
            let (ox, oy) = (f64::from(o.x) / unit, f64::from(o.y) / unit);
            let (ow, oh) = (f64::from(s.width) / unit, f64::from(s.height) / unit);
            ox < r
                && oy < b
                && ox + ow > x
                && oy + oh > y
                && crate::platform::in_front_of(&*w.window, &*win.window)
        })
    }

    /// The window a popup window belongs to.
    pub(crate) fn popup_window_owner(&self, id: WindowId) -> Option<WindowId> {
        self.popup_windows.get(&id).copied()
    }
}

/// Where `place` is in the window, and how big, in the platform's logical points.
fn logical(
    ui: &Ui,
    place: Rect,
) -> (
    winit::dpi::LogicalPosition<f32>,
    winit::dpi::LogicalSize<f32>,
) {
    let scale = ui.ui_scale();
    (
        winit::dpi::LogicalPosition::new(place.x * scale, place.y * scale),
        winit::dpi::LogicalSize::new(place.w * scale, place.h * scale),
    )
}

impl PopupHost {
    /// Whether the window's popups are elsewhere than the popup window.
    pub(crate) fn moves(&self, ui: &Ui, key: WindowKey) -> bool {
        ui.popup_bounds(key)
            .is_some_and(|b| snapped(b) != self.place)
    }

    /// Moves and sizes the popup window to where the window's popups now are, with its surface
    /// and its part of the frame; whether it changed. Run in the frame, before the popup window is
    /// drawn: run after it (as up to v0.42.0), the frame went into the old size and the window
    /// server stretched it to the new one until the next frame (the user, 2026-10-24: a menu
    /// flashing two or three times too big as a submenu opened).
    pub(crate) fn follow(
        &mut self,
        owner: &dyn Window,
        ui: &Ui,
        key: WindowKey,
        gpu: &zonus_ui_wgpu::Gpu,
    ) -> bool {
        let (Some(layer), Some(bounds)) = (ui.popup_layer(key), ui.popup_bounds(key)) else {
            return false;
        };
        let place = snapped(bounds);
        if place == self.place {
            return false;
        }
        self.place = place;
        let (at, size) = logical(ui, place);
        if !crate::platform::place_popup_window(
            &*self.window,
            owner,
            (f64::from(at.x), f64::from(at.y)),
            (f64::from(size.width), f64::from(size.height)),
        ) {
            self.window.set_outer_position(at.into());
            let _ = self.window.request_surface_size(size.into());
        }
        let physical = size.to_physical::<u32>(crate::platform::popup_scale(&*self.window, owner));
        self.config.width = physical.width.max(1);
        self.config.height = physical.height.max(1);
        self.surface.configure(&gpu.device, &self.config);
        self.renderer.set_part(Part::Only(layer, place.origin()));
        true
    }
}

/// The frame a window's popup window is drawn from: the window's.
pub(crate) struct Frame<'a> {
    pub ui: &'a Ui,
    pub key: WindowKey,
    pub report: &'a zonus_ui::FrameReport,
    pub trace: bool,
}

/// Draws a window's popup window from the frame just made.
pub(crate) fn draw(
    host: &mut PopupHost,
    gpu: &zonus_ui_wgpu::Gpu,
    pipeline: &zonus_ui_wgpu::ShapePipeline,
    surfaces: &mut zonus_ui_wgpu::Surfaces,
    format: wgpu::TextureFormat,
    f: Frame,
) -> bool {
    // In step with every frame of the window, drawn or not: a frame skipped here (the popup
    // window not on the screen yet) must not leave its widgets' quads stale.
    host.renderer
        .sync(&gpu.device, &gpu.queue, f.ui, f.key, f.report);
    let frame = match host.surface.get_current_texture() {
        wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
        wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
            host.surface.configure(&gpu.device, &host.config);
            host.window.request_redraw();
            return false;
        }
        // A window just ordered in reports itself occluded until the window server has placed
        // it; its `Occluded(false)` draws it again (`Runner::popup_window_event`).
        other => {
            if f.trace {
                eprintln!(
                    "zonus-ui popup window of {:?}: no drawable ({other:?})",
                    f.key
                );
            }
            return false;
        }
    };
    let scale = f.ui.scale(f.key).unwrap_or(1.0);
    let boxes: Vec<Rect> = (f.ui.popup_boxes(f.key).iter())
        .map(|b| {
            let b = b.translate(Point::new(-host.place.x, -host.place.y));
            Rect::new(b.x * scale, b.y * scale, b.w * scale, b.h * scale)
        })
        .collect();
    crate::platform::shape_popup_window(&*host.window, host.opaque, &boxes);
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    host.renderer.upload(
        &gpu.device,
        &gpu.queue,
        &mut encoder,
        [host.place.w, host.place.h],
        scale,
    );
    let target = [host.config.width, host.config.height];
    host.renderer
        .prepare_surfaces(gpu, surfaces, format, target, scale);
    let view = frame.texture.create_view(&Default::default());
    host.renderer
        .encode_transparent(pipeline, &mut encoder, &view, surfaces);
    gpu.queue.submit([encoder.finish()]);
    host.window.pre_present_notify();
    gpu.queue.present(frame);
    if f.trace {
        eprintln!(
            "zonus-ui popup window of {:?} presented at {:?}",
            f.key, host.place
        );
    }
    true
}
