//! The colour picker on its own (`ColourPopup`), opened by an app from anywhere: "Colour >
//! Custom..." on a clip's menu, as the C++ app's `launchColourCallout`. It previews live
//! (`ColourAction::Changed`), commits once when it closes (`Committed`), and Escape takes the
//! colour back and commits nothing, as a swatch's picker does (the swatch opens this same popup).

use zonus_ui::{
    Colour, ColourAction, ColourPopup, Container, NamedKey, Placement, Point, Rect, Size, WidgetId,
    accesskit,
};
use zonus_ui_testkit::{Harness, fixed};

const CLIP: Colour = Colour::rgb(0x884422);
const PALETTE: [Colour; 2] = [Colour::rgb(0x5b8def), Colour::rgb(0x43c59e)];

/// A window with a widget standing for the clip's lane, the picker opened from it as a menu
/// item's answer would open it: by the app, outside any event.
fn opened() -> (Harness, WidgetId, WidgetId) {
    let mut h = Harness::new(Size::new(500.0, 400.0));
    let lane = h.add_styled(Container::new(), fixed(500.0, 100.0));
    let clip = Rect::new(40.0, 20.0, 120.0, 40.0);
    let popup =
        h.ui.open_popup(
            lane,
            ColourPopup::new(CLIP).with_palette(&PALETTE),
            clip,
            Placement::Below,
        )
        .expect("the lane is alive");
    h.frame();
    (h, lane, popup)
}

#[test]
fn opened_by_the_app_it_previews_live_and_commits_once_on_close() {
    let (mut h, _, popup) = opened();
    assert!(h.ui.popups(h.window).contains(&popup));
    h.click_on(accesskit::Role::Button, Some("#43C59E"));
    assert_eq!(
        h.actions::<ColourAction>(),
        [ColourAction::Changed(PALETTE[1])]
    );
    // A press outside closes it: the colour is kept.
    h.click(Point::new(480.0, 380.0));
    assert!(h.ui.popups(h.window).is_empty());
    assert_eq!(
        h.actions::<ColourAction>(),
        [ColourAction::Committed(PALETTE[1])]
    );
}

#[test]
fn escape_takes_it_back_and_a_close_with_no_change_commits_nothing() {
    let (mut h, _, _) = opened();
    h.click_on(accesskit::Role::Button, Some("#5B8DEF"));
    assert_eq!(
        h.actions::<ColourAction>(),
        [ColourAction::Changed(PALETTE[0])]
    );
    h.key(NamedKey::Escape);
    assert!(h.ui.popups(h.window).is_empty());
    assert_eq!(
        h.actions::<ColourAction>(),
        [ColourAction::Changed(CLIP)],
        "back to the clip's colour, nothing committed"
    );
    let (mut h, _, _) = opened();
    h.click(Point::new(480.0, 380.0));
    assert!(
        h.actions::<ColourAction>().is_empty(),
        "unchanged: no commit"
    );
}
