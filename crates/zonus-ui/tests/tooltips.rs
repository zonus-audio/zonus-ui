//! Tooltips: shown after the pointer rests on a widget that has one, beside the pointer and
//! inside the window; gone on leaving, pressing or typing; at once when moving from one tooltip
//! to the next; and costing only a timer while waiting.

use std::time::{Duration, Instant};

use zonus_ui::{
    Container, Key, KeyEvent, Modifiers, Point, PointerButton, PointerEvent, PointerKind, Size,
    Theme, Tooltip, Ui, Widget, WindowKey, taffy, tokens,
};

struct Tipped(&'static str);

impl Widget for Tipped {
    fn tooltip(&self) -> Option<String> {
        Some(self.0.to_owned())
    }
}

struct Fx {
    ui: Ui,
    win: WindowKey,
    t0: Instant,
}

/// A 400x200 window: "Play" at 0..100, "Stop" at 100..200, nothing at 200..400, all 40 high.
fn fx() -> Fx {
    let t0 = Instant::now();
    let mut ui = Ui::new(t0);
    let win = ui.add_window(Container::new(), Size::new(400.0, 200.0), 1.0);
    let root = ui.root(win).unwrap();
    let sized = taffy::Style {
        size: taffy::Size {
            width: taffy::Dimension::length(100.0),
            height: taffy::Dimension::length(40.0),
        },
        ..Default::default()
    };
    ui.add_child_styled(root, Tipped("Play"), sized.clone())
        .unwrap();
    ui.add_child_styled(root, Tipped("Stop"), sized).unwrap();
    ui.frame(win, t0);
    Fx { ui, win, t0 }
}

impl Fx {
    fn at(&self, ms: u64) -> Instant {
        self.t0 + Duration::from_millis(ms)
    }

    fn move_to(&mut self, x: f32, y: f32, ms: u64) {
        let e = PointerEvent::new(PointerKind::Move, Point::new(x, y), Modifiers::default());
        self.ui.pointer_event(self.win, e, self.at(ms));
        self.ui.frame(self.win, self.at(ms));
    }

    fn wait(&mut self, ms: u64) {
        self.ui.fire_timers(self.at(ms));
        self.ui.frame(self.win, self.at(ms));
    }

    fn shown(&self) -> Option<String> {
        let id = self.ui.tooltip(self.win)?;
        Some(self.ui.widget::<Tooltip>(id)?.text().to_owned())
    }
}

fn delay() -> u64 {
    (Theme::neutral().metric(tokens::TOOLTIP_DELAY, Default::default()) * 1000.0) as u64
}

#[test]
fn a_tooltip_shows_after_a_rest_beside_the_pointer() {
    let mut fx = fx();
    fx.move_to(50.0, 20.0, 0);
    assert_eq!(fx.shown(), None, "not at once");
    assert!(!fx.ui.needs_frame(fx.win), "waiting costs no frames");
    assert!(fx.ui.next_deadline().is_some(), "only a timer");
    fx.wait(delay() / 2);
    assert_eq!(fx.shown(), None);
    fx.wait(delay() + 10);
    assert_eq!(fx.shown().as_deref(), Some("Play"));
    let r = fx.ui.rect(fx.ui.tooltip(fx.win).unwrap()).unwrap();
    assert!(
        r.y >= 20.0 + 12.0 && r.x >= 50.0 - 1.0,
        "below and right of the pointer: {r:?}"
    );
    assert!(
        r.right() <= 400.0 && r.bottom() <= 200.0,
        "inside the window: {r:?}"
    );
}

#[test]
fn moving_on_within_the_widget_does_not_restart_the_wait() {
    let mut fx = fx();
    fx.move_to(50.0, 20.0, 0);
    fx.move_to(60.0, 22.0, delay() / 2);
    fx.wait(delay() + 10);
    assert_eq!(
        fx.shown().as_deref(),
        Some("Play"),
        "small moves inside one widget keep the clock"
    );
}

#[test]
fn leaving_pressing_or_typing_hides_it() {
    let mut fx = fx();
    fx.move_to(50.0, 20.0, 0);
    fx.wait(delay() + 10);
    assert!(fx.shown().is_some());
    fx.move_to(300.0, 20.0, delay() + 20);
    assert_eq!(fx.shown(), None, "left for a widget without one");

    let mut fx = self::fx();
    fx.move_to(50.0, 20.0, 0);
    fx.wait(delay() + 10);
    let down = PointerEvent::new(
        PointerKind::Down(PointerButton::Primary),
        Point::new(50.0, 20.0),
        Modifiers::default(),
    );
    fx.ui.pointer_event(fx.win, down, fx.at(delay() + 20));
    fx.ui.frame(fx.win, fx.at(delay() + 20));
    assert_eq!(fx.shown(), None, "a press hides it");

    let mut fx = self::fx();
    fx.move_to(50.0, 20.0, 0);
    fx.wait(delay() + 10);
    fx.ui.key_event(
        fx.win,
        KeyEvent::press(Key::Character("a".into()), Modifiers::default()),
        fx.at(delay() + 20),
    );
    fx.ui.frame(fx.win, fx.at(delay() + 20));
    assert_eq!(fx.shown(), None, "so does a key");
}

#[test]
fn the_next_tooltip_shows_at_once_while_one_was_just_up() {
    let mut fx = fx();
    fx.move_to(50.0, 20.0, 0);
    fx.wait(delay() + 10);
    fx.move_to(150.0, 20.0, delay() + 50);
    assert_eq!(
        fx.shown().as_deref(),
        Some("Stop"),
        "moving from one to the next needs no new wait"
    );
    fx.move_to(300.0, 20.0, delay() + 100);
    fx.move_to(50.0, 20.0, delay() * 5);
    assert_eq!(fx.shown(), None, "after a while away, the wait is back");
}

#[test]
fn a_tooltip_draws_with_the_neutral_themes_tokens() {
    let mut fx = fx();
    fx.move_to(50.0, 20.0, 0);
    fx.wait(delay() + 10);
    let id = fx.ui.tooltip(fx.win).unwrap();
    for p in fx.ui.display_list(id).unwrap().items() {
        if let zonus_ui::Primitive::Rect {
            fill: zonus_ui::Paint::Solid(c),
            ..
        } = p
        {
            assert_ne!(*c, Theme::MISSING);
        }
        if let zonus_ui::Primitive::Text { runs, .. } = p {
            assert!(runs.iter().all(|r| r.colour != Theme::MISSING));
        }
    }
}

#[test]
fn a_hidden_tooltip_is_gone_from_the_accessibility_tree_too() {
    let mut fx = fx();
    fx.ui.access_update(fx.win, true);
    fx.move_to(50.0, 20.0, 0);
    fx.wait(delay() + 10);
    let tip = fx.ui.tooltip(fx.win).unwrap();
    fx.ui.access_update(fx.win, false);
    fx.move_to(300.0, 20.0, delay() + 20);
    let update = fx
        .ui
        .access_update(fx.win, false)
        .expect("the tooltip went");
    assert!(
        !update.nodes.is_empty(),
        "its parent says its children changed"
    );
    let full = fx.ui.access_update(fx.win, true).unwrap();
    assert!(
        full.nodes
            .iter()
            .all(|(id, n)| *id != tip.access_id() && !n.children().contains(&tip.access_id())),
        "nothing lists it any more"
    );
}

/// A pad with a tooltip per half (lane A's track header S/R pad), and nothing on its lowest 10 px.
struct Halves;

impl Widget for Halves {
    fn tooltip_at(&self, p: Point) -> Option<String> {
        if p.y >= 30.0 {
            None
        } else if p.x < 50.0 {
            Some("Sends".into())
        } else {
            Some("Receives".into())
        }
    }
}

/// `fx` with the pad at 200..300.
fn halves() -> Fx {
    let mut fx = fx();
    let root = fx.ui.root(fx.win).unwrap();
    let sized = taffy::Style {
        size: taffy::Size {
            width: taffy::Dimension::length(100.0),
            height: taffy::Dimension::length(40.0),
        },
        ..Default::default()
    };
    fx.ui.add_child_styled(root, Halves, sized).unwrap();
    fx.ui.frame(fx.win, fx.t0);
    fx
}

#[test]
fn a_widget_s_zones_each_show_their_own_tooltip() {
    let mut fx = halves();
    fx.move_to(220.0, 10.0, 0);
    fx.wait(delay() + 10);
    assert_eq!(fx.shown().as_deref(), Some("Sends"));
    let t = delay() + 20;
    fx.move_to(230.0, 12.0, t);
    assert_eq!(fx.shown().as_deref(), Some("Sends"), "kept within its zone");
    fx.move_to(280.0, 12.0, t + 10);
    assert_eq!(
        fx.shown().as_deref(),
        Some("Receives"),
        "the next zone's at once, as the next widget's"
    );
    fx.move_to(280.0, 35.0, t + 20);
    assert_eq!(fx.shown(), None, "a zone without one hides it");
}

#[test]
fn a_press_hides_it_until_the_pointer_reaches_another_zone() {
    let mut fx = halves();
    fx.move_to(220.0, 10.0, 0);
    fx.wait(delay() + 10);
    assert_eq!(fx.shown().as_deref(), Some("Sends"));
    let t = delay() + 20;
    let down = PointerEvent::new(
        PointerKind::Down(PointerButton::Primary),
        Point::new(220.0, 10.0),
        Modifiers::default(),
    );
    fx.ui.pointer_event(fx.win, down, fx.at(t));
    let up = PointerEvent::new(
        PointerKind::Up(PointerButton::Primary),
        Point::new(220.0, 10.0),
        Modifiers::default(),
    );
    fx.ui.pointer_event(fx.win, up, fx.at(t));
    fx.ui.frame(fx.win, fx.at(t));
    assert_eq!(fx.shown(), None);
    fx.move_to(225.0, 10.0, t + 10);
    fx.wait(t + 20 + delay());
    assert_eq!(fx.shown(), None, "not back in the same zone");
    fx.move_to(280.0, 10.0, t + 30 + delay());
    fx.wait(t + 40 + 2 * delay());
    assert_eq!(fx.shown().as_deref(), Some("Receives"));
}
