//! Drawing a window's frame (`Runtime::redraw`), apart from the event loop in `runner.rs`.

use std::time::Instant;

use winit::window::WindowId;
use zonus_ui::{Ui, WindowKey};

use crate::FrameEvent;
use crate::runner::{Runtime, show};

impl Runtime {
    /// Draws a window, telling `on_frame` when the frame's work begins (the drawable in hand),
    /// when it ends (submitted) and when it is presented.
    pub(crate) fn redraw(
        &mut self,
        ui: &mut Ui,
        id: WindowId,
        on_frame: &mut dyn FnMut(WindowKey, FrameEvent),
    ) {
        let (Some(win), Some(gpu), Some(_)) = (
            self.wins.get_mut(&id),
            self.gpu.as_ref(),
            self.pipeline.as_ref(),
        ) else {
            return;
        };
        win.redraw_pending = false;
        let live = crate::platform::in_live_resize(&*win.window);
        if live != win.in_transaction {
            crate::platform::present_with_transaction(&*win.window, live);
            win.in_transaction = live;
        }
        // One frame per step of a live resize, and only the step's own: a frame presented in Core
        // Animation's transaction keeps its drawable until the transaction commits, after this
        // step returns to AppKit, so a second frame waited 1 s for one (lane G's trace). A frame
        // asked for by anything else -- a meter, a timer, or the frame the press on the edge
        // started -- is presented in a transaction no step commits, and the step's frame then
        // waited that 1 s instead (the person's report: the window resized late or not at all).
        // It is owed: drawn on the next step (`SurfaceResized`) or once the resize ends
        // (`about_to_wait`).
        if live && !win.step_owed {
            win.redraw_pending = true;
            win.held_in_resize = true;
            if self.trace {
                eprintln!(
                    "zonus-ui frame {:?}: held until the next step of the live resize",
                    win.key
                );
            }
            return;
        }
        let asked = Instant::now();
        let texture = win.surface.get_current_texture();
        let acquire = asked.elapsed();
        if self.trace
            && !matches!(
                texture,
                wgpu::CurrentSurfaceTexture::Success(_)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(_)
            )
        {
            eprintln!(
                "zonus-ui frame {:?}: no drawable after {} us, live resize {live}: {texture:?}",
                win.key,
                acquire.as_micros()
            );
        }
        let frame = match texture {
            wgpu::CurrentSurfaceTexture::Success(f)
            | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                win.surface.configure(&gpu.device, &win.config);
                win.window.request_redraw();
                win.redraw_pending = true;
                return;
            }
            // Drawn again on `Occluded(false)`.
            wgpu::CurrentSurfaceTexture::Occluded => {
                win.occluded = true;
                // A platform that will not draw into a hidden window must not keep it hidden; one
                // whose new window is already shown (transparent) draws it on `Occluded(false)`.
                if crate::platform::SHOW_WHEN_OCCLUDED {
                    show(win);
                }
                return;
            }
            _ => {
                win.window.request_redraw();
                win.redraw_pending = true;
                return;
            }
        };
        if win.frameless && !win.overlay {
            let t = ui.window_theme(win.key);
            let s = zonus_ui::WidgetState::default();
            let chrome = (
                t.metric(zonus_ui::tokens::FRAMELESS_RADIUS, s),
                t.colour(zonus_ui::tokens::FRAMELESS_EDGE, s),
            );
            if win.chrome != Some(chrome) {
                crate::platform::frameless_chrome(&*win.window, chrome.0, chrome.1);
                win.chrome = Some(chrome);
            }
        }
        // The frame starts once the drawable is in hand: waiting for vsync is not frame work.
        let started = Instant::now();
        on_frame(win.key, FrameEvent::Began);
        let report = ui.frame(win.key, started);
        // Popups on a window of their own, or about to be (`sync_popup_windows`, after this frame),
        // are left out of this one once that window shows them, or from the start where another
        // window covers them (drawn here first, a menu showed under a pinned window and then
        // jumped above it: the user, 2026-12-21) or the platform says so
        // (`platform::leaves_out_new_popups`). Drawn here all the same where that window could
        // not be made: a modal dialog must not block the app unseen.
        let key = win.key;
        let (made, shown) = (
            win.popups.is_some(),
            win.popups.as_ref().is_some_and(|h| h.shown),
        );
        let failed = win.popups_failed;
        let elsewhere = made || (!failed && self.popups_leave_window(ui, id, key).is_some());
        let left_out = elsewhere
            && (shown
                || crate::platform::leaves_out_new_popups(ui, key)
                || ui
                    .popup_bounds(key)
                    .is_some_and(|b| self.covered_by_another(ui, id, &b)));
        if self.trace && elsewhere && !left_out {
            eprintln!("zonus-ui popups of {key:?} still drawn in their window");
        }
        let (Some(win), Some(gpu), Some(pipeline)) = (
            self.wins.get_mut(&id),
            self.gpu.as_ref(),
            self.pipeline.as_ref(),
        ) else {
            return;
        };
        win.renderer.set_part(match ui.popup_layer(key) {
            Some(layer) if left_out => zonus_ui_wgpu::Part::Without(layer),
            _ => zonus_ui_wgpu::Part::Whole,
        });
        win.renderer
            .sync(&gpu.device, &gpu.queue, ui, win.key, &report);
        let size = ui.window_size(win.key).unwrap_or_default();
        let scale = ui.scale(win.key).unwrap_or(1.0);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        win.renderer.upload(
            &gpu.device,
            &gpu.queue,
            &mut encoder,
            [size.w, size.h],
            scale,
        );
        let target = [win.config.width, win.config.height];
        win.renderer
            .prepare_surfaces(gpu, &mut self.surfaces, self.format, target, scale);
        let view = frame.texture.create_view(&Default::default());
        if win.overlay {
            win.renderer
                .encode_transparent(pipeline, &mut encoder, &view, &self.surfaces);
        } else {
            win.renderer.encode(
                pipeline,
                &mut encoder,
                &view,
                ui.window_theme(win.key).window_background(),
                &self.surfaces,
            );
        }
        gpu.queue.submit([encoder.finish()]);
        on_frame(win.key, FrameEvent::Ended);
        win.window.pre_present_notify();
        gpu.queue.present(frame);
        win.step_owed = false;
        show(win);
        if let Some(host) = &mut win.popups {
            // Its new place and the frame for it reach the screen together.
            let step = (host.shown && host.moves(ui, win.key))
                .then(|| crate::platform::FrameStep::begin(&host.window));
            host.follow(&*win.window, ui, win.key, gpu);
            let presented = crate::popups::draw(
                host,
                gpu,
                pipeline,
                &mut self.surfaces,
                self.format,
                crate::popups::Frame {
                    ui,
                    key: win.key,
                    report: &report,
                    trace: self.trace,
                },
            );
            if let Some(step) = step {
                step.end();
            }
            // Its first frame is on the screen: the window leaves the popups to it from now on.
            if presented && !host.shown {
                host.shown = true;
                crate::platform::cloak_popup_window(&*host.window, false);
                win.window.request_redraw();
            }
        }
        on_frame(win.key, FrameEvent::Presented);
        if self.trace {
            eprintln!(
                "zonus-ui frame {:?}: damage {} rects, repainted {}, moved {}, rebuilt {}, uploaded {} B, {} us, drawable after {} us{}",
                win.key,
                report.damage.len(),
                report.repainted.len(),
                report.moved.len(),
                win.renderer.last_sync_rebuilt,
                win.renderer.shapes().last_upload_bytes,
                started.elapsed().as_micros(),
                acquire.as_micros(),
                if live { ", live resize" } else { "" }
            );
        }
    }
}
