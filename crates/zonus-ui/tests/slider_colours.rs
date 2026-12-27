//! A slider's own colours (v0.65.0): the fill and the thumb in a colour the app computes (the
//! piano roll's Velocity slider tinted by its value), each falling back to the theme's token when
//! unset. The groove and the thumb's edge stay the theme's.

use zonus_ui::{
    Axis, Colour, Paint, PaintCtx, Primitive, Rect, Size, Slider, SliderColours, SliderLook,
    ValueRange, Widget, WidgetState, paint_slider_in, tokens,
};
use zonus_ui_testkit::{Harness, fixed};

fn rects(items: &[Primitive]) -> Vec<(Rect, Colour)> {
    items
        .iter()
        .filter_map(|p| match p {
            Primitive::Rect {
                rect,
                fill: Paint::Solid(c),
                ..
            } => Some((*rect, *c)),
            _ => None,
        })
        .collect()
}

fn slider() -> Slider {
    Slider::horizontal("Velocity", ValueRange::new(0.0, 127.0, 100.0), 64.0)
}

/// The groove, fill and thumb colours of a slider widget.
fn drawn(h: &Harness, id: zonus_ui::WidgetId) -> [Colour; 3] {
    let r = rects(h.ui.display_list(id).unwrap().items());
    let [g, f, t] = r.as_slice() else {
        panic!("a groove, a fill and a thumb: {r:?}");
    };
    [g.1, f.1, t.1]
}

#[test]
fn an_unset_colour_falls_back_to_the_theme() {
    let theme = zonus_ui::Theme::neutral();
    let c = |t| theme.colour(t, WidgetState::default());
    let (h, id) = Harness::single(slider(), Size::new(200.0, 40.0), fixed(140.0, 30.0));
    let got = drawn(&h, id);
    println!("unset: {got:?}");
    assert_eq!(
        got,
        [
            c(tokens::SLIDER_GROOVE),
            c(tokens::SLIDER_FILL),
            c(tokens::SLIDER_THUMB)
        ]
    );
}

#[test]
fn a_set_fill_and_thumb_replace_the_themes_and_the_groove_stays() {
    let theme = zonus_ui::Theme::neutral();
    let fill = Colour::rgb(0x2e9e4a);
    let thumb = Colour::rgb(0xe0a020);
    let (h, id) = Harness::single(
        slider().with_colours(SliderColours {
            fill: Some(fill),
            thumb: Some(thumb),
        }),
        Size::new(200.0, 40.0),
        fixed(140.0, 30.0),
    );
    let got = drawn(&h, id);
    println!("set: {got:?} wanted fill {fill:?}, thumb {thumb:?}");
    assert_eq!(
        got,
        [
            theme.colour(tokens::SLIDER_GROOVE, WidgetState::default()),
            fill,
            thumb
        ]
    );
}

#[test]
fn only_the_part_that_is_set_changes_and_the_app_can_change_it_live() {
    let theme = zonus_ui::Theme::neutral();
    let base = theme.colour(tokens::SLIDER_THUMB, WidgetState::default());
    let fill = Colour::rgb(0xaa3333);
    let (mut h, id) = Harness::single(
        slider().with_colours(SliderColours {
            fill: Some(fill),
            thumb: None,
        }),
        Size::new(200.0, 40.0),
        fixed(140.0, 30.0),
    );
    let got = drawn(&h, id);
    println!("fill only: {got:?}");
    assert_eq!((got[1], got[2]), (fill, base));
    let next = Colour::rgb(0x3355cc);
    h.ui.with_widget::<Slider, _>(id, |s, ctx| {
        s.set_colours(
            ctx,
            SliderColours {
                fill: Some(next),
                thumb: Some(next),
            },
        )
    });
    h.frame();
    let got = drawn(&h, id);
    println!("retinted: {got:?}");
    assert_eq!((got[1], got[2]), (next, next));
    h.ui.with_widget::<Slider, _>(id, |s, ctx| s.set_colours(ctx, SliderColours::default()));
    h.frame();
    let got = drawn(&h, id);
    println!("cleared: {got:?}");
    assert_eq!(
        got[1],
        theme.colour(tokens::SLIDER_FILL, WidgetState::default())
    );
}

#[test]
fn a_disabled_slider_keeps_its_tint() {
    // The app dims the colour it passes; the toolkit does not second-guess it.
    let fill = Colour::rgb(0x2e9e4a);
    let (h, id) = Harness::single(
        slider()
            .with_colours(SliderColours {
                fill: Some(fill),
                thumb: None,
            })
            .disabled(),
        Size::new(200.0, 40.0),
        fixed(140.0, 30.0),
    );
    let got = drawn(&h, id);
    println!("disabled: {got:?}");
    assert_eq!(got[1], fill);
}

#[test]
fn paint_slider_in_takes_the_colours_for_a_view_that_paints_itself() {
    struct P(SliderColours);
    impl Widget for P {
        fn paint(&mut self, ctx: &mut PaintCtx) {
            paint_slider_in(
                ctx,
                Rect::new(10.0, 4.0, 112.0, 20.0),
                Axis::Horizontal,
                0.5,
                SliderLook::PLAIN,
                WidgetState::default(),
                &self.0,
            );
        }
    }
    let fill = Colour::rgb(0x112233);
    let thumb = Colour::rgb(0x445566);
    let (h, id) = Harness::single(
        P(SliderColours {
            fill: Some(fill),
            thumb: Some(thumb),
        }),
        Size::new(200.0, 40.0),
        fixed(140.0, 30.0),
    );
    let got = drawn(&h, id);
    println!("paint_slider_in: {got:?}");
    assert_eq!((got[1], got[2]), (fill, thumb));
}
