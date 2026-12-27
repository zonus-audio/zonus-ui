//! Menus drawn by the toolkit (the user's decision of 2026-10-19: no native menus): items,
//! separators, disabled and checked items, shortcuts shown, submenus, the keyboard, choosing by
//! click or by press-drag-release, and AccessKit.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use zonus_ui::{
    Action, Container, EventCtx, Key, KeyEvent, Menu, MenuAction, MenuCommand, Modifiers, NamedKey,
    Placement, Point, PointerButton, PointerEvent, PointerKind, Rect, Size, Theme, Ui, Widget,
    WidgetId, WindowKey, accesskit, taffy,
};

type Log = Rc<RefCell<Vec<String>>>;

const CUT: u32 = 1;
const COPY: u32 = 2;
const PASTE: u32 = 3;
const SNAP: u32 = 4;
const BAR: u32 = 10;
const BEAT: u32 = 11;

fn menu() -> Menu {
    Menu::new()
        .command(MenuCommand::new(CUT, "Cut").shortcut("Cmd+X".parse().unwrap()))
        .command(MenuCommand::new(COPY, "Copy").disabled())
        .separator()
        .command(MenuCommand::new(PASTE, "Paste"))
        .command(MenuCommand::new(SNAP, "Snap").checked(true))
        .submenu(
            "Grid",
            Menu::new()
                .command(MenuCommand::new(BAR, "Bar"))
                .command(MenuCommand::new(BEAT, "Beat")),
        )
}

/// Opens the menu on a right press, at the pointer; logs what it chose.
struct Owner {
    log: Log,
}

impl Widget for Owner {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if e.kind == PointerKind::Down(PointerButton::Secondary) {
            let at = ctx.local(e.pos);
            ctx.show_menu(menu(), Rect::new(at.x, at.y, 0.0, 0.0), Placement::At);
            ctx.set_handled();
        }
    }

    fn on_child_action(&mut self, _: &mut EventCtx, action: &Action) -> bool {
        if let Some(MenuAction::Chosen(id)) = action.get::<MenuAction>() {
            self.log.borrow_mut().push(format!("chose {id}"));
            return true;
        }
        false
    }
}

struct Fx {
    ui: Ui,
    win: WindowKey,
    log: Log,
}

fn fx() -> Fx {
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Container::new(), Size::new(600.0, 400.0), 1.0);
    let root = ui.root(win).unwrap();
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let grow = taffy::Style {
        flex_grow: 1.0,
        ..Default::default()
    };
    ui.add_child_styled(root, Owner { log: log.clone() }, grow)
        .unwrap();
    ui.frame(win, Instant::now());
    Fx { ui, win, log }
}

impl Fx {
    fn pointer(&mut self, kind: PointerKind, x: f32, y: f32) {
        self.ui.pointer_event(
            self.win,
            PointerEvent::new(kind, Point::new(x, y), Modifiers::default()),
            Instant::now(),
        );
        self.ui.frame(self.win, Instant::now());
    }

    /// Right-click at (x, y): press and release without moving.
    fn open_at(&mut self, x: f32, y: f32) -> WidgetId {
        self.pointer(PointerKind::Down(PointerButton::Secondary), x, y);
        self.pointer(PointerKind::Up(PointerButton::Secondary), x, y);
        *self.ui.popups(self.win).last().expect("a menu opened")
    }

    fn key(&mut self, k: NamedKey) {
        self.ui.key_event(
            self.win,
            KeyEvent::press(Key::Named(k), Modifiers::default()),
            Instant::now(),
        );
        self.ui.frame(self.win, Instant::now());
    }

    fn chosen(&self) -> Vec<String> {
        std::mem::take(&mut *self.log.borrow_mut())
    }

