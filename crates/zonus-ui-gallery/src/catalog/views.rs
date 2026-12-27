//! The catalog's views: lists, tables, trees, tabs, scrolling, menus, tooltips, the dock and the
//! hosts of what others draw.

use std::time::{Duration, Instant};

use zonus_ui::taffy::prelude::*;
use zonus_ui::{
    Axis, Button, Column, Container, Dock, DockNode, Label, List, Menu, MenuBar, MenuCommand,
    MenuDecor, NativeHost, PanelInfo, Placement, Rect, ScrollBar, ScrollView, Shortcut, Size,
    SurfaceView, Table, Tabs, Tree, TreeItem, Ui, VirtualList, WidgetId, WindowKey,
};

use super::{Entry, add, click, fixed, hover, rest, st};

const NAMES: [&str; 8] = [
    "Kick",
    "Snare",
    "Hi-hat",
    "Bass",
    "Keys",
    "Lead vocal",
    "Pad",
    "FX return",
];

fn list(ui: &mut Ui, root: WidgetId) -> WidgetId {
    add(
        ui,
        root,
        List::new(8, |i| NAMES[i].to_string()),
        (180.0, 140.0),
    )
}

fn table(ui: &mut Ui, root: WidgetId) -> WidgetId {
    let columns = vec![Column::new("Name", 110.0), Column::new("Length", 70.0)];
    let t = Table::new(columns, 6, |r, c| {
        if c == 0 {
            NAMES[r].to_string()
        } else {
            format!("0:{:02}", 4 + 3 * r)
        }
    });
    add(ui, root, t, (200.0, 150.0))
}

/// The table with its lengths typed into in place, the names not.
fn editable_table(ui: &mut Ui, root: WidgetId) -> WidgetId {
    let columns = vec![Column::new("Name", 110.0), Column::new("Length", 70.0)];
    let t = Table::new(columns, 6, |r, c| {
        if c == 0 {
            NAMES[r].to_string()
        } else {
            format!("0:{:02}", 4 + 3 * r)
        }
    })
    .editable(|_, c| c == 1);
    add(ui, root, t, (200.0, 150.0))
}

fn tree(ui: &mut Ui, root: WidgetId) -> WidgetId {
    let leaf = |id, label: &str| TreeItem {
        id,
        label: label.into(),
        children: Vec::new(),
    };
    let items = vec![
        TreeItem {
            id: 1,
            label: "Drums".into(),
            children: vec![leaf(2, "Kick"), leaf(3, "Snare")],
        },
        TreeItem {
            id: 4,
            label: "Music".into(),
            children: vec![leaf(5, "Bass"), leaf(6, "Keys")],
        },
        leaf(7, "Lead vocal"),
    ];
    add(ui, root, Tree::new(items), (180.0, 140.0))
}

fn menu() -> Menu {
    Menu::new()
        .command(
            MenuCommand::new(1, "Cut").shortcut("Cmd+X".parse::<Shortcut>().expect("a shortcut")),
        )
        .command(
            MenuCommand::new(2, "Copy").shortcut("Cmd+C".parse::<Shortcut>().expect("a shortcut")),
        )
        .command(MenuCommand::new(3, "Paste").disabled())
        .separator()
        .command(MenuCommand::new(4, "Snap to grid").checked(true))
        .submenu("Colour", Menu::new().command(MenuCommand::new(5, "Red")))
}

/// A colour menu: a swatch for each colour, the current one ticked.
fn colours_menu() -> Menu {
    crate::theme::palette()
        .iter()
        .take(4)
        .enumerate()
        .fold(Menu::new(), |m, (i, &c)| {
            m.command(
                MenuCommand::new(20 + i as u32, format!("Colour {}", i + 1))
                    .swatch(c)
                    .checked(i == 1),
            )
        })
}

