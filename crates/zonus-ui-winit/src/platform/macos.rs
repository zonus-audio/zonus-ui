//! macOS: a native child view lives in a container `NSView` of our own inside the window's content
//! view. The container takes the visible part of the host (and clips the child to it, through its
//! layer's `masksToBounds`); the child sits in it at the host's place. Moving between windows
//! moves the container.

use std::sync::Arc;

use accesskit::TreeUpdate;
use accesskit_macos::SubclassingAdapter;
use objc2::rc::Retained;
use objc2::{AllocAnyThread, MainThreadMarker, msg_send, sel};
use objc2_app_kit::NSView;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::{CALayer, CALayerContentsGravity, CATransaction};
use winit::event::WindowEvent;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;
use zonus_ui::Rect;

pub(crate) struct Attached {
    container: Retained<NSView>,
    child: Retained<NSView>,
    /// The child is a view of our own (`create_container`), which takes its host's size.
    owned: bool,
}

/// The window's content view.
fn content_view(window: &dyn Window) -> Option<&NSView> {
    let RawWindowHandle::AppKit(h) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY: winit's handle names its live content view, and we are on the main thread.
    Some(unsafe { h.ns_view.cast::<NSView>().as_ref() })
}

/// Puts the native view `child` into `window`, hidden until it is placed.
pub(crate) fn attach(window: &dyn Window, child: RawWindowHandle) -> Result<Attached, String> {
    let RawWindowHandle::AppKit(c) = child else {
        return Err("not an AppKit view".into());
    };
    let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
    let parent = content_view(window).ok_or("the window has no AppKit view")?;
    // SAFETY: the app hands us a live NSView, and we are on the main thread.
    let child: Retained<NSView> =
        unsafe { Retained::retain(c.ns_view.cast::<NSView>().as_ptr()) }.ok_or("a null view")?;
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
    let container = NSView::initWithFrame(mtm.alloc(), frame);
    container.setWantsLayer(true);
    if let Some(layer) = container.layer() {
        layer.setMasksToBounds(true);
    }
    container.setHidden(true);
    parent.addSubview(&container);
    container.addSubview(&child);
    Ok(Attached {
        container,
        child,
        owned: false,
    })
}

/// An empty view of our own put into `window` as `attach` puts the app's, for a plug-in's editor
/// to open into: a CLAP, VST3 or AU editor is given a parent view, it does not hand one over. The
/// view takes its host's size at every `place` and goes when it is detached (the editor closed
/// first: it lives inside it).
pub(crate) fn create_container(window: &dyn Window) -> Result<(Attached, RawWindowHandle), String> {
    let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
    let view = NSView::initWithFrame(mtm.alloc(), frame);
    let handle =
        winit::raw_window_handle::AppKitWindowHandle::new(std::ptr::NonNull::from(&*view).cast());
    let raw = RawWindowHandle::AppKit(handle);
    // `attach` holds its own reference; this one goes at the end of the call.
    let mut attached = attach(window, raw)?;
    attached.owned = true;
    Ok((attached, raw))
}

/// Places the container at `visible` and the child at `rect` (both in the window's top-left
/// logical coordinates), or hides it when nothing of it can be seen.
pub(crate) fn place(a: &Attached, rect: Rect, visible: Rect) {
    if visible.is_empty() {
        a.container.setHidden(true);
        return;
    }
    let Some(parent) = (unsafe { a.container.superview() }) else {
        return;
    };
    let y = if parent.isFlipped() {
        f64::from(visible.y)
    } else {
        parent.frame().size.height - f64::from(visible.bottom())
    };
    let frame = NSRect::new(
        NSPoint::new(f64::from(visible.x), y),
        NSSize::new(f64::from(visible.w), f64::from(visible.h)),
    );
    a.container.setFrame(frame);
    // The container is not flipped: the child's origin is its bottom left.
    let origin = NSPoint::new(
        f64::from(rect.x - visible.x),
        f64::from(visible.bottom() - rect.bottom()),
    );
    a.child.setFrameOrigin(origin);
    if a.owned {
        a.child
            .setFrameSize(NSSize::new(f64::from(rect.w), f64::from(rect.h)));
    }
    a.container.setHidden(false);
}

