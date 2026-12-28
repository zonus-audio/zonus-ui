//! The event loop: winit in, `Ui` calls and frames out.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::window::{Window, WindowId};
use zonus_ui::{
    CursorIcon, Modifiers, Point, PointerButton, PointerEvent, PointerKind, Size, Ui, Widget,
    WindowKey,
};
use zonus_ui_wgpu::{Gpu, ShapePipeline, WindowRenderer};

use crate::mailbox::{AccessEvent, Mailbox, UserEvent};
use crate::{App, Shell, WindowSpec, translate};

pub(crate) struct Win {
    pub(crate) key: WindowKey,
    // Dropped before the window: the surface was made from it.
    pub(crate) surface: wgpu::Surface<'static>,
    pub(crate) config: wgpu::SurfaceConfiguration,
    pub(crate) renderer: WindowRenderer,
    /// Its popups on a window of their own, while they cross a native view (`popups.rs`).
    pub(crate) popups: Option<crate::popups::PopupHost>,
    /// The window for its open popups could not be made: it draws them itself until they close.
    pub(crate) popups_failed: bool,
    /// It lost the focus: settled in `about_to_wait`, when it is known whether to its own popup
    /// window (a click there; the focus comes back) or away (its popups close).
    pub(crate) focus_lost: bool,
    pub(crate) access: crate::access::Adapter,
    /// Whether the full AccessKit tree went out. Incremental updates before it are an error: on
    /// Linux the adapter is active from the start, and AccessKit panics on an update without a
    /// tree root ("Tried to initialize the accessibility tree without a root tree").
    pub(crate) access_initialised: bool,
    pub(crate) pointer: Point,
    /// Files being dragged in from the OS.
    pub(crate) files: Option<crate::files::FileDrag>,
    pub(crate) cursor: CursorIcon,
    /// The text-input area last handed to the platform, in window logical pixels.
    pub(crate) ime: Option<zonus_ui::Rect>,
    pub(crate) redraw_pending: bool,
    pub(crate) occluded: bool,
    /// Revealed once its first frame is presented: shown earlier, the platform fills it with its
    /// own background (white on macOS) until that frame lands, and a new window flashes.
    pub(crate) shown: bool,
    /// Opened without the platform's frame (`WindowSpec::decorations`), and the edge the pointer
    /// is on while it resizes from it (`frame::edge`).
    pub(crate) frameless: bool,
    /// Its edges resize it (`Shell::set_resizable`); a frameless window's own edges only then.
    pub(crate) resizable: bool,
    pub(crate) edge: Option<winit::window::ResizeDirection>,
    /// Its edges resize it through the adapter, not the platform (`platform::drop_frame_styles`),
    /// and the resize under way.
    pub(crate) own_edges: bool,
    pub(crate) resizing: Option<crate::frame::Resizing>,
    /// A frameless window's corner radius and edge as last given to the platform (`redraw`
    /// gives them again when its theme's change).
    pub(crate) chrome: Option<(f32, zonus_ui::Colour)>,
    /// Its frames presented in Core Animation's transaction: while the user drags its edge
    /// (macOS), a frame then reaches the screen with the window's new size, not after it.
    pub(crate) in_transaction: bool,
    /// A live-resize step (`SurfaceResized`) whose frame is not drawn yet: during a live resize
    /// only such a frame goes out (`redraw`), any other is held back until the next step or the
    /// resize's end (`held_in_resize`).
    pub(crate) step_owed: bool,
    pub(crate) held_in_resize: bool,
    /// A layer of the screen overlay (`overlay`): transparent, never under the pointer, never
    /// focused, not one of the app's windows.
    pub(crate) overlay: bool,
    /// Kept above the app's other windows (`WindowSpec::always_on_top`).
    pub(crate) pinned: bool,
    /// A layer of the overlay taken off the screen (`OverlayChange::Hide`): a frame presented
    /// after it, the empty picture the `Ui` repaints it with, must not reveal it again, or the next
    /// show finds it "shown" and never orders it in (every other drag showed no cable).
    pub(crate) hidden: bool,
    pub(crate) window: Arc<dyn Window>,
}

/// The window revealed, once.
pub(crate) fn show(win: &mut Win) {
    if !win.shown && !win.hidden {
        win.shown = true;
        if win.pinned || win.overlay {
            crate::platform::keep_above_once_shown(&*win.window);
        }
        crate::platform::reveal(&*win.window);
    }
}

