//! Lists and trees: rows made only while in view, chosen by click, ⌘/Ctrl-click and Shift-click,
//! walked by the keyboard with the cursor kept in view, activated by Return or a double click;
//! a tree's rows open and close by their triangle and the arrows. Each row is its own AccessKit
//! node.

use zonus_ui::{
    List, ListAction, Modifiers, NamedKey, Point, Size, Tree, TreeAction, TreeItem, WidgetId,
    accesskit,
};
use zonus_ui_testkit::{Harness, grow};

const ROW: f32 = 24.0;

/// A 200x120 view: five rows of 24 px.
fn fx(widget: impl zonus_ui::Widget) -> (Harness, WidgetId) {
    Harness::single(widget, Size::new(200.0, 120.0), grow())
}

fn cmd() -> Modifiers {
    if cfg!(target_os = "macos") {
        Modifiers {
            meta: true,
            ..Default::default()
        }
    } else {
        Modifiers {
            ctrl: true,
            ..Default::default()
        }
    }
}

fn shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..Default::default()
    }
}

fn click(h: &mut Harness, x: f32, y: f32, m: Modifiers) {
    h.hold(m);
    h.click(Point::new(x, y));
    h.release_modifiers();
}

/// Clicks row `i` of those in view (0 at the top).
fn row(h: &mut Harness, i: usize, m: Modifiers) {
    click(h, 60.0, ROW * i as f32 + ROW / 2.0, m);
}

fn key(h: &mut Harness, k: NamedKey, m: Modifiers) {
    h.hold(m);
    h.key(k);
    h.release_modifiers();
}

/// The rows AccessKit sees: (label, selected).
fn seen_rows(h: &mut Harness) -> Vec<(String, bool)> {
    let mut out: Vec<(f32, String, bool)> = h
        .access()
        .nodes()
        .into_iter()
        .filter(|n| {
            matches!(
                n.role(),
                accesskit::Role::ListBoxOption | accesskit::Role::TreeItem
            )
        })
        .map(|n| {
            (
                n.bounds.map_or(0.0, |b| b.y),
                n.label().unwrap_or_default().to_owned(),
                n.node.is_selected() == Some(true),
            )
        })
        .collect();
    // Top to bottom, as they are seen: tree order need not be.
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|(_, l, s)| (l, s)).collect()
}

fn names() -> List {
    List::new(1000, |i| format!("Track {}", i + 1)).multi()
}

#[test]
fn a_list_makes_only_the_rows_in_view() {
    let (mut h, _) = fx(names());
    let rows = seen_rows(&mut h);
    assert!(rows.len() <= 8 && rows[0].0 == "Track 1", "{rows:?}");
}

#[test]
fn clicks_choose_one_add_one_and_extend() {
    let (mut h, id) = fx(names());
    row(&mut h, 1, Modifiers::default());
    assert_eq!(h.actions::<ListAction>(), [ListAction::Selected(vec![1])]);
    row(&mut h, 3, cmd());
    assert_eq!(
        h.actions::<ListAction>(),
        [ListAction::Selected(vec![1, 3])],
        "⌘/Ctrl adds"
    );
    row(&mut h, 1, cmd());
    assert_eq!(
        h.actions::<ListAction>(),
        [ListAction::Selected(vec![3])],
        "and takes away"
    );
    row(&mut h, 0, shift());
    assert_eq!(
        h.actions::<ListAction>(),
        [ListAction::Selected(vec![0, 1])],
        "Shift extends from the anchor: the row last clicked, even one ⌘ took away"
    );
    let sel: Vec<bool> = seen_rows(&mut h).iter().take(5).map(|r| r.1).collect();
    assert_eq!(sel, [true, true, false, false, false]);
    assert_eq!(h.ui.focused(h.window), Some(id), "a click focuses the list");
}