/// Moves the native view into `window`.
pub(crate) fn move_to(a: &Attached, window: &dyn Window) {
    if let Some(parent) = content_view(window) {
        parent.addSubview(&a.container);
    }
}

/// Takes the native view out; it stays the app's.
pub(crate) fn detach(a: Attached) {
    a.child.removeFromSuperview();
    a.container.removeFromSuperview();
}

/// The child's frame as AppKit has it, in the window's top-left logical coordinates: for traces.
pub(crate) fn frame(a: &Attached) -> Option<Rect> {
    let parent = unsafe { a.container.superview() }?;
    let c = a.container.frame();
    let f = a.child.frame();
    let top = if parent.isFlipped() {
        c.origin.y
    } else {
        parent.frame().size.height - c.origin.y - c.size.height
    };
    let x = c.origin.x + f.origin.x;
    let y = top + (c.size.height - f.origin.y - f.size.height);
    Some(Rect::new(
        x as f32,
        y as f32,
        f.size.width as f32,
        f.size.height as f32,
    ))
}

/// A new window, kept from view until its first frame. macOS hands out no drawable for a hidden
/// window, nor for one just ordered in (it reports it occluded until the window server has placed
/// it), so it is shown fully transparent; `reveal` makes it opaque after the first present.
pub(crate) fn prepare_hidden(window: &dyn Window) {
    set_opacity(window, 0.0);
    window.set_visible(true);
}

pub(crate) fn reveal(window: &dyn Window) {
    set_opacity(window, 1.0);
}

/// The window's drawing anchored at its top left: while the user drags an edge, AppKit shows the
/// last frame until the next arrives, and with the layers' default gravity (`resize`) it stretched
/// it to the new size, the toolkit's header growing over the window (lane G's device window,
/// whose frames lag while its editor lays out). Set on the content view's layer and its
/// sublayers, the surface's among them.
pub(crate) fn anchor_drawing_top_left(window: &dyn Window) {
    if let Some(layer) = content_view(window).and_then(|v| v.layer()) {
        anchor_layers_top_left(&layer);
    }
}

fn anchor_layers_top_left(layer: &CALayer) {
    layer.setContentsGravity(visual_top_left(layer));
    // SAFETY: the view's own layer tree, on the main thread.
    if let Some(subs) = unsafe { layer.sublayers() } {
        for sub in subs.iter() {
            sub.setContentsGravity(visual_top_left(&sub));
        }
    }
}

/// The gravity that keeps a layer's contents at the top left of the screen. winit's view is
/// flipped, so its layer tree is: there "top" is the bottom of the screen (v0.25.0 used
/// `kCAGravityTopLeft` and anchored the last frame at the bottom, the header jumping while the
/// user dragged an edge; an image smaller than its layer shows where each gravity puts it).
fn visual_top_left(layer: &CALayer) -> &'static CALayerContentsGravity {
    // SAFETY: constants AppKit defines.
    unsafe {
        if layer.contentsAreFlipped() {
            objc2_quartz_core::kCAGravityBottomLeft
        } else {
            objc2_quartz_core::kCAGravityTopLeft
        }
    }
}

/// Brings `window` to the front with the keyboard, the app active, out of the Dock if it was
/// minimised (`makeKeyAndOrderFront` restores it; winit's `focus_window` skips a minimised
/// window). Whether it could.
pub(crate) fn raise(window: &dyn Window) -> bool {
    let (Some(w), Some(mtm)) = (
        content_view(window).and_then(|v| v.window()),
        MainThreadMarker::new(),
    ) else {
        return false;
    };
    // `activate` is macOS 14's; the older call works on every version the toolkit runs on.
    #[allow(deprecated)]
    objc2_app_kit::NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    w.makeKeyAndOrderFront(None);
    true
}

/// The work area (less the menu bar and the Dock) of the screen `window` is on, in logical points
/// from the top left of the first screen, as `monitors` gives them: the room popups may take
/// beyond the window (`Ui::set_popup_room`), on windows of their own.
pub(crate) fn work_area_of(window: &dyn Window) -> Option<Rect> {
    let mtm = MainThreadMarker::new()?;
    let screen = content_view(window)?.window()?.screen()?;
    let first = objc2_app_kit::NSScreen::screens(mtm).firstObject()?;
    let top = first.frame().size.height;
    let r = screen.visibleFrame();
    Some(Rect::new(
        r.origin.x as f32,
        (top - r.origin.y - r.size.height) as f32,
        r.size.width as f32,
        r.size.height as f32,
    ))
}

