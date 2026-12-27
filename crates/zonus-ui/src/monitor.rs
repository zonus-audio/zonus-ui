//! The monitors, as the platform adapter reports them (`Shell::monitors` in `zonus-ui-winit`):
//! data, and the choices an app makes with it before it opens a window `at` a place. Screen
//! coordinates in logical pixels, the space of `WindowSpec::at`.

use crate::geom::{Point, Rect};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Monitor {
    /// The whole screen.
    pub rect: Rect,
    /// What windows may take: the screen less the menu bar and the Dock (or the taskbar), where
    /// the platform says; the whole screen where it does not.
    pub work_area: Rect,
    /// Physical pixels per logical one.
    pub scale: f32,
}

/// How far `p` is from `r`: 0 inside it.
fn distance(r: &Rect, p: Point) -> f32 {
    let dx = (r.x - p.x).max(p.x - r.right()).max(0.0);
    let dy = (r.y - p.y).max(p.y - r.bottom()).max(0.0);
    dx.hypot(dy)
}

/// The monitor holding `p`, or the nearest one (a place from another machine's layout).
pub fn monitor_at(monitors: &[Monitor], p: Point) -> Option<&Monitor> {
    monitors
        .iter()
        .min_by(|a, b| distance(&a.rect, p).total_cmp(&distance(&b.rect, p)))
}

/// The monitor `r` (a window) covers most; where it covers none, the one nearest its centre.
pub fn monitor_for(monitors: &[Monitor], r: Rect) -> Option<&Monitor> {
    let area = |m: &Monitor| {
        let i = m.rect.intersect(&r);
        i.w * i.h
    };
    match monitors.iter().max_by(|a, b| area(a).total_cmp(&area(b))) {
        Some(m) if area(m) > 0.0 => Some(m),
        _ => monitor_at(monitors, Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0)),
    }
}
