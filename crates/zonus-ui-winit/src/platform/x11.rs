//! X11 (Linux and the BSDs; on a Wayland session through XWayland, `runner::run`): a native child
//! view lives in a container window of our own, a child of the app's window. The container takes
//! the visible part of the host (X11 clips a child window to its parent); the child sits in it at
//! the host's place. Moving between windows reparents the container. The requests go over a
//! connection of our own: window ids are the server's, whichever client made them.

use std::cell::Cell;
use std::sync::OnceLock;

use accesskit::TreeUpdate;
use winit::event::WindowEvent;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle, XlibWindowHandle};
use winit::window::Window;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ConfigureWindowAux, ConnectionExt as _, CreateWindowAux, PropMode, StackMode,
    WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use zonus_ui::Rect;

/// Our connection to the display the app's windows are on, and its screen's default depth, visual
/// and colormap; None where there is none.
pub(super) struct Conn {
    pub(super) c: RustConnection,
    pub(super) screen: usize,
    pub(super) root: u32,
    depth: u8,
    visual: u32,
    colormap: u32,
}

pub(super) fn conn() -> Option<&'static Conn> {
    static CONN: OnceLock<Option<Conn>> = OnceLock::new();
    CONN.get_or_init(|| {
        let (c, screen) = x11rb::connect(None).ok()?;
        let s = c.setup().roots.get(screen)?;
        let (root, depth, visual, colormap) =
            (s.root, s.root_depth, s.root_visual, s.default_colormap);
        Some(Conn {
            c,
            screen,
            root,
            depth,
            visual,
            colormap,
        })
    })
    .as_ref()
}

/// Xlib's error handler is the process's, and winit's keeps the last error to fail its own next
/// call with (an `XMapRaised` panicked on a plug-in's `GLXBadContext`). The errors of every other
/// display -- a plug-in editor's own connection -- are taken as handled here, so winit never sees
/// them. Once, with the app's display.
fn isolate_foreign_errors(window: &dyn Window) {
    use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
    static ONCE: OnceLock<()> = OnceLock::new();
    let Some(ours) = window.display_handle().ok().and_then(|h| match h.as_raw() {
        RawDisplayHandle::Xlib(x) => x.display.map(|d| d.as_ptr() as usize),
        _ => None,
    }) else {
        return;
    };
    ONCE.get_or_init(|| {
        winit::platform::x11::register_xlib_error_hook(Box::new(move |display, _event| {
            let foreign = display as usize != ours;
            if foreign {
                eprintln!("zonus-ui: an X11 error on a plug-in's own display, ignored");
            }
            foreign
        }));
    });
}

/// The X11 window of a handle (winit's, or a view the app hands over).
fn xid(handle: RawWindowHandle) -> Option<u32> {
    match handle {
        RawWindowHandle::Xlib(h) => u32::try_from(h.window).ok(),
        RawWindowHandle::Xcb(h) => Some(h.window.get()),
        _ => None,
    }
}

pub(super) fn window_xid(window: &dyn Window) -> Option<u32> {
    xid(window.window_handle().ok()?.as_raw())
}

pub(crate) struct Attached {
    container: u32,
    child: u32,
    /// The child is a window of our own (`create_container`), which takes its host's size.
    owned: bool,
    /// Physical pixels per logical one in the window the container is in.
    scale: Cell<f64>,
}

/// A window of ours inside `parent`, unmapped, with the screen's default depth and visual -- not
/// the parent's: a frameless window is ARGB (32 bits), and an OpenGL editor (DPF's Pugl) cannot
/// make its drawable inside that.
fn create_window(x: &Conn, parent: u32) -> Result<u32, String> {
    let c = &x.c;
    let id = c.generate_id().map_err(|e| format!("X11: {e}"))?;
    c.create_window(
        x.depth,
        id,
        parent,
        0,
        0,
        1,
        1,
        0,
        WindowClass::INPUT_OUTPUT,
        x.visual,
        // Another depth than the parent's needs its own colormap and border pixel.
        &CreateWindowAux::new()
            .colormap(x.colormap)
            .border_pixel(0)
            .background_pixel(0),
    )
    .map_err(|e| format!("X11: {e}"))?
    .check()
    .map_err(|e| format!("X11: {e}"))?;
    Ok(id)
}

