//! Following the OS appearance, dark or light.
//!
//! macOS and Windows tell winit: the system's appearance at start (`ActiveEventLoop::system_theme`)
//! and a window's `ThemeChanged` when it changes. On Linux winit knows nothing, and the settings
//! portal is asked instead (`platform/portal.rs`, started by `platform::watch_appearance`).
//! Where nothing reports an appearance, the app keeps its theme.

use zonus_ui::Appearance;

pub(crate) fn from_winit(theme: winit::window::Theme) -> Appearance {
    match theme {
        winit::window::Theme::Dark => Appearance::Dark,
        winit::window::Theme::Light => Appearance::Light,
    }
}
