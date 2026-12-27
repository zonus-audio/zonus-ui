//! The catalogue's buttons: a push button, a toggle switch, a checkbox (with a mixed state) and a
//! radio group. A press is a click (released over the control it started on), Space or Return
//! when focused, or an assistive technology's Click; a disabled control takes none and is skipped
//! by Tab; the app setting a value reports nothing back.

use zonus_ui::{
    Button, ButtonAction, CheckAction, CheckState, Checkbox, NamedKey, Paint, Point, PointerButton,
    Primitive, RadioAction, RadioGroup, Size, Theme, Toggle, ToggleAction, Widget, WidgetId,
    accesskit, taffy,
};
use zonus_ui_testkit::{AccessNode, Harness, fixed};

/// A 300x200 window with `widget` at (20, 20), 160x`h`.
fn fx(widget: impl Widget, h: f32) -> (Harness, WidgetId) {
    let mut harness = Harness::new(Size::new(300.0, 200.0));
    let pad = taffy::LengthPercentage::length(20.0);
    let padding = taffy::Rect {
        left: pad,
        right: pad,
        top: pad,
        bottom: pad,
    };
    let root = harness.root();
    harness.ui.set_style(
        root,
        taffy::Style {
            padding,
            ..Default::default()
        },
    );
    let id = harness.add_styled(widget, fixed(160.0, h));
    assert_eq!(
        harness.ui.rect(id).unwrap().origin(),
        Point::new(20.0, 20.0)
    );
    (harness, id)
}

fn no_missing_tokens(h: &Harness, id: WidgetId) {
    for id in std::iter::once(id).chain(h.ui.children(id).iter().copied()) {
        for p in h.ui.display_list(id).unwrap().items() {
            match p {
                Primitive::Rect {
                    fill: Paint::Solid(c),
                    border,
                    ..
                } => {
                    assert_ne!(*c, Theme::MISSING);
                    assert!(border.is_none_or(|b| b.colour != Theme::MISSING));
                }
                Primitive::Text { runs, .. } => {
                    assert!(runs.iter().all(|r| r.colour != Theme::MISSING))
                }
                _ => {}
            }
        }
    }
}

#[test]
fn a_button_presses_on_a_click_released_over_it() {
    let (mut h, id) = fx(Button::new("Play"), 32.0);
    h.click(Point::new(60.0, 36.0));
    assert_eq!(
        h.actions::<ButtonAction>(),
        [ButtonAction::Pressed { clicks: 1 }]
    );
    h.press(PointerButton::Primary, Point::new(60.0, 36.0));
    h.move_to(Point::new(250.0, 150.0));
    h.release(PointerButton::Primary, Point::new(250.0, 150.0));
    assert!(
        h.actions::<ButtonAction>().is_empty(),
        "released elsewhere: no press"
    );
    no_missing_tokens(&h, id);
}

#[test]
fn a_focused_button_presses_on_space_and_return_and_for_assistive_technologies() {
    let (mut h, id) = fx(Button::new("Play"), 32.0);
    h.focus(id);
    h.key(NamedKey::Space);
    h.key(NamedKey::Enter);
    assert_eq!(h.actions::<ButtonAction>().len(), 2);
    let node = h.access().of(id).unwrap().node;
    assert_eq!(node.role(), accesskit::Role::Button);
    assert_eq!(node.label(), Some("Play"));
    assert!(node.supports_action(accesskit::Action::Click));
    h.access_action_to(id.access_id(), accesskit::Action::Click, None);
    assert_eq!(
        h.actions::<ButtonAction>(),
        [ButtonAction::Pressed { clicks: 1 }]
    );
}

#[test]
fn a_disabled_button_takes_nothing_and_tab_passes_it() {
    let (mut h, id) = fx(Button::new("Play").disabled(), 32.0);
    h.click(Point::new(60.0, 36.0));
    h.focus(id);
    h.key(NamedKey::Space);
    assert!(h.actions::<ButtonAction>().is_empty());
    assert_eq!(h.ui.focused(h.window), None, "it cannot take the focus");
    assert!(h.access().of(id).unwrap().node.is_disabled());
    h.ui.with_widget::<Button, _>(id, |b, ctx| b.set_enabled(ctx, true));
    h.frame();
    h.click(Point::new(60.0, 36.0));
    assert_eq!(h.actions::<ButtonAction>().len(), 1, "enabled again");
    no_missing_tokens(&h, id);
}

