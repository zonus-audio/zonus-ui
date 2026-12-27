//! A disabled slider and combo, and their tooltips (lane G, 2026-10-23: C++ `FxChainPanel`
//! disables the Mix slider and the channel-window combo on a frozen track, and words their
//! tooltips). Disabled, a control takes no pointer, key or assistive technology's action, gives
//! up the focus and is skipped by Tab, draws its `:disabled` tokens and says so to AccessKit.

use zonus_ui::{
    Combo, ComboAction, NamedKey, Point, Primitive, Size, Slider, ValueAction, ValueRange, Widget,
    WidgetId, accesskit,
};
use zonus_ui_testkit::{Harness, fixed};

fn centre(h: &Harness, id: WidgetId) -> Point {
    let r = h.ui.rect(id).unwrap();
    Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0)
}

fn slider() -> (Harness, WidgetId) {
    let mut h = Harness::new(Size::new(300.0, 100.0));
    let s = h.add_styled(
        Slider::horizontal("Mix", ValueRange::new(0.0, 1.0, 1.0), 0.5)
            .with_tooltip("Dry / wet mix of this block"),
        fixed(200.0, 24.0),
    );
    (h, s)
}

/// The colours a widget's display list draws, in order.
fn colours(h: &Harness, id: WidgetId) -> Vec<u32> {
    h.ui.display_list(id)
        .unwrap()
        .items()
        .iter()
        .filter_map(|p| match p {
            Primitive::Rect {
                fill: zonus_ui::Paint::Solid(c),
                ..
            } => Some(c.0),
            _ => None,
        })
        .collect()
}

#[test]
fn a_disabled_slider_takes_nothing_and_says_so() {
    let (mut h, s) = slider();
    let enabled = colours(&h, s);
    h.focus(s);
    h.ui.with_widget::<Slider, _>(s, |w, ctx| w.set_enabled(ctx, false));
    h.frame();
    assert_eq!(h.ui.focused(h.window), None, "gave up the focus");
    assert_ne!(colours(&h, s), enabled, "drawn with its :disabled tokens");
    let at = centre(&h, s);
    h.drag(at, Point::new(at.x + 60.0, at.y), 6);
    h.key(NamedKey::Tab);
    h.key(NamedKey::ArrowRight);
    h.access_action(
        accesskit::Role::Slider,
        Some("Mix"),
        accesskit::Action::Increment,
        None,
    );
    assert!(
        h.actions::<ValueAction>().is_empty(),
        "no drag, key or Increment"
    );
    assert_eq!(h.ui.widget::<Slider>(s).unwrap().value(), 0.5);
    assert!(
        h.access()
            .get(accesskit::Role::Slider, Some("Mix"))
            .node
            .is_disabled()
    );

    h.ui.with_widget::<Slider, _>(s, |w, ctx| w.set_enabled(ctx, true));
    h.move_to(Point::new(290.0, 90.0));
    h.frame();
    assert_eq!(
        colours(&h, s),
        enabled,
        "enabled again (the pointer off it)"
    );
    h.drag(at, Point::new(at.x + 60.0, at.y), 6);
    assert!(!h.actions::<ValueAction>().is_empty(), "and dragged");
}

#[test]
fn a_disabled_combo_neither_opens_nor_steps() {
    let mut h = Harness::new(Size::new(300.0, 200.0));
    let c = h.add_styled(
        Combo::new(&["Off", "1-2", "3-4"], 0)
            .with_label("Channels")
            .with_tooltip("The block's channel window")
            .disabled(),
        fixed(120.0, 28.0),
    );
    let at = centre(&h, c);
    h.click(at);
    assert!(h.ui.popups(h.window).is_empty(), "no list");
    h.ui.focus(c);
    h.key(NamedKey::ArrowDown);
    h.access_action(
        accesskit::Role::ComboBox,
        Some("Channels"),
        accesskit::Action::Expand,
        None,
    );
    assert!(h.ui.popups(h.window).is_empty());
    assert!(h.actions::<ComboAction>().is_empty());
    assert!(
        h.access()
            .get(accesskit::Role::ComboBox, Some("Channels"))
            .node
            .is_disabled()
    );

    h.ui.with_widget::<Combo, _>(c, |w, ctx| w.set_enabled(ctx, true));
    h.frame();
    h.click(at);
    assert_eq!(h.ui.popups(h.window).len(), 1, "enabled, it opens");
}

