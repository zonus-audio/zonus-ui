//! A button that opens a menu opens it on the press, as a pop-up button and a menu bar do (lane G,
//! 2026-10-23, the user: "a normal menu shows already on mouse down"), so press, drag and release
//! on an item choose it in one gesture. `Button::opens_menu` and every `Combo`. The keyboard and
//! an assistive technology's Click press as before.

use zonus_ui::{
    Action, Button, ButtonAction, Combo, ComboAction, EventCtx, LayoutCtx, Menu, MenuAction,
    MenuCommand, NamedKey, Placement, Point, PointerButton, Rect, Size, Widget, WidgetId,
    accesskit,
};
use zonus_ui_testkit::{Harness, fixed};

/// A preset button: its press opens a menu below it.
struct Presets {
    button: Option<WidgetId>,
}

impl Widget for Presets {
    fn on_child_action(&mut self, ctx: &mut EventCtx, action: &Action) -> bool {
        if action.get::<ButtonAction>().is_some() {
            let menu = Menu::new()
                .command(MenuCommand::new(0, "Init"))
                .command(MenuCommand::new(1, "Warm"))
                .command(MenuCommand::new(2, "Wide"));
            let s = ctx.size();
            ctx.show_menu(menu, Rect::new(0.0, 0.0, s.w, s.h), Placement::Below);
            ctx.submit("opened");
            return true;
        }
        false
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        let b = *self
            .button
            .get_or_insert_with(|| ctx.add_child(Button::new("Presets").opens_menu()));
        ctx.place_child(b, Rect::new(0.0, 0.0, size.w, size.h));
    }
}

fn presets() -> (Harness, Point) {
    let mut h = Harness::new(Size::new(400.0, 300.0));
    h.add_styled(Presets { button: None }, fixed(120.0, 28.0));
    let at = h
        .access()
        .get(accesskit::Role::Button, Some("Presets"))
        .centre();
    (h, at)
}

#[test]
fn the_press_opens_the_menu_and_a_release_on_an_item_chooses_it() {
    let (mut h, at) = presets();
    h.press(PointerButton::Primary, at);
    assert_eq!(
        h.actions::<&str>(),
        ["opened"],
        "on the press, not the release"
    );
    assert_eq!(h.ui.popups(h.window).len(), 1);
    let wide = h
        .access()
        .get(accesskit::Role::MenuItem, Some("Wide"))
        .centre();
    h.move_to(wide);
    h.release(PointerButton::Primary, wide);
    assert_eq!(
        h.actions::<MenuAction>(),
        [MenuAction::Chosen(2)],
        "one gesture"
    );
    assert!(h.ui.popups(h.window).is_empty());
}

#[test]
fn a_click_leaves_the_menu_open_and_a_second_press_closes_it() {
    let (mut h, at) = presets();
    h.click(at);
    assert_eq!(h.actions::<&str>(), ["opened"]);
    assert_eq!(
        h.ui.popups(h.window).len(),
        1,
        "the opening release chose nothing"
    );
    assert!(h.actions::<MenuAction>().is_empty());
    h.press(PointerButton::Primary, at);
    h.release(PointerButton::Primary, at);
    assert!(
        h.ui.popups(h.window).is_empty(),
        "closed, as a pop-up button's"
    );
    assert!(h.actions::<&str>().is_empty(), "and not opened again");
}

#[test]
fn the_keyboard_and_an_assistive_technology_still_press_it() {
    let (mut h, _) = presets();
    h.key(NamedKey::Tab);
    h.key(NamedKey::Space);
    assert_eq!(h.actions::<&str>(), ["opened"]);
    h.key(NamedKey::Escape);
    h.access_action(
        accesskit::Role::Button,
        Some("Presets"),
        accesskit::Action::Click,
        None,
    );
    assert_eq!(h.actions::<&str>(), ["opened"]);
}

