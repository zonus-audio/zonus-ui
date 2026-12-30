//! The table and the tabs. A table's header names its columns: a click asks the app to sort
//! (the data is the app's), dragging a column's edge resizes it live and reports once; its rows
//! are the list's. Tabs show one page of several; a click or the arrows choose another, and the
//! pages not shown are hidden from assistive technologies too.

use zonus_ui::{
    Button, Colour, Column, Container, Label, NamedKey, Point, PointerButton, Primitive, Size,
    Table, TableAction, Tabs, TabsAction, TextStyle, Theme, WidgetId, WidgetState, accesskit,
    tokens,
};
use zonus_ui_testkit::fixed;
use zonus_ui_testkit::{Harness, grow};

fn fx(widget: impl zonus_ui::Widget) -> (Harness, WidgetId) {
    Harness::single(widget, Size::new(300.0, 200.0), grow())
}

fn table() -> Table {
    let cols = vec![
        Column::new("Name", 120.0),
        Column::new("Gain", 80.0),
        Column::new("Pan", 80.0),
    ];
    Table::new(cols, 50, |r, c| match c {
        0 => format!("Track {}", r + 1),
        1 => format!("{} dB", -(r as i32)),
        _ => "C".into(),
    })
}

#[test]
fn a_header_click_asks_to_sort_and_a_second_turns_the_order() {
    let (mut h, _) = fx(table());
    h.click(Point::new(60.0, 12.0));
    h.click(Point::new(60.0, 12.0));
    h.click(Point::new(160.0, 12.0));
    let a = h.actions::<TableAction>();
    let sorts: Vec<&TableAction> = a
        .iter()
        .filter(|x| matches!(x, TableAction::Sort { .. }))
        .collect();
    assert_eq!(
        sorts,
        [
            &TableAction::Sort {
                column: 0,
                ascending: true
            },
            &TableAction::Sort {
                column: 0,
                ascending: false
            },
            &TableAction::Sort {
                column: 1,
                ascending: true
            }
        ],
    );
}

#[test]
fn dragging_a_columns_edge_resizes_it_live_and_reports_once() {
    let (mut h, id) = fx(table());
    // The edge between Name and Gain is at x 120.
    h.move_to(Point::new(120.0, 12.0));
    assert_eq!(h.ui.cursor(h.window), zonus_ui::CursorIcon::ColResize);
    h.press(PointerButton::Primary, Point::new(120.0, 12.0));
    h.move_to(Point::new(160.0, 12.0));
    assert!(
        h.actions::<TableAction>().is_empty(),
        "live, not reported yet"
    );
    assert_eq!(h.ui.widget::<Table>(id).unwrap().column_width(0), 160.0);
    h.release(PointerButton::Primary, Point::new(160.0, 12.0));
    assert_eq!(
        h.actions::<TableAction>(),
        [TableAction::ColumnResized {
            column: 0,
            width: 160.0
        }]
    );
    h.press(PointerButton::Primary, Point::new(160.0, 12.0));
    h.move_to(Point::new(-100.0, 12.0));
    h.release(PointerButton::Primary, Point::new(-100.0, 12.0));
    assert_eq!(
        h.ui.widget::<Table>(id).unwrap().column_width(0),
        32.0,
        "a column keeps 32 px"
    );
}

#[test]
fn a_tables_rows_are_chosen_as_a_lists_and_read_as_rows() {
    let (mut h, _) = fx(table());
    // The rows start under the 24 px header.
    h.click(Point::new(60.0, 24.0 + 24.0 + 12.0));
    assert_eq!(
        h.actions::<TableAction>(),
        [
            TableAction::Selected(vec![1]),
            TableAction::CellClicked { row: 1, column: 0 }
        ]
    );
    let tree = h.access();
    let row = tree.find(accesskit::Role::Row, Some("Track 2, -1 dB, C"));
    assert!(
        row.is_some_and(|r| r.node.is_selected() == Some(true)),
        "a row reads its cells"
    );
    let headers: Vec<String> = tree
        .all(accesskit::Role::ColumnHeader)
        .iter()
        .filter_map(|n| n.label().map(str::to_owned))
        .collect();
    assert_eq!(headers, ["Name", "Gain", "Pan"]);
}