/// Puts the native view `child` into `window`, hidden until it is placed.
pub(crate) fn attach(window: &dyn Window, child: RawWindowHandle) -> Result<Attached, String> {
    let child = xid(child).ok_or("not an X11 window")?;
    let x = conn().ok_or("no X11 display (a native Wayland window cannot hold one)")?;
    let c = &x.c;
    let parent = window_xid(window).ok_or("the window is not an X11 window")?;
    isolate_foreign_errors(window);
    let container = create_window(x, parent)?;
    let _ = c.reparent_window(child, container, 0, 0);
    let _ = c.map_window(child);
    let _ = c.flush();
    Ok(Attached {
        container,
        child,
        owned: false,
        scale: Cell::new(window.scale_factor()),
    })
}

/// An empty window of our own put into `window` as `attach` puts the app's, for a plug-in's
/// editor to open into: a CLAP, VST3 or LV2 editor is given a parent window, it does not hand one
/// over. The window takes its host's size at every `place` and goes when it is detached (the
/// editor closed first: it lives inside it).
pub(crate) fn create_container(window: &dyn Window) -> Result<(Attached, RawWindowHandle), String> {
    let x = conn().ok_or("no X11 display (a native Wayland window cannot hold one)")?;
    let c = &x.c;
    let parent = window_xid(window).ok_or("the window is not an X11 window")?;
    isolate_foreign_errors(window);
    let container = create_window(x, parent)?;
    let child = create_window(x, container)?;
    let _ = c.map_window(child);
    let _ = c.flush();
    let raw = RawWindowHandle::Xlib(XlibWindowHandle::new(child.into()));
    Ok((
        Attached {
            container,
            child,
            owned: true,
            scale: Cell::new(window.scale_factor()),
        },
        raw,
    ))
}

/// Logical to physical pixels, rounded; a size at least 1 (X11 has no empty window).
fn px(v: f32, scale: f64) -> i32 {
    (f64::from(v) * scale).round() as i32
}

/// Places the container at `visible` and the child at `rect` (both in the window's top-left
/// logical coordinates), or hides it when nothing of it can be seen.
pub(crate) fn place(a: &Attached, rect: Rect, visible: Rect) {
    let Some(Conn { c, .. }) = conn() else {
        return;
    };
    if visible.is_empty() {
        let _ = c.unmap_window(a.container);
        let _ = c.flush();
        return;
    }
    let s = a.scale.get();
    let size = |v: f32| px(v, s).max(1) as u32;
    let _ = c.configure_window(
        a.container,
        &ConfigureWindowAux::new()
            .x(px(visible.x, s))
            .y(px(visible.y, s))
            .width(size(visible.w))
            .height(size(visible.h))
            .stack_mode(StackMode::ABOVE),
    );
    let mut child = ConfigureWindowAux::new()
        .x(px(rect.x - visible.x, s))
        .y(px(rect.y - visible.y, s));
    if a.owned {
        child = child.width(size(rect.w)).height(size(rect.h));
    }
    let _ = c.configure_window(a.child, &child);
    let _ = c.map_window(a.container);
    let _ = c.flush();
}

/// Moves the native view into `window`.
pub(crate) fn move_to(a: &Attached, window: &dyn Window) {
    let (Some(Conn { c, .. }), Some(parent)) = (conn(), window_xid(window)) else {
        return;
    };
    a.scale.set(window.scale_factor());
    let _ = c.reparent_window(a.container, parent, 0, 0);
    let _ = c.flush();
}

/// Takes the native view out; it stays the app's (a window of our own goes with the container).
pub(crate) fn detach(a: Attached) {
    let Some(Conn { c, root, .. }) = conn() else {
        return;
    };
    if !a.owned {
        let _ = c.unmap_window(a.child);
        let _ = c.reparent_window(a.child, *root, 0, 0);
    }
    let _ = c.destroy_window(a.container);
    let _ = c.flush();
}

/// The child's place as the server has it, in the window's top-left logical coordinates: for
/// traces.
pub(crate) fn frame(a: &Attached) -> Option<Rect> {
    let c = &conn()?.c;
    let outer = c.get_geometry(a.container).ok()?.reply().ok()?;
    let inner = c.get_geometry(a.child).ok()?.reply().ok()?;
    let s = a.scale.get() as f32;
    Some(Rect::new(
        f32::from(outer.x + inner.x) / s,
        f32::from(outer.y + inner.y) / s,
        f32::from(inner.width) / s,
        f32::from(inner.height) / s,
    ))
}

