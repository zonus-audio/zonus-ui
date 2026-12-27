//! Keyboard navigation and shortcuts: Tab walks the focusable widgets in tree order, the focus
//! ring shows only when the keyboard moved the focus, AccessKit follows the focus, and shortcuts
//! parse, match and display per platform.

use std::time::Instant;

use zonus_ui::{
    Container, EventCtx, Key, KeyEvent, Modifiers, NamedKey, Point, PointerButton, PointerEvent,
    PointerKind, Primitive, Shortcut, ShortcutMap, Size, TextField, Theme, Ui, Widget, WidgetId,
    WindowKey, accesskit, taffy, tokens,
};

/// A focusable widget that takes the focus on a press.
struct Focusable;

impl Widget for Focusable {
    fn accepts_focus(&self) -> bool {
        true
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if matches!(e.kind, PointerKind::Down(_)) {
            ctx.request_focus();
        }
    }
}

struct Fx {
    ui: Ui,
    win: WindowKey,
    ids: Vec<WidgetId>,
}

/// A row: focusable a, a plain container, focusable b, a hidden focusable (zero size), c.
fn row() -> Fx {
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Container::new(), Size::new(400.0, 50.0), 1.0);
    let root = ui.root(win).unwrap();
    ui.set_style(root, taffy::Style::default());
    let sized = |w: f32| taffy::Style {
        size: taffy::Size {
            width: taffy::Dimension::length(w),
            height: taffy::Dimension::length(30.0),
        },
        ..Default::default()
    };
    let a = ui.add_child_styled(root, Focusable, sized(50.0)).unwrap();
    let plain = ui
        .add_child_styled(root, Container::new(), sized(50.0))
        .unwrap();
    let b = ui.add_child_styled(root, Focusable, sized(50.0)).unwrap();
    let hidden = ui
        .add_child_styled(
            root,
            Focusable,
            taffy::Style {
                display: taffy::Display::None,
                ..Default::default()
            },
        )
        .unwrap();
    let c = ui.add_child_styled(root, Focusable, sized(50.0)).unwrap();
    ui.frame(win, Instant::now());
    Fx {
        ui,
        win,
        ids: vec![a, plain, b, hidden, c],
    }
}

fn tab(fx: &mut Fx, back: bool) -> bool {
    let m = Modifiers {
        shift: back,
        ..Modifiers::default()
    };
    fx.ui.key_event(
        fx.win,
        KeyEvent::press(Key::Named(NamedKey::Tab), m),
        Instant::now(),
    )
}

#[test]
fn tab_walks_the_focusable_widgets_in_order_and_wraps() {
    let mut fx = row();
    let (a, b, c) = (fx.ids[0], fx.ids[2], fx.ids[4]);
    let mut seen = Vec::new();
    for _ in 0..4 {
        assert!(
            tab(&mut fx, false),
            "Tab is taken when nothing else takes it"
        );
        seen.push(fx.ui.focused(fx.win));
    }
    assert_eq!(
        seen,
        [Some(a), Some(b), Some(c), Some(a)],
        "the plain and the hidden widgets are skipped"
    );
    tab(&mut fx, true);
    assert_eq!(
        fx.ui.focused(fx.win),
        Some(c),
        "Shift-Tab goes back, wrapping"
    );
}

fn has_ring(ui: &Ui, id: WidgetId) -> bool {
    let ring = ui.theme().colour(tokens::FOCUS_RING, Default::default());
    ui.display_list(id)
        .unwrap()
        .items()
        .iter()
        .any(|p| matches!(p, Primitive::Rect { border: Some(b), .. } if b.colour == ring))
}

#[test]
fn the_ring_shows_when_the_keyboard_moved_the_focus_and_not_after_a_click() {
    let mut fx = row();
    let (a, b) = (fx.ids[0], fx.ids[2]);
    tab(&mut fx, false);
    let report = fx.ui.frame(fx.win, Instant::now());
    assert!(has_ring(&fx.ui, a), "a keyboard focus is shown");
    assert!(report.repainted.contains(&a));
    tab(&mut fx, false);
    let report = fx.ui.frame(fx.win, Instant::now());
    assert!(
        !has_ring(&fx.ui, a) && has_ring(&fx.ui, b),
        "the ring moved"
    );
    assert!(
        report.repainted.contains(&a) && report.repainted.contains(&b),
        "both repainted: {:?}",
        report.repainted
    );
    let down = PointerEvent::new(
        PointerKind::Down(PointerButton::Primary),
        Point::new(10.0, 10.0),
        Modifiers::default(),
    );
    fx.ui.pointer_event(fx.win, down, Instant::now());
    fx.ui.frame(fx.win, Instant::now());
    assert_eq!(fx.ui.focused(fx.win), Some(a));
    assert!(!has_ring(&fx.ui, a), "a click focuses without a ring");
}

#[test]
fn a_widget_that_takes_tab_itself_keeps_it() {
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Container::new(), Size::new(400.0, 50.0), 1.0);
    let root = ui.root(win).unwrap();
    ui.set_style(root, taffy::Style::default());
    let field = ui.add_child(root, TextField::new("x")).unwrap();
    let other = ui.add_child(root, Focusable).unwrap();
    ui.frame(win, Instant::now());
    ui.focus(field);
    ui.key_event(
        win,
        KeyEvent::press(Key::Named(NamedKey::Tab), Modifiers::default()),
        Instant::now(),
    );
    assert_ne!(
        ui.focused(win),
        Some(other),
        "the field committed on Tab; moving on is its caller's choice"
    );
}

