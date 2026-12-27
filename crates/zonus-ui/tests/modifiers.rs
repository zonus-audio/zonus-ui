//! The modifiers held now (`Ui::modifiers`): what an app reads when an action arrives, as the C++
//! app reads `ModifierKeys::getCurrentModifiers()` -- "Add MIDI Clip Here", with Cmd at the
//! playhead. The `Ui` keeps the last state it saw, from pointer and key events and from the
//! platform's own reports of a change (`Ui::set_modifiers`), so a modifier pressed with the
//! pointer still counts.

use zonus_ui::{
    CursorIcon, EventCtx, Menu, MenuAction, MenuCommand, Modifiers, Placement, Point,
    PointerButton, PointerEvent, PointerKind, Rect, Size, Widget,
};
use zonus_ui_testkit::{Harness, fixed};

const HERE: u32 = 7;

/// Opens a one-item menu on a right press.
struct Owner;

impl Widget for Owner {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if e.kind == PointerKind::Down(PointerButton::Secondary) {
            let at = ctx.local(e.pos);
            let menu = Menu::new().command(MenuCommand::new(HERE, "Add MIDI Clip Here"));
            ctx.show_menu(menu, Rect::new(at.x, at.y, 0.0, 0.0), Placement::At);
            ctx.set_handled();
        }
    }
}

const META: Modifiers = Modifiers {
    shift: false,
    ctrl: false,
    alt: false,
    meta: true,
};

#[test]
fn the_modifiers_held_when_a_menu_item_is_chosen_are_there_for_the_app() {
    let mut h = Harness::new(Size::new(400.0, 300.0));
    h.add_styled(Owner, fixed(400.0, 300.0));
    assert_eq!(h.ui.modifiers(), Modifiers::default());
    h.right_click(Point::new(50.0, 50.0));
    // Cmd held while the item is clicked.
    h.hold(META);
    h.click(Point::new(70.0, 62.0));
    assert_eq!(h.actions::<MenuAction>(), [MenuAction::Chosen(HERE)]);
    assert_eq!(h.ui.modifiers(), META, "read as the action is handled");
    h.release_modifiers();
    h.move_to(Point::new(10.0, 10.0));
    assert_eq!(h.ui.modifiers(), Modifiers::default(), "let go");
}

#[test]
fn the_platform_reports_a_modifier_change_with_no_event_of_its_own() {
    let mut h = Harness::new(Size::new(100.0, 100.0));
    h.ui.set_modifiers(META);
    assert_eq!(h.ui.modifiers(), META);
    h.ui.set_modifiers(Modifiers::default());
    assert_eq!(h.ui.modifiers(), Modifiers::default());
}

const SHIFT: Modifiers = Modifiers {
    shift: true,
    ctrl: false,
    alt: false,
    meta: false,
};

/// A lane of points: ⇧ makes its cursor the add-point tool, followed with no pointer movement.
#[derive(Default)]
struct Lane {
    heard: std::rc::Rc<std::cell::RefCell<Vec<Modifiers>>>,
}

impl Widget for Lane {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if e.kind == PointerKind::Down(PointerButton::Primary) {
            ctx.capture_pointer();
        }
    }

    fn on_modifiers(&mut self, ctx: &mut EventCtx, modifiers: Modifiers) {
        if ctx.phase() != zonus_ui::Phase::Target {
            return;
        }
        self.heard.borrow_mut().push(modifiers);
        ctx.set_cursor(modifiers.shift.then_some(CursorIcon::AddPoint));
    }
}

/// C++ `modifierKeysChanged` -> `updateMouseCursor` (lane A's ⇧ point tool): a bare modifier
/// press or release reaches the widget under the pointer, and the cursor follows at once.
#[test]
fn a_bare_modifier_change_reaches_the_widget_under_the_pointer_and_its_cursor_follows() {
    let mut h = Harness::new(Size::new(400.0, 300.0));
    let heard = std::rc::Rc::default();
    let left = h.add_styled(
        Lane {
            heard: std::rc::Rc::clone(&heard),
        },
        fixed(200.0, 300.0),
    );
    let other = std::rc::Rc::<std::cell::RefCell<Vec<Modifiers>>>::default();
    h.add_styled(
        Lane {
            heard: std::rc::Rc::clone(&other),
        },
        fixed(200.0, 300.0),
    );
    assert_eq!(h.ui.rect(left).unwrap().x, 0.0);
    h.move_to(Point::new(50.0, 50.0));
    h.hold(SHIFT);
    assert_eq!(
        *heard.borrow(),
        [SHIFT],
        "heard by the widget under the pointer"
    );
    assert!(other.borrow().is_empty(), "not by one elsewhere");
    assert_eq!(
        h.ui.cursor(h.window),
        CursorIcon::AddPoint,
        "with no pointer movement"
    );
    h.hold(SHIFT);
    assert_eq!(heard.borrow().len(), 1, "no change, nothing heard");
    h.release_modifiers();
    assert_eq!(*heard.borrow(), [SHIFT, Modifiers::default()]);
    assert_eq!(h.ui.cursor(h.window), CursorIcon::Default);
    // A widget holding the pointer hears it wherever the pointer is.
    h.press(PointerButton::Primary, Point::new(50.0, 50.0));
    h.move_to(Point::new(300.0, 50.0));
    h.hold(SHIFT);
    assert_eq!(heard.borrow().last(), Some(&SHIFT), "the captured widget");
    assert!(other.borrow().is_empty(), "not the one under the pointer");
    h.release(PointerButton::Primary, Point::new(300.0, 50.0));
}

/// The point tool's two cursors are drawn by the toolkit: a white diamond with a black outline and
/// a minus, or a plus for add (C++ `EditToolCursors`), at twice the size for a 2x screen, the hot
/// spot at the centre.
#[test]
fn the_point_tools_cursors_are_drawn_by_the_toolkit_with_their_hot_spot_at_the_centre() {
    for (icon, plus) in [
        (CursorIcon::AddPoint, true),
        (CursorIcon::RemovePoint, false),
    ] {
        let image = icon.image(2.0).expect("a drawn cursor");
        assert_eq!((image.width, image.height), (40, 40), "{icon:?} at 2x");
        assert_eq!(image.hotspot, (20, 20), "the centre, in pixels");
        assert_eq!(image.rgba.len(), 40 * 40 * 4);
        let px = |x: usize, y: usize| {
            let i = (y * 40 + x) * 4;
            [
                image.rgba[i],
                image.rgba[i + 1],
                image.rgba[i + 2],
                image.rgba[i + 3],
            ]
        };
        assert_eq!(px(0, 0)[3], 0, "transparent round the diamond");
        assert_eq!(px(20, 20), [0, 0, 0, 255], "the bar's black at the centre");
        // Along the horizontal bar's half-width (0.42 r, r = 12 px), then the diamond's white.
        assert_eq!(px(16, 20), [0, 0, 0, 255], "the horizontal bar");
        assert_eq!(
            px(20, 16)[0..3],
            if plus { [0, 0, 0] } else { [255, 255, 255] }
        );
        let small = icon.image(1.0).expect("at 1x");
        assert_eq!(
            (small.width, small.height, small.hotspot),
            (20, 20, (10, 10))
        );
    }
    assert!(
        CursorIcon::Crosshair.image(2.0).is_none(),
        "a platform cursor is not drawn"
    );
}