#[test]
fn a_toggle_flips_and_reports_and_the_app_setting_it_reports_nothing() {
    let (mut h, id) = fx(Toggle::new("Loop", false), 24.0);
    h.click(Point::new(40.0, 30.0));
    assert_eq!(h.actions::<ToggleAction>(), [ToggleAction::Changed(true)]);
    h.focus(id);
    h.key(NamedKey::Space);
    assert_eq!(h.actions::<ToggleAction>(), [ToggleAction::Changed(false)]);
    h.ui.with_widget::<Toggle, _>(id, |t, ctx| t.set_on(ctx, true));
    h.frame();
    assert!(
        h.actions::<ToggleAction>().is_empty(),
        "the app's own change is not news to it"
    );
    let node = h.access().of(id).unwrap().node;
    assert_eq!(node.role(), accesskit::Role::Switch);
    assert_eq!(node.toggled(), Some(accesskit::Toggled::True));
    no_missing_tokens(&h, id);
}

#[test]
fn a_checkbox_goes_from_mixed_to_on_and_says_which() {
    let (mut h, id) = fx(Checkbox::new("Snap", CheckState::Mixed), 24.0);
    assert_eq!(
        h.access().of(id).unwrap().node.toggled(),
        Some(accesskit::Toggled::Mixed)
    );
    h.click(Point::new(30.0, 30.0));
    assert_eq!(
        h.actions::<CheckAction>(),
        [CheckAction::Changed(CheckState::On)],
        "a mixed box turns on"
    );
    h.click(Point::new(30.0, 30.0));
    assert_eq!(
        h.actions::<CheckAction>(),
        [CheckAction::Changed(CheckState::Off)]
    );
    let node = h.access().of(id).unwrap().node;
    assert_eq!(node.role(), accesskit::Role::CheckBox);
    assert_eq!(node.label(), Some("Snap"));
    assert_eq!(node.toggled(), Some(accesskit::Toggled::False));
    no_missing_tokens(&h, id);
}

#[test]
fn a_radio_group_selects_by_click_and_by_arrows() {
    let (mut h, id) = fx(RadioGroup::new(&["Bar", "Beat", "1/16"], 0), 72.0);
    // Three rows of 24 px from y 20.
    h.click(Point::new(40.0, 20.0 + 24.0 + 12.0));
    assert_eq!(h.actions::<RadioAction>(), [RadioAction::Selected(1)]);
    h.click(Point::new(40.0, 20.0 + 24.0 + 12.0));
    assert!(
        h.actions::<RadioAction>().is_empty(),
        "choosing the chosen one is no change"
    );
    h.focus(id);
    h.key(NamedKey::ArrowDown);
    h.key(NamedKey::ArrowDown);
    assert_eq!(
        h.actions::<RadioAction>(),
        [RadioAction::Selected(2), RadioAction::Selected(0)],
        "wrapping"
    );
    let tree = h.access();
    let group = tree.of(id).unwrap();
    assert_eq!(group.role(), accesskit::Role::RadioGroup);
    let options: Vec<AccessNode> = group
        .node
        .children()
        .iter()
        .filter_map(|&c| tree.of(WidgetId::from_access_id(c)))
        .collect();
    assert_eq!(options.len(), 3);
    let checked: Vec<Option<&str>> = options
        .iter()
        .filter(|n| n.node.toggled() == Some(accesskit::Toggled::True))
        .map(|n| n.label())
        .collect();
    assert_eq!(checked, [Some("Bar")], "exactly one is checked");
    assert!(
        options
            .iter()
            .all(|n| n.role() == accesskit::Role::RadioButton)
    );
    no_missing_tokens(&h, id);
}