#[test]
fn sliders_and_combos_have_tooltips_the_app_can_change() {
    let (mut h, s) = slider();
    let tip = |h: &Harness, id| h.ui.widget::<Slider>(id).unwrap().tooltip();
    assert_eq!(tip(&h, s).as_deref(), Some("Dry / wet mix of this block"));
    h.ui.with_widget::<Slider, _>(s, |w, ctx| w.set_tooltip(ctx, Some("Return level".into())));
    assert_eq!(tip(&h, s).as_deref(), Some("Return level"));
    let c = h.add_styled(
        Combo::new(&["Off"], 0).with_tooltip("Window"),
        fixed(80.0, 28.0),
    );
    assert_eq!(
        h.ui.widget::<Combo>(c).unwrap().tooltip().as_deref(),
        Some("Window")
    );
    h.ui.with_widget::<Combo, _>(c, |w, ctx| w.set_tooltip(ctx, None));
    assert_eq!(h.ui.widget::<Combo>(c).unwrap().tooltip(), None);
}

/// A disabled number draws its value dimmed (`number.text:disabled`, the person, 2026-11-15: a
/// greyed knob's read-out looked as live as an enabled one): in the neutral theme its text is
/// `control.text:disabled`'s colour, and every gallery theme that overrides `number.text` (on Dark,
/// where the disabled style would otherwise be the neutral's light text) overrides it too.
#[test]
fn a_disabled_number_draws_its_value_dimmed_in_every_theme() {
    use zonus_ui::{NumberEntry, Theme, WidgetState, tokens};
    let theme = Theme::neutral();
    let off = WidgetState {
        disabled: true,
        ..WidgetState::default()
    };
    let on = theme.text(tokens::NUMBER_TEXT, WidgetState::default());
    let dim = theme.text(tokens::NUMBER_TEXT, off);
    let control = theme.text("control.text", off);
    println!("neutral: on {:?}, off {:?}", on.colour, dim.colour);
    assert_ne!(on.colour, dim.colour);
    assert_eq!(dim.colour, control.colour);
    assert_eq!(dim.size, on.size);

    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../zonus-ui-gallery/themes");
    for name in ["light", "high-contrast"] {
        let text = std::fs::read_to_string(format!("{dir}/{name}.json")).unwrap();
        let json: serde_json::Value = serde_json::from_str(&text).unwrap();
        let t = &json["text"];
        println!(
            "{name}: number.text {} :disabled {}, control.text:disabled {}",
            t["number.text"], t["number.text:disabled"], t["control.text:disabled"]
        );
        assert!(t["number.text"].is_object());
        assert_eq!(
            t["number.text:disabled"], t["control.text:disabled"],
            "{name}"
        );
    }

    // Drawn: the value's glyphs in the disabled colour (the harness's theme is the neutral).
    let drawn = |entry: NumberEntry| {
        let (h, id) = Harness::single(entry, Size::new(200.0, 100.0), fixed(80.0, 28.0));
        h.ui.display_list(id)
            .unwrap()
            .items()
            .iter()
            .find_map(|p| match p {
                Primitive::Text { runs, .. } => runs.first().map(|r| r.colour),
                _ => None,
            })
            .expect("the value is drawn")
    };
    let (a, b) = (
        drawn(NumberEntry::new(120.0, 20.0, 300.0)),
        drawn(NumberEntry::new(120.0, 20.0, 300.0).disabled()),
    );
    println!("drawn: enabled {a:?}, disabled {b:?}");
    assert_eq!((a, b), (on.colour, dim.colour));
}
