//! Text turned a quarter turn (lane J, 2026-10-23: the C++ mixer draws a separator's caption
//! rotated): `PaintCtx::text_turned` and `Label::turned`. The turned label measures as its
//! upright text's box turned on its side; it is hit and read by assistive technologies as its own
//! rectangle, the text its value as before.

use zonus_ui::{Label, Primitive, Size, TextTurn, accesskit, taffy};
use zonus_ui_testkit::Harness;

/// Its measured size, not stretched by the row.
fn free() -> taffy::Style {
    taffy::Style {
        align_self: Some(taffy::AlignItems::START),
        ..Default::default()
    }
}

fn sizes(turn: TextTurn) -> (Size, Size, Vec<Primitive>, Vec<Primitive>) {
    let mut h = Harness::new(Size::new(300.0, 300.0));
    let upright = h.add_styled(Label::new("Drums bus"), free());
    let turned = h.add_styled(Label::new("Drums bus").turned(turn), free());
    h.frame();
    let list = |id| h.ui.display_list(id).unwrap().items().to_vec();
    (
        h.ui.rect(upright).unwrap().size(),
        h.ui.rect(turned).unwrap().size(),
        list(upright),
        list(turned),
    )
}

#[test]
fn a_turned_label_takes_its_text_s_box_on_its_side() {
    for turn in [TextTurn::Clockwise, TextTurn::CounterClockwise] {
        let (up, side, up_list, list) = sizes(turn);
        // The layout snaps each to the pixel grid where it sits: within a pixel.
        assert!(
            (side.w - up.h).abs() <= 1.0 && (side.h - up.w).abs() <= 1.0,
            "{turn:?}: {side:?} is not the upright {up:?} turned"
        );
        let [Primitive::Text { rect: box_up, .. }] = up_list.as_slice() else {
            panic!("one text: {up_list:?}");
        };
        let [Primitive::Text { rect, turn: t, .. }] = list.as_slice() else {
            panic!("one text: {list:?}");
        };
        assert_eq!(*t, turn);
        assert_eq!(
            (rect.x, rect.y, rect.w, rect.h),
            (0.0, 0.0, box_up.h, box_up.w),
            "the text's own box, exactly"
        );
    }
}

#[test]
fn an_upright_label_stays_upright_and_a_turned_one_is_read_as_before() {
    let (_, _, _, list) = sizes(TextTurn::Upright);
    assert!(matches!(
        list.as_slice(),
        [Primitive::Text {
            turn: TextTurn::Upright,
            ..
        }]
    ));
    let mut h = Harness::new(Size::new(300.0, 300.0));
    h.add_styled(Label::new("Drums bus").turned(TextTurn::Clockwise), free());
    let node = h.access().get(accesskit::Role::Label, None);
    assert_eq!(node.node.value(), Some("Drums bus"));
    let b = node.bounds.unwrap();
    assert!(b.h > b.w, "its bounds are the turned box: {b:?}");
}