/// A menu with icons and a colour submenu of swatches, as the Zonus app's clip menu.
fn decorated_menu(ui: &mut Ui) -> Menu {
    let play = crate::icon(ui, crate::PLAY);
    let palette = crate::theme::palette();
    let colours = colours_menu();
    let light = crate::icon(ui, crate::LIGHT);
    let window = crate::icon(ui, crate::WINDOW);
    // Every kind of row: icons on and off, a checked icon on its chip, one disabled, a checked
    // row with no icon ticking in the slot, a plain one, and the colour submenu's swatch.
    Menu::new()
        .command(MenuCommand::new(10, "Play from here").icon(play))
        .command(MenuCommand::new(12, "Solo").icon(light).checked(true))
        .command(MenuCommand::new(13, "Mute").icon(light).checked(false))
        .command(MenuCommand::new(14, "Float").icon(window).disabled())
        .separator()
        .command(MenuCommand::new(15, "Snap to grid").checked(true))
        .command(MenuCommand::new(11, "Split"))
        .submenu_with("Colour", MenuDecor::Swatch(palette[1]), colours)
}

fn menu_bar(ui: &mut Ui, root: WidgetId) -> WidgetId {
    add(
        ui,
        root,
        MenuBar::new(&["File", "Edit", "View"]),
        (240.0, 24.0),
    )
}

/// The bar's first title clicked, and its menu opened as the app does on `Opening(0)`.
fn open_bar(ui: &mut Ui, win: WindowKey, id: WidgetId, now: &mut Instant) {
    let r = ui.rect(id).expect("laid out");
    let at = zonus_ui::Point::new(r.x + 16.0, r.y + r.h / 2.0);
    super::pointer(ui, win, zonus_ui::PointerKind::Move, at, now);
    ui.with_widget::<MenuBar, _>(id, |b, ctx| b.open(ctx, 0, menu()));
    ui.frame(win, *now);
}

/// The bar's first menu opened with icons, and its colour submenu open with its swatches, as
/// the Zonus app's.
fn open_bar_decorated(ui: &mut Ui, win: WindowKey, id: WidgetId, now: &mut Instant) {
    let r = ui.rect(id).expect("laid out");
    let at = zonus_ui::Point::new(r.x + 16.0, r.y + r.h / 2.0);
    super::pointer(ui, win, zonus_ui::PointerKind::Move, at, now);
    let menu = decorated_menu(ui);
    ui.with_widget::<MenuBar, _>(id, |b, ctx| b.open(ctx, 0, menu));
    ui.frame(win, *now);
    // The pointer onto the menu's last row, "Colour": its submenu opens.
    let popup = ui.popups(win).last().copied();
    let row = popup.and_then(|p| ui.children(p).last().copied());
    if let Some(row) = row.and_then(|w| ui.rect(w)) {
        let at = zonus_ui::Point::new(row.x + 24.0, row.y + row.h / 2.0);
        super::pointer(ui, win, zonus_ui::PointerKind::Move, at, now);
        ui.frame(win, *now);
    }
}

/// The pointer resting on the button past the tooltip's delay.
fn tip(ui: &mut Ui, win: WindowKey, id: WidgetId, now: &mut Instant) {
    hover(ui, win, id, now);
    *now += Duration::from_secs(2);
    ui.fire_timers(*now);
    ui.frame(win, *now);
}

fn scroll_view(ui: &mut Ui, root: WidgetId) -> WidgetId {
    let view = add(ui, root, ScrollView::new(), (200.0, 120.0));
    let content = ui
        .add_child_styled(view, Container::new(), fixed(420.0, 300.0))
        .expect("alive");
    ui.set_style(
        content,
        Style {
            display: Display::Flex,
            flex_direction: FlexDirection::Column,
            ..fixed(420.0, 300.0)
        },
    );
    for n in NAMES {
        ui.add_child(
            content,
            Label::new(format!("{n}: a row wider than the view")),
        )
        .expect("alive");
    }
    view
}

