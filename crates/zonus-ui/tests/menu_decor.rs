//! A menu row's icon or colour swatch (`MenuCommand::icon`, `MenuCommand::swatch`, a submenu's
//! `Menu::submenu_with`): drawn in a slot before the label, which every row of that menu keeps so
//! the labels line up. The icon is tinted with the row's text colour, as a toolbar's is; a swatch
//! is a 14 px rounded square with a faint dark edge, as the C++ app's `makeColourSwatch`. The slot
//! is also the tick's column (the user's choice, 2026-10-22): a checked swatch is ringed, a checked
//! icon sits on a chip, both in the row's text colour, and a checked row with neither shows its
//! tick there.

use zonus_ui::{
    Colour, EventCtx, Menu, MenuCommand, MenuDecor, Paint, Placement, Point, PointerButton,
    PointerEvent, PointerKind, Primitive, Raster, Rect, Size, Widget, WidgetId, WidgetState,
    tokens,
};
use zonus_ui_testkit::{Harness, fixed};

const RED: Colour = Colour::rgb(0xd04040);

/// Opens `menu` on a right press.
struct Owner(Menu);

impl Widget for Owner {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if e.kind == PointerKind::Down(PointerButton::Secondary) {
            let at = ctx.local(e.pos);
            ctx.show_menu(
                self.0.clone(),
                Rect::new(at.x, at.y, 0.0, 0.0),
                Placement::At,
            );
            ctx.set_handled();
        }
    }
}

/// The open menu's rows.
fn rows(menu: impl FnOnce(&mut Harness) -> Menu) -> (Harness, Vec<WidgetId>) {
    let mut h = Harness::new(Size::new(500.0, 400.0));
    let m = menu(&mut h);
    h.add_styled(Owner(m), fixed(500.0, 400.0));
    h.right_click(Point::new(20.0, 20.0));
    let popup = *h.ui.popups(h.window).last().expect("the menu opened");
    let rows = h.ui.children(popup).to_vec();
    (h, rows)
}

/// Where a row's first text (its label, or a checked item's tick) starts.
fn texts_x(h: &Harness, row: WidgetId) -> Vec<f32> {
    h.ui.display_list(row)
        .unwrap()
        .items()
        .iter()
        .filter_map(|p| match p {
            Primitive::Text { origin, .. } => Some(origin.x),
            _ => None,
        })
        .collect()
}

#[test]
fn an_icon_and_a_swatch_sit_before_the_label_and_every_label_lines_up() {
    let mut icon = None;
    let (h, rows) = rows(|h| {
        let id =
            h.ui.add_image(Raster::from_rgba(2, 2, vec![255; 16]).unwrap());
        icon = Some(id);
        Menu::new()
            .command(MenuCommand::new(1, "Cut").icon(id))
            .command(MenuCommand::new(2, "Red").swatch(RED).checked(true))
            .command(MenuCommand::new(3, "Plain"))
            .submenu_with("Colour", MenuDecor::Swatch(RED), Menu::new())
    });
    let icon = icon.unwrap();
    let text =
        h.ui.theme()
            .text(tokens::MENU_TEXT, WidgetState::default())
            .colour;
    let items = h.ui.display_list(rows[0]).unwrap().items();
    let tinted = items.iter().find_map(|p| match p {
        Primitive::Image {
            image, tint, rect, ..
        } if *image == icon => Some((*tint, *rect)),
        _ => None,
    });
    let (tint, slot) = tinted.expect("the icon is drawn");
    assert_eq!(tint, Some(text), "tinted with the row's text colour");
    let swatch = |row: WidgetId| {
        h.ui.display_list(row)
            .unwrap()
            .items()
            .iter()
            .find_map(|p| match p {
                Primitive::Rect {
                    rect,
                    fill: Paint::Solid(c),
                    border: Some(b),
                    ..
                } if *c == RED => Some((*rect, *b)),
                _ => None,
            })
    };
    let (sq, edge) = swatch(rows[1]).expect("the swatch is drawn");
    assert_eq!((sq.w, sq.h), (14.0, 14.0), "14 px: {sq:?}");
    assert_eq!(edge.colour, Colour::rgba(0x0000_004d), "a faint dark edge");
    assert!(
        swatch(rows[3]).is_some(),
        "a submenu's row has its swatch too"
    );
    // Every label starts at the same x, after the slot; the tick keeps its place before it.
    // A label is the first text past the tick's column (the tick sits at 6 px).
    let label = |row| {
        texts_x(&h, row)
            .into_iter()
            .filter(|&x| x > 12.0)
            .fold(f32::MAX, f32::min)
    };
    let x = label(rows[0]);
    for &r in &rows[1..] {
        assert_eq!(label(r), x, "the labels line up");
    }
    assert!(
        slot.right() <= x,
        "the slot {slot:?} before the label at {x}"
    );
    // The checked swatch has no tick of its own: a ring in the text colour around it.
    assert_eq!(texts_x(&h, rows[1]).len(), 1, "the label alone, no tick");
    let ring =
        h.ui.display_list(rows[1])
            .unwrap()
            .items()
            .iter()
            .find_map(|p| match p {
                Primitive::Rect {
                    rect,
                    fill: Paint::Solid(c),
                    border: Some(b),
                    ..
                } if *c == Colour::TRANSPARENT && b.colour == text => Some(*rect),
                _ => None,
            });
    let ring = ring.expect("a ring");
    assert!(
        ring.x < sq.x && ring.right() > sq.right() && ring.y < sq.y && ring.bottom() > sq.bottom(),
        "the ring {ring:?} around the swatch {sq:?}"
    );
}

