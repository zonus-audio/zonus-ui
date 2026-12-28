//! Win32: a native child view lives in a child window of our own (the container) inside the
//! window. The container takes the visible part of the host and clips the child to it; the child
//! sits in it at the host's place. Moving between windows moves the container (`SetParent`).

use accesskit::TreeUpdate;
use accesskit_windows::{HWND, SubclassingAdapter};
use winit::event::WindowEvent;

use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;
use zonus_ui::Rect;

pub(crate) struct Attached {
    container: isize,
    child: isize,
    /// The child is a window of our own (`create_container`), which takes its host's size and
    /// goes with the container.
    owned: bool,
}

const WS_CHILD: u32 = 0x4000_0000;
const WS_POPUP: u32 = 0x8000_0000;
const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
const SW_HIDE: i32 = 0;
const SWP_SHOWWINDOW: u32 = 0x0040;
const HWND_TOP: isize = 0;

#[repr(C)]
struct WndClassExW {
    size: u32,
    style: u32,
    proc_: unsafe extern "system" fn(isize, u32, usize, isize) -> isize,
    cls_extra: i32,
    wnd_extra: i32,
    instance: isize,
    icon: isize,
    cursor: isize,
    background: isize,
    menu_name: *const u16,
    class_name: *const u16,
    icon_small: isize,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassExW(class: *const WndClassExW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: isize,
        menu: isize,
        instance: isize,
        param: *const core::ffi::c_void,
    ) -> isize;
    fn DefWindowProcW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn DestroyWindow(hwnd: isize) -> i32;
    fn SetParent(child: isize, parent: isize) -> isize;
    fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
    fn IsWindow(hwnd: isize) -> i32;
    fn GetDpiForWindow(hwnd: isize) -> u32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> isize;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn GetStockObject(which: i32) -> isize;
    fn CreateSolidBrush(colour: u32) -> isize;
}

/// The class of our child windows: black until what is in them draws.
fn view_class() -> *const u16 {
    static CLASS: std::sync::OnceLock<Vec<u16>> = std::sync::OnceLock::new();
    CLASS
        .get_or_init(|| {
            let name: Vec<u16> = "ZonusNativeView\0".encode_utf16().collect();
            const BLACK_BRUSH: i32 = 4;
            // SAFETY: the class lives as long as the process (its name is in the static).
            unsafe {
                let class = WndClassExW {
                    size: std::mem::size_of::<WndClassExW>() as u32,
                    style: 0,
                    proc_: DefWindowProcW,
                    cls_extra: 0,
                    wnd_extra: 0,
                    instance: GetModuleHandleW(std::ptr::null()),
                    icon: 0,
                    cursor: 0,
                    background: GetStockObject(BLACK_BRUSH),
                    menu_name: std::ptr::null(),
                    class_name: name.as_ptr(),
                    icon_small: 0,
                };
                RegisterClassExW(&class);
            }
            name
        })
        .as_ptr()
}

