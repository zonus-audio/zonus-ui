//! What differs by platform: how a host's parent view becomes a [`Parent`](crate::Parent), what
//! wgpu draws into, and where a press happened. `target_os` appears only in this module (the toolkit's cross-platform rule).

use raw_window_handle::RawWindowHandle;

use crate::Parent;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod metal_layer;
#[cfg(target_os = "macos")]
pub(crate) use macos::EDITOR_FRAME_SPACING;
#[cfg(target_os = "macos")]
pub use macos::{Layer, in_live_resize, pointer_in_view, request_redraw, surface_target};

#[cfg(not(target_os = "macos"))]
mod other;
#[cfg(not(target_os = "macos"))]
pub(crate) use other::EDITOR_FRAME_SPACING;
#[cfg(not(target_os = "macos"))]
pub use other::{Layer, in_live_resize, pointer_in_view, request_redraw, surface_target};

impl Parent {
    /// # Safety
    /// `view` is a live `NSView` that outlives the editor.
    #[cfg(target_os = "macos")]
    pub unsafe fn from_ns_view(view: *mut std::ffi::c_void) -> Option<Parent> {
        let view = std::ptr::NonNull::new(view)?;
        Some(Parent(RawWindowHandle::AppKit(
            raw_window_handle::AppKitWindowHandle::new(view),
        )))
    }

    /// # Safety
    /// `hwnd` is a live window that outlives the editor.
    #[cfg(target_os = "windows")]
    pub unsafe fn from_hwnd(hwnd: *mut std::ffi::c_void) -> Option<Parent> {
        let hwnd = std::num::NonZeroIsize::new(hwnd as isize)?;
        Some(Parent(RawWindowHandle::Win32(
            raw_window_handle::Win32WindowHandle::new(hwnd),
        )))
    }

    /// # Safety
    /// `window` is a live X11 window that outlives the editor.
    #[cfg(all(unix, not(target_os = "macos")))]
    pub unsafe fn from_x11(window: u64) -> Parent {
        Parent(RawWindowHandle::Xlib(
            raw_window_handle::XlibWindowHandle::new(window),
        ))
    }
}