#[test]
fn an_icon_only_button_is_square_named_and_draws_no_label() {
    const SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><path d="M4 2 L13 8 L4 14 Z"/></svg>"#;
    let mut h = Harness::new(Size::new(300.0, 200.0));
    let icon = h.ui.add_image(zonus_ui::Vector::from_svg(SVG).unwrap());
    let b = h.add_styled(
        Button::new("Play / Pause").with_icon(icon).icon_only(),
        taffy::Style {
            align_self: Some(taffy::AlignSelf::START),
            ..taffy::Style::DEFAULT
        },
    );
    let r = h.ui.rect(b).unwrap();
    assert_eq!((r.w, r.h), (28.0, 28.0), "square around its icon: {r:?}");
    let node = h
        .access()
        .get(accesskit::Role::Button, Some("Play / Pause"));
    assert_eq!(
        node.label(),
        Some("Play / Pause"),
        "named for assistive technologies"
    );
    assert!(
        !h.ui
            .display_list(b)
            .unwrap()
            .items()
            .iter()
            .any(|p| matches!(p, Primitive::Text { .. })),
        "the label is not drawn"
    );
    no_missing_tokens(&h, b);
    // Its tooltip is its name, unless it has one of its own.
    let at = Point::new(r.x + 14.0, r.y + 14.0);
    h.move_to(at);
    h.advance(std::time::Duration::from_secs(1));
    assert!(
        h.access()
            .find(accesskit::Role::Tooltip, None)
            .is_some_and(|t| t.label() == Some("Play / Pause"))
    );
}

/// An icon drawn at the size the app gives it, the square around it following: a toolbar's icons
/// grow with its thickness.
#[test]
fn an_icon_takes_the_size_it_is_given() {
    const SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><path d="M4 2 L13 8 L4 14 Z"/></svg>"#;
    let mut h = Harness::new(Size::new(300.0, 200.0));
    let icon = h.ui.add_image(zonus_ui::Vector::from_svg(SVG).unwrap());
    let b = h.add_styled(
        Button::new("Play")
            .with_icon(icon)
            .icon_only()
            .with_icon_size(24.0),
        taffy::Style {
            align_self: Some(taffy::AlignSelf::START),
            ..taffy::Style::DEFAULT
        },
    );
    let r = h.ui.rect(b).unwrap();
    assert_eq!(
        (r.w, r.h),
        (36.0, 36.0),
        "square around a 24 px icon: {r:?}"
    );
    let drawn: Vec<zonus_ui::Rect> = (h.ui.display_list(b).unwrap().items().iter())
        .filter_map(|p| match p {
            Primitive::Image { rect, .. } => Some(*rect),
            _ => None,
        })
        .collect();
    assert_eq!(
        drawn.iter().map(|r| (r.w, r.h)).collect::<Vec<_>>(),
        [(24.0, 24.0)],
        "drawn at 24 px: {drawn:?}"
    );
}

#[test]
fn a_flat_button_has_no_face_at_rest_and_tints_under_the_pointer() {
    let (mut h, b) = fx(Button::new("Undo").flat(), 28.0);
    let face = |h: &Harness| {
        h.ui.display_list(b)
            .unwrap()
            .items()
            .iter()
            .find_map(|p| match p {
                Primitive::Rect { fill, .. } => Some(*fill),
                _ => None,
            })
            .expect("a face primitive")
    };
    let is_linear = |p: &Paint| matches!(p, Paint::Linear { .. });
    assert!(
        matches!(face(&h), Paint::Solid(c) if c.alpha() == 0),
        "nothing at rest: {:?}",
        face(&h)
    );
    assert!(
        !h.ui
            .display_list(b)
            .unwrap()
            .items()
            .iter()
            .any(|p| matches!(p, Primitive::Rect { fill, .. } if is_linear(fill))),
        "no gradient: it is not raised"
    );
    let r = h.ui.rect(b).unwrap();
    h.move_to(Point::new(r.x + 10.0, r.y + 10.0));
    assert!(
        matches!(face(&h), Paint::Solid(c) if c.alpha() > 0),
        "a tint under the pointer"
    );
    no_missing_tokens(&h, b);
    // It still presses like any button.
    h.click(Point::new(r.x + 10.0, r.y + 10.0));
    assert_eq!(
        h.actions::<ButtonAction>(),
        [ButtonAction::Pressed { clicks: 1 }]
    );
}