/// Whether the user is dragging the window's edge.
pub(crate) fn in_live_resize(window: &dyn Window) -> bool {
    content_view(window).is_some_and(|v| v.inLiveResize())
}

/// The surface's frames presented in Core Animation's transaction (`presentsWithTransaction`)
/// rather than on their own: while the user drags an edge, a frame drawn at once for the new size
/// then reaches the screen together with the window's new frame and its edge, not after them.
/// wgpu reads the flag at each frame it hands out.
pub(crate) fn present_with_transaction(window: &dyn Window, on: bool) {
    let Some(layer) = content_view(window).and_then(|v| v.layer()) else {
        return;
    };
    let set = |l: &CALayer| {
        // SAFETY: a selector asked for before it is sent; CAMetalLayer's flag, on the main thread.
        unsafe {
            let responds: bool =
                msg_send![l, respondsToSelector: sel!(setPresentsWithTransaction:)];
            if responds {
                let _: () = msg_send![l, setPresentsWithTransaction: on];
            }
        }
    };
    set(&layer);
    // SAFETY: the view's own layer tree, on the main thread.
    if let Some(subs) = unsafe { layer.sublayers() } {
        for sub in subs.iter() {
            set(&sub);
        }
    }
}

/// A popup window's new frame and what is drawn for it, in one Core Animation transaction: on the
/// screen together at `end`. A submenu reaching above its menu moved the popup window's top at
/// once and the menu, still the last frame, jumped with it until the next one (the user,
/// 2026-12-21).
pub(crate) struct FrameStep(Arc<dyn Window>);

impl FrameStep {
    pub(crate) fn begin(popup: &Arc<dyn Window>) -> Self {
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        present_with_transaction(&**popup, true);
        Self(popup.clone())
    }

    pub(crate) fn end(self) {
        CATransaction::commit();
        // Now, not when the loop's own transaction ends: the drawable is held until then.
        CATransaction::flush();
        present_with_transaction(&*self.0, false);
    }
}

/// A window without the platform's frame (a floating dock): the system's shadow, its corners
/// rounded by `radius` and a 1 px `edge` round it, both on the content view's layer, which clips the
/// window's drawing to them; the shadow follows the rounded shape.
pub(crate) fn frameless_chrome(window: &dyn Window, radius: f32, edge: zonus_ui::Colour) {
    let Some(view) = content_view(window) else {
        return;
    };
    view.setWantsLayer(true);
    if let Some(layer) = view.layer() {
        let ch = |v: u8| f64::from(v) / 255.0;
        let colour = objc2_core_graphics::CGColor::new_srgb(
            ch(edge.r()),
            ch(edge.g()),
            ch(edge.b()),
            ch(edge.alpha()),
        );
        layer.setCornerRadius(f64::from(radius));
        layer.setMasksToBounds(true);
        layer.setBorderWidth(1.0);
        layer.setBorderColor(Some(&colour));
    }
    if let Some(w) = view.window() {
        w.setHasShadow(true);
        w.invalidateShadow();
    }
}

/// Popup windows are made shown here (`windows.rs`).
pub(crate) const CLOAKS_NEW_POPUP_WINDOWS: bool = false;

/// Popup windows are never cloaked here (`windows.rs`).
pub(crate) fn cloak_popup_window(_popup: &dyn Window, _cloak: bool) {}

/// A popup window is activated here as the platform does it (`windows.rs`).
pub(crate) fn never_activate(_popup: &dyn Window) {}

/// "Always on top" stays within the app here (`windows.rs`).
pub(crate) const PINNED_ONLY_WHILE_ACTIVE: bool = false;

/// Nothing to do here (`windows.rs`).
pub(crate) fn keep_above_other_apps(_window: &dyn Window, _on: bool) {}

/// A frameless window keeps its styles here: they move no drawable (`windows.rs`).
pub(crate) fn drop_frame_styles(_window: &dyn Window) -> bool {
    false
}