/// A hidden child window of ours in `parent`.
fn child_window(parent: isize) -> Result<isize, String> {
    // SAFETY: the parent is a live window; the class is registered.
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            view_class(),
            std::ptr::null(),
            WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
            0,
            0,
            1,
            1,
            parent,
            0,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        )
    };
    if hwnd == 0 {
        return Err(format!(
            "CreateWindowExW: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(hwnd)
}

/// Puts the native window `child` into `window`, hidden until it is placed.
pub(crate) fn attach(window: &dyn Window, child: RawWindowHandle) -> Result<Attached, String> {
    let RawWindowHandle::Win32(c) = child else {
        return Err("not a Win32 window".into());
    };
    let parent = hwnd(window).ok_or("the window has no Win32 handle")?;
    let container = child_window(parent)?;
    let child = c.hwnd.get();
    // SAFETY: both windows are alive; the child becomes a child window of the container.
    unsafe {
        let style = GetWindowLongPtrW(child, GWL_STYLE);
        SetWindowLongPtrW(
            child,
            GWL_STYLE,
            (style & !(WS_POPUP as isize)) | (WS_CHILD as isize),
        );
        SetParent(child, container);
    }
    Ok(Attached {
        container,
        child,
        owned: false,
    })
}

/// An empty child window of our own put into `window` as `attach` puts the app's, for a plug-in's
/// editor to open into: a CLAP, VST3 or LV2 editor is given a parent window, it does not hand one
/// over. It takes its host's size at every `place` and goes when it is detached (the editor closed
/// first: it lives inside it). Without one, Windows showed every plug-in's parameters, never its
/// own editor (the user, 2026-12-21).
pub(crate) fn create_container(window: &dyn Window) -> Result<(Attached, RawWindowHandle), String> {
    let parent = hwnd(window).ok_or("the window has no Win32 handle")?;
    let container = child_window(parent)?;
    let child = match child_window(container) {
        Ok(c) => c,
        Err(e) => {
            // SAFETY: made above, ours.
            unsafe { DestroyWindow(container) };
            return Err(e);
        }
    };
    // SAFETY: shown inside the hidden container, it is seen once that is placed.
    unsafe { ShowWindow(child, 4) }; // SW_SHOWNOACTIVATE
    let raw = RawWindowHandle::Win32(winit::raw_window_handle::Win32WindowHandle::new(
        std::num::NonZeroIsize::new(child).ok_or("a null window")?,
    ));
    Ok((
        Attached {
            container,
            child,
            owned: true,
        },
        raw,
    ))
}

/// Places the container at `visible` and the child at `rect` (both in the window's top-left
/// logical coordinates), or hides it when nothing of it can be seen.
pub(crate) fn place(a: &Attached, rect: Rect, visible: Rect) {
    // SAFETY: the windows are ours or the app's, alive while attached.
    unsafe {
        if visible.is_empty() {
            ShowWindow(a.container, SW_HIDE);
            return;
        }
        let scale = match GetDpiForWindow(a.container) {
            0 => 1.0,
            dpi => dpi as f32 / 96.0,
        };
        let px = |v: f32| (v * scale).round() as i32;
        SetWindowPos(
            a.container,
            HWND_TOP,
            px(visible.x),
            px(visible.y),
            px(visible.right()) - px(visible.x),
            px(visible.bottom()) - px(visible.y),
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let (x, y) = (px(rect.x) - px(visible.x), px(rect.y) - px(visible.y));
        let (w, h) = (
            px(rect.right()) - px(rect.x),
            px(rect.bottom()) - px(rect.y),
        );
        let size = if a.owned { 0 } else { SWP_NOSIZE };
        SetWindowPos(
            a.child,
            0,
            x,
            y,
            w,
            h,
            SWP_NOZORDER | SWP_NOACTIVATE | size | SWP_SHOWWINDOW,
        );
    }
}

/// Moves the native view into `window`.
pub(crate) fn move_to(a: &Attached, window: &dyn Window) {
    if let Some(parent) = hwnd(window) {
        // SAFETY: both windows are alive.
        unsafe { SetParent(a.container, parent) };
    }
}

/// Takes the native view out; the app's stays the app's, a container of ours goes.
pub(crate) fn detach(a: Attached) {
    // SAFETY: the windows are ours or the app's; the app's is given back as a hidden top-level
    // window.
    unsafe {
        if !a.owned && IsWindow(a.child) != 0 {
            ShowWindow(a.child, SW_HIDE);
            SetParent(a.child, 0);
        }
        DestroyWindow(a.container);
    }
}

/// The child's frame, for traces: not read back here.
pub(crate) fn frame(_a: &Attached) -> Option<Rect> {
    None
}

/// A new window is shown at once. Win32 sends no WM_PAINT to a hidden window, so winit never
/// delivers `RedrawRequested` to it: kept hidden until its first frame, it would stay hidden.
pub(crate) fn prepare_hidden(window: &dyn Window) {
    window.set_visible(true);
}

pub(crate) fn reveal(window: &dyn Window) {
    window.set_visible(true);
}

/// Live resizing is the platform's own here: nothing to anchor until P7 says otherwise.
pub(crate) fn anchor_drawing_top_left(_window: &dyn Window) {}

/// winit's raise does it here (`Shell::raise_window`).
pub(crate) fn raise(_window: &dyn Window) -> bool {
    false
}

/// Popups stay inside their window here: no room beyond it (Windows with P7; X11 and Wayland
/// have no popup windows in winit).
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

// --- A frameless window drawn with OpenGL --------------------------------------------------------

/// What makes a window's standard frame: its title bar (with the thin border) and its sizing
/// border.
const FRAME_STYLES: u32 = 0x00C0_0000 | 0x0004_0000; // WS_CAPTION | WS_THICKFRAME
const GWL_STYLE: i32 = -16;
const WM_STYLECHANGING: u32 = 0x007C;
const WM_SETTEXT: u32 = 0x000C;
const WM_SETICON: u32 = 0x0080;
const WM_NCPAINT: u32 = 0x0085;
const WM_NCACTIVATE: u32 = 0x0086;
const WS_VISIBLE: u32 = 0x1000_0000;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_FRAMECHANGED: u32 = 0x0020;
/// The subclass `keep_frameless` is, among a window's subclasses.
const KEEP_FRAMELESS: usize = 0x7A6F_6E75; // "zonu"
const NEVER_ACTIVATED: usize = 0x7A6F_6E76;
const WM_MOUSEACTIVATE: u32 = 0x0021;
const MA_NOACTIVATE: isize = 3;

#[repr(C)]
struct StyleStruct {
    old: u32,
    new: u32,
}

type SubclassProc = unsafe extern "system" fn(isize, u32, usize, isize, usize, usize) -> isize;

#[link(name = "user32")]
unsafe extern "system" {
    fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
    fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32)
    -> i32;
    fn ClientToScreen(hwnd: isize, point: *mut [i32; 2]) -> i32;
    fn GetForegroundWindow() -> isize;
    fn SetLayeredWindowAttributes(hwnd: isize, key: u32, alpha: u8, flags: u32) -> i32;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: isize,
        attr: u32,
        value: *const core::ffi::c_void,
        size: u32,
    ) -> i32;
}

#[link(name = "comctl32")]
unsafe extern "system" {
    fn SetWindowSubclass(hwnd: isize, proc_: SubclassProc, id: usize, data: usize) -> i32;
    fn DefSubclassProc(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
}

pub(super) fn hwnd(window: &dyn Window) -> Option<isize> {
    match window.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => Some(h.hwnd.get()),
        _ => None,
    }
}

/// "Always on top" is above every app's windows here: a pinned window is so only while the app is
/// active (`Runtime::sync_app_active`).
pub(crate) const PINNED_ONLY_WHILE_ACTIVE: bool = true;

/// Puts a topmost window back above every window, or, the app left, just below the window now in
/// front (another app's), above the app's own: it no longer covers the other apps.
pub(crate) fn keep_above_other_apps(window: &dyn Window, on: bool) {
    const HWND_TOPMOST: isize = -1;
    const HWND_NOTOPMOST: isize = -2;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOACTIVATE: u32 = 0x0010;
    let Some(hwnd) = hwnd(window) else {
        return;
    };
    // SAFETY: the window is alive (borrowed); only its place in the z-order changes. Placed after
    // a window that is not topmost, a topmost window stops being one.
    unsafe {
        let after = if on {
            HWND_TOPMOST
        } else {
            match GetForegroundWindow() {
                0 => HWND_NOTOPMOST,
                f if f == hwnd => HWND_NOTOPMOST,
                f => f,
            }
        };
        SetWindowPos(
            hwnd,
            after,
            0,
            0,
            0,
            0,
            SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE,
        );
    }
}

/// Popup windows are made hidden, cloaked, then shown (`popups.rs`).
pub(crate) const CLOAKS_NEW_POPUP_WINDOWS: bool = true;

/// Takes a popup window out of the screen's composition, or puts it back. Cloaked, it is shown
/// and drawn as any window but none of it is on the screen, so a new one never shows before its
/// first frame: shown at once, a menu and a dialog's dimming flashed as they opened (the user,
/// 2026-12-21). Hidden instead, the OpenGL driver of an Intel HD 5500 kept nothing drawn in it.
/// Cloaked, it is shown at once.
pub(crate) fn cloak_popup_window(popup: &dyn Window, cloak: bool) {
    const DWMWA_CLOAK: u32 = 13;
    if let Some(hwnd) = hwnd(popup) {
        let value = i32::from(cloak);
        // SAFETY: the window is alive (borrowed); the value is a BOOL, as DWMWA_CLOAK takes.
        unsafe { DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, (&raw const value).cast(), 4) };
    }
    if cloak {
        popup.set_visible(true);
    }
}