#[test]
fn the_keyboard_walks_the_rows_and_keeps_the_cursor_in_view() {
    let (mut h, _) = fx(names());
    row(&mut h, 0, Modifiers::default());
    h.actions::<ListAction>();
    for _ in 0..7 {
        key(&mut h, NamedKey::ArrowDown, Modifiers::default());
    }
    let last = h.actions::<ListAction>().pop();
    assert_eq!(last, Some(ListAction::Selected(vec![7])));
    let rows = seen_rows(&mut h);
    assert!(
        rows.iter().any(|r| r.0 == "Track 8" && r.1),
        "row 8 is in view and chosen: {rows:?}"
    );
    key(&mut h, NamedKey::ArrowDown, shift());
    key(&mut h, NamedKey::ArrowDown, shift());
    assert_eq!(
        h.actions::<ListAction>().pop(),
        Some(ListAction::Selected(vec![7, 8, 9]))
    );
    key(&mut h, NamedKey::End, Modifiers::default());
    assert_eq!(
        h.actions::<ListAction>().pop(),
        Some(ListAction::Selected(vec![999]))
    );
    assert!(seen_rows(&mut h).iter().any(|r| r.0 == "Track 1000"));
    key(&mut h, NamedKey::Enter, Modifiers::default());
    assert_eq!(h.actions::<ListAction>(), [ListAction::Activated(999)]);
}

#[test]
fn a_double_click_activates_and_a_single_list_takes_one() {
    let (mut h, _) = fx(List::new(10, |i| format!("Item {i}")));
    h.double_click(Point::new(60.0, ROW * 2.0 + ROW / 2.0));
    assert_eq!(
        h.actions::<ListAction>(),
        [ListAction::Selected(vec![2]), ListAction::Activated(2)]
    );
    row(&mut h, 4, cmd());
    assert_eq!(
        h.actions::<ListAction>(),
        [ListAction::Selected(vec![4])],
        "one at a time"
    );
}

fn tree() -> Tree {
    let item = |id, label: &str, children| TreeItem {
        id,
        label: label.into(),
        children,
    };
    Tree::new(vec![
        item(
            1,
            "Drums",
            vec![item(11, "Kick", vec![]), item(12, "Snare", vec![])],
        ),
        item(2, "Bass", vec![]),
        item(3, "Keys", vec![item(31, "Piano", vec![])]),
    ])
}

#[test]
fn a_tree_opens_and_closes_its_rows() {
    let (mut h, _) = fx(tree());
    let labels = |h: &mut Harness| seen_rows(h).into_iter().map(|r| r.0).collect::<Vec<_>>();
    assert_eq!(labels(&mut h), ["Drums", "Bass", "Keys"], "closed at first");
    // The triangle is at the left of the row, before its indent.
    click(&mut h, 8.0, ROW / 2.0, Modifiers::default());
    assert_eq!(h.actions::<TreeAction>(), [TreeAction::Expanded(1, true)]);
    assert_eq!(labels(&mut h), ["Drums", "Kick", "Snare", "Bass", "Keys"]);
    // Select Keys and open it by the keyboard; Left closes it, Left again goes to its parent.
    row(&mut h, 4, Modifiers::default());
    key(&mut h, NamedKey::ArrowRight, Modifiers::default());
    assert_eq!(
        labels(&mut h),
        ["Drums", "Kick", "Snare", "Bass", "Keys", "Piano"]
    );
    key(&mut h, NamedKey::ArrowRight, Modifiers::default());
    key(&mut h, NamedKey::ArrowLeft, Modifiers::default());
    key(&mut h, NamedKey::ArrowLeft, Modifiers::default());
    let a = h.actions::<TreeAction>();
    assert!(
        a.contains(&TreeAction::Selected(vec![3])) && a.contains(&TreeAction::Expanded(3, true)),
        "{a:?}"
    );
    assert!(
        a.contains(&TreeAction::Selected(vec![31])),
        "Right on an open row goes into it: {a:?}"
    );
    assert!(
        a.contains(&TreeAction::Expanded(3, false)) || labels(&mut h).len() == 5,
        "{a:?}"
    );
    let kick = h
        .access()
        .nodes()
        .into_iter()
        .find(|n| n.label() == Some("Kick"))
        .unwrap();
    assert_eq!(kick.role(), accesskit::Role::TreeItem);
    assert_eq!(kick.node.level(), Some(2), "a child is one level in");
}