/// Places and sizes the window, in physical screen pixels (`frame::Resizing`, which only a
/// window without the platform's frame styles uses).
pub(crate) fn set_frame(window: &dyn Window, x: i32, y: i32, w: i32, h: i32) {
    window.set_outer_position(winit::dpi::PhysicalPosition::new(x, y).into());
    let _ = window.request_surface_size(winit::dpi::PhysicalSize::new(w as u32, h as u32).into());
}

/// Where a window's surface starts on the screen, in physical pixels.
pub(crate) fn surface_origin(window: &dyn Window) -> Option<(i32, i32)> {
    let outer = window.outer_position().ok()?;
    let inner = window.surface_position();
    Some((outer.x + inner.x, outer.y + inner.y))
}

/// winit's window level holds for a window still hidden here (`x11.rs`).
pub(crate) fn keep_above_once_shown(_window: &dyn Window) {}

/// winit makes popup windows here (`x11.rs`).
pub(crate) fn popup_attributes(
    attrs: winit::window::WindowAttributes,
    _owner: &dyn Window,
    _at: (f64, f64),
) -> Option<winit::window::WindowAttributes> {
    Some(attrs)
}

/// Physical pixels per logical one in a popup window.
pub(crate) fn popup_scale(popup: &dyn Window, _owner: &dyn Window) -> f64 {
    popup.scale_factor()
}

/// Popup windows are transparent here (`x11.rs`).
pub(crate) fn shape_popup_window(_popup: &dyn Window, _opaque: bool, _boxes: &[Rect]) {}

/// A popup window's level: winit's own here.
pub(crate) const POPUP_LEVEL: winit::window::WindowLevel = winit::window::WindowLevel::Normal;

/// The menus and dialogs a window draws go on a window of their own where another of the app's
/// windows covers them (`popups.rs`): drawn in their window, they were under a pinned one.
pub(crate) const POPUPS_ABOVE_APP_WINDOWS: bool = true;

/// A menu gets its own window while it is still clear of the window in front of its own, so that a
/// submenu opening under that one finds it there (`Runtime::popups_leave_window`).
pub(crate) const POPUP_WINDOWS_AHEAD: bool = true;

/// Whether `key`'s window leaves its popups out until their own window has presented, wherever
/// they are. A dialog's only: drawn in both for a frame, its scrim dimmed the window twice, a
/// flash as it opened. A menu no window covers stays drawn in its window until then, or there
/// would be none at all for ~50 ms (a new window is occluded until the window server has placed
/// it); a covered one is left out everywhere (`redraw`).
pub(crate) fn leaves_out_new_popups(ui: &zonus_ui::Ui, key: zonus_ui::WindowKey) -> bool {
    super::modal_owner(ui) == Some(key)
}

/// Whether `other` is on the screen, on this Space, in front of `window`.
pub(crate) fn in_front_of(other: &dyn Window, window: &dyn Window) -> bool {
    let number = |w| Some(content_view(w)?.window()?.windowNumber());
    let (Some(mtm), Some(other), Some(window)) =
        (MainThreadMarker::new(), number(other), number(window))
    else {
        return false;
    };
    // The app's visible windows on this Space, front to back.
    let none = objc2_app_kit::NSWindowNumberListOptions::empty();
    let Some(order) = objc2_app_kit::NSWindow::windowNumbersWithOptions(none, mtm) else {
        return false;
    };
    order
        .iter()
        .map(|n| n.integerValue())
        .find(|&n| n == other || n == window)
        == Some(other)
}

/// What a window's screen coordinates are divided by to compare them with another window's:
/// winit scales each window's points by its own display's factor here.
pub(crate) fn screen_unit(window: &dyn Window) -> f64 {
    window.scale_factor()
}

