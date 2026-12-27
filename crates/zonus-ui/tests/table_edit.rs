//! A table's cells typed into in place, its context click, and new content with the same count
//! (lane J's MIDI event list, C++ `MidiEventListPanel`: a `TableListBox` edited in place).

use std::cell::RefCell;
use std::rc::Rc;

use zonus_ui::{
    Colour, Column, NamedKey, Point, Primitive, Size, Table, TableAction, WidgetId, accesskit,
};
use zonus_ui_testkit::{Harness, grow};

/// The rows' data, which the app changes.
type Data = Rc<RefCell<Vec<[String; 3]>>>;

fn data(n: usize) -> Data {
    Rc::new(RefCell::new(
        (0..n)
            .map(|r| [format!("Note {r}"), format!("{}", 60 + r), "-".to_string()])
            .collect(),
    ))
}

/// Columns of 120, 80 and 80 px under a 24 px header; rows of 24 px. Only the middle column is
/// editable.
fn table(d: &Data) -> Table {
    let cols = vec![
        Column::new("Event", 120.0),
        Column::new("Value", 80.0),
        Column::new("Length", 80.0),
    ];
    let d = d.clone();
    let n = d.borrow().len();
    Table::new(cols, n, move |r, c| d.borrow()[r][c].clone()).editable(|_, c| c == 1)
}

fn fx(t: Table) -> (Harness, WidgetId) {
    Harness::single(t, Size::new(300.0, 300.0), grow())
}

/// The middle of row `r`, column `c`.
fn cell(r: usize, c: usize) -> Point {
    let x = [60.0, 160.0, 240.0][c];
    Point::new(x, 24.0 + r as f32 * 24.0 + 12.0)
}

fn field(h: &mut Harness) -> Option<zonus_ui_testkit::AccessNode> {
    h.access().find(accesskit::Role::TextInput, None)
}

#[test]
fn a_double_click_names_the_cell_and_an_editable_one_opens_a_field_over_it() {
    let d = data(5);
    let (mut h, _) = fx(table(&d));
    h.double_click(cell(1, 1));
    let a = h.actions::<TableAction>();
    assert!(
        a.contains(&TableAction::CellActivated { row: 1, column: 1 }),
        "{a:?}"
    );
    assert!(a.contains(&TableAction::Activated(1)), "as before: {a:?}");
    let f = field(&mut h).expect("a field over the cell");
    assert_eq!(f.node.value(), Some("61"), "holding the cell's text");
    let b = f.bounds.expect("placed");
    assert_eq!(
        (b.x, b.y, b.w, b.h),
        (120.0, 48.0, 80.0, 24.0),
        "over the cell"
    );
    h.type_text("64");
    h.key(NamedKey::Enter);
    assert_eq!(
        h.actions::<TableAction>(),
        [TableAction::CellEdited {
            row: 1,
            column: 1,
            text: "64".into()
        }]
    );
    assert!(field(&mut h).is_none(), "closed");
    // Escape drops what was typed and reports nothing.
    h.double_click(cell(2, 1));
    h.actions::<TableAction>();
    h.type_text("99");
    h.key(NamedKey::Escape);
    assert!(h.actions::<TableAction>().is_empty());
    assert!(field(&mut h).is_none());
}

#[test]
fn a_cell_the_table_refuses_does_not_open_and_is_drawn_muted() {
    let d = data(5);
    let (mut h, _) = fx(table(&d));
    h.double_click(cell(1, 0));
    assert!(
        h.actions::<TableAction>()
            .contains(&TableAction::CellActivated { row: 1, column: 0 })
    );
    assert!(field(&mut h).is_none(), "the event column is not edited");
    // Row 3, not chosen: its cells' inks, left to right.
    let row = h
        .access()
        .find(accesskit::Role::Row, Some("Note 3, 63, -"))
        .expect("row 3")
        .widget();
    let inks: Vec<Colour> =
        h.ui.display_list(row)
            .unwrap()
            .items()
            .iter()
            .filter_map(|p| match p {
                Primitive::Text { runs, .. } => Some(runs[0].colour),
                _ => None,
            })
            .collect();
    let theme = h.ui.theme();
    let muted = theme.text("row.text:disabled", Default::default()).colour;
    let plain = theme.text("row.text", Default::default()).colour;
    assert_ne!(muted, plain);
    assert_eq!(
        inks,
        [muted, plain, muted],
        "only the editable cell in the usual ink"
    );
}