    /// The menu's rows as AccessKit sees them: (label, role, disabled, bounds).
    fn rows(&mut self, menu: WidgetId) -> Vec<(String, accesskit::Role, bool, Rect)> {
        let update = self.ui.access_update(self.win, true).unwrap();
        let (_, node) = update
            .nodes
            .iter()
            .find(|(id, _)| *id == menu.access_id())
            .unwrap();
        node.children()
            .iter()
            .filter_map(|c| update.nodes.iter().find(|(id, _)| id == c))
            .map(|(_, n)| {
                let b = n.bounds().unwrap();
                let r = Rect::new(
                    b.x0 as f32,
                    b.y0 as f32,
                    (b.x1 - b.x0) as f32,
                    (b.y1 - b.y0) as f32,
                );
                (
                    n.label().unwrap_or_default().to_owned(),
                    n.role(),
                    n.is_disabled(),
                    r,
                )
            })
            .collect()
    }

    fn row_centre(&mut self, menu: WidgetId, label: &str) -> Point {
        let r = self
            .rows(menu)
            .into_iter()
            .find(|r| r.0 == label)
            .unwrap()
            .3;
        Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0)
    }
}

#[test]
fn a_menu_lists_its_items_for_assistive_technologies() {
    let mut fx = fx();
    let m = fx.open_at(50.0, 50.0);
    let rows = fx.rows(m);
    let labels: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
    assert_eq!(
        labels,
        ["Cut", "Copy", "", "Paste", "Snap", "Grid"],
        "every row, the separator too"
    );
    assert_eq!(rows[0].1, accesskit::Role::MenuItem);
    assert!(rows[1].2, "Copy is disabled");
    assert_eq!(rows[2].1, accesskit::Role::Splitter, "the separator");
    assert_eq!(
        rows[4].1,
        accesskit::Role::MenuItemCheckBox,
        "Snap is checkable"
    );
    assert!(
        rows[2].3.h < rows[0].3.h,
        "a separator is thinner than an item"
    );
    let menu_rect = fx.ui.rect(m).unwrap();
    assert_eq!(menu_rect.origin(), Point::new(50.0, 50.0), "at the pointer");
}

#[test]
fn clicking_an_item_chooses_it_and_closes_the_menu() {
    let mut fx = fx();
    let m = fx.open_at(50.0, 50.0);
    assert!(fx.chosen().is_empty(), "the opening release chose nothing");
    let copy = fx.row_centre(m, "Copy");
    fx.pointer(PointerKind::Down(PointerButton::Primary), copy.x, copy.y);
    fx.pointer(PointerKind::Up(PointerButton::Primary), copy.x, copy.y);
    assert!(
        fx.chosen().is_empty() && fx.ui.popups(fx.win) == [m],
        "a disabled item does nothing"
    );
    let paste = fx.row_centre(m, "Paste");
    fx.pointer(PointerKind::Down(PointerButton::Primary), paste.x, paste.y);
    fx.pointer(PointerKind::Up(PointerButton::Primary), paste.x, paste.y);
    assert_eq!(fx.chosen(), [format!("chose {PASTE}")]);
    assert!(fx.ui.popups(fx.win).is_empty(), "the menu closed");
}

#[test]
fn press_drag_release_chooses_the_item_released_on() {
    let mut fx = fx();
    fx.pointer(PointerKind::Down(PointerButton::Secondary), 50.0, 50.0);
    let m = *fx.ui.popups(fx.win).last().unwrap();
    let cut = fx.row_centre(m, "Cut");
    fx.pointer(PointerKind::Move, cut.x, cut.y);
    fx.pointer(PointerKind::Up(PointerButton::Secondary), cut.x, cut.y);
    assert_eq!(fx.chosen(), [format!("chose {CUT}")]);
}

#[test]
fn the_keyboard_walks_the_items_and_skips_what_cannot_be_chosen() {
    let mut fx = fx();
    fx.open_at(50.0, 50.0);
    // Down: Cut; Down: Paste (Copy disabled, the separator skipped); Return.
    fx.key(NamedKey::ArrowDown);
    fx.key(NamedKey::ArrowDown);
    fx.key(NamedKey::Enter);
    assert_eq!(fx.chosen(), [format!("chose {PASTE}")]);
    fx.open_at(50.0, 50.0);
    fx.key(NamedKey::ArrowUp);
    fx.key(NamedKey::Escape);
    assert!(
        fx.chosen().is_empty() && fx.ui.popups(fx.win).is_empty(),
        "Escape closes, choosing nothing"
    );
}