/// Puts a popup window (`popups.rs`) at `at` with `size`, in logical points from the top left of
/// `owner`'s content, by its frame on the screen: winit's own placement of a popup came out
/// hundreds of points off with a second display above the first. Whether it was placed.
pub(crate) fn place_popup_window(
    popup: &dyn Window,
    owner: &dyn Window,
    at: (f64, f64),
    size: (f64, f64),
) -> bool {
    let (Some(p), Some(o)) = (
        content_view(popup).and_then(|v| v.window()),
        content_view(owner).and_then(|v| v.window()),
    ) else {
        return false;
    };
    let content = o.contentRectForFrameRect(o.frame());
    // AppKit's y grows upwards from the bottom of the content.
    let top = content.origin.y + content.size.height;
    let frame = NSRect::new(
        NSPoint::new(content.origin.x + at.0, top - at.1 - size.1),
        NSSize::new(size.0, size.1),
    );
    p.setFrame_display(frame, true);
    // The toolkit draws a popup's shadow itself; the system's, of the window's shape, would
    // double it as a dark ring.
    p.setHasShadow(false);
    // At the level of the system's menus: a child window keeps the level it was made with, and
    // below a pinned (floating) window it was hidden behind it (lane G's device window).
    p.setLevel(objc2_app_kit::NSPopUpMenuWindowLevel);
    true
}

/// A layer of the screen overlay (`overlay.rs`): above the menu bar and every floating window,
/// on every Space and beside a full-screen app, out of ⌘-` and the Window menu, without a shadow,
/// and the pointer goes through it.
pub(crate) fn make_overlay(window: &dyn Window) {
    use objc2_app_kit::NSWindowCollectionBehavior as B;
    let Some(w) = content_view(window).and_then(|v| v.window()) else {
        return;
    };
    w.setLevel(objc2_app_kit::NSStatusWindowLevel);
    w.setHasShadow(false);
    w.setIgnoresMouseEvents(true);
    w.setExcludedFromWindowsMenu(true);
    w.setHidesOnDeactivate(false);
    w.setCollectionBehavior(
        B::CanJoinAllSpaces | B::Stationary | B::IgnoresCycle | B::FullScreenAuxiliary,
    );
}

/// A layer shown without being made key: `orderFrontRegardless`, where winit's `set_visible`
/// would make it key and take the keyboard from the window being dragged in. Transparent until its
/// first frame, as `prepare_hidden`; `reveal` shows it.
pub(crate) fn prepare_overlay(window: &dyn Window) {
    set_opacity(window, 0.0);
    if let Some(w) = content_view(window).and_then(|v| v.window()) {
        w.orderFrontRegardless();
    }
}

/// A transparent new window reports itself occluded until `Occluded(false)`, which draws it.
pub(crate) const SHOW_WHEN_OCCLUDED: bool = false;

/// `NSWindow.alphaValue`.
fn set_opacity(window: &dyn Window, opacity: f64) {
    if let Some(w) = content_view(window).and_then(|v| v.window()) {
        w.setAlphaValue(opacity);
    }
}

// --- AccessKit (`access.rs`) -------------------------------------------------------------------

pub(crate) struct AccessInner(SubclassingAdapter);

impl AccessInner {
    pub(crate) fn new(
        window: &dyn Window,
        activation: crate::access::Post,
        action: crate::access::Post,
        _deactivation: crate::access::Post,
    ) -> Self {
        let view = match window.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::AppKit(h)) => h.ns_view.as_ptr(),
            _ => unreachable!("a macOS window has an AppKit view"),
        };
        // SAFETY: the view is the window's live content view, and we are on the main thread.
        Self(unsafe { SubclassingAdapter::new(view, activation, action) })
    }

    pub(crate) fn update_if_active(&mut self, updater: impl FnOnce() -> TreeUpdate) {
        if let Some(events) = self.0.update_if_active(updater) {
            events.raise();
        }
    }

    pub(crate) fn process_event(&mut self, _: &dyn Window, event: &WindowEvent) {
        if let WindowEvent::Focused(focused) = event
            && let Some(events) = self.0.update_view_focus_state(*focused)
        {
            events.raise();
        }
    }
}

/// AppKit resizes a borderless window from its edges itself (winit opens it resizable).
pub(crate) const OWN_FRAMELESS_EDGES: bool = false;