#[test]
fn a_latching_button_flips_lights_its_face_and_reports_like_a_toggle() {
    let (mut h, b) = fx(Button::new("Bypass").latching(false), 28.0);
    let face = |h: &Harness| {
        h.ui.display_list(b)
            .unwrap()
            .items()
            .iter()
            .find_map(|p| match p {
                Primitive::Rect { fill, .. } => Some(*fill),
                _ => None,
            })
            .expect("a face primitive")
    };
    let lit = h.ui.theme().colour("button.latched", Default::default());
    assert!(
        !matches!(face(&h), Paint::Solid(c) if c == lit),
        "off: an ordinary face"
    );
    h.click(Point::new(40.0, 30.0));
    assert_eq!(h.actions::<ToggleAction>(), [ToggleAction::Changed(true)]);
    assert!(
        h.actions::<ButtonAction>().is_empty(),
        "a toggle, not a press"
    );
    assert_eq!(face(&h), Paint::Solid(lit), "on: lit in button.latched");
    no_missing_tokens(&h, b);
    let node = h.access().of(b).unwrap().node;
    assert_eq!(node.role(), accesskit::Role::Button);
    assert_eq!(node.toggled(), Some(accesskit::Toggled::True));

    h.ui.with_widget::<Button, _>(b, |w, ctx| w.set_on(ctx, false));
    h.frame();
    assert!(
        h.actions::<ToggleAction>().is_empty(),
        "the app's own change is not news to it"
    );
    assert!(!h.ui.with_widget::<Button, _>(b, |w, _| w.is_on()).unwrap());

    // A face of the button's own choosing.
    let orange = zonus_ui::Colour::rgb(0xc87832);
    let (mut h2, b2) = fx(
        Button::new("Dry").latching(true).on_token("fx.bypass"),
        28.0,
    );
    let t = h2.ui.theme().clone().with_colour("fx.bypass", orange);
    h2.ui.set_theme(t);
    h2.frame();
    let face2 = h2
        .ui
        .display_list(b2)
        .unwrap()
        .items()
        .iter()
        .find_map(|p| match p {
            Primitive::Rect { fill, .. } => Some(*fill),
            _ => None,
        });
    assert_eq!(face2, Some(Paint::Solid(orange)), "lit in its own token");
}

#[test]
fn a_compact_button_is_short_and_its_label_centred_and_a_face_token_fills_it() {
    // Measured by content: a compact one has no 28 px minimum and less padding.
    let mut h = Harness::new(Size::new(300.0, 200.0));
    let own = || taffy::Style {
        align_self: Some(taffy::AlignSelf::START),
        ..Default::default()
    };
    let normal = h.add_styled(Button::new("Bypass"), own());
    let compact = h.add_styled(Button::new("Bypass").compact(), own());
    h.frame();
    let (n, c) = (h.ui.rect(normal).unwrap(), h.ui.rect(compact).unwrap());
    assert!(n.h >= 28.0 && c.h < 24.0, "normal {n:?}, compact {c:?}");
    assert!(c.w < n.w, "narrower: {} vs {}", c.w, n.w);

    // A face wider than its label: the label in the middle.
    let (h, b) = fx(Button::new("OK").face_token("button.latched"), 32.0);
    let items = h.ui.display_list(b).unwrap().items().to_vec();
    let text_x = items
        .iter()
        .find_map(|p| match p {
            Primitive::Text { origin, .. } => Some(origin.x),
            _ => None,
        })
        .expect("a label");
    // The display list is in the button's own pixels.
    assert!(
        text_x > 60.0,
        "centred in 160 px, not at the 12 px padding: starts {text_x} in"
    );
    let face = items.iter().find_map(|p| match p {
        Primitive::Rect { fill, .. } => Some(*fill),
        _ => None,
    });
    let lit = h.ui.theme().colour("button.latched", Default::default());
    assert_eq!(face, Some(Paint::Solid(lit)), "the face in its own token");
    no_missing_tokens(&h, b);
}

