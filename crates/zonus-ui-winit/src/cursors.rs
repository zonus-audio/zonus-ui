//! The cursors the toolkit draws itself (`CursorIcon::image`: the point tool's), made into the
//! platform's custom cursors once per shape and scale. On macOS the vendored `winit-appkit` reads
//! the picture's pixels at the main screen's backing scale (a `ZONUS PATCH`), so a 2x picture is
//! sharp on a Retina screen and the size it is meant to be.

use std::collections::HashMap;

use winit::event_loop::ActiveEventLoop;

/// A cursor the toolkit draws, made for the platform at `scale` (and kept); `None` for one the
/// platform has, or when it refuses the picture.
pub(crate) fn drawn(
    el: &dyn ActiveEventLoop,
    made: &mut HashMap<(zonus_ui::CursorIcon, u32), winit::cursor::CustomCursor>,
    icon: zonus_ui::CursorIcon,
    scale: f32,
) -> Option<winit::cursor::Cursor> {
    let key = (icon, (scale * 100.0).round() as u32);
    if let Some(c) = made.get(&key) {
        return Some(winit::cursor::Cursor::Custom(c.clone()));
    }
    let image = icon.image(scale)?;
    let source = winit::cursor::CustomCursorSource::from_rgba(
        image.rgba,
        image.width,
        image.height,
        image.hotspot.0,
        image.hotspot.1,
    )
    .ok()?;
    let cursor = el.create_custom_cursor(source).ok()?;
    made.insert(key, cursor.clone());
    Some(winit::cursor::Cursor::Custom(cursor))
}