#[test]
fn a_context_click_reports_its_row_keeping_a_selection_it_is_in() {
    let d = data(3);
    let (mut h, id) = fx(table(&d).multi());
    h.right_click(cell(2, 0));
    let a = h.actions::<TableAction>();
    assert_eq!(
        a[0],
        TableAction::Selected(vec![2]),
        "an unchosen row is chosen first"
    );
    assert!(
        matches!(a[1], TableAction::Context { row: Some(2), at } if at == cell(2, 0)),
        "{a:?}"
    );
    // Three chosen, a context click on one of them keeps all three.
    h.click(cell(0, 0));
    h.hold(zonus_ui::Modifiers {
        shift: true,
        ..Default::default()
    });
    h.click(cell(2, 0));
    h.release_modifiers();
    h.actions::<TableAction>();
    h.right_click(cell(1, 0));
    assert!(matches!(
        h.actions::<TableAction>().as_slice(),
        [TableAction::Context { row: Some(1), .. }]
    ));
    assert_eq!(
        h.ui.with_widget::<Table, _>(id, |t, _| t.selected()),
        Some(vec![0, 1, 2]),
        "the selection stays three"
    );
}

#[test]
fn a_context_click_below_the_rows_names_no_row() {
    let d = data(3);
    let (mut h, _) = fx(table(&d));
    let below = Point::new(60.0, 24.0 + 3.0 * 24.0 + 40.0);
    h.right_click(below);
    assert!(matches!(
        h.actions::<TableAction>().as_slice(),
        [TableAction::Context { row: None, at }] if *at == below
    ));
}

#[test]
fn new_content_with_the_same_count_shows_after_refresh_or_set_count() {
    let d = data(3);
    let (mut h, id) = fx(table(&d));
    let row_label = |h: &mut Harness, r: usize| {
        h.access()
            .all(accesskit::Role::Row)
            .into_iter()
            .find(|n| {
                n.label()
                    .is_some_and(|l| l.starts_with(&format!("Note {r}")))
            })
            .and_then(|n| n.label().map(str::to_string))
    };
    d.borrow_mut()[1][1] = "77".into();
    h.ui.with_widget::<Table, _>(id, |t, ctx| t.refresh(ctx));
    h.frame();
    assert_eq!(row_label(&mut h, 1).as_deref(), Some("Note 1, 77, -"));
    // The tempo map's way: `set_count` with the count it had.
    d.borrow_mut()[2][1] = "88".into();
    h.ui.with_widget::<Table, _>(id, |t, ctx| t.set_count(ctx, 3));
    h.frame();
    assert_eq!(row_label(&mut h, 2).as_deref(), Some("Note 2, 88, -"));
}

/// A single click names its cell, after the row it chose -- also on a row
/// chosen already, which chooses nothing new -- and the second press of a double click does not.
#[test]
fn a_single_click_names_the_cell_after_choosing_its_row() {
    let d = data(5);
    let (mut h, _) = fx(table(&d));
    h.click(cell(2, 2));
    let a = h.actions::<TableAction>();
    assert_eq!(
        a,
        [
            TableAction::Selected(vec![2]),
            TableAction::CellClicked { row: 2, column: 2 }
        ],
        "the row chosen, then the cell"
    );
    h.click(cell(2, 0));
    let a = h.actions::<TableAction>();
    assert_eq!(
        a,
        [TableAction::CellClicked { row: 2, column: 0 }],
        "a chosen row: only the cell"
    );
    h.double_click(cell(3, 1));
    let a = h.actions::<TableAction>();
    let clicked = a
        .iter()
        .filter(|x| matches!(x, TableAction::CellClicked { .. }))
        .count();
    assert_eq!(clicked, 1, "the double click's first press only: {a:?}");
    assert!(
        a.contains(&TableAction::CellActivated { row: 3, column: 1 }),
        "{a:?}"
    );
}