/// A new window stays hidden until its first frame (created hidden; nothing to do).
pub(crate) fn prepare_hidden(_window: &dyn Window) {}

pub(crate) fn reveal(window: &dyn Window) {
    window.set_visible(true);
}

/// Live resizing is the platform's own here: nothing to anchor until P7 says otherwise.
pub(crate) fn anchor_drawing_top_left(_window: &dyn Window) {}

/// winit's raise does it here (`Shell::raise_window`).
pub(crate) fn raise(_window: &dyn Window) -> bool {
    false
}

/// Popups stay inside their window's edges here: no room beyond it.
pub(crate) fn work_area_of(_window: &dyn Window) -> Option<zonus_ui::Rect> {
    None
}

/// No live resize to follow yet (P7).
pub(crate) fn in_live_resize(_window: &dyn Window) -> bool {
    false
}

pub(crate) fn present_with_transaction(_window: &dyn Window, _on: bool) {}

/// Nothing to hold together here (`macos.rs`).
pub(crate) struct FrameStep;

impl FrameStep {
    pub(crate) fn begin(_popup: &std::sync::Arc<dyn Window>) -> Self {
        Self
    }

    pub(crate) fn end(self) {}
}

/// A frameless window's shadow, rounded corners and edge come with P7.
pub(crate) fn frameless_chrome(_window: &dyn Window, _radius: f32, _edge: zonus_ui::Colour) {}

/// Popup windows are made hidden, and shown with their first frame (`popups.rs`).
pub(crate) const CLOAKS_NEW_POPUP_WINDOWS: bool = true;

/// Shows a popup window that has its first frame.
pub(crate) fn cloak_popup_window(popup: &dyn Window, cloak: bool) {
    if !cloak {
        popup.set_visible(true);
    }
}

/// No window manager activates a popup window (`popup_attributes`).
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

/// Where a window's surface starts on the screen, in physical pixels; None on native Wayland.
pub(crate) fn surface_origin(window: &dyn Window) -> Option<(i32, i32)> {
    let (x, id) = (conn()?, window_xid(window)?);
    let at = x.c.translate_coordinates(id, x.root, 0, 0).ok()?;
    let at = at.reply().ok()?;
    Some((i32::from(at.dst_x), i32::from(at.dst_y)))
}

/// The atom `name`.
pub(super) fn atom(x: &Conn, name: &str) -> Option<u32> {
    let asked = x.c.intern_atom(false, name.as_bytes()).ok()?;
    Some(asked.reply().ok()?.atom)
}

/// Keeps a window about to be shown above the others. winit asks the window manager for it as it
/// makes the window, but a manager answers only for windows already on the screen: a pinned FX
/// window opened under the main one until it was unpinned and pinned again (the user,
/// 2026-12-28). Of a window it has not seen yet it reads the state itself.
pub(crate) fn keep_above_once_shown(window: &dyn Window) {
    let above = || {
        let (x, id) = (conn()?, window_xid(window)?);
        let (state, above) = (atom(x, "_NET_WM_STATE")?, atom(x, "_NET_WM_STATE_ABOVE")?);
        let set =
            x.c.change_property32(PropMode::REPLACE, id, state, AtomEnum::ATOM, &[above]);
        set.ok()?.check().ok()
    };
    above();
}

/// winit's attributes for a popup window of `owner`, `at` logical points from its content's top
/// left: one the window manager leaves alone (override-redirect, as every X11 toolkit's menus),
/// placed on the screen, for winit makes no popup windows here. None on native Wayland.
pub(crate) fn popup_attributes(
    attrs: winit::window::WindowAttributes,
    owner: &dyn Window,
    at: (f64, f64),
) -> Option<winit::window::WindowAttributes> {
    use winit::platform::x11::{WindowAttributesX11, WindowType};
    let (left, top) = surface_origin(owner)?;
    let px = |v: f64| (v * owner.scale_factor()).round() as i32;
    let at = winit::dpi::PhysicalPosition::new(left + px(at.0), top + px(at.1));
    // A parent would clip it, as a child window of its own.
    // SAFETY: no parent, no handle to outlive.
    let attrs = unsafe { attrs.with_parent_window(None) };
    Some(
        attrs
            .with_window_type(winit::window::WindowType::Window)
            .with_position(at)
            .with_platform_attributes(Box::new(
                WindowAttributesX11::default()
                    .with_override_redirect(true)
                    .with_x11_window_type(vec![WindowType::PopupMenu]),
            )),
    )
}

