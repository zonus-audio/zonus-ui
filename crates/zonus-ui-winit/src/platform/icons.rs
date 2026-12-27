//! A window icon from the app's drawing, where windows have icons (Win32, X11, Wayland).

use winit::icon::{Icon, RgbaIcon};

/// `icon` rasterised `px` square.
pub(crate) fn rgba(icon: &zonus_ui::Vector, px: u32) -> Icon {
    let r = icon.rasterize(px, px);
    RgbaIcon::new(r.to_rgba(), px, px)
        .expect("a raster holds width x height pixels")
        .into()
}
