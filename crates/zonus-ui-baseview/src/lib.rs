//! A toolkit window inside a `baseview` child window: how a device editor arrives in its host.
//!
//! The host gives a parent view; [`Editor::open`] opens a baseview window in it and runs a `Ui`
//! there, drawn by the toolkit's wgpu renderer on a GPU of its own (a plug-in is a library with
//! its own address space, so it cannot share the host application's device). The content is an
//! [`EditorApp`]: it builds the window's widgets, and before each frame takes the widgets' actions
//! and shows the values that moved elsewhere (a host's automation).
//!
//! Input is translated here (`input`); nothing of baseview's leaks into the toolkit.

mod dialogs;
mod gfx;
mod handler;
mod input;
mod platform;

pub use dialogs::{PendingFile, pick_file, save_file};
pub use handler::{Editor, EditorApp, Parent};
