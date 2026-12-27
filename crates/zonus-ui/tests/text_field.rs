//! The text field, from the caller's side: typing, selection, committing and cancelling, undo in
//! the field, the clipboard, input-method composing, and the in-place rules (the only way to lose
//! what was typed is Escape; a click away commits; clicks right after opening are sat out).

use std::time::{Duration, Instant};

use zonus_ui::{
    CommitBy, Container, FieldAction, FieldOptions, ImeEvent, Key, KeyEvent, Modifiers, NamedKey,
    Point, PointerButton, PointerEvent, PointerKind, Primitive, Rect, Size, TextField, TextStyle,
    Theme, Ui, WidgetId, WidgetState, WindowKey, taffy, tokens,
};

struct Fx {
    ui: Ui,
    win: WindowKey,
    field: WidgetId,
    t0: Instant,
}

/// A 300x40 window holding a field over its top half (300x20) and an empty area below it.
fn open(text: &str, options: FieldOptions) -> Fx {
    let t0 = Instant::now();
    let mut ui = Ui::new(t0);
    let win = ui.add_window(Container::new(), Size::new(300.0, 40.0), 1.0);
    let root = ui.root(win).unwrap();
    ui.set_style(
        root,
        taffy::Style {
            display: taffy::Display::Block,
            ..Default::default()
        },
    );
    let height = taffy::Style {
        size: taffy::Size {
            width: taffy::Dimension::percent(1.0),
            height: taffy::Dimension::length(20.0),
        },
        ..Default::default()
    };
    let field = ui
        .add_child_styled(root, TextField::new(text).with_options(options), height)
        .unwrap();
    ui.frame(win, t0);
    ui.focus(field);
    ui.frame(win, t0);
    Fx { ui, win, field, t0 }
}

fn at(fx: &Fx, ms: u64) -> Instant {
    fx.t0 + Duration::from_millis(ms)
}

fn text(fx: &Fx) -> String {
    fx.ui.widget::<TextField>(fx.field).unwrap().text()
}

fn key(fx: &mut Fx, k: Key, m: Modifiers) -> bool {
    let now = at(fx, 1000);
    fx.ui.key_event(fx.win, KeyEvent::press(k, m), now)
}

fn named(fx: &mut Fx, k: NamedKey) -> bool {
    key(fx, Key::Named(k), Modifiers::default())
}

fn typed(fx: &mut Fx, s: &str) {
    for c in s.chars() {
        key(fx, Key::Character(c.to_string()), Modifiers::default());
    }
}

