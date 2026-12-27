//! Windows without a frame (`WindowSpec::decorations(false)`): their widgets are the chrome. A
//! widget moves its window through `EventCtx::move_window`, which the adapter hands to the
//! platform (winit's `drag_window`); the edges resize it. macOS keeps a borderless window's
//! edges itself (winit opens it `Borderless | Resizable`); elsewhere the adapter takes a press
//! within `EDGE` of the edge from the widgets and gives it to the platform's resize
//! (`drag_resize_window`), showing the resize cursor while the pointer is there.

use winit::window::ResizeDirection;
use zonus_ui::{CursorIcon, Point, Size};

/// How far in from a frameless window's edge a press resizes it, in logical pixels.
pub(crate) const EDGE: f32 = 5.0;

/// Whether the adapter resizes frameless windows from their edges itself.
pub(crate) const OWN_EDGES: bool = crate::platform::OWN_FRAMELESS_EDGES;

/// The edge (or corner) of a window of `size` that `p` is on, if any. A corner takes twice the
/// edge's reach along each side, so it is not a pixel to hunt for.
pub(crate) fn edge(size: Size, p: Point) -> Option<ResizeDirection> {
    let inside = p.x >= 0.0 && p.y >= 0.0 && p.x < size.w && p.y < size.h;
    if !inside {
        return None;
    }
    let near = |d: f32, reach: f32| d < reach;
    let (l, r, t, b) = (p.x, size.w - p.x, p.y, size.h - p.y);
    let corner = 2.0 * EDGE;
    use ResizeDirection as D;
    Some(match () {
        _ if near(t, EDGE) && near(l, corner) || near(l, EDGE) && near(t, corner) => D::NorthWest,
        _ if near(t, EDGE) && near(r, corner) || near(r, EDGE) && near(t, corner) => D::NorthEast,
        _ if near(b, EDGE) && near(l, corner) || near(l, EDGE) && near(b, corner) => D::SouthWest,
        _ if near(b, EDGE) && near(r, corner) || near(r, EDGE) && near(b, corner) => D::SouthEast,
        _ if near(t, EDGE) => D::North,
        _ if near(b, EDGE) => D::South,
        _ if near(l, EDGE) => D::West,
        _ if near(r, EDGE) => D::East,
        _ => return None,
    })
}

/// The smallest a window resized from its edge by the adapter gets, in logical pixels.
const MIN_SIDE: f64 = 100.0;

/// A frameless window resized from its edge by the adapter, not the platform: where it can't (a
/// Windows window without a sizing border, `platform::drop_frame_styles`). The window follows the
/// pointer, in physical screen pixels, until the button comes up.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Resizing {
    direction: ResizeDirection,
    /// Where the press was, on the screen.
    from: (f64, f64),
    /// The window's frame then: left, top, right, bottom.
    start: (f64, f64, f64, f64),
}

impl Resizing {
    /// A resize from `direction`'s edge, pressed at `at` in the window.
    pub(crate) fn begin(
        window: &dyn winit::window::Window,
        direction: ResizeDirection,
        at: winit::dpi::PhysicalPosition<f64>,
    ) -> Option<Self> {
        let o = window.outer_position().ok()?;
        let s = window.outer_size();
        let (x, y) = (f64::from(o.x), f64::from(o.y));
        Some(Self {
            direction,
            from: (x + at.x, y + at.y),
            start: (x, y, x + f64::from(s.width), y + f64::from(s.height)),
        })
    }

    /// The pointer at `at` in the window: the window's new frame placed.
    pub(crate) fn follow(
        &self,
        window: &dyn winit::window::Window,
        at: winit::dpi::PhysicalPosition<f64>,
    ) {
        let Ok(o) = window.outer_position() else {
            return;
        };
        let pointer = (f64::from(o.x) + at.x, f64::from(o.y) + at.y);
        let (l, t, r, b) = self.frame(pointer, MIN_SIDE * window.scale_factor());
        crate::platform::set_frame(
            window,
            l.round() as i32,
            t.round() as i32,
            (r - l).round() as i32,
            (b - t).round() as i32,
        );
    }

