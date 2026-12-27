//! The window's drawing: a wgpu surface on the baseview window, and the toolkit's renderer.

use std::time::Instant;

use crate::platform::{Layer, surface_target};
use baseview::{HandlerError, WindowContext};
use raw_window_handle::HasDisplayHandle;
use zonus_ui::{Ui, WindowKey};
use zonus_ui_wgpu::{Gpu, ShapePipeline, Surfaces, WindowRenderer, surface_format};

/// The window system's display, as an owned handle an instance can keep.
#[derive(Debug)]
struct Display(raw_window_handle::RawDisplayHandle);

// SAFETY: a display handle names the connection to the window system, not a thread's state; on
// the platforms we embed on it is a constant (AppKit, Win32) or a process-wide connection (X11).
unsafe impl Send for Display {}
unsafe impl Sync for Display {}

impl raw_window_handle::HasDisplayHandle for Display {
    fn display_handle(
        &self,
    ) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        // SAFETY: the handle was read from a live window of this process.
        Ok(unsafe { raw_window_handle::DisplayHandle::borrow_raw(self.0) })
    }
}

pub struct Gfx {
    gpu: Gpu,
    surface: wgpu::Surface<'static>,
    layer: Layer,
    config: wgpu::SurfaceConfiguration,
    pipeline: ShapePipeline,
    renderer: WindowRenderer,
    surfaces: Surfaces,
}

pub fn boxed(e: impl std::error::Error + 'static) -> HandlerError {
    HandlerError::from_boxed(Box::new(e))
}

/// A line on stderr about a frame, when `ZONUS_TRACE_GUI` is set (the same switch the handler's
/// `resized` traces under): the sizes it drew at and how long the drawable took to come.
fn trace(what: &str) {
    if std::env::var_os("ZONUS_TRACE_GUI").is_some() {
        eprintln!("zonus-ui-baseview: {what}");
    }
}

fn message(e: String) -> HandlerError {
    #[derive(Debug)]
    struct Msg(String);
    impl std::fmt::Display for Msg {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(&self.0)
        }
    }
    impl std::error::Error for Msg {}
    boxed(Msg(e))
}

impl Gfx {
    pub fn new(ctx: &WindowContext, physical: (u32, u32)) -> Result<Self, HandlerError> {
        // An instance that knows the window system the surface is for: without it the Metal backend
        // answers `MissingDisplayHandle`, which is what a headless instance does.
        let display = ctx
            .display_handle()
            .map_err(|e| message(format!("no display handle: {e}")))?
            .as_raw();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(
            Box::new(Display(display)),
        ));
        let gpu = Gpu::new(instance, None).map_err(message)?;
        // SAFETY: the surface lives in the handler, which baseview drops before the window.
        let (target, layer) = unsafe { surface_target(ctx) }?;
        let surface = unsafe { gpu.instance.create_surface_unsafe(target) }.map_err(boxed)?;
        let caps = surface.get_capabilities(&gpu.adapter);
        let format = surface_format(&caps);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: physical.0.max(1),
            height: physical.1.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: vec![],
            // Two frames queued, room for the editor's own animation to follow a resize step's
            // synchronous frame: the editor redraws continuously, so a display-link frame comes
            // right after the step's. With one queued that second frame waits for the first to be
            // presented -- up to a vsync, inside the host's resize step (the resize stuttering,
            // lane G's trace shape). Two leave it room to present without waiting.
            desired_maximum_frame_latency: 2,
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&gpu.device, &config);
        let pipeline = ShapePipeline::new(&gpu.device, format);
        let renderer = WindowRenderer::new(&gpu.device, &pipeline);
        Ok(Self {
            gpu,
            surface,
            layer,
            config,
            pipeline,
            renderer,
            surfaces: Surfaces::new(),
        })
    }

    pub fn resize(&mut self, physical: (u32, u32)) {
        self.layer.fit();
        self.config.width = physical.0.max(1);
        self.config.height = physical.1.max(1);
        self.surface.configure(&self.gpu.device, &self.config);
    }

    /// One frame of the window, drawn and presented.
    pub fn draw(
        &mut self,
        ui: &mut Ui,
        key: WindowKey,
        now: Instant,
        background: u32,
        resize_transaction: bool,
    ) {
        if resize_transaction {
            self.layer.present_with_transaction(true);
        }
        self.draw_frame(ui, key, now, background);
        if resize_transaction {
            self.layer.present_with_transaction(false);
        }
    }

    fn draw_frame(&mut self, ui: &mut Ui, key: WindowKey, now: Instant, background: u32) {
        let Some(size) = ui.window_size(key) else {
            return;
        };
        let scale = ui.scale(key).unwrap_or(1.0);
        let report = ui.frame(key, now);
        let gpu = &self.gpu;
        self.renderer
            .sync(&gpu.device, &gpu.queue, ui, key, &report);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        self.renderer.upload(
            &gpu.device,
            &gpu.queue,
            &mut encoder,
            [size.w, size.h],
            scale,
        );
        self.renderer.prepare_surfaces(
            gpu,
            &mut self.surfaces,
            self.config.format,
            [self.config.width, self.config.height],
            scale,
        );
        let asked = Instant::now();
        let texture = self.surface.get_current_texture();
        let acquire = asked.elapsed();
        let frame = match texture {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            // Lost or outdated: the next resize or redraw configures it again.
            other => {
                trace(&format!(
                    "draw: no drawable after {} us at {}x{}: {other:?}",
                    acquire.as_micros(),
                    self.config.width,
                    self.config.height
                ));
                self.surface.configure(&gpu.device, &self.config);
                return;
            }
        };
        let view = frame.texture.create_view(&Default::default());
        self.renderer.encode(
            &self.pipeline,
            &mut encoder,
            &view,
            background,
            &self.surfaces,
        );
        gpu.queue.submit([encoder.finish()]);
        gpu.queue.present(frame);
        trace(&format!(
            "draw: {}x{} logical -> {}x{} physical, drawable after {} us",
            size.w,
            size.h,
            self.config.width,
            self.config.height,
            acquire.as_micros()
        ));
    }
}
