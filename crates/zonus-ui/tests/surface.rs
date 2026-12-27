//! GPU surfaces: a widget can give part of the window to the app's own GPU drawing (the timeline).
//! The toolkit only reserves the rectangle, in paint order, and asks for a frame when the app says
//! its drawing changed; what is drawn there is the renderer's and the app's business.

use std::time::Instant;

use zonus_ui::{Container, Primitive, Rect, Size, SurfaceView, Ui, accesskit, taffy};

#[test]
fn a_surface_view_reserves_its_rectangle_for_the_apps_drawing() {
    let now = Instant::now();
    let mut ui = Ui::new(now);
    let a = ui.new_surface();
    let b = ui.new_surface();
    assert_ne!(a, b, "every surface has its own id");
    let win = ui.add_window(Container::new(), Size::new(300.0, 200.0), 1.0);
    let root = ui.root(win).unwrap();
    let style = taffy::Style {
        size: taffy::Size {
            width: taffy::Dimension::length(200.0),
            height: taffy::Dimension::length(100.0),
        },
        ..Default::default()
    };
    let view = ui
        .add_child_styled(root, SurfaceView::new(a).with_label("Timeline"), style)
        .unwrap();
    ui.frame(win, now);
    let items = ui.display_list(view).unwrap().items().to_vec();
    assert_eq!(
        items,
        [Primitive::Surface {
            rect: Rect::new(0.0, 0.0, 200.0, 100.0),
            surface: a,
        }]
    );
    let full = ui.access_update(win, true).unwrap();
    let node = full
        .nodes
        .iter()
        .find(|(id, _)| *id == view.access_id())
        .unwrap();
    assert_eq!(node.1.role(), accesskit::Role::Group);
    assert_eq!(node.1.label(), Some("Timeline"));

    // The app's drawing changed: the window needs a frame, though no widget did.
    assert!(!ui.needs_frame(win));
    ui.invalidate_surface(a);
    assert!(ui.needs_frame(win));
    ui.frame(win, now);
    assert!(!ui.needs_frame(win));
    ui.invalidate_surface(b);
    assert!(
        !ui.needs_frame(win),
        "a surface no widget shows asks for nothing"
    );
}