/// Physical pixels per logical one in a popup window: its owner's, whatever monitor it is on.
pub(crate) fn popup_scale(_popup: &dyn Window, owner: &dyn Window) -> f64 {
    owner.scale_factor()
}

/// Whether windows with an alpha channel are blended with what is under them.
pub(super) fn composited(x: &Conn) -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
        || atom(x, &format!("_NET_WM_CM_S{}", x.screen))
            .and_then(|a| x.c.get_selection_owner(a).ok()?.reply().ok())
            .is_some_and(|o| o.owner != 0)
}

/// Cuts a popup window that cannot be transparent (its surface is `opaque`, or nothing
/// composites the screen) to its popups' `boxes`, in its physical pixels: the rest of it would be
/// black, over the whole window for a dialog.
pub(crate) fn shape_popup_window(popup: &dyn Window, opaque: bool, boxes: &[Rect]) {
    use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
    let (Some(x), Some(id)) = (conn(), window_xid(popup)) else {
        return;
    };
    if !opaque && composited(x) {
        return;
    }
    let boxes: Vec<_> = boxes.iter().map(rectangle).collect();
    let order = x11rb::protocol::xproto::ClipOrdering::UNSORTED;
    let shaped = (x.c).shape_rectangles(SO::SET, SK::BOUNDING, order, id, 0, 0, &boxes);
    let _ = shaped.map(|s| s.check());
}

/// `r`, in physical pixels, grown to whole ones.
fn rectangle(r: &Rect) -> x11rb::protocol::xproto::Rectangle {
    let (left, top) = (r.x.floor(), r.y.floor());
    x11rb::protocol::xproto::Rectangle {
        x: left as i16,
        y: top as i16,
        width: (r.right().ceil() - left).max(1.0) as u16,
        height: (r.bottom().ceil() - top).max(1.0) as u16,
    }
}

/// A popup window's level: no window manager stacks it (`popup_attributes`).
pub(crate) const POPUP_LEVEL: winit::window::WindowLevel = winit::window::WindowLevel::Normal;

/// The menus and dialogs a window draws go on a window of their own where another of the app's
/// windows covers them (`popups.rs`): drawn in the main window, they went under a pinned FX window
/// (the user, 2026-12-28).
pub(crate) const POPUPS_ABOVE_APP_WINDOWS: bool = true;

/// A popup window is made only once the popups need it here (`macos.rs`).
pub(crate) const POPUP_WINDOWS_AHEAD: bool = false;

/// A window leaves its popups out until their own window has presented (`windows.rs`).
pub(crate) fn leaves_out_new_popups(_ui: &zonus_ui::Ui, _key: zonus_ui::WindowKey) -> bool {
    true
}

/// Any other window may be in front (`macos.rs` asks the window server).
pub(crate) fn in_front_of(_other: &dyn Window, _window: &dyn Window) -> bool {
    true
}

/// Screen coordinates are physical pixels here, the same for every window (`macos.rs`).
pub(crate) fn screen_unit(_window: &dyn Window) -> f64 {
    1.0
}

/// Puts a popup window at `at` with `size`, in logical points from the top left of `owner`'s
/// content, at once: its next frame is made for the new size.
pub(crate) fn place_popup_window(
    popup: &dyn Window,
    owner: &dyn Window,
    at: (f64, f64),
    size: (f64, f64),
) -> bool {
    let (Some(x), Some(id), Some((left, top))) = (conn(), window_xid(popup), surface_origin(owner))
    else {
        return false;
    };
    let px = |v: f64| (v * owner.scale_factor()).round() as i32;
    let place = ConfigureWindowAux::new()
        .x(left + px(at.0))
        .y(top + px(at.1))
        .width(px(size.0).max(1) as u32)
        .height(px(size.1).max(1) as u32);
    (x.c.configure_window(id, &place)).is_ok_and(|c| c.check().is_ok())
}

/// A layer of the screen overlay: what winit's attributes and `set_cursor_hittest` give, until
/// P7 (a layered `WS_EX_TRANSPARENT | WS_EX_NOACTIVATE` window; an X11 input shape and override
/// redirect).
pub(crate) fn make_overlay(_window: &dyn Window) {}

/// Shown by `reveal` after its first frame, as every window here.
pub(crate) fn prepare_overlay(_window: &dyn Window) {}

