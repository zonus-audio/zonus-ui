//! The combo box: it shows its choice, opens a list below it (the toolkit's menu, at least as
//! wide as the combo, the choice checked and lit), and reports a new choice; the arrows step the
//! choice while it is closed; the app setting the choice reports nothing.

use zonus_ui::{Combo, ComboAction, NamedKey, Point, Size, WidgetId, accesskit};
use zonus_ui_testkit::{Harness, fixed};

fn fx() -> (Harness, WidgetId) {
    let combo = Combo::new(&["Bar", "Beat", "1/16", "1/32"], 1);
    Harness::single(combo, Size::new(400.0, 300.0), fixed(160.0, 28.0))
}

#[test]
fn a_combo_shows_its_choice() {
    let (mut h, id) = fx();
    let n = h.access().of(id).unwrap().node;
    assert_eq!(n.role(), accesskit::Role::ComboBox);
    assert_eq!(n.value(), Some("Beat"));
    assert_eq!(n.is_expanded(), Some(false));
}

#[test]
fn a_click_opens_the_list_below_it_and_a_choice_reports() {
    let (mut h, id) = fx();
    h.click(Point::new(80.0, 14.0));
    let popups = h.ui.popups(h.window);
    assert_eq!(popups.len(), 1, "the list opened");
    let list = h.ui.rect(popups[0]).unwrap();
    let combo = h.ui.rect(id).unwrap();
    assert!(
        list.y >= combo.bottom() && list.x == combo.x && list.w >= combo.w,
        "below, at least as wide: {list:?}"
    );
    assert_eq!(h.access().of(id).unwrap().node.is_expanded(), Some(true));
    // The rows: the choice is checked.
    let rows: Vec<WidgetId> = h.ui.children(popups[0]).to_vec();
    let tree = h.access();
    let checked: Vec<bool> = rows
        .iter()
        .map(|&r| tree.of(r).unwrap().node.toggled() == Some(accesskit::Toggled::True))
        .collect();
    assert_eq!(checked, [false, true, false, false]);
    let third = h.ui.rect(rows[2]).unwrap();
    h.click(Point::new(third.x + 20.0, third.y + third.h / 2.0));
    assert_eq!(h.actions::<ComboAction>(), [ComboAction::Selected(2)]);
    assert!(h.ui.popups(h.window).is_empty(), "and the list closed");
    assert_eq!(h.access().of(id).unwrap().node.value(), Some("1/16"));
}

#[test]
fn choosing_the_choice_again_is_no_change() {
    let (mut h, _) = fx();
    h.click(Point::new(80.0, 14.0));
    let rows: Vec<WidgetId> = h.ui.children(h.ui.popups(h.window)[0]).to_vec();
    let second = h.ui.rect(rows[1]).unwrap();
    h.click(Point::new(second.x + 20.0, second.y + second.h / 2.0));
    assert!(h.actions::<ComboAction>().is_empty());
}

#[test]
fn the_keyboard_steps_a_closed_combo_and_opens_it() {
    let (mut h, id) = fx();
    h.focus(id);
    h.key(NamedKey::ArrowDown);
    h.key(NamedKey::ArrowUp);
    h.key(NamedKey::ArrowUp);
    assert_eq!(
        h.actions::<ComboAction>(),
        [
            ComboAction::Selected(2),
            ComboAction::Selected(1),
            ComboAction::Selected(0)
        ]
    );
    h.key(NamedKey::ArrowUp);
    assert!(
        h.actions::<ComboAction>().is_empty(),
        "no wrapping at the ends of a closed combo"
    );
    h.key(NamedKey::Space);
    assert_eq!(h.ui.popups(h.window).len(), 1, "Space opens it");
    // Opened on the choice: Down, Return picks the next.
    h.key(NamedKey::ArrowDown);
    h.key(NamedKey::Enter);
    assert_eq!(h.actions::<ComboAction>(), [ComboAction::Selected(1)]);
}

#[test]
fn the_app_setting_the_choice_reports_nothing() {
    let (mut h, id) = fx();
    h.ui.with_widget::<Combo, _>(id, |c, ctx| c.set_selected(ctx, 3));
    h.frame();
    assert!(h.actions::<ComboAction>().is_empty());
    assert_eq!(h.access().of(id).unwrap().node.value(), Some("1/32"));
}

#[test]
fn the_app_can_give_a_combo_new_choices() {
    let (mut h, id) = fx();
    h.ui.with_widget::<Combo, _>(id, |c, ctx| {
        c.set_items(ctx, &["Dark", "Light", "High Contrast", "Sepia"], 3)
    });
    h.frame();
    assert!(h.actions::<ComboAction>().is_empty());
    assert_eq!(h.access().of(id).unwrap().node.value(), Some("Sepia"));
    h.focus(id);
    h.key(NamedKey::ArrowUp);
    assert_eq!(h.actions::<ComboAction>(), [ComboAction::Selected(2)]);
    // A choice past the end is the last one.
    h.ui.with_widget::<Combo, _>(id, |c, ctx| c.set_items(ctx, &["Dark", "Light"], 9));
    h.frame();
    assert_eq!(h.access().of(id).unwrap().node.value(), Some("Light"));
}
