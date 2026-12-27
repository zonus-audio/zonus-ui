//! In-place editing: when a click opens a field (the truth table of `ClickToEdit` in the C++ app),
//! the deferred opening where a double-click means something else, child actions that a parent
//! takes before the app sees them, and numeric entry by dragging or typing.

use std::time::{Duration, Instant};

use zonus_ui::{
    Container, DeferredOpen, EditPress, EventCtx, Key, KeyEvent, Modifiers, NamedKey, NumberAction,
    NumberEntry, Point, PointerButton, PointerEvent, PointerKind, Size, TextField, TimerId, Ui,
    Widget, WidgetId, WindowKey, opens_field, taffy,
};

#[test]
fn a_field_opens_on_a_plain_undragged_click_on_the_text_of_what_was_already_selected() {
    let second = EditPress {
        on_text: true,
        was_selected: true,
        plain: true,
    };
    assert!(opens_field(&second, false), "the second click opens");
    assert!(
        !opens_field(
            &EditPress {
                was_selected: false,
                ..second
            },
            false
        ),
        "the first click on a name selects"
    );
    assert!(
        !opens_field(&second, true),
        "a press that became a drag does not open"
    );
    assert!(
        !opens_field(
            &EditPress {
                on_text: false,
                ..second
            },
            false
        ),
        "a click beside the name does not open"
    );
    assert!(
        !opens_field(
            &EditPress {
                plain: false,
                ..second
            },
            false
        ),
        "a click with a modifier does not open"
    );
}

#[test]
fn a_press_is_plain_only_with_the_primary_button_and_no_modifier() {
    let ev = |button, m| PointerEvent::new(PointerKind::Down(button), Point::ZERO, m);
    assert!(
        EditPress::new(
            &ev(PointerButton::Primary, Modifiers::default()),
            true,
            true
        )
        .plain
    );
    assert!(
        !EditPress::new(
            &ev(PointerButton::Secondary, Modifiers::default()),
            true,
            true
        )
        .plain
    );
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    assert!(!EditPress::new(&ev(PointerButton::Primary, shift), true, true).plain);
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    assert!(
        !EditPress::new(&ev(PointerButton::Primary, ctrl), true, true).plain,
        "ctrl-click is the context menu on macOS"
    );
}

/// A row whose name opens only after the double-click interval, unless a second click comes.
struct Row {
    deferred: DeferredOpen,
    opened: u32,
}

impl Widget for Row {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        match e.kind {
            PointerKind::Down(_) => self.deferred.cancel(ctx),
            PointerKind::Up(_) if e.click_count == 1 => self.deferred.arm(ctx),
            _ => {}
        }
    }

    fn on_timer(&mut self, _ctx: &mut EventCtx, timer: TimerId) {
        if self.deferred.fired(timer) {
            self.opened += 1;
        }
    }
}

#[test]
fn a_deferred_open_waits_out_the_double_click_and_a_second_click_cancels_it() {
    let t0 = Instant::now();
    let at = |ms| t0 + Duration::from_millis(ms);
    let mut ui = Ui::new(t0);
    let win = ui.add_window(
        Row {
            deferred: DeferredOpen::default(),
            opened: 0,
        },
        Size::new(100.0, 20.0),
        1.0,
    );
    let root = ui.root(win).unwrap();
    ui.frame(win, t0);
    let click = |ui: &mut Ui, ms| {
        for kind in [
            PointerKind::Down(PointerButton::Primary),
            PointerKind::Up(PointerButton::Primary),
        ] {
            ui.pointer_event(
                win,
                PointerEvent::new(kind, Point::new(5.0, 5.0), Modifiers::default()),
                at(ms),
            );
        }
    };
    click(&mut ui, 0);
    ui.fire_timers(at(400));
    assert_eq!(
        ui.widget::<Row>(root).unwrap().opened,
        0,
        "not before the interval"
    );
    ui.fire_timers(at(600));
    assert_eq!(
        ui.widget::<Row>(root).unwrap().opened,
        1,
        "a slow single click opens"
    );
    click(&mut ui, 1000);
    click(&mut ui, 1100);
    ui.fire_timers(at(2000));
    assert_eq!(
        ui.widget::<Row>(root).unwrap().opened,
        1,
        "a double-click is someone else's"
    );
}

struct Fx {
    ui: Ui,
    win: WindowKey,
    entry: WidgetId,
    t0: Instant,
}