pub(crate) struct Runtime {
    pub(crate) mailbox: Mailbox,
    pub(crate) gpu: Option<Gpu>,
    pub(crate) format: wgpu::TextureFormat,
    pub(crate) pipeline: Option<ShapePipeline>,
    pub(crate) wins: HashMap<WindowId, Win>,
    pub(crate) modifiers: Modifiers,
    pub(crate) trace: bool,
    pub(crate) appearance: Option<zonus_ui::Appearance>,
    /// The painters of the GPU surfaces, for every window.
    pub(crate) surfaces: zonus_ui_wgpu::Surfaces,
    /// The cursors the toolkit draws (`CursorIcon::image`), made once per shape and scale.
    pub(crate) drawn_cursors: HashMap<(zonus_ui::CursorIcon, u32), winit::cursor::CustomCursor>,
    /// Native child views, by host, with the window they are in now.
    pub(crate) natives:
        std::collections::HashMap<zonus_ui::WidgetId, (WindowKey, crate::platform::Attached)>,
    /// The app's icon, given to every window opened after `Shell::set_app_icon`.
    pub(crate) icons: Option<crate::platform::WindowIcons>,
    /// The monitors the screen overlay's layers cover, kept (hidden) between drags.
    pub(crate) overlay: Vec<zonus_ui::Rect>,
    /// Frames queued to the display at most (`Shell::set_frame_latency`).
    pub(crate) frame_latency: u32,
    /// One of the app's windows has the focus: its pinned windows are above every other app's
    /// only then (`sync_app_active`).
    pub(crate) app_active: bool,
    pub(crate) modal: crate::platform::Modal,
    /// Popup windows (`popups.rs`) and the window each belongs to.
    pub(crate) popup_windows: HashMap<WindowId, WindowId>,
}

impl Runtime {
    pub(crate) fn window_arc(&self, key: WindowKey) -> Option<&Arc<dyn Window>> {
        self.wins.values().find(|w| w.key == key).map(|w| &w.window)
    }

    /// Every open window.
    pub(crate) fn windows(&self) -> impl Iterator<Item = &Arc<dyn Window>> {
        self.wins.values().map(|w| &w.window)
    }

    pub(crate) fn gpu(&self) -> Option<&Gpu> {
        self.gpu.as_ref()
    }

    pub(crate) fn open_window(
        &mut self,
        el: &dyn ActiveEventLoop,
        ui: &mut Ui,
        spec: WindowSpec,
        root: impl Widget,
    ) -> Result<WindowKey, String> {
        let frameless = !spec.decorations;
        let resizable = spec.resizable;
        let pinned = spec.always_on_top;
        let key = self.open(
            el,
            ui,
            spec.attributes(),
            frameless,
            false,
            |ui, size, scale| Some(ui.add_window(root, size, scale)),
        )?;
        self.set_resizable(key, resizable);
        self.set_pinned(key, pinned);
        Ok(key)
    }

    /// Keeps `key` above the app's other windows, or not. Where the platform's "always on top" is
    /// above every app's windows, it is only while the app is active (`sync_app_active`).
    pub(crate) fn set_pinned(&mut self, key: WindowKey, on: bool) {
        let active = self.app_active;
        if let Some(w) = self.wins.values_mut().find(|w| w.key == key) {
            w.pinned = on;
            w.window.set_window_level(crate::level(on));
            if on && !active {
                crate::platform::keep_above_other_apps(&*w.window, false);
            }
        }
    }

    /// Whether one of the app's windows has the focus, and its pinned windows and popup windows
    /// above every other app's or not to match. A pinned FX window stayed above the other apps'
    /// windows when Zonus was left (the user, 2026-12-21).
    pub(crate) fn sync_app_active(&mut self) {
        if !crate::platform::PINNED_ONLY_WHILE_ACTIVE {
            return;
        }
        let active = self.wins.values().any(|w| {
            !w.overlay
                && (w.window.has_focus() || w.popups.as_ref().is_some_and(|h| h.window.has_focus()))
        });
        if active == self.app_active {
            return;
        }
        self.app_active = active;
        if self.trace {
            eprintln!("zonus-ui app active: {active}");
        }
        for w in self.wins.values() {
            if w.pinned {
                crate::platform::keep_above_other_apps(&*w.window, active);
            }
        }
        // After every pinned window: popups are above them all.
        for w in self.wins.values() {
            if let Some(h) = &w.popups {
                crate::platform::keep_above_other_apps(&*h.window, active);
            }
        }
    }

    pub(crate) fn waker(&self) -> crate::LoopWaker {
        self.mailbox.waker()
    }

    /// `Shell::set_window_size`: asked of the platform; a size given at once (no
    /// `SurfaceResized` follows) is taken as that event would be.
    pub(crate) fn set_window_size(&mut self, ui: &mut Ui, key: WindowKey, size: Size) {
        let Some(win) = self.wins.values_mut().find(|w| w.key == key) else {
            return;
        };
        let asked = winit::dpi::LogicalSize::new(size.w, size.h);
        if let Some(physical) = win.window.request_surface_size(asked.into()) {
            let scale = win.window.scale_factor();
            if let Some(gpu) = self.gpu.as_ref() {
                win.config.width = physical.width.max(1);
                win.config.height = physical.height.max(1);
                win.surface.configure(&gpu.device, &win.config);
            }
            let logical = physical.to_logical::<f32>(scale);
            ui.resize_window(key, Size::new(logical.width, logical.height), scale as f32);
            win.window.request_redraw();
        }
    }