#[test]
fn a_checked_icon_sits_on_a_chip_and_a_checked_row_without_one_ticks_in_the_slot() {
    let mut icon = None;
    let (h, rows) = rows(|h| {
        let id =
            h.ui.add_image(Raster::from_rgba(2, 2, vec![255; 16]).unwrap());
        icon = Some(id);
        Menu::new()
            .command(MenuCommand::new(1, "Solo").icon(id).checked(true))
            .command(MenuCommand::new(2, "Mute").icon(id).checked(false))
            .command(MenuCommand::new(3, "Snap to grid").checked(true))
    });
    let icon = icon.unwrap();
    let text =
        h.ui.theme()
            .text(tokens::MENU_TEXT, WidgetState::default())
            .colour;
    let chip = |row: WidgetId| {
        let items = h.ui.display_list(row).unwrap().items();
        let at = items
            .iter()
            .position(|p| matches!(p, Primitive::Image { image, .. } if *image == icon))?;
        items[..at].iter().find_map(|p| match p {
            Primitive::Rect {
                rect,
                fill: Paint::Solid(c),
                ..
            } if c.with_alpha(0xff) == text.with_alpha(0xff) && *c != text => Some(*rect),
            _ => None,
        })
    };
    assert!(
        chip(rows[0]).is_some(),
        "the checked icon on a chip, under it"
    );
    assert!(chip(rows[1]).is_none(), "an unchecked one on none");
    // The row with no icon ticks in the slot, before the label, which lines up with the others.
    let xs = texts_x(&h, rows[2]);
    let label = label_x(&h, rows[0], 0.0);
    assert_eq!(xs.len(), 2, "a label and a tick: {xs:?}");
    let tick = xs.iter().copied().fold(f32::MAX, f32::min);
    assert!(
        tick < label && tick < 16.0,
        "the tick at {tick} in the slot"
    );
    assert_eq!(label_x(&h, rows[2], tick), label, "the labels line up");
}

#[test]
fn a_menu_with_no_icon_keeps_no_slot() {
    let (h, rows) = rows(|_| {
        Menu::new()
            .command(MenuCommand::new(1, "Cut"))
            .command(MenuCommand::new(2, "Copy"))
    });
    let (hd, decorated) = rows_with_icon();
    assert!(
        texts_x(&h, rows[0])[0] < texts_x(&hd, decorated[1])[0],
        "the labels start sooner without the slot"
    );
}

fn rows_with_icon() -> (Harness, Vec<WidgetId>) {
    rows(|_| {
        Menu::new()
            .command(MenuCommand::new(1, "Red").swatch(RED))
            .command(MenuCommand::new(2, "Copy"))
    })
}

#[test]
fn a_disabled_row_dims_its_swatch() {
    let (h, rows) =
        rows(|_| Menu::new().command(MenuCommand::new(1, "Red").swatch(RED).disabled()));
    let dimmed = h.ui.display_list(rows[0]).unwrap().items().iter().any(|p| {
        matches!(p, Primitive::Rect { fill: Paint::Solid(c), border: Some(_), .. }
            if *c == RED.with_alpha(0x80))
    });
    assert!(dimmed, "the swatch at half its alpha");
}

/// Where a row's label starts, the first text past `after`.
fn label_x(h: &Harness, row: WidgetId, after: f32) -> f32 {
    texts_x(h, row)
        .into_iter()
        .filter(|&x| x > after)
        .fold(f32::MAX, f32::min)
}

#[test]
fn a_menu_keeps_the_tick_column_and_the_slot_only_when_a_row_needs_them() {
    // Neither: the label near the edge.
    let (h, plain) = rows(|_| Menu::new().command(MenuCommand::new(1, "Split")));
    let bare = label_x(&h, plain[0], 0.0);
    // A checkable row (ticked or not) keeps the tick column for every row.
    let (h, ticks) = rows(|_| {
        Menu::new()
            .command(MenuCommand::new(1, "Split"))
            .command(MenuCommand::new(2, "Snap").checked(false))
    });
    let ticked = label_x(&h, ticks[0], 0.0);
    // A swatch, no checkable row: the slot, no tick column.
    let (h, swatch) = rows(|_| Menu::new().command(MenuCommand::new(1, "Red").swatch(RED)));
    let slotted = label_x(&h, swatch[0], 0.0);
    let square =
        h.ui.display_list(swatch[0])
            .unwrap()
            .items()
            .iter()
            .find_map(|p| match p {
                Primitive::Rect {
                    rect,
                    fill: Paint::Solid(c),
                    ..
                } if *c == RED => Some(*rect),
                _ => None,
            });
    // Both: one shared column, the tick's and the slot's.
    let (h, both) =
        rows(|_| Menu::new().command(MenuCommand::new(1, "Red").swatch(RED).checked(true)));
    let full = label_x(&h, both[0], 0.0);
    assert!(bare < 14.0, "no column: the label at {bare}");
    assert!(
        ticked > bare + 8.0,
        "the tick column: {ticked} against {bare}"
    );
    let square = square.expect("the swatch");
    assert!(
        square.x < 14.0,
        "the slot at the edge without a tick column: {square:?}"
    );
    assert!(slotted > bare + 8.0, "the slot: {slotted} against {bare}");
    assert_eq!(full, slotted, "a checked swatch takes no second column");
}
