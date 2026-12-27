//! The gallery's platform part: a stand-in for a device editor, a native child view, on macOS
//! (as the toolkit places native views on macOS only until P7).

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::Editor;

#[cfg(not(target_os = "macos"))]
mod other;
#[cfg(not(target_os = "macos"))]
pub use other::Editor;