/// A popup window takes the clicks on it without being activated: its window keeps the focus
/// and the keyboard. Activated by a press on a dialog's button, it handed the focus back to its
/// window (`settle_focus`), which brought a pinned FX window above it, undimmed, before the
/// dialog closed on the release (the user, 2026-12-21).
pub(crate) fn never_activate(popup: &dyn Window) {
    if let Some(hwnd) = hwnd(popup) {
        // SAFETY: the window is alive (borrowed); the subclass is removed with it.
        unsafe { SetWindowSubclass(hwnd, never_activated, NEVER_ACTIVATED, 0) };
    }
}

unsafe extern "system" fn never_activated(
    hwnd: isize,
    msg: u32,
    wparam: usize,
    lparam: isize,
    _id: usize,
    _data: usize,
) -> isize {
    if msg == WM_MOUSEACTIVATE {
        return MA_NOACTIVATE;
    }
    // SAFETY: called from the subclass chain with the message it was given.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// Keeps the frame's styles off whenever winit sets the window's styles again (its level, its
/// resizability).
unsafe extern "system" fn keep_frameless(
    hwnd: isize,
    msg: u32,
    wparam: usize,
    lparam: isize,
    _id: usize,
    _data: usize,
) -> isize {
    match msg {
        WM_STYLECHANGING if wparam as i32 == GWL_STYLE && lparam != 0 => {
            // SAFETY: for `GWL_STYLE`, WM_STYLECHANGING's `lparam` points at the STYLESTRUCT the
            // change is read from after this returns.
            let styles = unsafe { &mut *(lparam as *mut StyleStruct) };
            styles.new &= !FRAME_STYLES;
        }
        // The window is all client area: there is no frame to paint. Left to the default, a
        // classic title bar was painted over the FX window as it opened, until its first frame
        // covered it (the user, 2026-12-20).
        WM_NCPAINT => return 0,
        // The active state changes, the frame is not repainted for it (an `lparam` of -1).
        // SAFETY: called from the subclass chain with the message it was given.
        WM_NCACTIVATE => return unsafe { DefSubclassProc(hwnd, msg, wparam, -1) },
        // The default paints the title bar with the new text or icon; done while the window
        // reads as hidden, it paints nothing (as Chromium does).
        WM_SETTEXT | WM_SETICON => {
            // SAFETY: the window is alive (its own message); the style is put back as it was.
            unsafe {
                let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
                let visible = style & WS_VISIBLE as isize != 0;
                if visible {
                    SetWindowLongPtrW(hwnd, GWL_STYLE, style & !(WS_VISIBLE as isize));
                }
                let result = DefSubclassProc(hwnd, msg, wparam, lparam);
                if visible {
                    SetWindowLongPtrW(hwnd, GWL_STYLE, style);
                }
                return result;
            }
        }
        _ => {}
    }
    // SAFETY: called from the subclass chain with the message it was given.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// winit gives a frameless window the styles of a framed one (`WS_CAPTION`, `WS_THICKFRAME`) and
/// hides that frame itself (`WM_NCCALCSIZE`). An OpenGL driver that places its drawable by those
/// styles (Intel's for the HD 5500) drew such a window's frame shifted right and down by a
/// standard border and title bar, cut at its right and bottom, while its clicks went to where the
/// widgets really are: nothing in the floating FX window could be pressed, not even its Close
/// (the user, 2026-12-20). Drawn with OpenGL, a frameless window loses those styles, for good;
/// without a sizing border the platform cannot resize it, so the adapter does (`frame::Resizing`).
/// Whether the styles are off.
pub(crate) fn drop_frame_styles(window: &dyn Window) -> bool {
    let Some(hwnd) = hwnd(window) else {
        return false;
    };
    // SAFETY: the window is alive (borrowed); the subclass is removed with it.
    unsafe {
        if SetWindowSubclass(hwnd, keep_frameless, KEEP_FRAMELESS, 0) == 0 {
            return false;
        }
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        SetWindowLongPtrW(hwnd, GWL_STYLE, style & !(FRAME_STYLES as isize));
        SetWindowPos(
            hwnd,
            0,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
    true
}

/// Places and sizes the window at once, in physical screen pixels (`frame::Resizing`): moved and
/// then sized, its far edge would jump with each step of a drag on its near one.
pub(crate) fn set_frame(window: &dyn Window, x: i32, y: i32, w: i32, h: i32) {
    if let Some(hwnd) = hwnd(window) {
        // SAFETY: the window is alive (borrowed).
        unsafe { SetWindowPos(hwnd, 0, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE) };
    }
}

// --- The dimming under a dialog (`windows_modal.rs`) --------------------------------------------

/// The class of our scrims, by colour (a COLORREF): one plain window of it.
fn scrim_class(colour: u32) -> Vec<u16> {
    let name: Vec<u16> = format!("ZonusScrim{colour:06x}\0").encode_utf16().collect();
    // SAFETY: the class is made once per colour (a second registration fails and changes nothing,
    // but for its brush, freed with the process) and keeps a copy of its name.
    unsafe {
        let class = WndClassExW {
            size: std::mem::size_of::<WndClassExW>() as u32,
            style: 0,
            proc_: DefWindowProcW,
            cls_extra: 0,
            wnd_extra: 0,
            instance: GetModuleHandleW(std::ptr::null()),
            icon: 0,
            cursor: 0,
            background: CreateSolidBrush(colour),
            menu_name: std::ptr::null(),
            class_name: name.as_ptr(),
            icon_small: 0,
        };
        RegisterClassExW(&class);
    }
    name
}

/// A window of `rgb` at `alpha` over `[x, y, w, h]` of the screen, owned by `over` and so above
/// it, which takes the clicks and is never activated.
pub(super) fn make_scrim(over: isize, place: [i32; 4], rgb: [u8; 3], alpha: u8) -> Option<isize> {
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const WS_EX_LAYERED: u32 = 0x0008_0000;
    const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
    const WS_EX_TOPMOST: u32 = 0x0000_0008;
    const GWL_EXSTYLE: i32 = -20;
    const LWA_ALPHA: u32 = 2;
    let class = scrim_class(u32::from_le_bytes([rgb[0], rgb[1], rgb[2], 0]));
    let [x, y, w, h] = place;
    // SAFETY: `over` is a live window of ours; the class is registered.
    unsafe {
        // Above a topmost window only a topmost one goes.
        let topmost = GetWindowLongPtrW(over, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST;
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | topmost,
            class.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            x,
            y,
            w,
            h,
            over,
            0,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        if hwnd == 0 {
            return None;
        }
        SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
        let flags = SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOZORDER;
        SetWindowPos(hwnd, 0, x, y, w, h, flags);
        Some(hwnd)
    }
}

pub(super) fn move_scrim(hwnd: isize, [x, y, w, h]: [i32; 4]) {
    // SAFETY: ours; a handle whose owner was closed is gone, and the call fails.
    unsafe { SetWindowPos(hwnd, 0, x, y, w, h, SWP_NOACTIVATE | SWP_NOZORDER) };
}

pub(super) fn remove_scrim(hwnd: isize) {
    // SAFETY: ours, unless its owner took it with it.
    unsafe {
        if IsWindow(hwnd) != 0 {
            DestroyWindow(hwnd);
        }
    }
}

/// A popup window above every other of the app's again.
pub(super) fn raise_popup(popup: &dyn Window) {
    if popup.window_handle().is_ok() {
        keep_above_other_apps(popup, true);
    }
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

/// A popup window shows all of itself here (`x11.rs`).
pub(crate) fn shape_popup_window(_popup: &dyn Window, _opaque: bool, _boxes: &[Rect]) {}

/// Puts a popup window (`popups.rs`) at `at` with `size`, in logical points from the top left of
/// `owner`'s content: a Win32 popup is placed in screen coordinates, not its parent's. Whether it
/// was placed.
pub(crate) fn place_popup_window(
    popup: &dyn Window,
    owner: &dyn Window,
    at: (f64, f64),
    size: (f64, f64),
) -> bool {
    let Some((left, top)) = surface_origin(owner) else {
        return false;
    };
    let scale = owner.scale_factor();
    let x = left + (at.0 * scale).round() as i32;
    let y = top + (at.1 * scale).round() as i32;
    let w = (size.0 * scale).round().max(1.0) as i32;
    let h = (size.1 * scale).round().max(1.0) as i32;
    set_frame(popup, x, y, w, h);
    true
}

/// Where a window's surface starts on the screen, in physical pixels: below its title bar, where
/// it has one. winit's `surface_position` is `GetClientRect`'s, always (0, 0) here, and a popup
/// placed from it was a title bar too high, over the menu bar (the user, 2026-12-20).
pub(crate) fn surface_origin(window: &dyn Window) -> Option<(i32, i32)> {
    let hwnd = hwnd(window)?;
    let mut point = [0i32; 2];
    // SAFETY: the window is alive (borrowed); `point` is a POINT, two i32s.
    (unsafe { ClientToScreen(hwnd, &mut point) } != 0).then_some((point[0], point[1]))
}

/// A popup window is above every window of the app, a pinned one too: the menus and dialogs of
/// the main window went under a pinned FX window (the user, 2026-12-20).
pub(crate) const POPUP_LEVEL: winit::window::WindowLevel = winit::window::WindowLevel::AlwaysOnTop;

/// The menus and dialogs a window draws go on a window of their own where another of the app's
/// windows covers them (`popups.rs`): drawn in their window, they are under it.
pub(crate) const POPUPS_ABOVE_APP_WINDOWS: bool = true;

/// A popup window is made only once the popups need it here (`macos.rs`).
pub(crate) const POPUP_WINDOWS_AHEAD: bool = false;

/// A window leaves its popups out until their own window has presented: drawn in it first, they
/// showed for a frame under the window covering them, then vanished (the user, 2026-12-21).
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

/// A layer of the screen overlay: what winit's attributes and `set_cursor_hittest` give, until
/// P7 (a layered `WS_EX_TRANSPARENT | WS_EX_NOACTIVATE` window; an X11 input shape and override
/// redirect).
pub(crate) fn make_overlay(_window: &dyn Window) {}

/// Shown by `reveal` after its first frame, as every window here.
pub(crate) fn prepare_overlay(_window: &dyn Window) {}

/// A platform that will not draw into a hidden window must not keep it hidden.
pub(crate) const SHOW_WHEN_OCCLUDED: bool = true;

// --- AccessKit (`access.rs`) -------------------------------------------------------------------

pub(crate) struct AccessInner(SubclassingAdapter);

impl AccessInner {
    pub(crate) fn new(
        window: &dyn Window,
        activation: crate::access::Post,
        action: crate::access::Post,
        _deactivation: crate::access::Post,
    ) -> Self {
        let hwnd = match window.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(h)) => h.hwnd.get() as *mut _,
            _ => unreachable!("a Windows window has an HWND"),
        };
        Self(SubclassingAdapter::new(HWND(hwnd), activation, action))
    }

    pub(crate) fn update_if_active(&mut self, updater: impl FnOnce() -> TreeUpdate) {
        if let Some(events) = self.0.update_if_active(updater) {
            events.raise();
        }
    }

    pub(crate) fn process_event(&mut self, _: &dyn Window, _: &WindowEvent) {}
}

/// A frameless window has no edges here but those the adapter gives it (`frame.rs`).
pub(crate) const OWN_FRAMELESS_EDGES: bool = true;

/// The monitors, their work areas the whole screens until P7 reads the platform's
/// (`GetMonitorInfo`'s `rcWork`, `_NET_WORKAREA`).
pub(crate) fn monitors(el: &dyn winit::event_loop::ActiveEventLoop) -> Vec<zonus_ui::Monitor> {
    super::monitors::from_winit(el)
}

/// The title bar's icon and the taskbar's (`ICON_SMALL`, `ICON_BIG`).
pub(crate) struct WindowIcons {
    small: winit::icon::Icon,
    big: winit::icon::Icon,
}

/// The app's icon at the sizes Win32 shows it: 32 px covers the title bar up to 200 %, 256 px is
/// the taskbar's ceiling.
pub(crate) fn app_icon(icon: &zonus_ui::Vector) -> WindowIcons {
    WindowIcons {
        small: super::icons::rgba(icon, 32),
        big: super::icons::rgba(icon, 256),
    }
}

pub(crate) fn set_window_icons(window: &dyn Window, icons: &WindowIcons) {
    use winit::platform::windows::WindowExtWindows;
    window.set_window_icon(Some(icons.small.clone()));
    window.set_taskbar_icon(Some(icons.big.clone()));
}

/// Shows `t` in Explorer, which runs on its own (its exit code says nothing about success).
pub(crate) fn show_in_file_manager(t: &crate::reveal::Target) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("explorer")
        .raw_arg(super::explorer::explorer_arg(
            &t.path.to_string_lossy(),
            t.folder,
        ))
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("explorer: {e}"))
}

/// A file: the Common Item Dialog picks files or folders, never both (`Shell::pick_file_or_folder`).
pub(crate) fn pick_file_or_folder(dialog: rfd::FileDialog) -> Option<std::path::PathBuf> {
    dialog.pick_file()
}
