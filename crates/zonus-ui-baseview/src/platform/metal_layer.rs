//! The editor's own `CAMetalLayer`, laid in its view, for wgpu to draw into.
//!
//! wgpu's `SurfaceTargetUnsafe::from_window` makes the layer through `raw-window-metal`, which
//! registers an Objective-C class by a fixed name (`RawWindowMetalLayer`) and aborts the process when
//! the class already exists. A plug-in is a library with its own copy of that crate, loaded into an
//! application that has the same class from its own copy, so the second registration is fatal. Making
//! the layer here and handing wgpu the layer itself (`CoreAnimationLayer`) never touches that class.

use std::ffi::c_void;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};
use objc2_foundation::{NSRect, NSString};

/// A `CAMetalLayer` added under a view's own layer, kept the size of the view.
pub struct MetalLayer {
    view: Retained<AnyObject>,
    layer: Retained<AnyObject>,
}

impl MetalLayer {
    /// Adds a layer to `ns_view`.
    ///
    /// # Safety
    /// `ns_view` is a live `NSView`, used on the main thread.
    pub unsafe fn new(ns_view: *mut c_void) -> Option<Self> {
        let view: Retained<AnyObject> = unsafe { Retained::retain(ns_view.cast::<AnyObject>()) }?;
        unsafe {
            let _: () = msg_send![&*view, setWantsLayer: Bool::YES];
            let host: Option<Retained<AnyObject>> = msg_send![&*view, layer];
            let host = host?;
            let layer: Retained<AnyObject> = msg_send![class!(CAMetalLayer), layer];
            let _: () = msg_send![&*host, addSublayer: &*layer];
            // Until the new drawable reaches the screen, keep the previous one at its original
            // scale. The default gravity stretches that drawable to the new bounds.
            let flipped: Bool = msg_send![&*layer, contentsAreFlipped];
            let gravity = NSString::from_str(if flipped.as_bool() {
                "bottomLeft"
            } else {
                "topLeft"
            });
            let _: () = msg_send![&*layer, setContentsGravity: &*gravity];
            let this = Self { view, layer };
            this.fit();
            Some(this)
        }
    }

    /// Present the resize frame in the same AppKit transaction as the new geometry.
    pub fn present_with_transaction(&self, enabled: bool) {
        // SAFETY: the live CAMetalLayer is accessed on the main thread.
        unsafe {
            let _: () = msg_send![&*self.layer, setPresentsWithTransaction: Bool::from(enabled)];
        }
    }

    /// The layer's frame and scale follow the view's.
    pub fn fit(&self) {
        // SAFETY: both objects are alive (held here) and the message names are AppKit's and Core
        // Animation's; called on the main thread, where baseview delivers its events.
        unsafe {
            let bounds: NSRect = msg_send![&*self.view, bounds];
            let window: Option<Retained<AnyObject>> = msg_send![&*self.view, window];
            let scale: f64 = match window {
                Some(w) => msg_send![&*w, backingScaleFactor],
                None => 1.0,
            };
            // AppKit manages the view's backing layer. Suppress implicit geometry animations
            // for our sublayer without changing the enclosing transaction's settings.
            let transaction = class!(CATransaction);
            let _: () = msg_send![transaction, begin];
            let _: () = msg_send![transaction, setDisableActions: Bool::YES];
            let _: () = msg_send![&*self.layer, setFrame: bounds];
            let _: () = msg_send![&*self.layer, setContentsScale: scale];
            let _: () = msg_send![transaction, commit];
        }
    }

    /// The layer, for `SurfaceTargetUnsafe::CoreAnimationLayer`.
    pub fn as_ptr(&self) -> *mut c_void {
        Retained::as_ptr(&self.layer).cast_mut().cast()
    }
}

impl Drop for MetalLayer {
    fn drop(&mut self) {
        // SAFETY: as in `fit`.
        unsafe {
            let _: () = msg_send![&*self.layer, removeFromSuperlayer];
        }
    }
}
