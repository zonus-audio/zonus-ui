//! A widget reads where its children were laid out, in its own coordinates (lane I, 2026-10-24:
//! a toolbar edited in place, C++ `ToolbarStripEditing`, finds the item under a press and the
//! insertion point at the items' midpoints, and paints a marker there).

use std::cell::RefCell;
use std::rc::Rc;

use zonus_ui::{
    Container, EventCtx, PaintCtx, Point, PointerEvent, PointerKind, Rect, Size, Widget, WidgetId,
    taffy,
};
use zonus_ui_testkit::{Harness, fixed};

type Seen = Rc<RefCell<Vec<(String, Vec<Option<Rect>>)>>>;

/// A row of three 40x20 items, 10 px apart and 5 px in; it records its children's rectangles,
/// and the rectangle of a widget that is not its child, as each context sees them.
struct Strip {
    seen: Seen,
    stranger: Rc<RefCell<Option<WidgetId>>>,
}

impl Strip {
    fn rects(
        &self,
        children: Vec<WidgetId>,
        rect: impl Fn(WidgetId) -> Option<Rect>,
    ) -> Vec<Option<Rect>> {
        let mut out: Vec<Option<Rect>> = children.into_iter().map(&rect).collect();
        out.push(self.stranger.borrow().and_then(rect));
        out
    }
}

impl Widget for Strip {
    fn layout_with_taffy(&self) -> bool {
        true
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if e.kind == PointerKind::Move {
            let r = self.rects(ctx.children(), |c| ctx.child_rect(c));
            self.seen.borrow_mut().push(("pointer".into(), r));
        }
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let r = self.rects(ctx.children(), |c| ctx.child_rect(c));
        self.seen.borrow_mut().push(("paint".into(), r));
    }
}

#[test]
fn a_widget_reads_its_childrens_rectangles_in_its_own_coordinates() {
    let seen: Seen = Rc::default();
    let stranger = Rc::new(RefCell::new(None));
    let mut h = Harness::new(Size::new(300.0, 100.0));
    let strip = h.add_styled(
        Strip {
            seen: seen.clone(),
            stranger: stranger.clone(),
        },
        taffy::Style {
            size: taffy::Size {
                width: taffy::Dimension::length(200.0),
                height: taffy::Dimension::length(30.0),
            },
            margin: taffy::Rect {
                left: taffy::LengthPercentageAuto::length(50.0),
                right: taffy::LengthPercentageAuto::length(0.0),
                top: taffy::LengthPercentageAuto::length(20.0),
                bottom: taffy::LengthPercentageAuto::length(0.0),
            },
            padding: taffy::Rect {
                left: taffy::LengthPercentage::length(5.0),
                right: taffy::LengthPercentage::length(0.0),
                top: taffy::LengthPercentage::length(5.0),
                bottom: taffy::LengthPercentage::length(0.0),
            },
            gap: taffy::Size {
                width: taffy::LengthPercentage::length(10.0),
                height: taffy::LengthPercentage::length(0.0),
            },
            ..Default::default()
        },
    );
    for _ in 0..3 {
        h.ui.add_child_styled(strip, Container::new(), fixed(40.0, 20.0))
            .unwrap();
    }
    *stranger.borrow_mut() = Some(h.add_styled(Container::new(), fixed(10.0, 10.0)));
    h.frame();
    // A paint after the items are placed: the marker's paint, as a drag over the strip asks.
    h.ui.with_widget::<Strip, _>(strip, |_, ctx| ctx.request_paint());
    h.frame();
    h.move_to(Point::new(70.0, 30.0));
    let want = vec![
        Some(Rect::new(5.0, 5.0, 40.0, 20.0)),
        Some(Rect::new(55.0, 5.0, 40.0, 20.0)),
        Some(Rect::new(105.0, 5.0, 40.0, 20.0)),
        None,
    ];
    let seen = seen.borrow();
    for kind in ["paint", "pointer"] {
        let (_, got) = seen.iter().rev().find(|s| s.0 == kind).expect(kind);
        assert_eq!(
            got, &want,
            "{kind}: the strip's own coordinates, None for a stranger"
        );
    }
}
