//! What the adapter does per platform: native child views, so far. macOS is done in P5; Win32 and
//! X11 are stubs until P7 (`SetWindowPos`, `XMoveWindow`).

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub(crate) use macos::*;

// The system menu's Quit, pointed at the app's quit flow (`App::quit_requested`).
#[cfg(target_os = "macos")]
mod quit_menu;
#[cfg(target_os = "macos")]
pub(crate) use quit_menu::retarget_quit_menu;

/// Elsewhere there is no system-menu Quit to repoint (the app quits through its own menu, or with
/// its last window), so the runner's call is a no-op.
#[cfg(not(target_os = "macos"))]
pub(crate) fn retarget_quit_menu(_mailbox: &crate::mailbox::Mailbox) {}

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub(crate) use windows::*;

#[cfg(all(unix, not(target_os = "macos")))]
mod x11;
#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) use x11::*;

// The OS appearance: macOS and Windows report it through winit; Linux and the BSDs through the
// freedesktop settings portal, watched on a thread.
// The monitors from winit, where the platform's own work area is not read yet.
#[cfg(not(target_os = "macos"))]
mod monitors;
// Window icons, where windows have them.
#[cfg(not(target_os = "macos"))]
mod icons;

#[cfg(all(unix, not(target_os = "macos")))]
mod portal;
#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) use portal::watch as watch_appearance;

#[cfg(not(all(unix, not(target_os = "macos"))))]
pub(crate) fn watch_appearance(_: crate::mailbox::Mailbox, _: bool) {}

/// The event loop. Linux is X11 in v1 (decided 2026-10-19): on a Wayland session the app runs
/// under XWayland, which also carries plug-in and device editors (foreign native windows are X11
/// only). `ZONUS_UI_WAYLAND=1` keeps a native Wayland window (no editors in it).
pub(crate) fn event_loop() -> Result<winit::event_loop::EventLoop, winit::error::EventLoopError> {
    #[cfg(all(unix, not(target_os = "macos")))]
    if std::env::var_os("DISPLAY").is_some() && std::env::var_os("ZONUS_UI_WAYLAND").is_none() {
        use winit::platform::x11::EventLoopBuilderExtX11;
        return winit::event_loop::EventLoop::builder().with_x11().build();
    }
    winit::event_loop::EventLoop::new()
}

// The pieces of revealing a path that are plain text, compiled for tests everywhere.
#[cfg(any(test, target_os = "windows"))]
mod explorer;
#[cfg(all(unix, any(test, not(target_os = "macos"))))]
mod file_uri;

/// The window whose dialog blocks the app's other windows.
pub(crate) fn modal_owner(ui: &zonus_ui::Ui) -> Option<zonus_ui::WindowKey> {
    ui.active_dialog().map(|(key, _)| key)
}

/// Where a dialog is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum DialogPlace {
    /// On a window of its own, above the app's others.
    #[cfg_attr(target_os = "windows", allow(dead_code))]
    Own,
    /// Where a menu would be: on one of its own only where another window covers it.
    #[default]
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    AsMenus,
    /// In its window.
    #[cfg_attr(any(target_os = "windows", target_os = "macos"), allow(dead_code))]
    Inside,
}

// The other windows dimmed and shut while a dialog is open.
#[cfg(target_os = "windows")]
mod windows_modal;
#[cfg(target_os = "windows")]
pub(crate) use windows_modal::Modal;
#[cfg(all(unix, not(target_os = "macos")))]
mod x11_modal;
#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) use x11_modal::Modal;
