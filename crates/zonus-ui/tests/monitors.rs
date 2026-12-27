//! The monitors (`Monitor`, from the platform adapter's `Shell::monitors`): which one a point or a
//! window is on, and a window's place kept inside a work area (`Rect::kept_inside`) -- what an app
//! does before it opens a window `at` a place, as the C++ app keeps its call-outs on the screen.
//! Screen coordinates, logical pixels, the space of `WindowSpec::at`.

use zonus_ui::{Monitor, Point, Rect, monitor_at, monitor_for};

/// A laptop's screen, and a 5K above it and to the left, as on the user's desk.
fn desk() -> Vec<Monitor> {
    vec![
        Monitor {
            rect: Rect::new(0.0, 0.0, 1728.0, 1117.0),
            work_area: Rect::new(0.0, 33.0, 1728.0, 1084.0),
            scale: 2.0,
        },
        Monitor {
            rect: Rect::new(-437.0, -1440.0, 2560.0, 1440.0),
            work_area: Rect::new(-437.0, -1440.0, 2560.0, 1440.0),
            scale: 2.0,
        },
    ]
}

#[test]
fn a_point_is_on_the_monitor_holding_it_or_the_nearest() {
    let d = desk();
    assert_eq!(monitor_at(&d, Point::new(100.0, 100.0)), Some(&d[0]));
    assert_eq!(monitor_at(&d, Point::new(2000.0, -10.0)), Some(&d[1]));
    // Off every screen (a layout from another machine): the nearest.
    assert_eq!(monitor_at(&d, Point::new(2500.0, 1000.0)), Some(&d[0]));
    assert_eq!(monitor_at(&d, Point::new(0.0, -3000.0)), Some(&d[1]));
    assert_eq!(monitor_at(&[], Point::ZERO), None);
}

#[test]
fn a_window_is_on_the_monitor_it_covers_most() {
    let d = desk();
    // Mostly on the 5K, a little on the laptop.
    let w = Rect::new(100.0, -300.0, 400.0, 400.0);
    assert_eq!(monitor_for(&d, w), Some(&d[1]));
    let w = Rect::new(100.0, -100.0, 400.0, 400.0);
    assert_eq!(monitor_for(&d, w), Some(&d[0]));
}

#[test]
fn a_place_is_kept_inside_a_work_area() {
    let area = desk()[0].work_area;
    // Beside a window at the right edge: moved back in, its size kept.
    let r = Rect::new(1700.0, 198.0, 480.0, 400.0).kept_inside(area);
    assert_eq!(r, Rect::new(1248.0, 198.0, 480.0, 400.0));
    // Under the menu bar: moved down below it.
    assert_eq!(
        Rect::new(10.0, 0.0, 100.0, 100.0).kept_inside(area),
        Rect::new(10.0, 33.0, 100.0, 100.0)
    );
    // Larger than the area: as large as it.
    assert_eq!(
        Rect::new(-50.0, 0.0, 3000.0, 2000.0).kept_inside(area),
        area
    );
    // Inside already: unchanged.
    let inside = Rect::new(100.0, 100.0, 300.0, 200.0);
    assert_eq!(inside.kept_inside(area), inside);
}
