//! macOS: the editor makes its own layer (see `metal_layer`) and wgpu draws into it, and a press
//! learns where it happened from AppKit.

use std::time::Duration;

use baseview::{HandlerError, WindowContext};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};
use objc2_foundation::{NSPoint, NSRect};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::metal_layer::MetalLayer;
use crate::gfx::boxed;

/// Allow display-link jitter around 30 fps. Presenting on every refresh can make the embedded
/// Metal layer flicker even when the underlying drawable pixels stay constant.
pub(crate) const EDITOR_FRAME_SPACING: Option<Duration> = Some(Duration::from_millis(32));

/// What the window keeps for its surface: the editor's own layer, when it could be made.
pub struct Layer(Option<MetalLayer>);

impl Layer {
    /// After the window's size changed: the layer is the size of its view again.
    pub fn fit(&self) {
        if let Some(layer) = &self.0 {
            layer.fit();
        }
    }

    pub fn present_with_transaction(&self, enabled: bool) {
        if let Some(layer) = &self.0 {
            layer.present_with_transaction(enabled);
        }
    }
}

/// Whether AppKit is tracking a drag on the editor's hosting window.
pub fn in_live_resize(ctx: &WindowContext) -> bool {
    let Ok(RawWindowHandle::AppKit(handle)) = ctx.window_handle().map(|h| h.as_raw()) else {
        return false;
    };
    // SAFETY: baseview's view is alive for the window's life and accessed on the main thread.
    unsafe {
        let view = &*handle.ns_view.as_ptr().cast::<AnyObject>();
        let window: Option<Retained<AnyObject>> = msg_send![view, window];
        window.is_some_and(|window| {
            let live: Bool = msg_send![&*window, inLiveResize];
            live.as_bool()
        })
    }
}

/// What wgpu draws into for this window.
///
/// # Safety
/// `ctx` is a live window, on the main thread; the target is used while it lives.
pub unsafe fn surface_target(
    ctx: &WindowContext,
) -> Result<(wgpu::SurfaceTargetUnsafe, Layer), HandlerError> {
    if let Ok(RawWindowHandle::AppKit(h)) = ctx.window_handle().map(|h| h.as_raw()) {
        // SAFETY: baseview's own view, alive for the window's life, on the main thread.
        if let Some(layer) = unsafe { MetalLayer::new(h.ns_view.as_ptr()) } {
            return Ok((
                wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer.as_ptr()),
                Layer(Some(layer)),
            ));
        }
    }
    // SAFETY: as above.
    Ok((
        unsafe { wgpu::SurfaceTargetUnsafe::from_window(ctx) }.map_err(boxed)?,
        Layer(None),
    ))
}

/// Asks baseview for a frame.
pub fn request_redraw(ctx: &WindowContext) {
    ctx.request_redraw();
}

/// AppKit's mouse button events: left, right and other, down and up.
const BUTTON_EVENTS: [usize; 6] = [1, 2, 3, 4, 25, 26];

/// Where a press or a release happened, logical pixels from the top left of the editor's view.
///
/// baseview's button events carry no position, and its view hears the cursor move only while its
/// window is the key window (its tracking area is `ActiveInKeyWindow`). In a window that is not
/// key -- a device window beside the host's main one -- no move comes before the press, and the last
/// position known is stale: the press lands somewhere else, and a knob under the cursor never
/// moves. The event AppKit is dispatching says where it is; the cursor now is the fallback.
pub fn pointer_in_view(ctx: &WindowContext) -> Option<(f64, f64)> {
    let Ok(RawWindowHandle::AppKit(h)) = ctx.window_handle().map(|h| h.as_raw()) else {
        return None;
    };
    // SAFETY: baseview's own view, alive while its window is, on the main thread (where baseview
    // delivers its events); the messages are AppKit's, with the types it declares.
    unsafe {
        let view: Retained<AnyObject> = Retained::retain(h.ns_view.as_ptr().cast::<AnyObject>())?;
        let window: Option<Retained<AnyObject>> = msg_send![&*view, window];
        let window = window?;
        let app: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
        let event: Option<Retained<AnyObject>> = msg_send![&*app, currentEvent];
        let dispatched = event.filter(|e| {
            let kind: usize = msg_send![&**e, type];
            let in_window: Option<Retained<AnyObject>> = msg_send![&**e, window];
            BUTTON_EVENTS.contains(&kind)
                && in_window.is_some_and(|w| Retained::as_ptr(&w) == Retained::as_ptr(&window))
        });
        let at: NSPoint = match dispatched {
            Some(e) => msg_send![&*e, locationInWindow],
            None => {
                let screen: NSPoint = msg_send![class!(NSEvent), mouseLocation];
                msg_send![&*window, convertPointFromScreen: screen]
            }
        };
        let none: Option<&AnyObject> = None;
        let p: NSPoint = msg_send![&*view, convertPoint: at, fromView: none];
        let flipped: Bool = msg_send![&*view, isFlipped];
        let bounds: NSRect = msg_send![&*view, bounds];
        let y = if flipped.as_bool() {
            p.y
        } else {
            bounds.size.height - p.y
        };
        Some((p.x, y))
    }
}