/// The monitors from AppKit, which knows each one's work area (`visibleFrame`: less the menu bar
/// and the Dock). AppKit's screen coordinates start at the first screen's bottom left and grow
/// upwards; the toolkit's start at its top left and grow downwards.
pub(crate) fn monitors(_: &dyn winit::event_loop::ActiveEventLoop) -> Vec<zonus_ui::Monitor> {
    let Some(mtm) = MainThreadMarker::new() else {
        return Vec::new();
    };
    let screens = objc2_app_kit::NSScreen::screens(mtm);
    let Some(first) = screens.firstObject() else {
        return Vec::new();
    };
    let top = first.frame().size.height;
    let flip = |r: NSRect| {
        Rect::new(
            r.origin.x as f32,
            (top - r.origin.y - r.size.height) as f32,
            r.size.width as f32,
            r.size.height as f32,
        )
    };
    screens
        .iter()
        .map(|s| zonus_ui::Monitor {
            rect: flip(s.frame()),
            work_area: flip(s.visibleFrame()),
            scale: s.backingScaleFactor() as f32,
        })
        .collect()
}

/// macOS has no window icons: the app's icon is the Dock's, set once for the app.
pub(crate) struct WindowIcons;

/// Shows `icon` in the Dock (and the app switcher) while the app runs.
pub(crate) fn app_icon(icon: &zonus_ui::Vector) -> WindowIcons {
    let Some(mtm) = MainThreadMarker::new() else {
        return WindowIcons;
    };
    let data = objc2_foundation::NSData::with_bytes(&zonus_ui::macos_app_icon_png(icon, 1024));
    if let Some(image) =
        objc2_app_kit::NSImage::initWithData(objc2_app_kit::NSImage::alloc(), &data)
    {
        // SAFETY: a decoded image, on the main thread.
        unsafe {
            objc2_app_kit::NSApplication::sharedApplication(mtm)
                .setApplicationIconImage(Some(&image));
        }
    }
    WindowIcons
}

pub(crate) fn set_window_icons(_: &dyn Window, _: &WindowIcons) {}

/// Shows `t` in Finder: a folder opened in a viewer of its own, a file selected in its folder.
pub(crate) fn show_in_file_manager(t: &crate::reveal::Target) -> Result<(), String> {
    let path = objc2_foundation::NSString::from_str(&t.path.to_string_lossy());
    let workspace = objc2_app_kit::NSWorkspace::sharedWorkspace();
    let shown = if t.folder {
        workspace.selectFile_inFileViewerRootedAtPath(None, &path)
    } else {
        workspace
            .selectFile_inFileViewerRootedAtPath(Some(&path), &objc2_foundation::NSString::new())
    };
    if shown {
        Ok(())
    } else {
        Err(format!("Finder did not show {}", t.path.display()))
    }
}

/// A file or a folder from one `NSOpenPanel` (`Shell::pick_file_or_folder`).
pub(crate) fn pick_file_or_folder(dialog: rfd::FileDialog) -> Option<std::path::PathBuf> {
    dialog.pick_file_or_folder()
}

#[cfg(test)]
mod tests {
    use objc2_quartz_core::{CALayer, kCAGravityBottomLeft, kCAGravityTopLeft};

    use super::anchor_layers_top_left;

    /// Finder really opens: run by hand (`cargo test -p zonus-ui-winit -- --ignored reveal`) and
    /// read Finder's windows; the script cannot look at Finder.
    #[test]
    #[ignore = "opens Finder windows"]
    fn reveal_opens_finder_on_a_file_and_on_a_folder() {
        let dir = std::env::temp_dir().join("zonus-reveal-finder");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("dark theme.json");
        std::fs::write(&file, "{}").unwrap();
        for path in [&file, &dir] {
            let t = crate::reveal::target(path).unwrap();
            assert_eq!(super::show_in_file_manager(&t), Ok(()), "{path:?}");
        }
    }

    /// winit's view is flipped: the surface's layer under it keeps its last frame at the top left
    /// of the screen only with `bottomLeft` (lane G saw the header jump with v0.25.0's `topLeft`).
    #[test]
    fn the_last_frame_stays_at_the_top_left_of_the_screen() {
        for (flipped, want) in [
            (true, unsafe { kCAGravityBottomLeft }),
            (false, unsafe { kCAGravityTopLeft }),
        ] {
            let root = CALayer::new();
            root.setGeometryFlipped(flipped);
            let surface = CALayer::new();
            root.addSublayer(&surface);
            anchor_layers_top_left(&root);
            assert_eq!(
                &*surface.contentsGravity(),
                want,
                "under a layer flipped {flipped}"
            );
        }
    }
}