#[test]
fn the_app_chooses_rows_without_hearing_back_and_the_cursor_comes_into_view() {
    // Lane I's command list: after Add, the new row is the selection, scrolled to.
    let (mut h, id) = fx(names());
    h.ui.with_widget::<List, _>(id, |l, ctx| l.set_selected(ctx, &[499]));
    h.frame();
    assert_eq!(h.ui.widget::<List>(id).unwrap().selected(), [499]);
    assert!(
        h.actions::<ListAction>().is_empty(),
        "the app's own choice is not reported"
    );
    let rows = seen_rows(&mut h);
    assert!(
        rows.iter().any(|(l, s)| l == "Track 500" && *s),
        "in view and shown chosen: {rows:?}"
    );
    // Rows past the end are dropped; none clears.
    h.ui.with_widget::<List, _>(id, |l, ctx| l.set_selected(ctx, &[2, 5000]));
    assert_eq!(h.ui.widget::<List>(id).unwrap().selected(), [2]);
    h.ui.with_widget::<List, _>(id, |l, ctx| l.set_selected(ctx, &[]));
    assert!(h.ui.widget::<List>(id).unwrap().selected().is_empty());
    // The keyboard goes on from the app's choice.
    h.ui.with_widget::<List, _>(id, |l, ctx| l.set_selected(ctx, &[10]));
    h.ui.focus(id);
    key(&mut h, NamedKey::ArrowDown, Modifiers::default());
    assert_eq!(h.actions::<ListAction>(), [ListAction::Selected(vec![11])]);
}

#[test]
fn new_rows_replace_the_old_in_place_keeping_the_list_and_its_focus() {
    let (mut h, id) = fx(names());
    h.ui.focus(id);
    row(&mut h, 1, Modifiers::default());
    h.actions::<ListAction>();
    h.ui.with_widget::<List, _>(id, |l, ctx| {
        l.set_labels(ctx, 3, |i| ["Play", "Stop", "Record"][i].to_owned())
    });
    h.frame();
    let rows = seen_rows(&mut h);
    assert_eq!(
        rows,
        [
            ("Play".to_owned(), false),
            ("Stop".to_owned(), true),
            ("Record".to_owned(), false)
        ],
        "the new labels, the choice kept where it still is"
    );
    assert_eq!(h.ui.widget::<List>(id).unwrap().label(2), "Record");
    assert_eq!(
        h.ui.focused(h.window),
        Some(id),
        "the same list, still focused"
    );
}

/// A list's rows can carry an icon left of their text (lane I: the command-list editor's icon
/// gutter, C++ `CommandItemListEditor`); a row without one has none but its text in line with
/// the others', and `set_labels` keeps them.
#[test]
fn a_lists_rows_can_carry_icons() {
    let mut images = zonus_ui::Ui::new(std::time::Instant::now());
    let icon = images.add_image(zonus_ui::Raster::from_rgba(1, 1, vec![255; 4]).unwrap());
    let (mut h, list) =
        fx(List::new(3, |i| format!("Command {i}")).with_icons(move |i| (i != 1).then_some(icon)));
    // The rows in view, top to bottom: the list's row widgets, under its scroll view.
    let row_items = |h: &Harness, i: usize| {
        let mut rows = Vec::new();
        let mut stack = vec![list];
        while let Some(w) = stack.pop() {
            if h.ui.debug_name(w) == Some("RowWidget") {
                rows.push(w);
            }
            stack.extend(h.ui.children(w).iter().copied());
        }
        rows.sort_by(|a, b| {
            h.ui.rect(*a)
                .unwrap()
                .y
                .total_cmp(&h.ui.rect(*b).unwrap().y)
        });
        h.ui.display_list(rows[i]).unwrap().items().to_vec()
    };
    let shape = |items: &[zonus_ui::Primitive]| {
        let image = items.iter().find_map(|p| match p {
            zonus_ui::Primitive::Image { rect, image, .. } => Some((*rect, *image)),
            _ => None,
        });
        let text_x = items.iter().find_map(|p| match p {
            zonus_ui::Primitive::Text { origin, .. } => Some(origin.x),
            _ => None,
        });
        (image, text_x)
    };
    let (image, text_x) = shape(&row_items(&h, 0));
    let (rect, id) = image.expect("row 0 has its icon");
    assert_eq!(id, icon);
    assert!(
        text_x.unwrap() >= rect.right(),
        "the text after the icon: {text_x:?} vs {rect:?}"
    );
    let (none, plain_x) = shape(&row_items(&h, 1));
    assert!(none.is_none(), "row 1 has none");
    assert_eq!(plain_x, text_x, "and its text in line with the others'");
    h.ui.with_widget::<List, _>(list, |l, ctx| {
        l.set_labels(ctx, 3, |i| format!("Renamed {i}"))
    });
    h.frame();
    assert!(
        shape(&row_items(&h, 2)).0.is_some(),
        "set_labels keeps the icons"
    );
}