    pub(crate) fn set_resizable(&mut self, key: WindowKey, on: bool) {
        if let Some(win) = self.wins.values_mut().find(|w| w.key == key) {
            win.resizable = on;
            win.window.set_resizable(on);
            if !on {
                win.edge = None;
            }
        }
    }

    /// Every window's swapchain configured again with `frames` queued at most.
    pub(crate) fn set_frame_latency(&mut self, frames: u32) {
        self.frame_latency = frames;
        let Some(gpu) = self.gpu.as_ref() else {
            return;
        };
        for w in self.wins.values_mut() {
            w.config.desired_maximum_frame_latency = frames;
            w.surface.configure(&gpu.device, &w.config);
            w.window.request_redraw();
            w.redraw_pending = true;
        }
    }

    /// The screen overlay's layers.
    pub(crate) fn overlay_windows(&mut self) -> impl Iterator<Item = &mut Win> {
        self.wins.values_mut().filter(|w| w.overlay)
    }

    pub(crate) fn retain_windows(&mut self, keep: impl Fn(&Win) -> bool) {
        self.wins.retain(|_, w| keep(w));
    }

    /// Opens a layer of the screen overlay.
    pub(crate) fn open_layer(
        &mut self,
        el: &dyn ActiveEventLoop,
        ui: &mut Ui,
        attrs: winit::window::WindowAttributes,
        add: impl FnOnce(&mut Ui, Size, f32) -> Option<WindowKey>,
    ) -> Result<WindowKey, String> {
        self.open(el, ui, attrs, true, true, add)
    }

    /// Opens a window with `attrs`, its root added by `add` (`None` gives up and closes it).
    fn open(
        &mut self,
        el: &dyn ActiveEventLoop,
        ui: &mut Ui,
        attrs: winit::window::WindowAttributes,
        frameless: bool,
        overlay: bool,
        add: impl FnOnce(&mut Ui, Size, f32) -> Option<WindowKey>,
    ) -> Result<WindowKey, String> {
        let window: Arc<dyn Window> = Arc::from(
            el.create_window(attrs)
                .map_err(|e| format!("window: {e}"))?,
        );
        if self.gpu.is_none() {
            // wgpu's environment variables (`WGPU_BACKEND` and the like) are honoured: a driver
            // that draws one backend wrong can be worked around without a new build.
            let instance =
                wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle_from_env(
                    Box::new(el.owned_display_handle()),
                ));
            let probe = instance
                .create_surface(window.clone())
                .map_err(|e| format!("surface: {e}"))?;
            let gpu = Gpu::new(instance, Some(&probe))?;
            if self.trace {
                eprintln!("zonus-ui GPU: {:?}", gpu.adapter.get_info());
            }
            self.format = zonus_ui_wgpu::surface_format(&probe.get_capabilities(&gpu.adapter));
            self.pipeline = Some(ShapePipeline::new(&gpu.device, self.format));
            drop(probe);
            self.gpu = Some(gpu);
        }
        let gpu = self.gpu.as_ref().expect("opened above");
        // Before its surface: the drawable is placed by the window's styles then.
        let own_edges = frameless
            && gpu.adapter.get_info().backend == wgpu::Backend::Gl
            && crate::platform::drop_frame_styles(&*window);
        if self.trace && own_edges {
            eprintln!("zonus-ui frameless window without the platform's frame styles (OpenGL)");
        }
        let surface = gpu
            .instance
            .create_surface(window.clone())
            .map_err(|e| format!("surface: {e}"))?;
        let physical = window.surface_size();
        // An overlay's layer lets the desktop through: alpha premultiplied, as the shapes are.
        let modes = surface.get_capabilities(&gpu.adapter).alpha_modes;
        let alpha_mode = if overlay {
            crate::overlay::alpha_mode(&modes)
        } else {
            crate::overlay::opaque_mode(&modes)
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: self.format,
            width: physical.width.max(1),
            height: physical.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: self.frame_latency,
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&gpu.device, &config);
        crate::platform::anchor_drawing_top_left(&*window);
        if let Some(icons) = &self.icons {
            crate::platform::set_window_icons(&*window, icons);
        }
        if overlay {
            // The pointer goes through to the windows below, as if the layer were not there.
            let _ = window.set_cursor_hittest(false);
            crate::platform::make_overlay(&*window);
        }
        // AccessKit's adapter must exist before the window is shown.
        let access = crate::access::Adapter::new(&*window, &self.mailbox);
        let scale = window.scale_factor();
        let logical = physical.to_logical::<f32>(scale);
        let Some(key) = add(ui, Size::new(logical.width, logical.height), scale as f32) else {
            return Err("nothing to show in the window".into());
        };
        let renderer =
            WindowRenderer::new(&gpu.device, self.pipeline.as_ref().expect("opened above"));
        // Revealed by `redraw` after its first present, not here (`platform::prepare_hidden`).
        if overlay {
            crate::platform::prepare_overlay(&*window);
        } else {
            crate::platform::prepare_hidden(&*window);
        }
        window.request_redraw();
        report_position(ui, key, &*window);
        self.wins.insert(
            window.id(),
            Win {
                key,
                surface,
                config,
                renderer,
                access,
                access_initialised: false,
                pointer: Point::ZERO,
                files: None,
                cursor: CursorIcon::Default,
                ime: None,
                redraw_pending: true,
                occluded: false,
                shown: false,
                frameless,
                resizable: true,
                edge: None,
                own_edges,
                resizing: None,
                chrome: None,
                in_transaction: false,
                step_owed: false,
                held_in_resize: false,
                popups: None,
                popups_failed: false,
                focus_lost: false,
                overlay,
                pinned: false,
                hidden: false,
                window,
            },
        );
        Ok(key)
    }

    pub(crate) fn close_window(&mut self, el: &dyn ActiveEventLoop, ui: &mut Ui, key: WindowKey) {
        // A native view in the closing window would go with it: move it to another window first.
        // Its host is rescued by the `Ui` (a dock panel) or removed, and the next frame says which.
        if let Some(other) = self
            .wins
            .values()
            .find(|w| w.key != key && !w.overlay)
            .map(|w| w.window.clone())
        {
            for (k, a) in self.natives.values_mut().filter(|(k, _)| *k == key) {
                crate::platform::move_to(a, &*other);
                crate::platform::place(a, zonus_ui::Rect::ZERO, zonus_ui::Rect::ZERO);
                *k = self
                    .wins
                    .values()
                    .find(|w| w.window.id() == other.id())
                    .map_or(*k, |w| w.key);
            }
        }
        self.wins.retain(|_, w| w.key != key);
        ui.remove_window(key);
        // The overlay's layers are not the app's windows: the last of those ends the app.
        if self.wins.values().all(|w| w.overlay) {
            el.exit();
        }
    }
}

