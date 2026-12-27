//! Keyboard and focus: keys follow the focus through the three phases, a press elsewhere takes the
//! focus away before the press is handled, IME input reaches only the focused widget, and the
//! clipboard goes through a seam the platform fills.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use crate::common::{Log, down, log, take};
use zonus_ui::{
    Clipboard, EventCtx, ImeEvent, Key, KeyEvent, LayoutCtx, Modifiers, NamedKey, Phase,
    PointerEvent, PointerKind, Rect, Size, Ui, Widget, WidgetId, WindowKey,
};

/// Logs keys, focus and IME; takes the focus on a press when `focusable`.
struct Keys {
    name: &'static str,
    log: Log,
    focusable: bool,
    places: Vec<Rect>,
    ime: Option<Rect>,
    handle: bool,
}

impl Keys {
    fn new(name: &'static str, log: &Log) -> Self {
        Self {
            name,
            log: log.clone(),
            focusable: false,
            places: Vec::new(),
            ime: None,
            handle: false,
        }
    }

    fn note(&self, s: String) {
        self.log.borrow_mut().push(format!("{} {s}", self.name));
    }
}

impl Widget for Keys {
    fn accepts_focus(&self) -> bool {
        self.focusable
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if self.focusable && ctx.phase() == Phase::Target && matches!(e.kind, PointerKind::Down(_))
        {
            ctx.request_focus();
            ctx.set_handled();
        }
    }

    fn on_key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) {
        self.note(format!("key {:?} {:?}", e.key, ctx.phase()));
        if self.handle && ctx.phase() == Phase::Target {
            ctx.set_handled();
        }
        if ctx.phase() == Phase::Target
            && e.key == Key::Character("c".into())
            && e.modifiers.command()
        {
            ctx.set_clipboard_text(self.name);
        }
        if ctx.phase() == Phase::Target
            && e.key == Key::Character("v".into())
            && e.modifiers.command()
        {
            let pasted = ctx.clipboard_text();
            self.note(format!("pasted {pasted:?}"));
        }
    }

    fn on_focus(&mut self, ctx: &mut EventCtx, focused: bool) {
        self.note(format!("focus {focused}"));
        if focused {
            ctx.set_ime_area(self.ime);
        }
    }

    fn on_ime(&mut self, _ctx: &mut EventCtx, e: &ImeEvent) {
        self.note(format!("ime {e:?}"));
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        for (i, c) in ctx.children().into_iter().enumerate() {
            ctx.place_child(
                c,
                self.places
                    .get(i)
                    .copied()
                    .unwrap_or(Rect::new(0.0, 0.0, size.w, size.h)),
            );
        }
    }
}

struct Scene {
    ui: Ui,
    win: WindowKey,
    root: WidgetId,
    a: WidgetId,
    b: WidgetId,
    plain: WidgetId,
    log: Log,
}