/// A platform that will not draw into a hidden window must not keep it hidden.
pub(crate) const SHOW_WHEN_OCCLUDED: bool = true;

// --- AccessKit (`access.rs`) -------------------------------------------------------------------

pub(crate) struct AccessInner(accesskit_unix::Adapter);

impl AccessInner {
    pub(crate) fn new(
        _: &dyn Window,
        activation: crate::access::Post,
        action: crate::access::Post,
        deactivation: crate::access::Post,
    ) -> Self {
        Self(accesskit_unix::Adapter::new(
            activation,
            action,
            deactivation,
        ))
    }

    pub(crate) fn update_if_active(&mut self, updater: impl FnOnce() -> TreeUpdate) {
        self.0.update_if_active(updater);
    }

    /// The window's place on the screen, which AT-SPI asks of the app (no compositor tells
    /// it), and focus.
    pub(crate) fn process_event(&mut self, window: &dyn Window, event: &WindowEvent) {
        match event {
            WindowEvent::Moved(_) | WindowEvent::SurfaceResized(_) => {
                let outer = window.outer_position().unwrap_or_default();
                let size = window.outer_size();
                let inner = window.surface_position();
                let surface = window.surface_size();
                let rect = |x: i32, y: i32, w: u32, h: u32| {
                    accesskit::Rect::from_origin_size(
                        (f64::from(x), f64::from(y)),
                        (f64::from(w), f64::from(h)),
                    )
                };
                // `surface_position` is relative to the outer frame.
                self.0.set_root_window_bounds(
                    rect(outer.x, outer.y, size.width, size.height),
                    rect(
                        outer.x + inner.x,
                        outer.y + inner.y,
                        surface.width,
                        surface.height,
                    ),
                );
            }
            WindowEvent::Focused(focused) => self.0.update_window_focus_state(*focused),
            _ => {}
        }
    }
}

/// A frameless window has no edges here but those the adapter gives it (`frame.rs`).
pub(crate) const OWN_FRAMELESS_EDGES: bool = true;

/// The monitors, their work areas the whole screens until P7 reads the platform's
/// (`GetMonitorInfo`'s `rcWork`, `_NET_WORKAREA`).
pub(crate) fn monitors(el: &dyn winit::event_loop::ActiveEventLoop) -> Vec<zonus_ui::Monitor> {
    super::monitors::from_winit(el)
}

/// One icon, which the window manager or compositor scales (`_NET_WM_ICON`, `xdg-toplevel-icon`).
pub(crate) struct WindowIcons(winit::icon::Icon);

/// The app's icon at 256 px, enough for a dock at 200 %.
pub(crate) fn app_icon(icon: &zonus_ui::Vector) -> WindowIcons {
    WindowIcons(super::icons::rgba(icon, 256))
}

pub(crate) fn set_window_icons(window: &dyn Window, icons: &WindowIcons) {
    window.set_window_icon(Some(icons.0.clone()));
}

/// Shows `t` through the freedesktop file manager service (`org.freedesktop.FileManager1`, which
/// Nautilus, Dolphin, Nemo, Thunar and Caja offer), else opens its folder with `xdg-open`, the file
/// not selected then.
pub(crate) fn show_in_file_manager(t: &crate::reveal::Target) -> Result<(), String> {
    const NAME: &str = "org.freedesktop.FileManager1";
    let uri = super::file_uri::file_uri(&t.path);
    let method = if t.folder { "ShowFolders" } else { "ShowItems" };
    let shown = || -> zbus::Result<()> {
        let conn = zbus::blocking::Connection::session()?;
        conn.call_method(
            Some(NAME),
            "/org/freedesktop/FileManager1",
            Some(NAME),
            method,
            &(vec![uri.as_str()], ""),
        )?;
        Ok(())
    };
    if shown().is_ok() {
        return Ok(());
    }
    let folder = if t.folder {
        t.path.as_path()
    } else {
        t.path.parent().unwrap_or(&t.path)
    };
    let mut child = std::process::Command::new("xdg-open")
        .arg(folder)
        .spawn()
        .map_err(|e| format!("xdg-open: {e}"))?;
    // Reaped on a thread of its own, so it does not linger as a zombie.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// A file: the XDG portal (and zenity) pick files or folders, never both (`Shell::pick_file_or_folder`).
pub(crate) fn pick_file_or_folder(dialog: rfd::FileDialog) -> Option<std::path::PathBuf> {
    dialog.pick_file()
}