struct Runner<A: App> {
    app: A,
    ui: Ui,
    rt: Runtime,
    started: bool,
}

/// Runs the app until its last window closes or it calls `Shell::exit`.
pub fn run(app: impl App) -> Result<(), String> {
    let event_loop = crate::platform::event_loop().map_err(|e| format!("event loop: {e}"))?;
    let rt = Runtime {
        mailbox: Mailbox::new(event_loop.create_proxy()),
        gpu: None,
        format: wgpu::TextureFormat::Bgra8Unorm,
        pipeline: None,
        wins: HashMap::new(),
        natives: HashMap::new(),
        icons: None,
        overlay: Vec::new(),
        frame_latency: crate::DEFAULT_FRAME_LATENCY,
        app_active: true,
        modal: Default::default(),
        popup_windows: HashMap::new(),
        modifiers: Modifiers::default(),
        trace: std::env::var_os("ZONUS_UI_TRACE").is_some(),
        appearance: None,
        surfaces: zonus_ui_wgpu::Surfaces::new(),
        drawn_cursors: HashMap::new(),
    };
    crate::platform::watch_appearance(rt.mailbox.clone(), rt.trace);
    let mut ui = Ui::new(Instant::now());
    // The system clipboard; where there is none (a headless session), the in-memory one stays.
    match arboard::Clipboard::new() {
        Ok(c) => ui.set_clipboard(Box::new(SystemClipboard(c))),
        Err(e) => eprintln!("zonus-ui: no system clipboard ({e}); using an in-memory one"),
    }
    let runner = Runner {
        app,
        ui,
        rt,
        started: false,
    };
    event_loop
        .run_app(runner)
        .map_err(|e| format!("event loop: {e}"))
}

