//! Everything that differs between operating systems. Nothing outside `platform/` may test
//! `target_os` (a test in `tests/platform_rule.rs` enforces it). Every platform has its module:
//! Windows and X11 may be stubs until phase P7, but none may be missing.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub(crate) use macos::*;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub(crate) use windows::*;

// Linux and the other Unix desktops run on X11 in v1; Wayland goes through XWayland.
#[cfg(all(unix, not(target_os = "macos")))]
mod x11;
#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) use x11::*;