#[test]
fn a_held_button_looks_pressed_while_its_menu_is_open_and_reports_nothing() {
    // Lane G: a device header's "Presets" stays down while the menu it opened is open, as a
    // macOS pop-up button does; not latching, not lit.
    // Each harness has its own fonts: a text is compared by where and in what colour it is drawn.
    let fill = |h: &Harness, id: WidgetId| -> Vec<String> {
        h.ui.display_list(id)
            .unwrap()
            .items()
            .iter()
            .map(|p| match p {
                zonus_ui::Primitive::Text { rect, runs, .. } => {
                    format!("text {rect:?} {:?}", runs.first().map(|r| r.colour))
                }
                other => format!("{other:?}"),
            })
            .collect()
    };
    let (mut pressed, a) = fx(Button::new("Presets"), 28.0);
    pressed.press(PointerButton::Primary, Point::new(40.0, 30.0));
    let down = fill(&pressed, a);
    let (mut held, b) = fx(Button::new("Presets"), 28.0);
    let rest = fill(&held, b);
    held.ui
        .with_widget::<Button, _>(b, |w, ctx| w.set_held(ctx, true));
    held.frame();
    assert_eq!(fill(&held, b), down, "the pressed face");
    assert_ne!(rest, down);
    assert!(
        held.actions::<ButtonAction>().is_empty(),
        "nothing reported"
    );
    held.ui
        .with_widget::<Button, _>(b, |w, ctx| w.set_held(ctx, false));
    held.frame();
    assert_eq!(fill(&held, b), rest, "up again");
}

/// The app gives a button another face colour while it runs, and takes it away again (lane G: the
/// sidechain button turns orange while its input listens to nothing).
#[test]
fn the_app_can_change_a_buttons_face_token() {
    let (mut h, b) = fx(Button::new("Sidechain"), 32.0);
    let first_fill = |h: &Harness| {
        h.ui.display_list(b)
            .unwrap()
            .items()
            .iter()
            .find_map(|p| match p {
                Primitive::Rect { fill, .. } => Some(*fill),
                _ => None,
            })
    };
    let plain = first_fill(&h);
    h.ui.with_widget::<Button, _>(b, |w, ctx| {
        w.set_face_token(ctx, Some("button.latched".into()))
    });
    h.frame();
    let lit = first_fill(&h);
    assert_ne!(lit, plain, "the new face");
    assert_eq!(
        lit,
        Some(Paint::Solid(
            h.ui.theme().colour("button.latched", Default::default())
        )),
        "in the token's colour"
    );
    h.ui.with_widget::<Button, _>(b, |w, ctx| w.set_face_token(ctx, None));
    h.frame();
    assert_eq!(first_fill(&h), plain, "and back");
}

/// A button that asks for it reports a secondary (right) press as `SecondaryPressed`, on the
/// press, as a context click (lane G: the Inspector's Solo makes the track solo-safe); others
/// ignore it, so nothing that treats any `ButtonAction` as a press sees one.
#[test]
fn a_secondary_press_is_reported_only_by_a_button_that_asks_for_it() {
    let (mut h, b) = fx(Button::new("Solo").reports_secondary(), 32.0);
    let r = h.ui.rect(b).unwrap();
    let at = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
    h.press(PointerButton::Secondary, at);
    assert_eq!(
        h.actions::<ButtonAction>(),
        [ButtonAction::SecondaryPressed]
    );
    h.release(PointerButton::Secondary, at);
    assert!(h.actions::<ButtonAction>().is_empty(), "once, on the press");
    h.click(at);
    assert_eq!(
        h.actions::<ButtonAction>(),
        [ButtonAction::Pressed { clicks: 1 }]
    );

    let (mut h, b) = fx(Button::new("Mute"), 32.0);
    let r = h.ui.rect(b).unwrap();
    h.right_click(Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0));
    assert!(h.actions::<ButtonAction>().is_empty(), "not asked for");
}