impl<A: App> Runner<A> {
    fn shell<'a>(ui: &'a mut Ui, rt: &'a mut Runtime, el: &'a dyn ActiveEventLoop) -> Shell<'a> {
        Shell {
            ui,
            now: Instant::now(),
            rt,
            el,
        }
    }

    fn deliver_actions(&mut self, el: &dyn ActiveEventLoop) {
        let actions = self.ui.take_actions();
        if !actions.is_empty() {
            let mut shell = Self::shell(&mut self.ui, &mut self.rt, el);
            self.app.actions(&mut shell, actions);
        }
    }

    fn pointer(&mut self, id: WindowId, kind: PointerKind) {
        if !self.rt.wins.contains_key(&id) {
            return;
        }
        let was_dragging = self.ui.is_dragging();
        if was_dragging {
            // Where the windows are, read again for every move of a drag: the OS may have placed
            // a window without telling (macOS cascades a new one), and a stale position puts the
            // pointer beside where it really is in the window it is over.
            self.report_all_positions();
        }
        let Some(win) = self.rt.wins.get(&id) else {
            return;
        };
        let event = PointerEvent::new(kind, win.pointer, self.rt.modifiers);
        self.ui.pointer_event(win.key, event, Instant::now());
        if !was_dragging && self.ui.is_dragging() {
            self.report_all_positions();
            if self.rt.trace {
                for w in self.rt.wins.values() {
                    eprintln!(
                        "zonus-ui drag began; window {:?} at {:?} (logical), pointer {:?} in {:?}",
                        w.key,
                        self.ui.window_position(w.key),
                        win_pointer(&self.rt, id),
                        self.rt.wins.get(&id).map(|w| w.key)
                    );
                }
            }
        }
    }

    /// The windows that lost the focus: to their own popup window, a click there, which hands
    /// it back and keeps the popups (the window keeps the keyboard); else the pointer's state is
    /// cancelled and the popups close, as the platform's own menus do.
    fn settle_focus(&mut self) {
        let now = Instant::now();
        for win in self.rt.wins.values_mut() {
            if !std::mem::take(&mut win.focus_lost) {
                continue;
            }
            if win.popups.as_ref().is_some_and(|h| h.window.has_focus()) {
                win.window.focus_window();
                continue;
            }
            if !win.window.has_focus() {
                self.ui.pointer_cancel(win.key, now);
                if crate::platform::modal_owner(&self.ui).is_none() {
                    self.ui.close_popups(win.key);
                }
            }
        }
    }

    /// A popup window's pointer events, moved by its place into its window's (`popups.rs`).
    fn popup_window_event(&mut self, owner: WindowId, event: WindowEvent) {
        let Some(win) = self.rt.wins.get_mut(&owner) else {
            return;
        };
        let Some(host) = &win.popups else {
            return;
        };
        let scale = crate::platform::popup_scale(&*host.window, &*win.window);
        let us = self.ui.ui_scale();
        let offset = Point::new(host.place.x * us, host.place.y * us);
        let at = |p: winit::dpi::PhysicalPosition<f64>| {
            let l = p.to_logical::<f32>(scale);
            Point::new(l.x + offset.x, l.y + offset.y)
        };
        match event {
            WindowEvent::PointerMoved { position, .. } => {
                win.pointer = at(position);
                self.pointer(owner, PointerKind::Move);
            }
            WindowEvent::PointerButton {
                state,
                button,
                position,
                ..
            } => {
                win.pointer = at(position);
                let kind = translate::press(state, button);
                self.pointer(owner, kind);
            }
            WindowEvent::MouseWheel { delta, phase, .. } => {
                if let Some(kind) = translate::wheel(delta, phase, scale) {
                    self.pointer(owner, kind);
                }
            }
            // It is drawn in its window's frames: a frame it lost (not yet on the screen, or
            // resized) asks for another, or it would stay empty until the pointer moved (lane G's
            // device window with a real plug-in editor).
            WindowEvent::RedrawRequested
            | WindowEvent::Occluded(false)
            | WindowEvent::SurfaceResized(_) => {
                if self.rt.trace {
                    eprintln!("zonus-ui popup window of {:?}: {event:?}", win.key);
                }
                win.window.request_redraw();
            }
            _ => {}
        }
    }

    /// Draws a window now, then follows its native views to where the frame placed them.
    fn draw(&mut self, el: &dyn ActiveEventLoop, id: WindowId) {
        // Laid out first, and what the layout submitted (a panel's new size) answered by the
        // app, so the frame paints the answer (`Ui::layout`); a few rounds at most, so a panel and
        // the app answering each other cannot hold the frame.
        if let Some(key) = self.rt.wins.get(&id).map(|w| w.key) {
            for _ in 0..3 {
                if !self.ui.layout(key, Instant::now()) {
                    break;
                }
                self.deliver_actions(el);
            }
        }
        let app = &mut self.app;
        self.rt
            .redraw(&mut self.ui, id, &mut |key, e| app.frame(key, e));
        let placed = self.rt.follow_natives(&mut self.ui);
        if !placed.is_empty() {
            let mut shell = Self::shell(&mut self.ui, &mut self.rt, el);
            for p in &placed {
                self.app.native_placed(&mut shell, p);
            }
        }
    }

    /// The windows widgets asked to move with the pointer (`EventCtx::move_window`): the platform
    /// takes the press over, and the release goes to it, so the toolkit's pointer state ends here.
    fn move_windows(&mut self) {
        for key in self.ui.take_window_moves() {
            let Some(window) = self.rt.winit_window(key) else {
                continue;
            };
            match window.drag_window() {
                Ok(()) => self.ui.pointer_cancel(key, Instant::now()),
                Err(e) if self.rt.trace => eprintln!("zonus-ui window not moved: {e}"),
                Err(_) => {}
            }
        }
    }

    /// Tells the app of a new appearance; every window reports the same change, once is enough.
    fn set_appearance(&mut self, el: &dyn ActiveEventLoop, appearance: zonus_ui::Appearance) {
        if self.rt.appearance == Some(appearance) {
            return;
        }
        self.rt.appearance = Some(appearance);
        if self.rt.trace {
            eprintln!("zonus-ui appearance {appearance:?}");
        }
        let mut shell = Self::shell(&mut self.ui, &mut self.rt, el);
        self.app.appearance_changed(&mut shell, appearance);
    }

    fn report_all_positions(&mut self) {
        for w in self.rt.wins.values() {
            report_position(&mut self.ui, w.key, &*w.window);
        }
    }

    /// What arrived in the mailbox: an accessibility client's request, the portal's appearance,
    /// the system menu's Quit.
    fn user_event(&mut self, el: &dyn ActiveEventLoop, event: UserEvent) {
        let (window, event) = match event {
            UserEvent::Access { window, event } => (window, event),
            UserEvent::Appearance(appearance) => {
                if let Some(a) = appearance {
                    self.set_appearance(el, a);
                }
                return;
            }
            // The system menu's Quit (or ⌘Q): the app's quit flow, which may ask before ending.
            UserEvent::Quit => {
                let mut shell = Self::shell(&mut self.ui, &mut self.rt, el);
                self.app.quit_requested(&mut shell);
                return;
            }
        };
        let Some(win) = self.rt.wins.get_mut(&window) else {
            return;
        };
        if self.rt.trace {
            eprintln!("zonus-ui accessibility {event:?}");
        }
        match event {
            AccessEvent::InitialTreeRequested => {
                let ui = &mut self.ui;
                let key = win.key;
                win.access
                    .update_if_active(|| ui.access_update(key, true).expect("a live window"));
                win.access_initialised = true;
            }
            AccessEvent::ActionRequested(request) => {
                self.ui.access_action(&request, Instant::now());
                self.deliver_actions(el);
            }
            AccessEvent::Deactivated => win.access_initialised = false,
        }
    }
}