#[test]
fn a_submenu_opens_beside_its_row_and_its_choice_reaches_the_owner() {
    let mut fx = fx();
    let m = fx.open_at(50.0, 50.0);
    let grid = fx.row_centre(m, "Grid");
    fx.pointer(PointerKind::Move, grid.x, grid.y);
    let popups = fx.ui.popups(fx.win);
    assert_eq!(popups.len(), 2, "hovering opens the submenu");
    let sub = popups[1];
    assert!(
        fx.ui.rect(sub).unwrap().x >= fx.ui.rect(m).unwrap().right() - 1.0,
        "beside the menu"
    );
    let beat = fx.row_centre(sub, "Beat");
    fx.pointer(PointerKind::Move, beat.x, beat.y);
    fx.pointer(PointerKind::Down(PointerButton::Primary), beat.x, beat.y);
    fx.pointer(PointerKind::Up(PointerButton::Primary), beat.x, beat.y);
    assert_eq!(fx.chosen(), [format!("chose {BEAT}")]);
    assert!(fx.ui.popups(fx.win).is_empty(), "the whole menu closed");

    // By keys: Up wraps to Grid, Right opens it, Left closes it again.
    fx.open_at(50.0, 50.0);
    fx.key(NamedKey::ArrowUp);
    fx.key(NamedKey::ArrowRight);
    assert_eq!(fx.ui.popups(fx.win).len(), 2);
    fx.key(NamedKey::ArrowLeft);
    assert_eq!(fx.ui.popups(fx.win).len(), 1);
}

#[test]
fn an_assistive_technology_can_choose_an_item() {
    let mut fx = fx();
    let m = fx.open_at(50.0, 50.0);
    let update = fx.ui.access_update(fx.win, true).unwrap();
    let (_, node) = update
        .nodes
        .iter()
        .find(|(id, _)| *id == m.access_id())
        .unwrap();
    let cut = node.children()[0];
    let request = accesskit::ActionRequest {
        action: accesskit::Action::Click,
        target_tree: accesskit::TreeId::ROOT,
        target_node: cut,
        data: None,
    };
    fx.ui.access_action(&request, Instant::now());
    assert_eq!(fx.chosen(), [format!("chose {CUT}")]);
}

#[test]
fn a_menu_draws_with_the_neutral_themes_tokens_and_shows_shortcuts() {
    let mut fx = fx();
    let m = fx.open_at(50.0, 50.0);
    let mut ids = vec![m];
    ids.extend_from_slice(fx.ui.children(m));
    let mut texts = 0;
    for id in ids {
        for p in fx.ui.display_list(id).unwrap().items() {
            match p {
                zonus_ui::Primitive::Rect {
                    fill: zonus_ui::Paint::Solid(c),
                    ..
                } => assert_ne!(*c, Theme::MISSING),
                zonus_ui::Primitive::Text { runs, .. } => {
                    texts += 1;
                    assert!(runs.iter().all(|r| r.colour != Theme::MISSING));
                }
                _ => {}
            }
        }
    }
    // Five labels, Cut's shortcut, Snap's check mark and Grid's arrow are text.
    assert!(
        texts >= 8,
        "labels, a shortcut, a check and an arrow: {texts}"
    );
}

#[test]
fn an_incremental_update_carries_a_new_menu_and_its_rows() {
    // What an adapter does: a full tree once, then only what changed.
    let mut fx = fx();
    fx.ui.access_update(fx.win, true);
    let m = fx.open_at(50.0, 50.0);
    let update = fx.ui.access_update(fx.win, false).expect("the menu is new");
    let ids: Vec<_> = update.nodes.iter().map(|(id, _)| *id).collect();
    assert!(
        update
            .nodes
            .iter()
            .any(|(_, n)| n.children().contains(&m.access_id())),
        "a parent lists the menu"
    );
    let (_, menu) = update
        .nodes
        .iter()
        .find(|(id, _)| *id == m.access_id())
        .expect("the menu");
    for row in menu.children() {
        assert!(ids.contains(row), "row {row:?} sent");
    }
    assert_eq!(menu.children().len(), 6);
}
