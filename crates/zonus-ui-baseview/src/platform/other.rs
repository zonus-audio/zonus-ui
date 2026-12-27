//! Windows and Linux: wgpu makes the surface from the window.

use std::time::Duration;

use baseview::{HandlerError, WindowContext};

use crate::gfx::boxed;

pub(crate) const EDITOR_FRAME_SPACING: Option<Duration> = None;

/// Nothing to keep: the surface owns what it needs.
pub struct Layer;

impl Layer {
    pub fn fit(&self) {}

    pub fn present_with_transaction(&self, _enabled: bool) {}
}

/// Asks for a frame. On Windows the window is also invalidated: baseview's frames come from a
/// WM_TIMER, which Windows makes only when nothing else is waiting, and a host that draws
/// continuously (Zonus's meters) always has a WM_PAINT waiting first. The editor then never drew
/// again after its first frame: no knob moved (the user, 2026-12-21). A WM_PAINT of its own takes
/// its turn among the host's.
pub fn request_redraw(ctx: &WindowContext) {
    ctx.request_redraw();
    #[cfg(target_os = "windows")]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        #[link(name = "user32")]
        unsafe extern "system" {
            fn InvalidateRect(hwnd: isize, rect: *const core::ffi::c_void, erase: i32) -> i32;
        }
        if let Ok(RawWindowHandle::Win32(h)) = ctx.window_handle().map(|h| h.as_raw()) {
            // SAFETY: the editor's own window, alive while its context is.
            unsafe { InvalidateRect(h.hwnd.get(), std::ptr::null(), 0) };
        }
    }
}

pub fn in_live_resize(_ctx: &WindowContext) -> bool {
    false
}

/// What wgpu draws into for this window.
///
/// # Safety
/// `ctx` is a live window; the target is used while it lives.
pub unsafe fn surface_target(
    ctx: &WindowContext,
) -> Result<(wgpu::SurfaceTargetUnsafe, Layer), HandlerError> {
    // SAFETY: as above.
    Ok((
        unsafe { wgpu::SurfaceTargetUnsafe::from_window(ctx) }.map_err(boxed)?,
        Layer,
    ))
}

/// Where a press or a release happened: these platforms move the cursor before every press, so the
/// last move is the place.
pub fn pointer_in_view(_ctx: &WindowContext) -> Option<(f64, f64)> {
    None
}