impl<A: App> ApplicationHandler for Runner<A> {
    /// Windows may be made from here on: the app opens its own, once.
    fn can_create_surfaces(&mut self, el: &dyn ActiveEventLoop) {
        if self.started {
            return;
        }
        self.started = true;
        // The system menu exists by now (winit made it before the first events); point its Quit at
        // the app's quit flow, so it asks about unsaved changes instead of ending the app. A no-op
        // where there is no system-menu Quit (`platform/`).
        crate::platform::retarget_quit_menu(&self.rt.mailbox);
        self.rt.appearance = el.system_theme().map(crate::appearance::from_winit);
        let mut shell = Self::shell(&mut self.ui, &mut self.rt, el);
        self.app.start(&mut shell);
        if self.rt.wins.is_empty() {
            el.exit();
        }
    }

    fn proxy_wake_up(&mut self, el: &dyn ActiveEventLoop) {
        for event in self.rt.mailbox.take() {
            self.user_event(el, event);
        }
    }

    fn window_event(&mut self, el: &dyn ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let Some(key) = crate::platform::modal_owner(&self.ui)
            && let Some(win) = self
                .rt
                .wins
                .get(&self.rt.popup_window_owner(id).unwrap_or(id))
            && win.key != key
            && matches!(
                event,
                WindowEvent::CloseRequested
                    | WindowEvent::PointerButton { .. }
                    | WindowEvent::MouseWheel { .. }
                    | WindowEvent::KeyboardInput { .. }
                    | WindowEvent::Ime(_)
                    | WindowEvent::Focused(true)
            )
        {
            if let Some(owner) = self.rt.wins.values().find(|w| w.key == key) {
                owner.window.focus_window();
            }
            return;
        }
        if let Some(owner) = self.rt.popup_window_owner(id) {
            self.popup_window_event(owner, event);
            return;
        }
        let Some(win) = self.rt.wins.get_mut(&id) else {
            return;
        };
        win.access.process_event(&*win.window, &event);
        let key = win.key;
        let scale = win.window.scale_factor();
        let mut draw_now = false;
        match event {
            WindowEvent::CloseRequested => {
                let mut shell = Self::shell(&mut self.ui, &mut self.rt, el);
                self.app.close_requested(&mut shell, key);
            }
            WindowEvent::SurfaceResized(physical) => {
                if let Some(gpu) = self.rt.gpu.as_ref() {
                    win.config.width = physical.width.max(1);
                    win.config.height = physical.height.max(1);
                    win.surface.configure(&gpu.device, &win.config);
                }
                let logical = physical.to_logical::<f32>(scale);
                self.ui
                    .resize_window(key, Size::new(logical.width, logical.height), scale as f32);
                // The user dragging an edge: the frame for the new size now, inside AppKit's
                // resize, so it is shown with the window's new frame (lane G: the header jumped,
                // the edge ran ahead of the drawing).
                draw_now = crate::platform::in_live_resize(&*win.window);
                win.step_owed = true;
            }
            WindowEvent::Moved(_) => {
                report_position(&mut self.ui, key, &*win.window);
                // Its popups close, as the platform's own menus do.
                if crate::platform::modal_owner(&self.ui) != Some(key) {
                    self.ui.close_popups(key);
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                report_position(&mut self.ui, key, &*win.window);
                let logical = win.window.surface_size().to_logical::<f32>(scale_factor);
                self.ui.resize_window(
                    key,
                    Size::new(logical.width, logical.height),
                    scale_factor as f32,
                );
            }
            WindowEvent::RedrawRequested => draw_now = true,
            WindowEvent::Occluded(occluded) => {
                if self.rt.trace && win.overlay {
                    eprintln!(
                        "zonus-ui screen overlay layer {:?} occluded {occluded}",
                        win.key
                    );
                }
                // A window under its own popup window goes on drawing: that one's frames are its.
                win.occluded = occluded && win.popups.is_none();
                if !win.occluded {
                    win.window.request_redraw();
                    win.redraw_pending = true;
                }
            }
            WindowEvent::ModifiersChanged(m) => {
                self.rt.modifiers = translate::modifiers(m.state());
                self.ui.set_modifiers(self.rt.modifiers);
            }
            WindowEvent::PointerMoved { position, .. } => {
                // The adapter resizing it: the window follows, the widgets never see it.
                if let Some(resizing) = win.resizing {
                    resizing.follow(&*win.window, position);
                    return;
                }
                let p = position.to_logical::<f32>(scale);
                win.pointer = Point::new(p.x, p.y);
                if win.frameless && win.resizable && crate::frame::OWN_EDGES {
                    let size = win.window.surface_size().to_logical::<f32>(scale);
                    win.edge = crate::frame::edge(Size::new(size.width, size.height), win.pointer);
                }
                self.pointer(id, PointerKind::Move);
            }
            WindowEvent::PointerLeft { .. } => self.ui.pointer_left(key, Instant::now()),
            WindowEvent::PointerButton {
                state,
                button,
                position,
                ..
            } => {
                // Where the press was: a press can arrive with no move before it (a window
                // brought forward by its click).
                let p = position.to_logical::<f32>(scale);
                win.pointer = Point::new(p.x, p.y);
                let kind = translate::press(state, button);
                // The end of a resize the adapter made.
                if win.resizing.is_some() {
                    if matches!(kind, PointerKind::Up(PointerButton::Primary)) {
                        win.resizing = None;
                    }
                    return;
                }
                // A frameless window's edge: the platform resizes it, or else the adapter; the
                // widgets never see it.
                if let (Some(edge), PointerKind::Down(PointerButton::Primary)) = (win.edge, kind) {
                    let resized = if win.own_edges {
                        win.resizing = crate::frame::Resizing::begin(&*win.window, edge, position);
                        win.resizing.is_some()
                    } else {
                        win.window.drag_resize_window(edge).is_ok()
                    };
                    if resized {
                        self.ui.pointer_cancel(key, Instant::now());
                        return;
                    }
                }
                self.pointer(id, kind);
                self.move_windows();
            }
            WindowEvent::MouseWheel { delta, phase, .. } => {
                if let Some(kind) = translate::wheel(delta, phase, scale) {
                    self.pointer(id, kind);
                }
            }
            WindowEvent::Focused(false) => {
                win.focus_lost = true;
                // Its button may come up where it is not heard.
                win.resizing = None;
            }
            WindowEvent::DragEntered { id, position } => {
                // A new drag replaces one whose end never came.
                if let Some(old) = win.files.take() {
                    old.left(&mut self.ui);
                }
                let trace = self.rt.trace;
                win.files = Some(crate::files::FileDrag::enter(
                    el, id, position, scale, trace,
                ));
            }
            WindowEvent::DataTransferReceived { id, value, .. } => {
                if let Some(f) = win.files.as_mut().filter(|f| f.id() == id) {
                    let (m, trace) = (self.rt.modifiers, self.rt.trace);
                    f.received(el, &mut self.ui, key, &*value, m, trace);
                }
            }
            WindowEvent::DragPosition { id, position, .. } => {
                if let Some(f) = win.files.as_mut().filter(|f| f.id() == id) {
                    let (m, trace) = (self.rt.modifiers, self.rt.trace);
                    let at = crate::files::logical(position, scale);
                    f.moved(el, &mut self.ui, key, at, m, trace);
                }
            }
            WindowEvent::DragDropped { id, .. } => {
                if let Some(f) = win.files.take_if(|f| f.id() == id) {
                    let effect = f.dropped(&mut self.ui);
                    if self.rt.trace {
                        eprintln!("zonus-ui file drag: dropped, {effect:?}");
                    }
                }
            }
            WindowEvent::DragLeft { id } => {
                if let Some(f) = win.files.take_if(|f| f.id() == id) {
                    f.left(&mut self.ui);
                }
            }
            WindowEvent::ThemeChanged(theme) => {
                self.set_appearance(el, crate::appearance::from_winit(theme))
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let event = translate::key(&event, self.rt.modifiers);
                let mut handled = self.ui.key_event(key, event.clone(), Instant::now());
                if !handled && event.is_press() {
                    let mut shell = Self::shell(&mut self.ui, &mut self.rt, el);
                    handled = self.app.key(&mut shell, key, &event);
                }
                if self.rt.trace {
                    eprintln!(
                        "zonus-ui key {:?} {:?} text {:?}: handled {handled}",
                        event.key, event.state, event.text
                    );
                }
            }
            WindowEvent::Ime(ime) => {
                let Some(event) = translate::ime(ime) else {
                    return;
                };
                let taken = self.ui.ime_event(key, event.clone(), Instant::now());
                if self.rt.trace {
                    eprintln!("zonus-ui ime {event:?}: taken {taken}");
                }
            }
            _ => {}
        }
        if draw_now {
            self.draw(el, id);
        }
        self.deliver_actions(el);
    }

    fn about_to_wait(&mut self, el: &dyn ActiveEventLoop) {
        let wake = {
            let mut shell = Self::shell(&mut self.ui, &mut self.rt, el);
            self.app.idle(&mut shell)
        };
        self.deliver_actions(el);
        let now = Instant::now();
        if self.ui.next_deadline().is_some_and(|d| d <= now) {
            self.ui.fire_timers(now);
            self.deliver_actions(el);
        }
        self.rt.sync_overlay(el, &mut self.ui);
        self.settle_focus();
        self.rt.sync_app_active();
        self.rt.sync_popup_windows(el, &mut self.ui);
        for win in self.rt.wins.values_mut() {
            if win.access_initialised
                && let Some(update) = self.ui.access_update(win.key, false)
            {
                if self.rt.trace {
                    eprintln!(
                        "zonus-ui accessibility update: {} nodes, focus {:?}",
                        update.nodes.len(),
                        update.focus
                    );
                }
                win.access.update_if_active(|| update);
            }
            let ime = self.ui.ime_area(win.key);
            if ime != win.ime {
                if self.rt.trace {
                    eprintln!("zonus-ui text input {ime:?}");
                }
                crate::ime::request(&*win.window, win.ime, ime);
                win.ime = ime;
            }
            let cursor = win
                .edge
                .map_or_else(|| self.ui.cursor(win.key), crate::frame::cursor);
            if cursor != win.cursor {
                win.cursor = cursor;
                let scale = win.window.scale_factor() as f32;
                let shown = crate::cursors::drawn(el, &mut self.rt.drawn_cursors, cursor, scale)
                    .unwrap_or_else(|| winit::cursor::Cursor::Icon(translate::cursor(cursor)));
                win.window.set_cursor(shown);
            }
            if win.held_in_resize && !crate::platform::in_live_resize(&*win.window) {
                win.held_in_resize = false;
                win.redraw_pending = true;
                win.window.request_redraw();
            }
            if self.ui.needs_frame(win.key) && !win.redraw_pending && !win.occluded {
                win.redraw_pending = true;
                win.window.request_redraw();
            }
        }
        // The earliest of the next timer, when the app asked to be woken and the dialog's look
        // at the other windows.
        let look = self.rt.modal.look_again().map(|d| Instant::now() + d);
        let deadline = [self.ui.next_deadline(), wake, look]
            .into_iter()
            .flatten()
            .min();
        el.set_control_flow(match deadline {
            Some(at) => ControlFlow::WaitUntil(at),
            None => ControlFlow::Wait,
        });
    }
}

/// The system clipboard through `arboard`, text only.
struct SystemClipboard(arboard::Clipboard);

impl zonus_ui::Clipboard for SystemClipboard {
    fn get(&mut self) -> Option<String> {
        self.0.get_text().ok()
    }

