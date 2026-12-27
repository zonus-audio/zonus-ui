//! The menu bar: flat titles, a menu opened on the press under its title, moved along the bar by
//! the pointer while one is open, closed by a press on its own title; the menu made by the app as
//! it opens, its choice reaching the app; every title an AccessKit menu item.

use zonus_ui::accesskit::Role;
use zonus_ui::{
    Menu, MenuAction, MenuBar, MenuBarAction, MenuCommand, Paint, PointerButton, Primitive, Size,
    Theme, WidgetId,
};
use zonus_ui_testkit::{Harness, fixed};

const TITLES: [&str; 3] = ["File", "Edit", "View"];

fn bar() -> (Harness, WidgetId) {
    let (h, id) = Harness::single(
        MenuBar::new(&TITLES),
        Size::new(400.0, 300.0),
        fixed(300.0, 24.0),
    );
    (h, id)
}

/// The menu of title `i`, as the app makes it when the bar asks.
fn menu(i: usize) -> Menu {
    Menu::new()
        .command(MenuCommand::new(
            10 * i as u32 + 1,
            format!("{} one", TITLES[i]),
        ))
        .command(MenuCommand::new(
            10 * i as u32 + 2,
            format!("{} two", TITLES[i]),
        ))
}

/// The app's side: every `Opening` answered with its menu; the rest returned.
fn answer(h: &mut Harness, bar: WidgetId) -> Vec<u32> {
    let mut chosen = Vec::new();
    for a in h.take_actions() {
        if let Some(&MenuBarAction::Opening(i)) = a.get::<MenuBarAction>() {
            h.ui.with_widget::<MenuBar, _>(bar, |b, ctx| b.open(ctx, i, menu(i)));
        } else if let Some(&MenuAction::Chosen(id)) = a.get::<MenuAction>() {
            chosen.push(id);
        }
    }
    h.frame();
    chosen
}

fn open_title(h: &Harness, bar: WidgetId) -> Option<usize> {
    h.ui.widget::<MenuBar>(bar).and_then(MenuBar::open_index)
}

#[test]
fn a_menu_opens_on_the_press_below_its_title_and_a_click_chooses() {
    let (mut h, bar) = bar();
    let edit = h.access().get(Role::MenuItem, Some("Edit"));
    h.press(PointerButton::Primary, edit.centre());
    answer(&mut h, bar);
    assert_eq!(
        open_title(&h, bar),
        Some(1),
        "open on the press, before the release"
    );
    let (m, t) = (
        h.access().get(Role::Menu, None).bounds.unwrap(),
        edit.bounds.unwrap(),
    );
    assert!(
        (m.y - t.bottom()).abs() < 1.5 && (m.x - t.x).abs() < 1.5,
        "below its title: menu at {m:?}, title at {t:?}"
    );
    h.release(PointerButton::Primary, edit.centre());
    assert!(
        answer(&mut h, bar).is_empty(),
        "the opening press's release chooses nothing"
    );
    h.click_on(Role::MenuItem, Some("Edit two"));
    assert_eq!(
        answer(&mut h, bar),
        [12],
        "the choice reaches the app through the bar"
    );
    assert_eq!(open_title(&h, bar), None, "and the menu is gone");
}

#[test]
fn press_drag_release_chooses_in_one_gesture() {
    let (mut h, bar) = bar();
    let file = h.access().get(Role::MenuItem, Some("File")).centre();
    h.press(PointerButton::Primary, file);
    answer(&mut h, bar);
    let one = h.access().get(Role::MenuItem, Some("File one")).centre();
    h.move_to(one);
    h.release(PointerButton::Primary, one);
    assert_eq!(answer(&mut h, bar), [1]);
}

#[test]
fn the_open_menu_moves_along_the_bar_and_a_press_on_its_title_closes_it() {
    let (mut h, bar) = bar();
    let at = |h: &mut Harness, t: &str| h.access().get(Role::MenuItem, Some(t)).centre();
    // Hovering opens nothing while no menu is open.
    let p = at(&mut h, "View");
    h.move_to(p);
    answer(&mut h, bar);
    assert_eq!(open_title(&h, bar), None);

    let p = at(&mut h, "File");
    h.click(p);
    answer(&mut h, bar);
    assert_eq!(open_title(&h, bar), Some(0));
    let p = at(&mut h, "View");
    h.move_to(p);
    answer(&mut h, bar);
    assert_eq!(
        open_title(&h, bar),
        Some(2),
        "the pointer moved the menu along the bar"
    );
    assert_eq!(h.ui.popups(h.window).len(), 1, "one menu at a time");
    assert!(h.access().find(Role::MenuItem, Some("View one")).is_some());
    assert!(h.access().find(Role::MenuItem, Some("File one")).is_none());

    let p = at(&mut h, "View");
    h.click(p);
    answer(&mut h, bar);
    assert_eq!(
        open_title(&h, bar),
        None,
        "a press on the open title closes it, opening nothing"
    );
    assert!(h.ui.popups(h.window).is_empty());
}

#[test]
fn titles_are_flat_menu_items_and_the_open_one_says_so() {
    let (mut h, bar) = bar();
    assert_eq!(h.access().all(Role::MenuItem).len(), 3);
    assert!(h.access().find(Role::MenuBar, None).is_some());
    h.click_on(Role::MenuItem, Some("View"));
    answer(&mut h, bar);
    assert_eq!(
        h.access()
            .get(Role::MenuItem, Some("View"))
            .node
            .is_expanded(),
        Some(true)
    );
    // Drawn from the theme's tokens, and no gradient: a title is not a button.
    let title = h.ui.children(bar)[2];
    for p in h.ui.display_list(title).unwrap().items() {
        if let Primitive::Rect { fill, .. } = p {
            assert!(
                matches!(fill, Paint::Solid(c) if *c != Theme::MISSING),
                "{fill:?}"
            );
        }
    }
}

/// Zonus's piano roll (lane J): a press on the menu bar left the focused editor without the
/// focus, so its Edit menu acted on something else. The bar leaves the focus
/// where it is; its menu takes it to move by keys, and gives it back as it closes -- by a choice
/// or by Escape -- to the widget that had it.
#[test]
fn a_menu_from_the_bar_gives_the_focus_back_to_the_focused_widget() {
    let (mut h, bar) = bar();
    let field = h.add_styled(zonus_ui::TextField::new("notes"), fixed(200.0, 24.0));
    h.focus(field);
    h.frame();
    assert_eq!(h.ui.focused(h.window), Some(field));

    let edit = h.access().get(Role::MenuItem, Some("Edit")).centre();
    h.press(PointerButton::Primary, edit);
    answer(&mut h, bar);
    h.release(PointerButton::Primary, edit);
    answer(&mut h, bar);
    assert_ne!(
        h.ui.focused(h.window),
        Some(field),
        "the open menu has the keys"
    );
    h.click_on(Role::MenuItem, Some("Edit one"));
    assert_eq!(answer(&mut h, bar), [11]);
    assert_eq!(
        h.ui.focused(h.window),
        Some(field),
        "a choice gives the focus back to the field"
    );

    h.press(PointerButton::Primary, edit);
    answer(&mut h, bar);
    h.release(PointerButton::Primary, edit);
    answer(&mut h, bar);
    h.key(zonus_ui::NamedKey::Escape);
    h.frame();
    assert_eq!(h.ui.focused(h.window), Some(field), "and so does Escape");
}