/// Root (not focusable) holds `a` and `b` (focusable, side by side at the top) and `plain` (not
/// focusable) below them.
fn scene() -> Scene {
    let log = log();
    let mut ui = Ui::new(Instant::now());
    let root = Keys {
        places: vec![
            Rect::new(0.0, 0.0, 100.0, 50.0),
            Rect::new(100.0, 0.0, 100.0, 50.0),
            Rect::new(0.0, 50.0, 200.0, 50.0),
        ],
        ..Keys::new("root", &log)
    };
    let win = ui.add_window(root, Size::new(200.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    let a = ui
        .add_child(
            root,
            Keys {
                focusable: true,
                ime: Some(Rect::new(5.0, 5.0, 10.0, 20.0)),
                ..Keys::new("a", &log)
            },
        )
        .unwrap();
    let b = ui
        .add_child(
            root,
            Keys {
                focusable: true,
                ..Keys::new("b", &log)
            },
        )
        .unwrap();
    let plain = ui.add_child(root, Keys::new("plain", &log)).unwrap();
    ui.frame(win, Instant::now());
    Scene {
        ui,
        win,
        root,
        a,
        b,
        plain,
        log,
    }
}

fn press(key: Key) -> KeyEvent {
    KeyEvent::press(key, Modifiers::default())
}

#[test]
fn without_focus_keys_go_to_the_window_root() {
    let mut s = scene();
    let handled =
        s.ui.key_event(s.win, press(Key::Named(NamedKey::Enter)), Instant::now());
    assert!(!handled);
    assert_eq!(take(&s.log), ["root key Named(Enter) Target"]);
    assert_eq!(s.ui.focused(s.win), None);
}

#[test]
fn a_press_on_a_focusable_widget_focuses_it_and_keys_follow_through_three_phases() {
    let mut s = scene();
    s.ui.pointer_event(s.win, down(10.0, 10.0), Instant::now());
    assert_eq!(s.ui.focused(s.win), Some(s.a));
    take(&s.log);
    s.ui.key_event(s.win, press(Key::Character("x".into())), Instant::now());
    assert_eq!(
        take(&s.log),
        [
            "root key Character(\"x\") Capture",
            "a key Character(\"x\") Target",
            "root key Character(\"x\") Bubble"
        ]
    );
}

#[test]
fn a_press_elsewhere_takes_the_focus_away_before_it_is_handled() {
    let mut s = scene();
    s.ui.pointer_event(s.win, down(10.0, 10.0), Instant::now());
    take(&s.log);
    s.ui.pointer_event(s.win, down(10.0, 70.0), Instant::now());
    assert_eq!(
        take(&s.log),
        ["a focus false"],
        "the field commits before the click lands"
    );
    assert_eq!(s.ui.focused(s.win), None);
    s.ui.pointer_event(s.win, down(150.0, 10.0), Instant::now());
    assert_eq!(take(&s.log), ["b focus true"]);
    let _ = (s.root, s.plain);
}

#[test]
fn focus_moves_between_widgets_and_a_removed_widget_drops_it() {
    let mut s = scene();
    s.ui.pointer_event(s.win, down(10.0, 10.0), Instant::now());
    s.ui.pointer_event(s.win, down(150.0, 10.0), Instant::now());
    assert_eq!(
        take(&s.log),
        ["a focus true", "a focus false", "b focus true"]
    );
    s.ui.remove(s.b);
    assert_eq!(s.ui.focused(s.win), None);
    assert!(take(&s.log).is_empty(), "a removed widget is not told");
}

#[test]
fn the_focused_widget_asks_for_text_input_and_gets_the_ime() {
    let mut s = scene();
    assert_eq!(s.ui.ime_area(s.win), None, "nobody wants text input");
    s.ui.pointer_event(s.win, down(10.0, 10.0), Instant::now());
    assert_eq!(
        s.ui.ime_area(s.win),
        Some(Rect::new(5.0, 5.0, 10.0, 20.0)),
        "in window coordinates"
    );
    take(&s.log);
    let compose = ImeEvent::Preedit {
        text: "ˇ".into(),
        cursor: Some((0, 2)),
    };
    assert!(s.ui.ime_event(s.win, compose.clone(), Instant::now()));
    assert!(s.ui.ime_event(s.win, ImeEvent::Commit("č".into()), Instant::now()));
    assert_eq!(
        take(&s.log),
        [
            format!("a ime {compose:?}"),
            "a ime Commit(\"č\")".to_string()
        ]
    );
    s.ui.pointer_event(s.win, down(10.0, 70.0), Instant::now());
    assert_eq!(s.ui.ime_area(s.win), None, "text input ends with the focus");
    assert!(
        !s.ui
            .ime_event(s.win, ImeEvent::Commit("x".into()), Instant::now()),
        "no one to take it"
    );
}

#[test]
fn the_clipboard_goes_through_the_platforms_seam() {
    #[derive(Default)]
    struct Fake(Rc<RefCell<Option<String>>>);
    impl Clipboard for Fake {
        fn get(&mut self) -> Option<String> {
            self.0.borrow().clone()
        }
        fn set(&mut self, text: &str) {
            *self.0.borrow_mut() = Some(text.to_owned());
        }
    }
    let mut s = scene();
    let store = Rc::new(RefCell::new(None));
    s.ui.set_clipboard(Box::new(Fake(store.clone())));
    s.ui.pointer_event(s.win, down(10.0, 10.0), Instant::now());
    let cmd = Modifiers {
        meta: cfg!(target_os = "macos"),
        ctrl: !cfg!(target_os = "macos"),
        ..Modifiers::default()
    };
    s.ui.key_event(
        s.win,
        KeyEvent::press(Key::Character("c".into()), cmd),
        Instant::now(),
    );
    assert_eq!(store.borrow().as_deref(), Some("a"));
    take(&s.log);
    s.ui.key_event(
        s.win,
        KeyEvent::press(Key::Character("v".into()), cmd),
        Instant::now(),
    );
    assert!(take(&s.log).contains(&"a pasted Some(\"a\")".to_string()));
}

#[test]
fn a_handled_key_reports_it() {
    let mut s = scene();
    s.ui.with_widget::<Keys, _>(s.a, |k, _| k.handle = true);
    s.ui.pointer_event(s.win, down(10.0, 10.0), Instant::now());
    assert!(s.ui.key_event(s.win, press(Key::Named(NamedKey::Escape)), Instant::now()));
}
