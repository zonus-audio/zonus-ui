//! A widget that tells the app its size from `layout` (Zonus's mixer, arrangement and piano roll
//! do: the app lays their content out for that size) is answered in the same frame: the platform
//! adapter lays the window out (`Ui::layout`), gives the app the actions, then paints
//! (`Ui::frame`). Painted in one go, each frame showed the content laid out for the size before,
//! a resize step late (the user, 2026-10-24: the mixer's items jumped as its height changed).

use std::time::Instant;

use zonus_ui::{
    LayoutCtx, PaintCtx, Primitive, Rect, Size, TextLayout, Widget, WidgetCtx, WidgetId, taffy,
    tokens,
};
use zonus_ui_testkit::Harness;

/// A panel whose text the app sets for the size the panel reported.
struct Panel {
    reported: Option<Size>,
    text: String,
    layout: Option<TextLayout>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Resized(Size);

impl Panel {
    fn set_text(&mut self, ctx: &mut WidgetCtx, text: String) {
        self.text = text;
        self.layout = None;
        ctx.request_layout();
    }
}

impl Widget for Panel {
    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        if self.reported != Some(size) {
            self.reported = Some(size);
            ctx.submit(Resized(size));
        }
        let style = ctx.theme().text(tokens::TEXT_BODY, Default::default());
        self.layout = Some(ctx.text_layout(&self.text, &style, None));
        ctx.request_paint();
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        if let Some(t) = &self.layout {
            ctx.text(t, zonus_ui::Point::ZERO);
        }
    }
}

/// What the panel's display list draws: the glyph count of its text.
fn glyphs(h: &Harness, id: WidgetId) -> usize {
    h.ui.display_list(id)
        .unwrap()
        .items()
        .iter()
        .map(|p| match p {
            Primitive::Text { runs, .. } => runs.iter().map(|r| r.glyphs.len()).sum(),
            _ => 0,
        })
        .sum()
}

/// The app: the text for a size is its height, as digits.
fn answer(h: &mut Harness, id: WidgetId) -> bool {
    let mut answered = false;
    for a in h.ui.take_actions() {
        if let Some(&Resized(size)) = a.get::<Resized>() {
            let text = "8".repeat(size.h as usize / 10);
            h.ui.with_widget::<Panel, _>(id, |p, ctx| p.set_text(ctx, text));
            answered = true;
        }
    }
    answered
}

#[test]
fn a_size_reported_from_layout_is_answered_before_the_frame_is_painted() {
    let mut h = Harness::new(Size::new(300.0, 200.0));
    let panel = Panel {
        reported: None,
        text: String::new(),
        layout: None,
    };
    let id = h.add_styled(
        panel,
        taffy::Style {
            size: taffy::Size {
                width: taffy::Dimension::percent(1.0),
                height: taffy::Dimension::percent(1.0),
            },
            ..taffy::Style::DEFAULT
        },
    );
    answer(&mut h, id);
    h.frame();
    assert_eq!(glyphs(&h, id), 20, "200 px: twenty digits");
    // A resize step, as the platform adapter runs it: lay out, answer, paint.
    h.ui.resize_window(h.window, Size::new(300.0, 120.0), 1.0);
    let now = Instant::now();
    assert!(h.ui.layout(h.window, now), "the resize laid the window out");
    assert!(
        answer(&mut h, id),
        "the panel reported its new size from the layout"
    );
    let report = h.ui.frame(h.window, now);
    assert_eq!(
        glyphs(&h, id),
        12,
        "the frame painted the content for the new size, not the old"
    );
    assert!(
        report.moved.contains(&id),
        "the frame reports what the early layout moved: {:?}",
        report.moved
    );
    assert_eq!(h.ui.rect(id).unwrap(), Rect::new(0.0, 0.0, 300.0, 120.0));
    // Nothing to lay out: no layout, nothing reported.
    assert!(!h.ui.layout(h.window, now));
}
