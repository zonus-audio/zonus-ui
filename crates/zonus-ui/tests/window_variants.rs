//! A theme's variants (lane G, 2026-10-23: a floating dock window a step lighter than the main
//! window): a theme file names, per variant, the tokens that differ; a window shown in a variant
//! resolves every token through it, the toolkit's widgets and the app's alike, its texts laid out
//! again; switching the theme brings the new theme's variant.

use zonus_ui::{
    Colour, Container, Label, PaintCtx, Primitive, Size, Theme, ThemeSet, Widget, WidgetState,
    tokens,
};
use zonus_ui_testkit::{Harness, fixed};

const S: WidgetState = WidgetState {
    hovered: false,
    pressed: false,
    focused: false,
    disabled: false,
    selected: false,
    checked: false,
};

const FILE: &str = r##"{
    "name": "Night",
    "base": "neutral",
    "colours": { "panel": "#202228" },
    "text": { "text.body": { "colour": "#c0c0c0" } },
    "variants": {
        "floating": {
            "colours": { "panel": "#2c2f37" },
            "text": { "text.body": { "colour": "#e0e0e0" } }
        }
    }
}"##;

fn night() -> Theme {
    ThemeSet::new(Theme::neutral())
        .parse(FILE, "night")
        .unwrap()
        .0
}

#[test]
fn a_theme_file_names_what_a_variant_changes_and_the_rest_is_the_themes() {
    let t = night();
    let floating = t.variant("floating");
    assert_eq!(floating.colour(tokens::PANEL, S), Colour::rgb(0x2c2f37));
    assert_eq!(
        t.colour(tokens::PANEL, S),
        Colour::rgb(0x202228),
        "the theme itself unchanged"
    );
    assert_eq!(
        floating.text(tokens::TEXT_BODY, S).colour,
        Colour::rgb(0xe0e0e0)
    );
    assert_eq!(
        floating.colour(tokens::FIELD_BORDER, S),
        t.colour(tokens::FIELD_BORDER, S),
        "what the variant does not name is the theme's"
    );
    assert_eq!(
        t.variant("nothing"),
        t.variant("nothing").variant("nothing")
    );
    assert_eq!(
        t.variant("nothing").colour(tokens::PANEL, S),
        t.colour(tokens::PANEL, S),
        "an unknown variant is the theme"
    );
    // Written back and read again, the variant is kept.
    let again = ThemeSet::new(Theme::neutral())
        .parse(&t.to_json(), "again")
        .unwrap()
        .0;
    assert_eq!(
        again.variant("floating").colour(tokens::PANEL, S),
        Colour::rgb(0x2c2f37)
    );
}

/// Paints the panel colour over itself.
struct Panel;

impl Widget for Panel {
    fn paint(&mut self, ctx: &mut PaintCtx) {
        let c = ctx.colour(tokens::PANEL, ctx.state());
        ctx.fill(ctx.bounds(), c);
    }
}

fn fill(h: &Harness, id: zonus_ui::WidgetId) -> Colour {
    h.ui.display_list(id)
        .unwrap()
        .items()
        .iter()
        .find_map(|p| match p {
            Primitive::Rect {
                fill: zonus_ui::Paint::Solid(c),
                ..
            } => Some(*c),
            _ => None,
        })
        .expect("painted")
}

fn text_colour(h: &Harness, id: zonus_ui::WidgetId) -> Colour {
    h.ui.display_list(id)
        .unwrap()
        .items()
        .iter()
        .find_map(|p| match p {
            Primitive::Text { runs, .. } => runs.first().map(|r| r.colour),
            _ => None,
        })
        .expect("a text")
}

#[test]
fn a_window_in_a_variant_resolves_every_token_through_it() {
    let mut h = Harness::new(Size::new(200.0, 100.0));
    h.ui.set_theme(night());
    let main = h.add_styled(Panel, fixed(50.0, 50.0));
    let float = h.add_window(Container::new(), Size::new(200.0, 100.0), 1.0);
    let root = h.ui.root(float).unwrap();
    let panel =
        h.ui.add_child_styled(root, Panel, fixed(50.0, 50.0))
            .unwrap();
    let label =
        h.ui.add_child_styled(root, Label::new("Bus"), fixed(80.0, 20.0))
            .unwrap();
    h.frame();
    assert_eq!(fill(&h, panel), Colour::rgb(0x202228));

    h.ui.set_window_variant(float, Some("floating"));
    h.frame();
    assert_eq!(fill(&h, panel), Colour::rgb(0x2c2f37), "the app's widget");
    assert_eq!(
        text_colour(&h, label),
        Colour::rgb(0xe0e0e0),
        "a toolkit label, its text laid out again"
    );
    assert_eq!(
        fill(&h, main),
        Colour::rgb(0x202228),
        "the main window as it was"
    );
    assert_eq!(
        h.ui.window_theme(float).colour(tokens::PANEL, S),
        Colour::rgb(0x2c2f37),
        "the adapter's clear colour and frame read it"
    );

    // Another theme: its own floating values.
    h.ui.set_theme(Theme::neutral());
    h.frame();
    assert_eq!(
        fill(&h, panel),
        Theme::neutral()
            .variant("floating")
            .colour(tokens::PANEL, S),
        "the neutral theme's floating panel"
    );
    assert_ne!(fill(&h, panel), Theme::neutral().colour(tokens::PANEL, S));
    // A theme without the variant: its own values.
    h.ui.set_theme(Theme::new("Plain").with_colour(tokens::PANEL, Colour::rgb(0x101010)));
    h.frame();
    assert_eq!(
        fill(&h, panel),
        Colour::rgb(0x101010),
        "no variant: the theme's"
    );

    h.ui.set_theme(night());
    h.ui.set_window_variant(float, None);
    h.frame();
    assert_eq!(fill(&h, panel), Colour::rgb(0x202228), "back to the theme");
    assert_eq!(text_colour(&h, label), Colour::rgb(0xc0c0c0));
}
