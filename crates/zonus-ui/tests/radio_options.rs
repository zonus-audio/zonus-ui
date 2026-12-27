//! A radio group's options as lane G's Export Audio needs them: a muted detail line under an
//! option ("Whole project" over "12.3 s"), which the app may change, and an option the app turns
//! off ("Loop region" with no loop set), which takes no press and which the arrows pass over.

use zonus_ui::{
    Colour, NamedKey, Point, Primitive, RadioAction, RadioGroup, Rect, Size, Theme, WidgetId,
    accesskit, taffy,
};
use zonus_ui_testkit::Harness;

/// `group` in a 300x200 window at (0, 0), at its own size.
fn fx(group: RadioGroup) -> (Harness, WidgetId) {
    let mut h = Harness::new(Size::new(300.0, 200.0));
    let id = h.add_styled(
        group,
        taffy::Style {
            align_self: Some(taffy::AlignSelf::START),
            ..taffy::Style::DEFAULT
        },
    );
    (h, id)
}

/// An option's texts: each one's box in the window and its glyphs' colour.
fn texts(h: &Harness, option: WidgetId) -> Vec<(Rect, Colour)> {
    let at = h.ui.rect(option).unwrap();
    h.ui.display_list(option)
        .unwrap()
        .items()
        .iter()
        .filter_map(|p| match p {
            Primitive::Text { rect, runs, .. } => {
                Some((rect.translate(Point::new(at.x, at.y)), runs[0].colour))
            }
            _ => None,
        })
        .collect()
}

fn description(h: &mut Harness, option: WidgetId) -> Option<String> {
    h.access()
        .of(option)
        .unwrap()
        .node
        .description()
        .map(str::to_string)
}

#[test]
fn an_option_shows_a_muted_detail_under_its_label_which_the_app_may_change() {
    let group = RadioGroup::new(&["Whole project", "Loop region"], 0)
        .with_details(&["12.3 s", "4.0 s from 2.0 s"]);
    let (mut h, id) = fx(group);
    let options = h.ui.children(id).to_vec();
    assert_eq!(options.len(), 2);
    let plain = {
        let (h, id) = fx(RadioGroup::new(&["Whole project", "Loop region"], 0));
        h.ui.rect(id).unwrap()
    };
    let r = h.ui.rect(id).unwrap();
    assert!(r.h > plain.h, "taller with details: {plain:?} -> {r:?}");
    for &o in &options {
        let t = texts(&h, o);
        assert_eq!(t.len(), 2, "a label and a detail: {t:?}");
        let ((label, ink), (detail, muted)) = (t[0], t[1]);
        assert_eq!(detail.x, label.x, "indented to the label's text");
        assert!(
            detail.y >= label.bottom() - 1.0,
            "below the label: {label:?} {detail:?}"
        );
        assert!(detail.h < label.h, "smaller: {label:?} {detail:?}");
        assert_ne!(muted, ink, "muted");
        assert!(muted != Theme::MISSING && ink != Theme::MISSING);
        assert!(
            h.ui.rect(o).unwrap().bottom() >= detail.bottom(),
            "inside its option, so a click on it chooses the option"
        );
    }
    assert_eq!(
        description(&mut h, options[1]).as_deref(),
        Some("4.0 s from 2.0 s")
    );
    // A click on a detail chooses its option.
    let detail = texts(&h, options[1])[1].0;
    h.click(Point::new(detail.x + 4.0, detail.y + detail.h / 2.0));
    assert_eq!(h.actions::<RadioAction>(), [RadioAction::Selected(1)]);
    h.ui.with_widget::<RadioGroup, _>(id, |g, ctx| g.set_detail(ctx, 1, "8.0 s from 2.0 s"));
    h.frame();
    assert_eq!(
        description(&mut h, options[1]).as_deref(),
        Some("8.0 s from 2.0 s")
    );
    assert_eq!(h.ui.rect(id).unwrap(), r, "the same size");
    assert!(h.actions::<RadioAction>().is_empty(), "nothing reported");
}

#[test]
fn an_option_the_app_turns_off_takes_no_press_and_the_arrows_pass_over_it() {
    let (mut h, id) = fx(RadioGroup::new(
        &["Whole project", "Loop region", "Selection"],
        0,
    ));
    let options = h.ui.children(id).to_vec();
    let on_ink = texts(&h, options[1])[0].1;
    h.ui.with_widget::<RadioGroup, _>(id, |g, ctx| g.set_option_enabled(ctx, 1, false));
    h.frame();
    assert!(
        !h.ui
            .with_widget::<RadioGroup, _>(id, |g, _| g.is_option_enabled(1))
            .unwrap()
    );
    assert_ne!(texts(&h, options[1])[0].1, on_ink, "greyed out");
    let node = h.access().of(options[1]).unwrap();
    assert!(
        node.node.is_disabled(),
        "disabled for assistive technologies"
    );
    assert!(!node.node.supports_action(accesskit::Action::Click));
    let c = h.ui.rect(options[1]).unwrap();
    h.click(Point::new(c.x + 10.0, c.y + c.h / 2.0));
    assert!(h.actions::<RadioAction>().is_empty(), "no press");
    h.focus(id);
    h.key(NamedKey::ArrowDown);
    h.key(NamedKey::ArrowUp);
    assert_eq!(
        h.actions::<RadioAction>(),
        [RadioAction::Selected(2), RadioAction::Selected(0)],
        "passed over, both ways"
    );
    h.ui.with_widget::<RadioGroup, _>(id, |g, ctx| g.set_option_enabled(ctx, 1, true));
    h.frame();
    assert_eq!(texts(&h, options[1])[0].1, on_ink);
    h.key(NamedKey::ArrowDown);
    assert_eq!(h.actions::<RadioAction>(), [RadioAction::Selected(1)]);
}