fn command() -> Modifiers {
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

/// The platform's word modifier: Option on macOS, Ctrl elsewhere.
fn word() -> Modifiers {
    if cfg!(target_os = "macos") {
        Modifiers {
            alt: true,
            ..Default::default()
        }
    } else {
        Modifiers {
            ctrl: true,
            ..Default::default()
        }
    }
}

fn actions(fx: &mut Fx) -> Vec<FieldAction> {
    fx.ui
        .take_actions()
        .into_iter()
        .filter_map(|a| a.take::<FieldAction>().ok())
        .filter(|a| !matches!(a, FieldAction::Edited(_)))
        .collect()
}

fn no_select_all() -> FieldOptions {
    FieldOptions {
        select_all_on_focus: false,
        ..FieldOptions::default()
    }
}

#[test]
fn opening_selects_everything_so_typing_replaces_it() {
    let mut fx = open("Track 1", FieldOptions::default());
    typed(&mut fx, "Bass");
    assert_eq!(text(&fx), "Bass");
}

#[test]
fn typing_goes_at_the_caret_and_backspace_deletes_before_it() {
    let mut fx = open("ab", no_select_all());
    named(&mut fx, NamedKey::End);
    typed(&mut fx, "cd");
    named(&mut fx, NamedKey::ArrowLeft);
    named(&mut fx, NamedKey::Backspace);
    assert_eq!(text(&fx), "abd");
    named(&mut fx, NamedKey::Home);
    key(&mut fx, Key::Named(NamedKey::ArrowRight), shift());
    typed(&mut fx, "X");
    assert_eq!(text(&fx), "Xbd", "a selection is replaced");
}

#[test]
fn enter_commits_the_raw_text_and_escape_cancels() {
    let mut fx = open("  name ", no_select_all());
    assert!(named(&mut fx, NamedKey::Enter));
    assert_eq!(
        actions(&mut fx),
        [FieldAction::Committed {
            text: "  name ".into(),
            by: CommitBy::Enter
        }],
        "raw text: trimming is the caller's"
    );
    let mut fx = open("name", FieldOptions::default());
    typed(&mut fx, "other");
    assert!(named(&mut fx, NamedKey::Escape));
    assert_eq!(actions(&mut fx), [FieldAction::Cancelled]);
    assert_eq!(
        fx.ui.focused(fx.win),
        None,
        "a finished field gives the focus up"
    );
}

#[test]
fn a_click_away_commits() {
    let mut fx = open("x", FieldOptions::default());
    typed(&mut fx, "kept");
    let down = PointerEvent::new(
        PointerKind::Down(PointerButton::Primary),
        Point::new(10.0, 30.0),
        Modifiers::default(),
    );
    let now = at(&fx, 2000);
    fx.ui.pointer_event(fx.win, down, now);
    assert_eq!(
        actions(&mut fx),
        [FieldAction::Committed {
            text: "kept".into(),
            by: CommitBy::FocusLost
        }]
    );
}

#[test]
fn tab_commits_and_says_which_way() {
    let mut fx = open("a", FieldOptions::default());
    assert!(named(&mut fx, NamedKey::Tab), "the field takes Tab");
    assert_eq!(
        actions(&mut fx),
        [FieldAction::Committed {
            text: "a".into(),
            by: CommitBy::Tab { backwards: false }
        }]
    );
    let mut fx = open("b", FieldOptions::default());
    key(&mut fx, Key::Named(NamedKey::Tab), shift());
    assert_eq!(
        actions(&mut fx),
        [FieldAction::Committed {
            text: "b".into(),
            by: CommitBy::Tab { backwards: true }
        }]
    );
}

#[test]
fn undo_takes_back_a_run_of_typing_and_redo_restores_it() {
    let mut fx = open("", no_select_all());
    typed(&mut fx, "hello");
    named(&mut fx, NamedKey::Backspace);
    assert_eq!(text(&fx), "hell");
    key(&mut fx, Key::Character("z".into()), command());
    assert_eq!(text(&fx), "hello", "the deletion is one step");
    key(&mut fx, Key::Character("z".into()), command());
    assert_eq!(text(&fx), "", "the typing is one step");
    let redo = Modifiers {
        shift: true,
        ..command()
    };
    key(&mut fx, Key::Character("z".into()), redo);
    assert_eq!(text(&fx), "hello");
}

#[test]
fn copy_cut_and_paste_use_the_clipboard() {
    let mut fx = open("one two", FieldOptions::default());
    key(&mut fx, Key::Character("c".into()), command());
    named(&mut fx, NamedKey::End);
    key(&mut fx, Key::Character("v".into()), command());
    assert_eq!(text(&fx), "one twoone two");
    key(&mut fx, Key::Character("a".into()), command());
    key(&mut fx, Key::Character("x".into()), command());
    assert_eq!(text(&fx), "");
    key(&mut fx, Key::Character("v".into()), command());
    assert_eq!(text(&fx), "one twoone two");
}

#[test]
fn a_paste_into_one_line_drops_line_breaks() {
    let mut fx = open("", no_select_all());
    fx.ui
        .with_widget::<TextField, _>(fx.field, |_, ctx| ctx.set_clipboard_text("a\nb\r\nc"));
    key(&mut fx, Key::Character("v".into()), command());
    assert_eq!(text(&fx), "a b c");
}

#[test]
fn a_dead_key_composes_through_the_input_method() {
    let mut fx = open("", no_select_all());
    let now = at(&fx, 1000);
    fx.ui.ime_event(
        fx.win,
        ImeEvent::Preedit {
            text: "ˇ".into(),
            cursor: Some((2, 2)),
        },
        now,
    );
    assert!(fx.ui.widget::<TextField>(fx.field).unwrap().is_composing());
    fx.ui.ime_event(
        fx.win,
        ImeEvent::Preedit {
            text: String::new(),
            cursor: None,
        },
        now,
    );
    fx.ui.ime_event(fx.win, ImeEvent::Commit("č".into()), now);
    typed(&mut fx, "aj");
    assert_eq!(text(&fx), "čaj");
    assert!(!fx.ui.widget::<TextField>(fx.field).unwrap().is_composing());
}

#[test]
fn the_field_asks_for_text_input_at_its_caret() {
    let fx = open("abc", no_select_all());
    let area = fx
        .ui
        .ime_area(fx.win)
        .expect("a focused field wants text input");
    assert!(
        area.y >= 0.0 && area.bottom() <= 20.5 && area.h > 5.0,
        "the caret's box, inside the field: {area:?}"
    );
}

#[test]
fn allowed_characters_and_a_maximum_length_filter_what_is_typed() {
    let digits = FieldOptions {
        allowed: Some(|c: char| c.is_ascii_digit()),
        max_length: Some(3),
        select_all_on_focus: false,
        ..FieldOptions::default()
    };
    let mut fx = open("", digits);
    typed(&mut fx, "1a2b34");
    assert_eq!(text(&fx), "123");
}

#[test]
fn words_move_with_the_platforms_word_modifier() {
    let mut fx = open("alpha beta gamma", no_select_all());
    named(&mut fx, NamedKey::End);
    key(&mut fx, Key::Named(NamedKey::Backspace), word());
    assert_eq!(text(&fx), "alpha beta ");
    named(&mut fx, NamedKey::Home);
    key(
        &mut fx,
        Key::Named(NamedKey::ArrowRight),
        Modifiers {
            shift: true,
            ..word()
        },
    );
    typed(&mut fx, "A");
    assert_eq!(text(&fx), "A beta ");
}

#[test]
fn a_click_places_the_caret_and_a_double_click_selects_a_word() {
    let mut fx = open("alpha beta", no_select_all());
    let click = |fx: &mut Fx, x: f32, ms: u64| {
        let now = at(fx, ms);
        for kind in [
            PointerKind::Down(PointerButton::Primary),
            PointerKind::Up(PointerButton::Primary),
        ] {
            fx.ui.pointer_event(
                fx.win,
                PointerEvent::new(kind, Point::new(x, 10.0), Modifiers::default()),
                now,
            );
        }
    };
    click(&mut fx, 290.0, 2000);
    typed(&mut fx, "!");
    assert_eq!(
        text(&fx),
        "alpha beta!",
        "a click right of the text puts the caret at the end"
    );
    click(&mut fx, 8.0, 3000);
    click(&mut fx, 8.0, 3100);
    typed(&mut fx, "x");
    assert_eq!(text(&fx), "x beta!", "the double-click selected the word");
}

#[test]
fn clicks_right_after_opening_are_sat_out() {
    // The double-click that opened the field lands in it; it must not select one word.
    let opts = FieldOptions {
        sit_out_clicks: true,
        ..FieldOptions::default()
    };
    let mut fx = open("alpha beta", opts);
    let now = at(&fx, 100);
    for kind in [
        PointerKind::Down(PointerButton::Primary),
        PointerKind::Up(PointerButton::Primary),
    ] {
        fx.ui.pointer_event(
            fx.win,
            PointerEvent::new(kind, Point::new(8.0, 10.0), Modifiers::default()),
            now,
        );
    }
    typed(&mut fx, "new");
    assert_eq!(text(&fx), "new", "everything was still selected");
}

#[test]
fn a_focused_field_paints_its_text_and_a_caret() {
    let mut fx = open("abc", no_select_all());
    let now = at(&fx, 10);
    fx.ui.frame(fx.win, now);
    let list = fx.ui.display_list(fx.field).unwrap();
    assert!(
        list.items()
            .iter()
            .any(|p| matches!(p, Primitive::Text { .. })),
        "text: {:?}",
        list.items()
    );
    let caret = list
        .items()
        .iter()
        .any(|p| matches!(p, Primitive::Rect { rect, .. } if rect.w <= 2.0 && rect.h > 8.0));
    assert!(caret, "a thin caret: {:?}", list.items());
    let _ = Rect::ZERO;
}

/// A field opened in place: added and focused in one go, before it was ever laid out, as a widget
/// opening a field over a name does.
fn open_in_place(text: &str) -> Fx {
    let t0 = Instant::now();
    let mut ui = Ui::new(t0);
    let win = ui.add_window(Container::new(), Size::new(300.0, 40.0), 1.0);
    let root = ui.root(win).unwrap();
    ui.set_style(
        root,
        taffy::Style {
            display: taffy::Display::Block,
            ..Default::default()
        },
    );
    ui.frame(win, t0);
    let height = taffy::Style {
        size: taffy::Size {
            width: taffy::Dimension::length(200.0),
            height: taffy::Dimension::length(28.0),
        },
        ..Default::default()
    };
    let body = Theme::neutral().text(tokens::FIELD_TEXT, WidgetState::default());
    ui.set_theme(Theme::neutral().with_text(tokens::FIELD_TEXT, TextStyle { size: 14.0, ..body }));
    let field = ui
        .add_child_styled(root, TextField::new(text), height)
        .unwrap();
    ui.focus(field);
    ui.frame(win, t0);
    Fx { ui, win, field, t0 }
}

/// Where the field's text starts, from its display list, in window coordinates.
fn first_glyph_x(fx: &Fx) -> f32 {
    let list = fx.ui.display_list(fx.field).unwrap();
    let x = list
        .items()
        .iter()
        .find_map(|p| match p {
            Primitive::Text { runs, origin, .. } => runs
                .first()
                .and_then(|r| r.glyphs.first())
                .map(|g| origin.x + g.x),
            _ => None,
        })
        .expect("the field paints its text");
    fx.ui.rect(fx.field).unwrap().x + x
}

#[test]
fn a_field_focused_before_its_first_layout_shows_its_text_from_the_start() {
    let mut fx = open_in_place("Track 1");
    let start = first_glyph_x(&fx);
    let field = fx.ui.rect(fx.field).unwrap();
    assert!(
        start >= field.x + 3.0 && start <= field.x + 6.0,
        "the text starts at the padding, not scrolled away: glyph at {start}, field at {}",
        field.x
    );
    let ime = fx.ui.ime_area(fx.win).expect("text input");
    assert!(
        field.contains(Point::new(ime.x, ime.y)),
        "the IME area {ime:?} lies inside the field {field:?}"
    );
    typed(&mut fx, "Tra");
    let now = at(&fx, 1100);
    fx.ui.frame(fx.win, now);
    let start = first_glyph_x(&fx);
    assert!(
        start >= field.x + 3.0,
        "typing over the selection does not scroll the first letter away: glyph at {start}"
    );
    assert_eq!(text(&fx), "Tra");
}

#[test]
fn bare_modifier_keys_pass_through_a_field() {
    let mut fx = open("abc", no_select_all());
    for k in [
        NamedKey::Shift,
        NamedKey::Control,
        NamedKey::Alt,
        NamedKey::Meta,
    ] {
        assert!(!named(&mut fx, k), "{k:?} alone is not the field's");
    }
}

#[test]
fn a_long_text_scrolls_to_keep_the_caret_in_view_and_back() {
    let long = "a rather long name that cannot fit into two hundred pixels at all";
    let mut fx = open_in_place(long);
    named(&mut fx, NamedKey::End);
    let now = at(&fx, 1100);
    fx.ui.frame(fx.win, now);
    let field = fx.ui.rect(fx.field).unwrap();
    let caret = fx.ui.ime_area(fx.win).unwrap();
    assert!(
        caret.x > field.x && caret.right() <= field.right(),
        "the caret at the end is inside the field: {caret:?} in {field:?}"
    );
    assert!(
        first_glyph_x(&fx) < field.x,
        "the start scrolled out to the left: {}",
        first_glyph_x(&fx)
    );
    named(&mut fx, NamedKey::Home);
    let now = at(&fx, 1200);
    fx.ui.frame(fx.win, now);
    let start = first_glyph_x(&fx);
    assert!(
        start >= field.x + 3.0 && start <= field.x + 6.0,
        "Home scrolls back to the padding: {start}"
    );
}

#[test]
fn a_picker_field_hands_up_and_down_over_and_stays_open_on_enter() {
    // Lane I's command picker: filtered as typed, Up and Down move through the matches, Enter adds
    // the highlighted one and the field stays for the next pick.
    let mut fx = open(
        "",
        FieldOptions {
            navigation_keys: true,
            stay_open: true,
            ..FieldOptions::default()
        },
    );
    typed(&mut fx, "mute");
    actions(&mut fx);
    assert!(named(&mut fx, NamedKey::ArrowDown), "taken");
    assert!(named(&mut fx, NamedKey::ArrowUp));
    named(&mut fx, NamedKey::ArrowDown);
    assert_eq!(
        actions(&mut fx),
        [
            FieldAction::Navigate(1),
            FieldAction::Navigate(-1),
            FieldAction::Navigate(1)
        ]
    );
    assert_eq!(text(&fx), "mute", "the caret moved nowhere, nothing typed");
    named(&mut fx, NamedKey::Enter);
    assert_eq!(
        actions(&mut fx),
        [FieldAction::Committed {
            text: "mute".into(),
            by: CommitBy::Enter
        }]
    );
    assert_eq!(fx.ui.focused(fx.win), Some(fx.field), "still open");
    // Its text selected: the next query replaces it.
    typed(&mut fx, "s");
    assert_eq!(text(&fx), "s");
    named(&mut fx, NamedKey::Escape);
    assert_eq!(actions(&mut fx).last(), Some(&FieldAction::Cancelled));
    assert_ne!(
        fx.ui.focused(fx.win),
        Some(fx.field),
        "Escape still closes it"
    );
}

#[test]
fn without_the_options_up_and_down_stay_the_carets_and_enter_closes() {
    let mut fx = open("abc", FieldOptions::default());
    named(&mut fx, NamedKey::ArrowDown);
    assert!(
        !actions(&mut fx)
            .iter()
            .any(|a| matches!(a, FieldAction::Navigate(_)))
    );
    named(&mut fx, NamedKey::Enter);
    assert_ne!(fx.ui.focused(fx.win), Some(fx.field));
}

/// The texts a field's display list draws, as their glyph counts.
fn texts(h: &zonus_ui_testkit::Harness, id: zonus_ui::WidgetId) -> Vec<usize> {
    h.ui.display_list(id)
        .unwrap()
        .items()
        .iter()
        .filter_map(|p| match p {
            zonus_ui::Primitive::Text { runs, .. } => {
                Some(runs.iter().map(|r| r.glyphs.len()).sum())
            }
            _ => None,
        })
        .filter(|&n| n > 0)
        .collect()
}

/// A placeholder (lane G: C++ "Search effects…"): dimmed in the field while it is empty, gone
/// once something is typed, back when it is emptied; assistive technologies read it as such.
#[test]
fn a_placeholder_shows_while_the_field_is_empty() {
    let options = FieldOptions {
        placeholder: Some("Search effects".into()),
        ..FieldOptions::default()
    };
    let mut h = zonus_ui_testkit::Harness::new(Size::new(300.0, 100.0));
    let f = h.add_styled(
        TextField::new("").with_options(options),
        zonus_ui_testkit::fixed(200.0, 28.0),
    );
    h.frame();
    let shown = texts(&h, f);
    assert!(
        shown.len() == 1 && shown[0] >= 13,
        "the placeholder's glyphs alone: {shown:?}"
    );
    let node = h.access().get(zonus_ui::accesskit::Role::TextInput, None);
    assert_eq!(node.node.placeholder(), Some("Search effects"));
    h.ui.focus(f);
    h.type_text("eq");
    h.frame();
    assert_eq!(texts(&h, f), [2], "only the typed text");
    h.ui.with_widget::<TextField, _>(f, |w, ctx| w.set_text(ctx, ""));
    h.frame();
    assert_eq!(texts(&h, f).len(), 1, "back when emptied");
}