    fn set(&mut self, text: &str) {
        if let Err(e) = self.0.set_text(text) {
            eprintln!("zonus-ui: the clipboard refused the text: {e}");
        }
    }
}

/// Tells the `Ui` where the window's content is on the screen, in logical pixels, so a drag can
/// follow the pointer into another of our windows. Wayland reports no position: then none.
fn report_position(ui: &mut Ui, key: WindowKey, window: &dyn Window) {
    let scale = window.scale_factor();
    // The surface is placed relative to the frame, the frame on the desktop.
    let surface = window.surface_position();
    let at = window.outer_position().ok().map(|p| {
        Point::new(
            (f64::from(p.x + surface.x) / scale) as f32,
            (f64::from(p.y + surface.y) / scale) as f32,
        )
    });
    ui.set_window_position(key, at);
    // The room beyond the window popups may take, where the platform shows them on windows of
    // their own (`popups.rs`), in the window's toolkit pixels.
    let u = ui.ui_scale();
    let room = at
        .zip(crate::platform::work_area_of(window))
        .map(|(at, work)| {
            zonus_ui::Rect::new(
                (work.x - at.x) / u,
                (work.y - at.y) / u,
                work.w / u,
                work.h / u,
            )
        });
    ui.set_popup_room(key, room);
}

fn win_pointer(rt: &Runtime, id: WindowId) -> Option<Point> {
    rt.wins.get(&id).map(|w| w.pointer)
}