fn tabs(fx_pages: &mut Vec<WidgetId>) -> Harness {
    let (mut h, id) = fx(Tabs::new(&["Mix", "FX", "Routing"], 0));
    for name in ["mix page", "fx page", "routing page"] {
        fx_pages.push(h.ui.add_child(id, Label::new(name)).unwrap());
    }
    h.frame();
    h
}

#[test]
fn tabs_show_one_page_and_a_click_or_the_arrows_choose_another() {
    let mut pages = Vec::new();
    let mut h = tabs(&mut pages);
    let shown = |h: &Harness| {
        pages
            .iter()
            .map(|&p| h.ui.rect(p).is_some_and(|r| !r.is_empty()))
            .collect::<Vec<_>>()
    };
    assert_eq!(shown(&h), [true, false, false]);
    let page = h.ui.rect(pages[0]).unwrap();
    assert!(page.y >= 28.0, "below the strip: {page:?}");
    // The tabs are left to right in the strip; FX is the second.
    h.click_on(accesskit::Role::Tab, Some("FX"));
    assert_eq!(h.actions::<TabsAction>(), [TabsAction::Selected(1)]);
    assert_eq!(shown(&h), [false, true, false]);
    h.key(NamedKey::ArrowRight);
    assert_eq!(h.actions::<TabsAction>(), [TabsAction::Selected(2)]);
    let tree = h.access();
    let hidden: Vec<bool> = pages
        .iter()
        .map(|&p| tree.of(p).is_some_and(|n| n.node.is_hidden()))
        .collect();
    assert_eq!(
        hidden,
        [true, true, false],
        "pages not shown are hidden from assistive technologies"
    );
}

#[test]
fn the_app_chooses_a_tables_rows_without_hearing_back() {
    // Lane A's tempo map: points chosen in the lane are the rows chosen in the table.
    let (mut h, id) = fx(table());
    h.ui.with_widget::<Table, _>(id, |t, ctx| t.set_selected(ctx, &[3, 40]));
    h.frame();
    assert_eq!(h.ui.widget::<Table>(id).unwrap().selected(), [3, 40]);
    assert!(
        h.actions::<TableAction>().is_empty(),
        "not reported back to the app"
    );
}

#[test]
fn a_hidden_page_paints_nothing_takes_no_input_and_is_out_of_the_access_tree() {
    // Lane I's settings: a hidden page's children overflowed its empty place and painted over
    // the shown page, and the testkit found their buttons first.
    let (mut h, id) = fx(Tabs::new(&["Menus", "Macros"], 0));
    let shown = h.ui.add_child(id, Container::new()).unwrap();
    let hidden = h.ui.add_child(id, Container::new()).unwrap();
    h.ui.add_child_styled(shown, Button::new("Add"), fixed(80.0, 24.0))
        .unwrap();
    let other =
        h.ui.add_child_styled(hidden, Button::new("Add"), fixed(80.0, 24.0))
            .unwrap();
    h.frame();
    let clip = h.ui.paint_clip(other).unwrap();
    assert!(
        clip.is_empty(),
        "the hidden page's button paints nowhere: {clip:?}"
    );
    let page = h.ui.paint_clip(hidden).unwrap();
    assert!(page.is_empty(), "nor the page itself: {page:?}");
    let r = h.ui.rect(other).unwrap();
    assert_ne!(
        h.ui.hit_test(h.window, Point::new(r.x + 2.0, r.y + 2.0)),
        Some(other),
        "nor is hit"
    );
    let tree = h.access();
    let adds: Vec<_> = tree
        .nodes()
        .into_iter()
        .filter(|n| n.role() == accesskit::Role::Button && n.label() == Some("Add"))
        .collect();
    assert_eq!(
        adds.len(),
        1,
        "only the shown page's button: {}",
        tree.outline()
    );
    // Shown again, its subtree comes back.
    h.click_on(accesskit::Role::Tab, Some("Macros"));
    let tree = h.access();
    assert!(tree.of(other).is_some(), "{}", tree.outline());
    assert!(!h.ui.paint_clip(other).unwrap().is_empty());
}

