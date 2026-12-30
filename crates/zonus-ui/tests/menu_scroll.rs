//! A menu taller than its room scrolls (the user, 2026-10-24: a menu taller than the screen was
//! cut). It moves a whole row at a time, so no row is ever cut: by the wheel, by the keyboard
//! (the highlighted row is kept in view), and by resting the pointer on the arrow strip at its
//! top or bottom, as a macOS menu does. A combo's list opens with its choice in view. Rows out of
//! view are neither drawn nor hit; assistive technologies still have every item.

use std::time::Duration;

use zonus_ui::{
    Colour, Combo, ComboAction, EventCtx, Menu, MenuAction, MenuCommand, NamedKey, Placement,
    Point, PointerButton, PointerEvent, PointerKind, Primitive, Rect, Size, TextStyle, Theme,
    Widget, WidgetId, WidgetState, accesskit, tokens,
};
use zonus_ui_testkit::{Harness, fixed};

/// Opens thirty presets at the top of a 300x200 window on a right press.
struct Owner;

impl Widget for Owner {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if e.kind == PointerKind::Down(PointerButton::Secondary) {
            let mut menu = Menu::new();
            for i in 0..30 {
                menu = menu.command(MenuCommand::new(i, format!("Preset {i}")));
            }
            ctx.show_menu(menu, Rect::new(10.0, 0.0, 0.0, 0.0), Placement::At);
            ctx.set_handled();
        }
    }
}

fn open() -> (Harness, WidgetId) {
    let mut h = Harness::new(Size::new(300.0, 200.0));
    h.add_styled(Owner, fixed(300.0, 200.0));
    h.right_click(Point::new(10.0, 0.0));
    let menu = h.ui.popups(h.window)[0];
    (h, menu)
}

/// The rows in view, by index.
fn shown(h: &Harness, menu: WidgetId) -> Vec<usize> {
    h.ui.children(menu)
        .iter()
        .enumerate()
        .filter(|(_, r)| !h.ui.paint_clip(**r).unwrap().is_empty())
        .map(|(i, _)| i)
        .collect()
}

#[test]
fn a_menu_taller_than_its_room_shows_whole_rows_from_the_top() {
    let (mut h, menu) = open();
    let r = h.ui.rect(menu).unwrap();
    assert_eq!(r.h, 200.0, "as tall as the room");
    let rows = shown(&h, menu);
    assert_eq!(rows.first(), Some(&0));
    assert!(rows.len() < 30 && rows.len() > 4, "{rows:?}");
    let window = Rect::new(0.0, 0.0, 300.0, 200.0);
    for &i in &rows {
        let rr = h.ui.rect(h.ui.children(menu)[i]).unwrap();
        assert!(
            r.contains_rect(&rr) && window.contains_rect(&rr),
            "row {i} whole: {rr:?}"
        );
    }
    assert_eq!(
        h.access().all(accesskit::Role::MenuItem).len(),
        30,
        "every item for assistive technologies"
    );
}

#[test]
fn the_wheel_scrolls_by_rows_and_stops_at_the_ends() {
    let (mut h, menu) = open();
    let first = shown(&h, menu);
    h.wheel(Point::new(60.0, 100.0), 0.0, -3.0);
    let after = shown(&h, menu);
    assert_eq!(after[0], 3, "three rows down: {after:?}");
    assert_eq!(after.len(), first.len());
    h.wheel(Point::new(60.0, 100.0), 0.0, -100.0);
    assert_eq!(
        *shown(&h, menu).last().unwrap(),
        29,
        "the last row at the bottom"
    );
    h.wheel(Point::new(60.0, 100.0), 0.0, 100.0);
    assert_eq!(shown(&h, menu)[0], 0, "and back to the top");
}

#[test]
fn the_keyboard_keeps_the_highlight_in_view_and_chooses_beyond_the_first_view() {
    let (mut h, menu) = open();
    h.key(NamedKey::ArrowUp); // from nothing: the last row
    assert_eq!(*shown(&h, menu).last().unwrap(), 29);
    h.key(NamedKey::Enter);
    assert_eq!(h.actions::<MenuAction>(), [MenuAction::Chosen(29)]);
}

#[test]
fn resting_on_the_bottom_arrow_scrolls() {
    let (mut h, menu) = open();
    h.move_to(Point::new(60.0, 194.0));
    h.advance(Duration::from_millis(600));
    assert!(shown(&h, menu)[0] > 2, "{:?}", shown(&h, menu));
    // A row out of view is not hit: the bottom strip is not a row.
    h.click(Point::new(60.0, 194.0));
    assert!(h.actions::<MenuAction>().is_empty());
}