#[test]
fn a_combo_opens_its_list_on_the_press() {
    let mut h = Harness::new(Size::new(400.0, 300.0));
    let combo = h.add_styled(
        Combo::new(&["Light", "Dark", "High Contrast"], 0),
        fixed(160.0, 28.0),
    );
    let r = h.ui.rect(combo).unwrap();
    let at = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
    h.press(PointerButton::Primary, at);
    assert_eq!(h.ui.popups(h.window).len(), 1, "open on the press");
    let dark = h
        .access()
        .get(accesskit::Role::MenuItemCheckBox, Some("Dark"))
        .centre();
    h.move_to(dark);
    h.release(PointerButton::Primary, dark);
    assert_eq!(h.actions::<ComboAction>(), [ComboAction::Selected(1)]);
}

/// A device header: two menu buttons side by side, both owned by it (lane G's preset and
/// sidechain buttons).
struct Header {
    buttons: Vec<(WidgetId, &'static str)>,
}

impl Widget for Header {
    fn on_child_action(&mut self, ctx: &mut EventCtx, action: &Action) -> bool {
        if action.get::<ButtonAction>().is_some() {
            let Some(i) = self.buttons.iter().position(|b| b.0 == action.source) else {
                return false;
            };
            let (label, at) = (self.buttons[i].1, place(i));
            let menu = Menu::new()
                .command(MenuCommand::new(0, "One"))
                .command(MenuCommand::new(1, "Two"));
            ctx.show_menu(menu, at, Placement::Below);
            ctx.submit(format!("opened {label}"));
            return true;
        }
        false
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, _: Size) {
        if self.buttons.is_empty() {
            for label in ["Presets", "Sidechain"] {
                let b = ctx.add_child(Button::new(label).opens_menu());
                self.buttons.push((b, label));
            }
        }
        for (i, &(b, _)) in self.buttons.iter().enumerate() {
            ctx.place_child(b, place(i));
        }
    }
}

fn place(i: usize) -> Rect {
    Rect::new(i as f32 * 130.0, 0.0, 120.0, 28.0)
}

fn header() -> (Harness, Point, Point) {
    let mut h = Harness::new(Size::new(400.0, 300.0));
    h.add_styled(Header { buttons: vec![] }, fixed(260.0, 28.0));
    let centre = |h: &mut Harness, n| h.access().get(accesskit::Role::Button, Some(n)).centre();
    let (p, s) = (centre(&mut h, "Presets"), centre(&mut h, "Sidechain"));
    (h, p, s)
}

#[test]
fn a_press_on_another_menu_button_switches_to_its_menu() {
    let (mut h, presets, sidechain) = header();
    h.click(presets);
    assert_eq!(h.actions::<String>(), ["opened Presets"]);
    h.press(PointerButton::Primary, sidechain);
    assert_eq!(
        h.actions::<String>(),
        ["opened Sidechain"],
        "the first menu closed and the press went on to the other button, as between menu-bar titles"
    );
    assert_eq!(h.ui.popups(h.window).len(), 1, "only the second menu");
    let two = h
        .access()
        .get(accesskit::Role::MenuItem, Some("Two"))
        .centre();
    h.move_to(two);
    h.release(PointerButton::Primary, two);
    assert_eq!(
        h.actions::<MenuAction>(),
        [MenuAction::Chosen(1)],
        "and chooses in the same gesture"
    );
}

#[test]
fn a_press_on_its_own_button_or_elsewhere_only_closes_the_menu() {
    let (mut h, presets, _) = header();
    h.click(presets);
    h.actions::<String>();
    h.click(presets);
    assert!(h.ui.popups(h.window).is_empty());
    assert!(
        h.actions::<String>().is_empty(),
        "its own button: closed, not opened again"
    );
    h.click(presets);
    h.actions::<String>();
    h.click(Point::new(390.0, 290.0));
    assert!(h.ui.popups(h.window).is_empty());
    assert!(
        h.actions::<String>().is_empty(),
        "elsewhere: closed, nothing else"
    );
}
