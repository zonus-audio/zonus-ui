//! The device editor stand-in: a `baseview` window opened into the toolkit's native container at
//! the editor panel's host (`Shell::create_native_container`), drawing orange with its own wgpu
//! surface on the toolkit's GPU: how a plug-in's editor arrives, given a parent view (P4, P9). The
//! toolkit moves, clips and sizes the container with its `NativeHost`; the stand-in's own size is
//! set here, through baseview's `resize`, as a plug-in's would be through its own API. After the
//! spike's `cand-own/src/child.rs`.

use std::cell::RefCell;

use baseview::dpi::LogicalSize;
use baseview::{
    Event, EventStatus, HandlerError, WindowContext, WindowHandler, WindowSettings, WindowSize,
};
use zonus_ui::{Size, WidgetId};
use zonus_ui_winit::Shell;
use zonus_ui_winit::raw_window_handle::WindowHandle;

pub struct Editor {
    window: baseview::Window,
    size: Size,
}

struct StandIn {
    ctx: WindowContext,
    instance: wgpu::Instance,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: RefCell<Option<(wgpu::Surface<'static>, wgpu::SurfaceConfiguration)>>,
}

fn boxed(e: impl std::error::Error + 'static) -> HandlerError {
    HandlerError::from_boxed(Box::new(e))
}

impl StandIn {
    fn configure(&self, size: WindowSize) -> Result<(), HandlerError> {
        let mut slot = self.surface.borrow_mut();
        if slot.is_none() {
            // SAFETY: the surface lives in the handler, which baseview drops before the window.
            let target =
                unsafe { wgpu::SurfaceTargetUnsafe::from_window(&self.ctx) }.map_err(boxed)?;
            let surface = unsafe { self.instance.create_surface_unsafe(target) }.map_err(boxed)?;
            let config = wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format: wgpu::TextureFormat::Bgra8Unorm,
                width: 1,
                height: 1,
                present_mode: wgpu::PresentMode::Fifo,
                alpha_mode: wgpu::CompositeAlphaMode::Auto,
                view_formats: vec![],
                desired_maximum_frame_latency: 2,
                color_space: wgpu::SurfaceColorSpace::Auto,
            };
            *slot = Some((surface, config));
        }
        let (surface, config) = slot.as_mut().expect("made above");
        config.width = size.physical.width.max(1);
        config.height = size.physical.height.max(1);
        surface.configure(&self.device, config);
        Ok(())
    }
}

impl WindowHandler for StandIn {
    fn draw(&self) -> Result<(), HandlerError> {
        if self.surface.borrow().is_none() {
            self.configure(self.ctx.size())?;
        }
        let slot = self.surface.borrow();
        let (surface, _) = slot.as_ref().expect("configured above");
        let wgpu::CurrentSurfaceTexture::Success(frame) = surface.get_current_texture() else {
            return Ok(());
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("device editor stand-in"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.85,
                        g: 0.35,
                        b: 0.1,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        self.queue.submit([encoder.finish()]);
        self.queue.present(frame);
        Ok(())
    }

    fn resized(&self, size: WindowSize) -> Result<(), HandlerError> {
        self.configure(size)?;
        self.ctx.request_redraw();
        Ok(())
    }

    fn on_event(&self, _event: Event) -> EventStatus {
        EventStatus::Ignored
    }
}

impl Editor {
    /// Opens the stand-in into a container the toolkit makes at `host`, at `size`.
    pub fn open(shell: &mut Shell, host: WidgetId, size: Size) -> Result<Self, String> {
        let gpu = shell.gpu().ok_or("no GPU")?;
        let (instance, device, queue) =
            (gpu.instance.clone(), gpu.device.clone(), gpu.queue.clone());
        let container = shell.create_native_container(host)?;
        // SAFETY: the container lives until `detach_native`, which comes after `close`.
        let parent = unsafe { WindowHandle::borrow_raw(container) };
        let settings = WindowSettings::new()
            .with_title("device editor stand-in")
            .with_size(LogicalSize::new(
                f64::from(size.w.max(1.0)),
                f64::from(size.h.max(1.0)),
            ))
            .with_parent(&parent);
        let opened = baseview::Window::create(settings, move |ctx: WindowContext| {
            Ok(StandIn {
                ctx,
                instance,
                device,
                queue,
                surface: RefCell::new(None),
            })
        })
        .and_then(|window| window.show().map(|()| window));
        match opened {
            Ok(window) => Ok(Self { window, size }),
            Err(e) => {
                shell.detach_native(host);
                Err(format!("baseview: {e:?}"))
            }
        }
    }

    /// Closes the stand-in: dropping its baseview window takes the view away.
    pub fn close(self) {}

    /// The host's size changed: baseview resizes its view and its surface.
    pub fn resize(&mut self, size: Size) {
        if size != self.size && size.w >= 1.0 && size.h >= 1.0 {
            self.size = size;
            self.window
                .resize(LogicalSize::new(f64::from(size.w), f64::from(size.h)))
                .ok();
        }
    }
}