const PLAY: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><path d="M4 2 L13 8 L4 14 Z"/></svg>"#;
const PAUSE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><path d="M4 2 H7 V14 H4 Z M9 2 H12 V14 H9 Z"/></svg>"#;

/// The tints and images a button's display list draws.
fn icons(h: &Harness, b: WidgetId) -> Vec<(zonus_ui::ImageId, zonus_ui::Colour)> {
    h.ui.display_list(b)
        .unwrap()
        .items()
        .iter()
        .filter_map(|p| match p {
            Primitive::Image { image, tint, .. } => Some((*image, tint.unwrap())),
            _ => None,
        })
        .collect()
}

/// The colours its label's glyphs are drawn in.
fn label_inks(h: &Harness, b: WidgetId) -> Vec<zonus_ui::Colour> {
    h.ui.display_list(b)
        .unwrap()
        .items()
        .iter()
        .filter_map(|p| match p {
            Primitive::Text { runs, .. } => Some(runs.iter().map(|r| r.colour)),
            _ => None,
        })
        .flatten()
        .collect()
}

/// The app swaps a button's icon while it runs (lane A: Play is drawn as Pause while the transport
/// rolls), and a button that gains or loses one is laid out again.
#[test]
fn the_app_can_change_a_buttons_icon() {
    let mut h = Harness::new(Size::new(300.0, 200.0));
    let play = h.ui.add_image(zonus_ui::Vector::from_svg(PLAY).unwrap());
    let pause = h.ui.add_image(zonus_ui::Vector::from_svg(PAUSE).unwrap());
    let start = taffy::Style {
        align_self: Some(taffy::AlignSelf::START),
        ..taffy::Style::DEFAULT
    };
    let b = h.add_styled(
        Button::new("Play").with_icon(play).icon_only(),
        start.clone(),
    );
    assert_eq!(icons(&h, b).iter().map(|i| i.0).collect::<Vec<_>>(), [play]);
    h.ui.with_widget::<Button, _>(b, |w, ctx| w.set_icon(ctx, Some(pause)));
    h.frame();
    assert_eq!(
        icons(&h, b).iter().map(|i| i.0).collect::<Vec<_>>(),
        [pause],
        "the new icon"
    );
    let t = h.add_styled(Button::new("Record"), start);
    let plain = h.ui.rect(t).unwrap();
    h.ui.with_widget::<Button, _>(t, |w, ctx| w.set_icon(ctx, Some(play)));
    h.frame();
    let with = h.ui.rect(t).unwrap();
    assert!(
        with.w > plain.w,
        "wider with an icon: {plain:?} -> {with:?}"
    );
    h.ui.with_widget::<Button, _>(t, |w, ctx| w.set_icon(ctx, None));
    h.frame();
    assert_eq!(h.ui.rect(t).unwrap(), plain, "and back without one");
    assert!(icons(&h, t).is_empty());
}