#[test]
fn accessibility_follows_the_focus_and_can_move_it() {
    let mut fx = row();
    let (a, b) = (fx.ids[0], fx.ids[2]);
    fx.ui.access_update(fx.win, true);
    tab(&mut fx, false);
    let update = fx
        .ui
        .access_update(fx.win, false)
        .expect("the focus changed");
    assert_eq!(update.focus, a.access_id());
    let request = accesskit::ActionRequest {
        action: accesskit::Action::Focus,
        target_tree: accesskit::TreeId::ROOT,
        target_node: b.access_id(),
        data: None,
    };
    fx.ui.access_action(&request, Instant::now());
    assert_eq!(
        fx.ui.focused(fx.win),
        Some(b),
        "an assistive technology moved the focus"
    );
    let full = fx.ui.access_update(fx.win, true).unwrap();
    let (_, node) = full
        .nodes
        .iter()
        .find(|(id, _)| *id == b.access_id())
        .unwrap();
    assert!(
        node.supports_action(accesskit::Action::Focus),
        "a focusable widget says so"
    );
}

#[test]
fn a_focus_hidden_from_accessibility_is_the_windows_root_there() {
    // AccessKit panics on a focus it has no node for, and a hidden node's subtree is left out:
    // a Windows UI Automation client attaching ended the app (2026-12-20).
    let mut fx = row();
    let root = fx.ui.root(fx.win).unwrap();
    let hidden = fx
        .ui
        .add_child_styled(
            root,
            Container::new(),
            taffy::Style {
                display: taffy::Display::None,
                ..Default::default()
            },
        )
        .unwrap();
    let inside = fx
        .ui
        .add_child_styled(hidden, Focusable, taffy::Style::default())
        .unwrap();
    fx.ui.frame(fx.win, Instant::now());
    fx.ui.focus(inside);
    let full = fx.ui.access_update(fx.win, true).unwrap();
    assert!(
        full.nodes.iter().any(|(id, _)| *id == full.focus),
        "the focus is a node of the tree"
    );
    assert_ne!(full.focus, inside.access_id());
}

fn key(c: &str, m: Modifiers) -> KeyEvent {
    KeyEvent::press(Key::Character(c.into()), m)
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

#[test]
fn a_shortcut_parses_matches_and_reads_as_the_platform_writes_it() {
    let redo: Shortcut = "Cmd+Shift+Z".parse().unwrap();
    assert!(redo.matches(&key(
        "Z",
        Modifiers {
            shift: true,
            ..cmd()
        }
    )));
    assert!(
        redo.matches(&key(
            "z",
            Modifiers {
                shift: true,
                ..cmd()
            }
        )),
        "letters match either case"
    );
    assert!(!redo.matches(&key("z", cmd())), "Shift is part of it");
    assert!(
        !redo.matches(&key(
            "z",
            Modifiers {
                shift: true,
                alt: true,
                ..cmd()
            }
        )),
        "an extra modifier is a different shortcut"
    );
    let space: Shortcut = "Space".parse().unwrap();
    assert!(space.matches(&KeyEvent::press(
        Key::Named(NamedKey::Space),
        Modifiers::default()
    )));
    let f5: Shortcut = "Alt+F5".parse().unwrap();
    assert!(f5.matches(&KeyEvent::press(
        Key::Named(NamedKey::F(5)),
        Modifiers {
            alt: true,
            ..Default::default()
        }
    )));
    assert!("Cmd+Nonsense".parse::<Shortcut>().is_err());
    let shown = redo.to_string();
    if cfg!(target_os = "macos") {
        assert_eq!(shown, "⇧⌘Z");
    } else {
        assert_eq!(shown, "Ctrl+Shift+Z");
    }
    assert_eq!(
        redo.to_string().parse::<Shortcut>().ok(),
        Some(redo),
        "what is shown reads back"
    );
}

#[test]
fn a_shortcut_map_finds_the_command_and_allows_several_keys_per_command() {
    let mut map = ShortcutMap::new();
    map.bind("Cmd+Z".parse().unwrap(), "undo");
    map.bind("Cmd+Shift+Z".parse().unwrap(), "redo");
    map.bind("Cmd+Y".parse().unwrap(), "redo");
    assert_eq!(map.find(&key("z", cmd())), Some(&"undo"));
    assert_eq!(map.find(&key("y", cmd())), Some(&"redo"));
    assert_eq!(map.shortcuts_for(&"redo").len(), 2);
    let previous = map.bind("Cmd+Z".parse().unwrap(), "something else");
    assert_eq!(
        previous,
        Some("undo"),
        "one key, one command: binding again replaces and says what"
    );
    let _ = Theme::neutral();
}

#[test]
fn a_shortcut_presses_the_keys_that_match_it() {
    for text in ["Cmd+Shift+Z", "Ctrl+Alt+F5", "Space", "Cmd+A", "Shift+Tab"] {
        let s: Shortcut = text.parse().unwrap();
        assert!(s.matches(&s.press()), "{text}");
    }
    let other: Shortcut = "Cmd+Z".parse().unwrap();
    assert!(!other.matches(&"Cmd+Shift+Z".parse::<Shortcut>().unwrap().press()));
}