/// A child view covers native plug-in editors as well as the GPU content. It follows
/// its parent through moves and resizes, leaving the space between windows untouched.
struct Scrim(Retained<NSView>);

impl Drop for Scrim {
    fn drop(&mut self) {
        self.0.removeFromSuperview();
    }
}

#[derive(Default)]
pub(crate) struct Modal {
    views: std::collections::HashMap<winit::window::WindowId, Scrim>,
    panel: Option<winit::window::WindowId>,
}

impl Modal {
    /// A dialog floats above every window of the app.
    pub(crate) fn place(
        &self,
        _wins: &std::collections::HashMap<winit::window::WindowId, crate::runner::Win>,
    ) -> super::DialogPlace {
        super::DialogPlace::Own
    }

    /// When to look again at what no event tells (`x11_modal.rs`).
    pub(crate) fn look_again(&self) -> Option<std::time::Duration> {
        None
    }

    pub(crate) fn sync(
        &mut self,
        ui: &mut zonus_ui::Ui,
        wins: &std::collections::HashMap<winit::window::WindowId, crate::runner::Win>,
    ) {
        use objc2_app_kit::{NSAutoresizingMaskOptions as Mask, NSPopUpMenuWindowLevel};
        let dialog = ui.active_dialog();
        let panel =
            dialog.and_then(|(key, _)| wins.values().find(|w| w.key == key)?.popups.as_ref());
        let next = panel.map(|p| p.window.id());
        // Placement resets the menu level whenever the surface changes size.
        if self.panel != next
            && let Some((owner, _)) = dialog
            && let Some(win) = wins.values().find(|win| win.key == owner)
            && let Some(window) = content_view(&*win.window).and_then(|v| v.window())
        {
            window.makeKeyWindow();
        }
        if self.panel != next || next.is_some() {
            for popup in wins.values().filter_map(|w| w.popups.as_ref()) {
                let id = Some(popup.window.id());
                if (id == self.panel || id == next)
                    && let Some(w) = content_view(&*popup.window).and_then(|v| v.window())
                {
                    let level = NSPopUpMenuWindowLevel + isize::from(id == next);
                    if w.level() != level {
                        w.setLevel(level);
                    }
                }
            }
            self.panel = next;
        }
        let Some((owner, id)) = dialog else {
            self.views.clear();
            return;
        };
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let tint = ui
            .theme()
            .colour(zonus_ui::tokens::DIALOG_SCRIM, Default::default());
        let ch = |v: u8| f64::from(v) / 255.0;
        let mut live = std::collections::HashSet::new();
        for win in wins.values().filter(|w| !w.overlay) {
            // The owner too as soon as the dialog has a window of its own, which its own leaves it
            // to (`leaves_out_new_popups`); without one it draws the dialog and its scrim itself.
            if win.key == owner && panel.is_none() {
                continue;
            }
            let windows = std::iter::once(&*win.window).chain(
                win.popups
                    .iter()
                    .filter(|_| win.key != owner)
                    .map(|p| &*p.window),
            );
            for window in windows {
                let Some(parent) = content_view(window) else {
                    continue;
                };
                live.insert(window.id());
                self.views.entry(window.id()).or_insert_with(|| {
                    let view = NSView::initWithFrame(mtm.alloc(), parent.bounds());
                    view.setAutoresizingMask(Mask::ViewWidthSizable | Mask::ViewHeightSizable);
                    view.setWantsLayer(true);
                    if let Some(layer) = view.layer() {
                        let color = objc2_core_graphics::CGColor::new_srgb(
                            ch(tint.r()),
                            ch(tint.g()),
                            ch(tint.b()),
                            ch(tint.alpha()),
                        );
                        layer.setBackgroundColor(Some(&color));
                    }
                    parent.addSubview(&view);
                    Scrim(view)
                });
            }
        }
        self.views.retain(|key, _| live.contains(key));
        ui.set_native_scrim(
            id,
            wins.iter()
                .any(|(key, w)| w.key == owner && live.contains(key)),
        );
    }
}