fn entry() -> Fx {
    let t0 = Instant::now();
    let mut ui = Ui::new(t0);
    let win = ui.add_window(Container::new(), Size::new(200.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    ui.set_style(
        root,
        taffy::Style {
            display: taffy::Display::Block,
            ..Default::default()
        },
    );
    let size = taffy::Style {
        size: taffy::Size {
            width: taffy::Dimension::length(80.0),
            height: taffy::Dimension::length(24.0),
        },
        ..Default::default()
    };
    let n = NumberEntry::new(50.0, 0.0, 100.0).with_drag_step(0.5);
    let entry = ui.add_child_styled(root, n, size).unwrap();
    ui.frame(win, t0);
    Fx { ui, win, entry, t0 }
}

fn pointer(fx: &mut Fx, kind: PointerKind, x: f32, y: f32, ms: u64) {
    let now = fx.t0 + Duration::from_millis(ms);
    fx.ui.pointer_event(
        fx.win,
        PointerEvent::new(kind, Point::new(x, y), Modifiers::default()),
        now,
    );
    fx.ui.frame(fx.win, now);
}

fn numbers(fx: &mut Fx) -> Vec<NumberAction> {
    fx.ui
        .take_actions()
        .into_iter()
        .map(|a| {
            a.take::<NumberAction>()
                .expect("only the entry's own actions reach the app")
        })
        .collect()
}

fn value(fx: &Fx) -> f64 {
    fx.ui.widget::<NumberEntry>(fx.entry).unwrap().value()
}

#[test]
fn dragging_changes_the_value_live_and_commits_once_on_release() {
    let mut fx = entry();
    pointer(
        &mut fx,
        PointerKind::Down(PointerButton::Primary),
        40.0,
        12.0,
        0,
    );
    pointer(&mut fx, PointerKind::Move, 40.0, 2.0, 10);
    pointer(&mut fx, PointerKind::Move, 40.0, -8.0, 20);
    pointer(
        &mut fx,
        PointerKind::Up(PointerButton::Primary),
        40.0,
        -8.0,
        30,
    );
    assert_eq!(value(&fx), 60.0, "20 px up at 0.5 per pixel");
    assert_eq!(
        numbers(&mut fx),
        [
            NumberAction::Changed(55.0),
            NumberAction::Changed(60.0),
            NumberAction::Committed(60.0)
        ]
    );
}

#[test]
fn a_drag_stops_at_the_range() {
    let mut fx = entry();
    pointer(
        &mut fx,
        PointerKind::Down(PointerButton::Primary),
        40.0,
        12.0,
        0,
    );
    pointer(&mut fx, PointerKind::Move, 40.0, -500.0, 10);
    pointer(
        &mut fx,
        PointerKind::Up(PointerButton::Primary),
        40.0,
        -500.0,
        20,
    );
    assert_eq!(value(&fx), 100.0);
}

fn type_keys(fx: &mut Fx, s: &str) {
    let now = fx.t0 + Duration::from_millis(5000);
    for c in s.chars() {
        fx.ui.key_event(
            fx.win,
            KeyEvent::press(Key::Character(c.to_string()), Modifiers::default()),
            now,
        );
    }
}

fn press(fx: &mut Fx, k: NamedKey) {
    let now = fx.t0 + Duration::from_millis(5000);
    fx.ui.key_event(
        fx.win,
        KeyEvent::press(Key::Named(k), Modifiers::default()),
        now,
    );
    fx.ui.frame(fx.win, now);
}

fn click(fx: &mut Fx) {
    pointer(fx, PointerKind::Down(PointerButton::Primary), 40.0, 12.0, 0);
    pointer(fx, PointerKind::Up(PointerButton::Primary), 40.0, 12.0, 10);
}

#[test]
fn a_click_opens_a_field_over_the_value_and_a_typed_number_commits() {
    let mut fx = entry();
    click(&mut fx);
    let field = fx.ui.focused(fx.win).expect("the field has the focus");
    assert_eq!(fx.ui.parent(field), Some(fx.entry));
    assert_eq!(fx.ui.widget::<TextField>(field).unwrap().text(), "50");
    type_keys(&mut fx, "42.5");
    press(&mut fx, NamedKey::Enter);
    assert_eq!(value(&fx), 42.5);
    assert_eq!(
        numbers(&mut fx),
        [NumberAction::Committed(42.5)],
        "the field's own actions stay inside the entry"
    );
    assert!(!fx.ui.contains(field), "the field is gone");
}

#[test]
fn text_that_is_not_a_number_changes_nothing() {
    let mut fx = entry();
    click(&mut fx);
    type_keys(&mut fx, "abc");
    press(&mut fx, NamedKey::Enter);
    assert_eq!(value(&fx), 50.0);
    assert_eq!(numbers(&mut fx), []);
    click(&mut fx);
    type_keys(&mut fx, "7");
    press(&mut fx, NamedKey::Escape);
    assert_eq!(value(&fx), 50.0, "Escape keeps the old value");
    assert_eq!(numbers(&mut fx), []);
}

#[test]
fn a_typed_number_is_held_to_the_range() {
    let mut fx = entry();
    click(&mut fx);
    type_keys(&mut fx, "250");
    press(&mut fx, NamedKey::Enter);
    assert_eq!(value(&fx), 100.0);
}

#[test]
fn a_focused_entry_steps_with_the_arrows_and_opens_its_field_on_enter() {
    let mut fx = entry();
    fx.ui.focus(fx.entry);
    press(&mut fx, NamedKey::ArrowUp);
    press(&mut fx, NamedKey::ArrowUp);
    press(&mut fx, NamedKey::ArrowDown);
    assert_eq!(value(&fx), 51.0, "one step is one unit by default");
    assert_eq!(
        numbers(&mut fx),
        [
            NumberAction::Committed(51.0),
            NumberAction::Committed(52.0),
            NumberAction::Committed(51.0)
        ]
    );
    press(&mut fx, NamedKey::Enter);
    let field = fx.ui.focused(fx.win).expect("the field took the focus");
    assert_eq!(fx.ui.parent(field), Some(fx.entry));
    type_keys(&mut fx, "7");
    press(&mut fx, NamedKey::Enter);
    assert_eq!(value(&fx), 7.0);
    assert_eq!(
        fx.ui.focused(fx.win),
        Some(fx.entry),
        "Return gives the focus back to the entry"
    );
}

/// Three entries one under another; the middle one is `fx.entry`. Returns the first and the last.
fn three() -> (Fx, WidgetId, WidgetId) {
    let t0 = Instant::now();
    let mut ui = Ui::new(t0);
    let win = ui.add_window(Container::new(), Size::new(200.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    ui.set_style(
        root,
        taffy::Style {
            display: taffy::Display::Block,
            ..Default::default()
        },
    );
    let size = taffy::Style {
        size: taffy::Size {
            width: taffy::Dimension::length(80.0),
            height: taffy::Dimension::length(24.0),
        },
        ..Default::default()
    };
    let first = ui
        .add_child_styled(root, NumberEntry::new(1.0, 0.0, 100.0), size.clone())
        .unwrap();
    let entry = ui
        .add_child_styled(root, NumberEntry::new(50.0, 0.0, 100.0), size.clone())
        .unwrap();
    let last = ui
        .add_child_styled(root, NumberEntry::new(9.0, 0.0, 100.0), size)
        .unwrap();
    ui.frame(win, t0);
    (Fx { ui, win, entry, t0 }, first, last)
}

fn tab(fx: &mut Fx, backwards: bool) {
    let now = fx.t0 + Duration::from_millis(5000);
    let m = Modifiers {
        shift: backwards,
        ..Modifiers::default()
    };
    fx.ui
        .key_event(fx.win, KeyEvent::press(Key::Named(NamedKey::Tab), m), now);
    fx.ui.frame(fx.win, now);
}

#[test]
fn tab_in_an_open_field_commits_and_moves_on_and_shift_tab_moves_back() {
    let (mut fx, first, last) = three();
    fx.ui.focus(fx.entry);
    press(&mut fx, NamedKey::Enter);
    type_keys(&mut fx, "42");
    tab(&mut fx, false);
    assert_eq!(value(&fx), 42.0, "Tab committed");
    assert_eq!(
        fx.ui.focused(fx.win),
        Some(last),
        "and the focus went on to the next widget"
    );

    fx.ui.focus(fx.entry);
    press(&mut fx, NamedKey::Enter);
    type_keys(&mut fx, "43");
    tab(&mut fx, true);
    assert_eq!(value(&fx), 43.0);
    assert_eq!(
        fx.ui.focused(fx.win),
        Some(first),
        "Shift-Tab goes to the previous one"
    );
}