fn dock(ui: &mut Ui, root: WidgetId) -> WidgetId {
    let d = add(ui, root, Dock::new("catalog"), (360.0, 160.0));
    for (id, title) in [
        ("mixer", "Mixer"),
        ("browser", "Browser"),
        ("notes", "Notes"),
    ] {
        ui.add_dock_panel(d, id, Label::new(title), PanelInfo::new(title));
    }
    let tree = DockNode::Split {
        axis: Axis::Horizontal,
        children: vec![
            DockNode::Tabs {
                panels: vec!["mixer".into(), "browser".into()],
                active: 0,
            },
            DockNode::Tabs {
                panels: vec!["notes".into()],
                active: 0,
            },
        ],
        ratios: vec![0.6, 0.4],
    };
    ui.set_dock_tree(d, tree);
    d
}

/// A floating window's dock: its header is the window's chrome, with the pin and dock-back.
fn floating_dock(ui: &mut Ui, root: WidgetId, pinned: bool) -> WidgetId {
    // Its window in the theme's floating variant, a step lighter, as the app shows one.
    if let Some(w) = ui.window_of(root) {
        ui.set_window_variant(w, Some(zonus_ui::tokens::FLOATING));
    }
    let d = add(ui, root, Dock::new("float-1").floating(), (360.0, 160.0));
    for (id, title) in [("fx", "FX: Track 1"), ("eq", "EQ")] {
        ui.add_dock_panel(d, id, Label::new(title), PanelInfo::new(title));
    }
    let tree = DockNode::Tabs {
        panels: vec!["fx".into(), "eq".into()],
        active: 0,
    };
    ui.set_dock_tree(d, tree);
    ui.set_dock_pinned(d, pinned);
    d
}