#[test]
fn tabs_past_the_edge_wait_behind_a_button_with_a_menu() {
    // Settings: ten tabs in a 660 px window.
    let titles = [
        "General", "Audio", "MIDI", "Plug-ins", "Themes", "Keys", "Toolbar", "Menus", "Macros",
        "Paths",
    ];
    // Tall enough for the menu: popups stay in their window.
    let (mut h, _) = Harness::single(Tabs::new(&titles, 0), Size::new(300.0, 400.0), grow());
    h.frame();
    let tree = h.access();
    let seen: Vec<String> = tree
        .nodes()
        .into_iter()
        .filter(|n| n.role() == accesskit::Role::Tab && n.bounds.is_some_and(|b| b.w > 0.0))
        .filter_map(|n| n.label().map(str::to_owned))
        .collect();
    assert!(
        seen.len() < titles.len() && seen[0] == "General",
        "only those that fit: {seen:?}"
    );
    assert!(
        tree.find(accesskit::Role::Tab, Some("Paths")).is_none(),
        "a tab waiting behind the button is not found: assistive technologies skip it"
    );
    let more = tree.get(accesskit::Role::Button, Some("More tabs"));
    let b = more.bounds.unwrap();
    assert!(b.right() <= 300.0 + 0.5, "at the strip's right end: {b:?}");
    // The menu lists the rest; choosing one selects it and brings it into the strip.
    h.click_on(accesskit::Role::Button, Some("More tabs"));
    let menu = h.access();
    let items: Vec<String> = menu
        .nodes()
        .into_iter()
        .filter(|n| n.role() == accesskit::Role::MenuItem)
        .filter_map(|n| n.label().map(str::to_owned))
        .collect();
    assert_eq!(items.last().map(String::as_str), Some("Paths"), "{items:?}");
    assert!(!items.contains(&"General".to_owned()), "{items:?}");
    h.click_on(accesskit::Role::MenuItem, Some("Paths"));
    assert_eq!(h.actions::<TabsAction>(), [TabsAction::Selected(9)]);
    let tree = h.access();
    let paths = tree.get(accesskit::Role::Tab, Some("Paths"));
    assert!(
        paths
            .bounds
            .is_some_and(|b| b.w > 0.0 && b.right() <= 300.0),
        "the chosen tab in the strip: {:?}",
        paths.bounds
    );
}

/// The inks of the texts `id` itself drew, in order.
fn inks(h: &Harness, id: WidgetId) -> Vec<Colour> {
    h.ui.display_list(id)
        .unwrap()
        .items()
        .iter()
        .filter_map(|p| match p {
            Primitive::Text { runs, .. } => runs.first().map(|r| r.colour),
            _ => None,
        })
        .collect()
}

#[test]
fn a_theme_switched_live_draws_the_header_in_its_ink() {
    let (mut h, t) = fx(table());
    h.frame();
    let header = h.ui.children(t)[0];
    let old = Theme::neutral().text(tokens::TABLE_HEADER_TEXT, WidgetState::default());
    assert_eq!(inks(&h, header), [old.colour; 3], "the three titles");
    // Another ink alone: no metric changes, so the switch itself lays nothing out.
    let ink = Colour::rgb(0x123456);
    let style = TextStyle { colour: ink, ..old };
    h.ui.set_theme(Theme::neutral().with_text(tokens::TABLE_HEADER_TEXT, style));
    h.frame();
    assert_eq!(inks(&h, header), [ink; 3], "the titles in the new ink");
}