    /// The frame with the pointer at `pointer` on the screen, no side shorter than `min`: the
    /// edges that move follow it, the others stay.
    fn frame(&self, pointer: (f64, f64), min: f64) -> (f64, f64, f64, f64) {
        use ResizeDirection as D;
        let (dx, dy) = (pointer.0 - self.from.0, pointer.1 - self.from.1);
        let (mut l, mut t, mut r, mut b) = self.start;
        let d = self.direction;
        if matches!(d, D::West | D::NorthWest | D::SouthWest) {
            l = (l + dx).min(r - min);
        }
        if matches!(d, D::East | D::NorthEast | D::SouthEast) {
            r = (r + dx).max(l + min);
        }
        if matches!(d, D::North | D::NorthWest | D::NorthEast) {
            t = (t + dy).min(b - min);
        }
        if matches!(d, D::South | D::SouthWest | D::SouthEast) {
            b = (b + dy).max(t + min);
        }
        (l, t, r, b)
    }
}

/// The cursor that shows an edge's resize.
pub(crate) fn cursor(direction: ResizeDirection) -> CursorIcon {
    use ResizeDirection as D;
    match direction {
        D::East | D::West => CursorIcon::EwResize,
        D::North | D::South => CursorIcon::NsResize,
        D::NorthEast | D::SouthWest => CursorIcon::NeswResize,
        D::NorthWest | D::SouthEast => CursorIcon::NwseResize,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Size = Size { w: 300.0, h: 200.0 };

    #[test]
    fn the_edges_and_corners_of_a_frameless_window_resize_it_and_its_inside_does_not() {
        let at = |x, y| edge(SIZE, Point::new(x, y));
        assert_eq!(at(150.0, 100.0), None, "the middle");
        assert_eq!(at(150.0, EDGE), None, "just past the top edge's reach");
        assert_eq!(at(150.0, 1.0), Some(ResizeDirection::North));
        assert_eq!(at(150.0, 199.0), Some(ResizeDirection::South));
        assert_eq!(at(0.0, 100.0), Some(ResizeDirection::West));
        assert_eq!(at(298.0, 100.0), Some(ResizeDirection::East));
        assert_eq!(
            at(1.0, 8.0),
            Some(ResizeDirection::NorthWest),
            "a corner is wider"
        );
        assert_eq!(at(292.0, 1.0), Some(ResizeDirection::NorthEast));
        assert_eq!(at(2.0, 197.0), Some(ResizeDirection::SouthWest));
        assert_eq!(at(299.0, 199.0), Some(ResizeDirection::SouthEast));
        assert_eq!(at(-1.0, 100.0), None, "outside");
        assert_eq!(cursor(ResizeDirection::SouthEast), CursorIcon::NwseResize);
    }

    #[test]
    fn an_edge_resized_by_the_adapter_follows_the_pointer_and_the_other_edges_stay() {
        let at = |direction| Resizing {
            direction,
            from: (100.0, 200.0),
            start: (100.0, 200.0, 500.0, 800.0),
        };
        let west = at(ResizeDirection::West);
        assert_eq!(west.frame((80.0, 260.0), 50.0), (80.0, 200.0, 500.0, 800.0));
        assert_eq!(
            west.frame((480.0, 200.0), 50.0),
            (450.0, 200.0, 500.0, 800.0),
            "no narrower than the least"
        );
        let south_east = at(ResizeDirection::SouthEast);
        assert_eq!(
            south_east.frame((130.0, 240.0), 50.0),
            (100.0, 200.0, 530.0, 840.0)
        );
        let north = at(ResizeDirection::North);
        assert_eq!(
            north.frame((0.0, 150.0), 50.0),
            (100.0, 150.0, 500.0, 800.0)
        );
    }
}