pub(super) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "List",
            purpose: "Rows of text, chosen by click, Shift and Cmd/Ctrl, and the arrows; virtualised.",
            api: &[
                "List::new(count, |i| label)",
                ".multi()",
                ".with_icons(|i| Option<ImageId>)  // set_icons to change them",
            ],
            actions: "`ListAction::Selected(indices)`, `ListAction::Activated(index)`.",
            tokens: &["row.text", "row.selected", "row.alt", "focus.ring"],
            size: Size::new(212.0, 172.0),
            states: vec![
                st("normal", list, rest),
                st("selected", list, click),
                st(
                    "icons",
                    |ui, root| {
                        let icons = [crate::icon(ui, crate::PLAY), crate::icon(ui, crate::LIGHT)];
                        let l = List::new(8, |i| NAMES[i].to_string())
                            .with_icons(move |i| (i % 3 != 2).then_some(icons[i % 2]));
                        add(ui, root, l, (180.0, 140.0))
                    },
                    rest,
                ),
            ],
        },
        Entry {
            name: "VirtualList",
            purpose: "Rows of any widget, made only while they are on screen (`RowMaker`), for long \
                      lists in a `ScrollView`.",
            api: &[
                "VirtualList::new(count, row_height, Box::new(|i| widget))",
                ".with_width(w)",
                ".with_label(text)  // what assistive technologies hear",
            ],
            actions: "what its rows report.",
            tokens: &[],
            size: Size::new(212.0, 172.0),
            states: vec![st(
                "normal",
                |ui, r| {
                    let make: zonus_ui::RowMaker = Box::new(|i| {
                        Box::new(Label::new(format!("Row {i}"))) as Box<dyn zonus_ui::Widget>
                    });
                    add(
                        ui,
                        r,
                        VirtualList::new(1000, 22.0, make).with_width(180.0),
                        (180.0, 140.0),
                    )
                },
                rest,
            )],
        },
        Entry {
            name: "Table",
            purpose: "Rows in columns under a header; columns resized by their edges, sorted by their \
                      titles. Cells may be typed into in place, the others drawn muted.",
            api: &[
                "Table::new(vec![Column::new(title, width), ..], count, |row, column| text)",
                ".multi()",
                ".editable(|row, column| bool)  // a double click opens a field over the cell",
                "table.edit_cell(ctx, row, column)",
                "table.refresh(ctx)  // new content, the same count",
            ],
            actions: "`TableAction::Selected(indices)`, `Activated(index)`, `CellClicked { row, column }`, `CellActivated { row, column }`, \
                      `CellEdited { row, column, text }`, `Context { row, at }`, sorting by a title.",
            tokens: &[
                "table.header",
                "table.header.text",
                "table.rule",
                "row.text",
                "row.selected",
                "row.alt",
            ],
            size: Size::new(232.0, 182.0),
            states: vec![
                st("normal", table, rest),
                st("selected", table, click),
                st("editable", editable_table, rest),
                st(
                    "editing",
                    |ui, r| {
                        let t = editable_table(ui, r);
                        ui.with_widget::<Table, _>(t, |w, ctx| w.edit_cell(ctx, 1, 1));
                        t
                    },
                    rest,
                ),
            ],
        },
        Entry {
            name: "Tree",
            purpose: "Items under items, folded and unfolded by their disclosure.",
            api: &[
                "Tree::new(vec![TreeItem { id, label, children }, ..])",
                ".multi()",
            ],
            actions: "`TreeAction::Selected(ids)`, `Activated(id)`, `Expanded(id, open)`.",
            tokens: &["row.text", "row.selected", "row.alt", "focus.ring"],
            size: Size::new(212.0, 172.0),
            states: vec![st("normal", tree, rest), st("selected", tree, click)],
        },
        Entry {
            name: "Tabs",
            purpose: "A strip of titles over pages, one page shown; titles that do not fit wait \
                      behind a \u{bb} button whose menu lists them.",
            api: &["Tabs::new(&titles, selected)"],
            actions: "`TabsAction::Selected(index)`.",
            tokens: &["tab", "tab.text", "tab.strip"],
            size: Size::new(292.0, 64.0),
            states: vec![
                st(
                    "normal",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Tabs::new(&["Mixer", "Browser", "Notes"], 1),
                            (260.0, 28.0),
                        )
                    },
                    rest,
                ),
                st(
                    "overflow",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Tabs::new(
                                &["General", "Audio", "MIDI", "Plug-ins", "Themes", "Keys"],
                                1,
                            ),
                            (260.0, 28.0),
                        )
                    },
                    rest,
                ),
                st(
                    "hover",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            Tabs::new(&["Mixer", "Browser", "Notes"], 1),
                            (260.0, 28.0),
                        )
                    },
                    hover,
                ),
            ],
        },
        Entry {
            name: "ScrollView",
            purpose: "A viewport over larger content, with bars that appear when it overflows; views \
                      can be synced along an axis.",
            api: &[
                "ScrollView::new()",
                ".with_zoom_grips()",
                ".synced(group, axis)",
                ".without_bar(axis)",
            ],
            actions: "`ScrollAction::Scrolled(offset)`.",
            tokens: &["scroll.track", "scroll.size", "scroll.line", "scroll.thumb"],
            size: Size::new(232.0, 152.0),
            states: vec![
                st("overflowing", scroll_view, rest),
                st("hover", scroll_view, hover),
            ],
        },
        Entry {
            name: "ScrollBar",
            purpose: "A bar on its own: the visible part of a range as a thumb, optionally with grips at \
                      its ends that zoom.",
            api: &[
                "ScrollBar::new(Axis::Horizontal | Vertical)",
                ".with_metrics(content, visible, offset)",
                ".with_zoom_grips()",
            ],
            actions: "`ScrollBarAction::Scrolled(offset)`, `ScrollBarAction::Zoom { factor, anchor_start }`.",
            tokens: &["scroll.track", "scroll.thumb", "scroll.grip"],
            size: Size::new(232.0, 44.0),
            states: vec![
                st(
                    "normal",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            ScrollBar::new(Axis::Horizontal).with_metrics(1000.0, 250.0, 300.0),
                            (200.0, 12.0),
                        )
                    },
                    rest,
                ),
                st(
                    "zoom-grips",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            ScrollBar::new(Axis::Horizontal)
                                .with_metrics(1000.0, 250.0, 300.0)
                                .with_zoom_grips(),
                            (200.0, 12.0),
                        )
                    },
                    rest,
                ),
                st(
                    "hover",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            ScrollBar::new(Axis::Horizontal).with_metrics(1000.0, 250.0, 300.0),
                            (200.0, 12.0),
                        )
                    },
                    hover,
                ),
            ],
        },
        Entry {
            name: "MenuBar",
            purpose: "A window's row of menu titles, drawn by the toolkit; a title opens the menu the app \
                      gives it.",
            api: &[
                "MenuBar::new(&titles)",
                "bar.open(ctx, index, menu)  // on `Opening(index)`",
            ],
            actions: "`MenuBarAction::Opening(index)`; the menu's `MenuAction::Chosen(id)`.",
            tokens: &[
                "menu.text",
                "menu.bar.hover",
                "menu.highlight",
                "menu.radius",
            ],
            size: Size::new(440.0, 300.0),
            states: vec![
                st("normal", menu_bar, rest),
                st(
                    "hover",
                    |ui, r| {
                        add(
                            ui,
                            r,
                            MenuBar::new(&["File", "Edit", "View"]),
                            (240.0, 24.0),
                        )
                    },
                    |ui, win, id, now| {
                        let r = ui.rect(id).expect("laid out");
                        super::pointer(
                            ui,
                            win,
                            zonus_ui::PointerKind::Move,
                            zonus_ui::Point::new(r.x + 16.0, r.y + r.h / 2.0),
                            now,
                        );
                    },
                ),
                st("open", menu_bar, open_bar),
                st("open-icons-and-swatches", menu_bar, open_bar_decorated),
            ],
        },
        Entry {
            name: "MenuPopup",
            purpose: "A menu (`Menu`, data: commands with shortcuts, ticks and disabled ones, separators, \
                      submenus) shown as a popup: a context menu, a bar's menu, a combo's list. Taller \
                      than its room, it scrolls by whole rows: the wheel, the keyboard, the arrow \
                      strips under a resting pointer.",
            api: &[
                "Menu::new().command(MenuCommand::new(id, label).shortcut(s).checked(on).disabled()).separator().submenu(label, menu)",
                "MenuCommand::new(id, label).icon(image) | .swatch(colour)",
                "menu.submenu_with(label, MenuDecor::Icon(image) | MenuDecor::Swatch(colour), menu)",
                "ctx.show_menu(menu, anchor, Placement::At | Below | ..)",
                "ui.modifiers()  // held at the choice",
            ],
            actions: "`MenuAction::Chosen(id)`, to the widget that opened it.",
            tokens: &[
                "menu.background",
                "menu.border",
                "menu.shadow",
                "menu.highlight",
                "menu.text",
                "menu.shortcut",
                "menu.swatch.edge",
                "menu.separator",
                "menu.separator.line",
                "menu.row",
                "menu.radius",
                "menu.padding",
            ],
            size: Size::new(260.0, 260.0),
            states: vec![
                st(
                    "open",
                    |ui, r| {
                        ui.with_widget::<Container, _>(r, |_, ctx| {
                            ctx.show_menu(menu(), Rect::new(16.0, 16.0, 0.0, 0.0), Placement::At)
                        })
                        .expect("the panel")
                    },
                    rest,
                ),
                st(
                    "swatches-ticked",
                    |ui, r| {
                        ui.with_widget::<Container, _>(r, |_, ctx| {
                            let at = Rect::new(16.0, 16.0, 0.0, 0.0);
                            ctx.show_menu(colours_menu(), at, Placement::At)
                        })
                        .expect("the panel")
                    },
                    rest,
                ),
                st(
                    "icons-and-swatches",
                    |ui, r| {
                        let m = decorated_menu(ui);
                        ui.with_widget::<Container, _>(r, |_, ctx| {
                            ctx.show_menu(m, Rect::new(16.0, 16.0, 0.0, 0.0), Placement::At)
                        })
                        .expect("the panel")
                    },
                    rest,
                ),
                st(
                    "scrolling",
                    |ui, r| {
                        // Taller than its room: whole rows between arrow strips.
                        let mut m = zonus_ui::Menu::new();
                        for i in 1..=30 {
                            m = m.command(zonus_ui::MenuCommand::new(i, format!("Preset {i}")));
                        }
                        ui.with_widget::<Container, _>(r, |_, ctx| {
                            ctx.show_menu(m, Rect::new(16.0, 16.0, 0.0, 0.0), Placement::At)
                        })
                        .expect("the panel")
                    },
                    rest,
                ),
            ],
        },
        Entry {
            name: "Tooltip",
            purpose: "The text a widget gives (`Widget::tooltip`), shown by the toolkit after the pointer rests \
                      on it, beside the pointer, inside the window.",
            api: &["Button::new(..).with_tooltip(text)  // or any widget's `tooltip()`"],
            actions: "nothing.",
            tokens: &[
                "tooltip.background",
                "tooltip.border",
                "tooltip.text",
                "tooltip.radius",
                "tooltip.padding",
                "tooltip.delay",
            ],
            size: Size::new(300.0, 100.0),
            states: vec![st(
                "shown",
                |ui, r| {
                    add(
                        ui,
                        r,
                        Button::new("Render").with_tooltip("Render the selection to a new track"),
                        (120.0, 32.0),
                    )
                },
                tip,
            )],
        },
        Entry {
            name: "Dock",
            purpose: "The app's panels in splits and tab groups, dragged between them, floated into windows \
                      and back; the app owns the tree (`DockNode`).",
            api: &[
                "Dock::new(name)",
                ".floating()  // a frameless window's dock: its headers move it, pin it, dock back",
                "ui.add_dock_panel(dock, id, widget, PanelInfo::new(title))",
                "ui.set_dock_tree(dock, DockNode::Split { .. } | DockNode::Tabs { .. })",
                "ui.set_dock_pinned(dock, on)  // a floating dock's pin lit",
            ],
            actions: "`DockAction` (tabs chosen, dividers dragged, drops on zones and walls, close, float, `TabMenu { panel, at }` on a tab's secondary click without selecting it; \
                      in a floating dock, float docks back and `Pin { dock, on }`).",
            tokens: &[
                "dock.divider",
                "dock.header",
                "dock.tab",
                "dock.tab.text",
                "dock.button",
                "dock.button.text",
                "dock.pin",
                "dock.overlay",
                "dock.overlay.edge",
            ],
            size: Size::new(392.0, 192.0),
            states: vec![
                st("split", dock, rest),
                st("floating", |ui, r| floating_dock(ui, r, false), rest),
                st("floating-pinned", |ui, r| floating_dock(ui, r, true), rest),
            ],
        },
        Entry {
            name: "NativeHost",
            purpose: "A place for a native child view (a plug-in's or a device's editor) that the platform \
                      adapter moves, clips and hides with it. It draws nothing itself: the picture is the \
                      empty place.",
            api: &[
                "NativeHost::new()",
                "shell.attach_native(host, raw_window_handle)",
            ],
            actions: "nothing; the `Ui` reports where it is (`NativeChange`).",
            tokens: &[],
            size: Size::new(232.0, 112.0),
            states: vec![st(
                "empty",
                |ui, r| add(ui, r, NativeHost::new(), (200.0, 80.0)),
                rest,
            )],
        },
        Entry {
            name: "SurfaceView",
            purpose: "A rectangle the app draws into with the GPU (`SurfacePainter`), composited with the \
                      widgets: a waveform, a spectrum. Without a painter it shows nothing but its place.",
            api: &[
                "SurfaceView::new(ui.new_surface())",
                ".with_label(text)  // what assistive technologies hear",
            ],
            actions: "nothing.",
            tokens: &[],
            size: Size::new(232.0, 112.0),
            states: vec![st(
                "unpainted",
                |ui, r| {
                    let s = ui.new_surface();
                    add(
                        ui,
                        r,
                        SurfaceView::new(s).with_label("Waveform"),
                        (200.0, 80.0),
                    )
                },
                rest,
            )],
        },
    ]
}
