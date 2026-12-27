//! The monitors as winit reports them: each one's place and size, its scale, and its whole screen
//! as its work area, since winit knows no work area. A platform that does reports its own
//! (`platform::monitors`: macOS's `NSScreen.visibleFrame`).

use winit::event_loop::ActiveEventLoop;
use zonus_ui::{Monitor, Rect};

pub(crate) fn from_winit(el: &dyn ActiveEventLoop) -> Vec<Monitor> {
    el.available_monitors()
        .filter_map(|m| {
            let scale = m.scale_factor();
            let at = m.position()?.to_logical::<f32>(scale);
            let size = m.current_video_mode()?.size().to_logical::<f32>(scale);
            let rect = Rect::new(at.x, at.y, size.width, size.height);
            Some(Monitor {
                rect,
                work_area: rect,
                scale: scale as f32,
            })
        })
        .collect()
}
