//! The toolkit's message dialog (lane A, 2026-10-24, the user: "draw our own dialogs, not the
//! system's"): a level, a title, wrapped text and one to three buttons, centred over its window
//! on a scrim that takes every press, key and wheel until it answers, once, as
//! `DialogAction::Answered(Some(button) | None)`. Return is the default button (the right one),
//! Escape is `None`; Tab stays inside it.

use zonus_ui::{
    Button, ButtonAction, DialogAction, DialogLevel, MessageDialog, NamedKey, Point, Size,
    accesskit,
};
use zonus_ui_testkit::{Harness, fixed};

/// A window with a button of its own, and the dialog asking whether to save.
fn open() -> Harness {
    let mut h = Harness::new(Size::new(600.0, 400.0));
    h.add_styled(Button::new("Behind"), fixed(120.0, 32.0));
    h.ui.show_dialog(
        h.window,
        MessageDialog::new(
            DialogLevel::Warning,
            "Save changes to \u{201c}Song\u{201d}?",
            "Your changes are lost if you don't save them.",
        )
        .with_buttons(&["Don't Save", "Cancel", "Save"]),
    )
    .expect("open");
    h.frame();
    h
}

#[test]
fn it_says_what_it_asks_to_assistive_technologies_and_focuses_the_default() {
    let mut h = open();
    let a = h.access();
    let d = a.get(
        accesskit::Role::Dialog,
        Some("Save changes to \u{201c}Song\u{201d}?"),
    );
    assert_eq!(
        d.node.description(),
        Some("Your changes are lost if you don't save them.")
    );
    for b in ["Don't Save", "Cancel", "Save"] {
        a.get(accesskit::Role::Button, Some(b));
    }
    let save = a.get(accesskit::Role::Button, Some("Save")).id;
    assert_eq!(
        h.ui.focused(h.window).map(|w| w.access_id()),
        Some(save),
        "the default (right) button has the focus"
    );
    let r = h.ui.rect(h.ui.popups(h.window)[0]).unwrap();
    assert_eq!((r.w, r.h), (600.0, 400.0), "its scrim covers the window");
}

#[test]
fn return_escape_and_a_click_answer_once_and_close_it() {
    let mut h = open();
    h.key(NamedKey::Enter);
    assert_eq!(
        h.actions::<DialogAction>(),
        [DialogAction::Answered(Some(2))]
    );
    assert!(h.ui.popups(h.window).is_empty());

    let mut h = open();
    h.key(NamedKey::Escape);
    assert_eq!(h.actions::<DialogAction>(), [DialogAction::Answered(None)]);
    assert!(h.ui.popups(h.window).is_empty());

    let mut h = open();
    h.click_on(accesskit::Role::Button, Some("Don't Save"));
    assert_eq!(
        h.actions::<DialogAction>(),
        [DialogAction::Answered(Some(0))]
    );
    assert!(h.ui.popups(h.window).is_empty());
    assert!(
        h.actions::<ButtonAction>().is_empty(),
        "its buttons' presses stay its own"
    );
}

#[test]
fn nothing_under_it_is_reached_until_it_answers() {
    let mut h = open();
    // The window's own button, under the scrim.
    h.click(Point::new(60.0, 16.0));
    assert!(
        h.actions::<ButtonAction>().is_empty(),
        "no press reaches it"
    );
    assert_eq!(h.ui.popups(h.window).len(), 1, "and the dialog stays");
    assert!(
        h.shortcut("Cmd+S"),
        "a shortcut is taken, not left to the app"
    );
    assert!(h.actions::<DialogAction>().is_empty());
    // Tab goes round its own buttons only.
    let mut seen = Vec::new();
    for _ in 0..4 {
        h.key(NamedKey::Tab);
        let f = h.ui.focused(h.window).unwrap();
        seen.push(h.ui.widget::<Button>(f).map(|b| b.label().to_owned()));
    }
    assert!(
        seen.iter()
            .all(|l| matches!(l.as_deref(), Some("Don't Save" | "Cancel" | "Save"))),
        "Tab stays inside: {seen:?}"
    );
}

#[test]
fn one_ok_button_by_default() {
    let mut h = Harness::new(Size::new(400.0, 300.0));
    h.ui.show_dialog(
        h.window,
        MessageDialog::new(DialogLevel::Error, "Export failed", "The disk is full."),
    );
    h.frame();
    h.access().get(accesskit::Role::Button, Some("OK"));
    h.key(NamedKey::Enter);
    assert_eq!(
        h.actions::<DialogAction>(),
        [DialogAction::Answered(Some(0))]
    );
}

/// Zonus' report (2026-10-25): Import Audio's "One After Another" was cut to "One After Anot".
/// Each button is as wide as its label needs, none narrower than the usual one, side by side
/// without overlapping, inside the panel.
#[test]
fn a_long_label_widens_its_button_and_nothing_overlaps() {
    let mut h = Harness::new(Size::new(900.0, 400.0));
    h.ui.show_dialog(
        h.window,
        MessageDialog::new(
            DialogLevel::Info,
            "Import Audio",
            "Where do the 2 files go? \"Takes\" and \"One After Another\" place them on Track 1.",
        )
        .with_buttons(&["One After Another", "Takes", "New Tracks"]),
    )
    .expect("open");
    h.frame();
    let a = h.access();
    let rect = |name: &str| {
        a.get(accesskit::Role::Button, Some(name))
            .bounds
            .expect("laid out")
    };
    let (one, takes, new) = (rect("One After Another"), rect("Takes"), rect("New Tracks"));
    let label = {
        let style =
            h.ui.theme()
                .text(zonus_ui::tokens::BUTTON_TEXT, Default::default());
        h.ui.text_layout("One After Another", &style, None).width()
    };
    assert!(
        one.w >= label + 2.0 * 12.0 - 0.5,
        "the long label fits its button: {} for a {label} px label",
        one.w
    );
    assert!(
        takes.w >= 96.0 && new.w >= 96.0,
        "the others keep the usual width"
    );
    assert!(
        one.x + one.w <= takes.x && takes.x + takes.w <= new.x,
        "side by side, no overlap: {one:?} {takes:?} {new:?}"
    );
}

#[test]
fn the_scrim_stays_in_its_window_when_menus_can_extend_onto_the_desktop() {
    let mut h = open();
    h.ui.set_popup_room(
        h.window,
        Some(zonus_ui::Rect::new(-200.0, -100.0, 1440.0, 900.0)),
    );
    h.frame();
    let dialog = h.ui.popups(h.window)[0];
    assert_eq!(
        h.ui.rect(dialog),
        Some(zonus_ui::Rect::new(0.0, 0.0, 600.0, 400.0))
    );
}