#[test]
fn back_on_a_row_from_an_arrow_the_scrolling_stops() {
    // The person, 2026-12-21: the menu kept scrolling with the pointer back on its rows, which
    // took the moves, until it left the menu.
    let (mut h, menu) = open();
    h.move_to(Point::new(60.0, 194.0));
    h.advance(Duration::from_millis(300));
    let first = shown(&h, menu)[0];
    assert!(first > 0, "it scrolled down");
    h.move_to(Point::new(60.0, 100.0));
    h.advance(Duration::from_millis(600));
    assert_eq!(shown(&h, menu)[0], first, "stopped on the row");
    h.move_to(Point::new(60.0, 6.0));
    h.advance(Duration::from_millis(300));
    let back = shown(&h, menu)[0];
    assert!(back < first, "the top arrow scrolls up: {back}");
    h.move_to(Point::new(60.0, 100.0));
    h.advance(Duration::from_millis(600));
    assert_eq!(shown(&h, menu)[0], back, "and stops again");
}

#[test]
fn a_combo_list_opens_with_its_choice_in_view() {
    let mut h = Harness::new(Size::new(300.0, 200.0));
    let items: Vec<String> = (0..40).map(|i| format!("Item {i}")).collect();
    let refs: Vec<&str> = items.iter().map(String::as_str).collect();
    let c = h.add_styled(Combo::new(&refs, 33), fixed(140.0, 28.0));
    let r = h.ui.rect(c).unwrap();
    h.click(Point::new(r.x + 20.0, r.y + 14.0));
    let menu = h.ui.popups(h.window)[0];
    assert!(shown(&h, menu).contains(&33), "{:?}", shown(&h, menu));
    h.key(NamedKey::Enter);
    assert_eq!(
        h.actions::<ComboAction>(),
        [] as [ComboAction; 0],
        "its own choice again"
    );
}

/// Opens the thirty presets as a drop-down under a bar title at (10, 40, 50, 20).
struct Title;

impl Widget for Title {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if e.kind == PointerKind::Down(PointerButton::Primary) {
            let mut menu = Menu::new();
            for i in 0..30 {
                menu = menu.command(MenuCommand::new(i, format!("Preset {i}")));
            }
            ctx.show_menu(menu, Rect::new(10.0, 40.0, 50.0, 20.0), Placement::Below);
            ctx.set_handled();
        }
    }
}

#[test]
fn a_drop_down_taller_than_its_room_stays_under_its_title_and_scrolls() {
    // The user, 2026-10-25: a long menu from Zonus's menu bar rose over the bar itself.
    let mut h = Harness::new(Size::new(300.0, 200.0));
    h.add_styled(Title, fixed(300.0, 200.0));
    h.click(Point::new(20.0, 50.0));
    let menu = h.ui.popups(h.window)[0];
    let r = h.ui.rect(menu).unwrap();
    assert!(
        r.y >= 60.0 && r.bottom() <= 200.0 + 0.01,
        "under the title (bottom 60), inside the window: {r:?}"
    );
    let rows = shown(&h, menu);
    assert_eq!(rows.first(), Some(&0), "from the top: {rows:?}");
    assert!(rows.len() < 30, "it scrolls: {} rows shown", rows.len());
}

#[test]
fn a_drop_down_with_more_room_above_opens_above_and_never_over_its_title() {
    let mut h = Harness::new(Size::new(300.0, 200.0));
    struct Low;
    impl Widget for Low {
        fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
            if e.kind == PointerKind::Down(PointerButton::Primary) {
                let mut menu = Menu::new();
                for i in 0..30 {
                    menu = menu.command(MenuCommand::new(i, format!("Preset {i}")));
                }
                ctx.show_menu(menu, Rect::new(10.0, 150.0, 50.0, 20.0), Placement::Below);
                ctx.set_handled();
            }
        }
    }
    h.add_styled(Low, fixed(300.0, 200.0));
    h.click(Point::new(20.0, 160.0));
    let menu = h.ui.popups(h.window)[0];
    let r = h.ui.rect(menu).unwrap();
    assert!(
        r.y >= -0.01 && r.bottom() <= 150.0 + 0.01,
        "above the title (top 150), inside the window: {r:?}"
    );
}

#[test]
fn a_theme_switched_live_draws_the_arrows_in_its_ink() {
    let (mut h, menu) = open();
    h.frame();
    let inks = |h: &Harness| -> Vec<Colour> {
        h.ui.display_list(menu)
            .unwrap()
            .items()
            .iter()
            .filter_map(|p| match p {
                Primitive::Text { runs, .. } => runs.first().map(|r| r.colour),
                _ => None,
            })
            .collect()
    };
    let old = Theme::neutral().text(tokens::MENU_TEXT, WidgetState::default());
    assert_eq!(inks(&h)[1], old.colour, "more rows below");
    // Another ink alone: no metric changes, so the switch itself lays nothing out.
    let ink = Colour::rgb(0x123456);
    let style = TextStyle { colour: ink, ..old };
    h.ui.set_theme(Theme::neutral().with_text(tokens::MENU_TEXT, style));
    h.frame();
    assert_eq!(inks(&h)[1], ink, "the arrow in the new ink");
}
