//! The prompt (lane J, 2026-10-23: the C++ app's `promptChannelRange`, a one-field AlertWindow):
//! a popup with a title, a message, a field holding the text all selected, OK and Cancel. Enter
//! is OK, Escape and a press outside are Cancel; the answer reaches the owner once.

use zonus_ui::{
    EventCtx, Placement, Point, PointerButton, PointerEvent, PointerKind, Prompt, PromptAction,
    Rect, Size, Widget, accesskit,
};
use zonus_ui_testkit::{Harness, fixed};

/// Opens the prompt on a right press, below the press; with `tab`, one that answers Tab.
struct Owner {
    tab: bool,
}

impl Widget for Owner {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if e.kind == PointerKind::Down(PointerButton::Secondary) {
            let at = ctx.local(e.pos);
            let prompt = Prompt::new("Channels", "First and last channel, e.g. 3-6", "1-2");
            ctx.open_popup(
                if self.tab {
                    prompt.tab_commits()
                } else {
                    prompt
                },
                Rect::new(at.x, at.y, 0.0, 0.0),
                Placement::At,
            );
            ctx.set_handled();
        }
    }
}

fn open() -> Harness {
    let mut h = Harness::new(Size::new(500.0, 400.0));
    h.add_styled(Owner { tab: false }, fixed(500.0, 400.0));
    h.right_click(Point::new(20.0, 20.0));
    assert_eq!(h.ui.popups(h.window).len(), 1, "open");
    h
}

#[test]
fn typed_text_and_enter_answer_once_and_close_it() {
    let mut h = open();
    let dialog = h.access().get(accesskit::Role::Dialog, Some("Channels"));
    assert_eq!(
        dialog.node.description(),
        Some("First and last channel, e.g. 3-6")
    );
    // The field has the focus and its text is selected: typing replaces it.
    h.type_text("3-6");
    h.key(zonus_ui::NamedKey::Enter);
    assert_eq!(
        h.actions::<PromptAction>(),
        [PromptAction::Committed("3-6".into())]
    );
    assert!(h.ui.popups(h.window).is_empty(), "closed");
}

#[test]
fn escape_cancel_and_a_press_outside_cancel_and_ok_takes_the_text() {
    let mut h = open();
    h.key(zonus_ui::NamedKey::Escape);
    assert_eq!(h.actions::<PromptAction>(), [PromptAction::Cancelled]);
    assert!(h.ui.popups(h.window).is_empty());

    let mut h = open();
    h.click_on(accesskit::Role::Button, Some("Cancel"));
    assert_eq!(h.actions::<PromptAction>(), [PromptAction::Cancelled]);

    let mut h = open();
    h.click(Point::new(480.0, 380.0));
    assert_eq!(
        h.actions::<PromptAction>(),
        [PromptAction::Cancelled],
        "a press outside"
    );

    let mut h = open();
    h.click_on(accesskit::Role::Button, Some("OK"));
    assert_eq!(
        h.actions::<PromptAction>(),
        [PromptAction::Committed("1-2".into())],
        "the text as it stands"
    );
    assert!(h.ui.popups(h.window).is_empty());
}

/// A prompt that asks for it answers Tab and Shift-Tab with the text and the direction, and
/// closes, so a rename can go on to the next row's (lane G: C++ `PresetsBrowserRows`). Without
/// it, Tab answers nothing.
#[test]
fn tab_answers_with_the_direction_when_the_prompt_asks_for_it() {
    for (keys, backwards) in [("Tab", false), ("Shift+Tab", true)] {
        let mut h = Harness::new(Size::new(500.0, 400.0));
        h.add_styled(Owner { tab: true }, fixed(500.0, 400.0));
        h.right_click(Point::new(20.0, 20.0));
        h.type_text("Warm pad");
        h.shortcut(keys);
        assert_eq!(
            h.actions::<PromptAction>(),
            [PromptAction::Tabbed {
                text: "Warm pad".into(),
                backwards
            }],
            "{keys}"
        );
        assert!(h.ui.popups(h.window).is_empty(), "{keys}: closed");
    }
    let mut h = open();
    h.key(zonus_ui::NamedKey::Tab);
    assert!(h.actions::<PromptAction>().is_empty(), "not asked for");
    assert_eq!(h.ui.popups(h.window).len(), 1, "still open");
}