/// The app draws a button's icon and label in an ink of its own while its face stays as it is
/// (lane A: the paused Play button's glyph flashes into its lit face and back). The token is read
/// in the button's state, so a theme's `:hovered` variant brings the glyph back under the pointer.
#[test]
fn the_app_can_give_a_buttons_ink_a_token_of_its_own() {
    let theme = Theme::neutral()
        .with_colour("pulse", zonus_ui::Colour::rgb(0x2f87d8))
        .with_colour("pulse:hovered", zonus_ui::Colour::rgb(0xffffff));
    let mut h = Harness::new(Size::new(300.0, 200.0));
    h.ui.set_theme(theme);
    let play = h.ui.add_image(zonus_ui::Vector::from_svg(PLAY).unwrap());
    let b = h.add_styled(
        Button::new("Play").with_icon(play).latching(true),
        fixed(120.0, 28.0),
    );
    let face = |h: &Harness| {
        h.ui.display_list(b)
            .unwrap()
            .items()
            .iter()
            .find_map(|p| match p {
                Primitive::Rect { fill, .. } => Some(*fill),
                _ => None,
            })
    };
    let lit = face(&h);
    let (icon_ink, text_ink) = (icons(&h, b)[0].1, label_inks(&h, b));
    let pulse = zonus_ui::Colour::rgb(0x2f87d8);
    assert_ne!(icon_ink, pulse);
    h.ui.with_widget::<Button, _>(b, |w, ctx| w.set_ink_token(ctx, Some("pulse".into())));
    h.frame();
    assert_eq!(face(&h), lit, "the face stays as it is");
    assert_eq!(icons(&h, b)[0].1, pulse, "the icon in the token's ink");
    let inks = label_inks(&h, b);
    assert!(
        !inks.is_empty() && inks.iter().all(|&c| c == pulse),
        "the label too: {inks:?}"
    );
    // Under the pointer, the token's `:hovered` variant.
    let r = h.ui.rect(b).unwrap();
    h.move_to(Point::new(r.x + 10.0, r.y + 10.0));
    let white = zonus_ui::Colour::rgb(0xffffff);
    assert_eq!(icons(&h, b)[0].1, white, "hovered: the icon");
    let inks = label_inks(&h, b);
    assert!(
        inks.iter().all(|&c| c == white),
        "hovered: the label {inks:?}"
    );
    h.move_to(Point::new(290.0, 190.0));
    h.ui.with_widget::<Button, _>(b, |w, ctx| w.set_ink_token(ctx, None));
    h.frame();
    assert_eq!(icons(&h, b)[0].1, icon_ink, "the usual ink again");
    assert_eq!(label_inks(&h, b), text_ink);
    no_missing_tokens(&h, b);
}

/// A badge (`set_badge`) is drawn on the icon, centred in it: Zonus's Count-In says how many bars
/// it counts in the ring's open centre (C++ `ToolbarButton::setBadge`). None is drawn when it is
/// empty, and setting the same badge again lays nothing out.
#[test]
fn a_badge_is_drawn_centred_on_the_icon() {
    const SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><circle cx="8" cy="8" r="6" fill="none" stroke="black"/></svg>"#;
    let mut h = Harness::new(Size::new(300.0, 200.0));
    let icon = h.ui.add_image(zonus_ui::Vector::from_svg(SVG).unwrap());
    let b = h.add_styled(
        Button::new("Count-In: 2 bars")
            .with_icon(icon)
            .icon_only()
            .with_icon_size(24.0),
        taffy::Style {
            align_self: Some(taffy::AlignSelf::START),
            ..taffy::Style::DEFAULT
        },
    );
    let texts = |h: &Harness| -> Vec<zonus_ui::Rect> {
        (h.ui.display_list(b).unwrap().items().iter())
            .filter_map(|p| match p {
                Primitive::Text { rect, .. } => Some(*rect),
                _ => None,
            })
            .collect()
    };
    assert!(texts(&h).is_empty(), "no badge: an icon only");
    h.ui.with_widget::<Button, _>(b, |w, ctx| w.set_badge(ctx, "2"));
    h.frame();
    let image = (h.ui.display_list(b).unwrap().items().iter())
        .find_map(|p| match p {
            Primitive::Image { rect, .. } => Some(*rect),
            _ => None,
        })
        .expect("the icon");
    let t = texts(&h);
    assert_eq!(t.len(), 1, "the badge drawn: {t:?}");
    let (cx, cy) = (t[0].x + t[0].w / 2.0, t[0].y + t[0].h / 2.0);
    let (ix, iy) = (image.x + image.w / 2.0, image.y + image.h / 2.0);
    assert!(
        (cx - ix).abs() <= 1.0 && (cy - iy).abs() <= 1.0,
        "centred on the icon: text {t:?}, icon {image:?}"
    );
    assert!(
        t[0].h < image.h,
        "smaller than the icon: {} vs {}",
        t[0].h,
        image.h
    );
    assert_eq!(h.ui.widget::<Button>(b).unwrap().badge(), "2");
    h.ui.with_widget::<Button, _>(b, |w, ctx| w.set_badge(ctx, ""));
    h.frame();
    assert!(texts(&h).is_empty(), "taken off");
}
