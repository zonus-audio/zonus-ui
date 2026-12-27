//! The progress bar and the colour swatch. A progress bar shows how far, or that something runs
//! when nobody knows how far (animated only then). A swatch opens a picker below it: dragging in
//! the square or the hue strip, a palette swatch or a typed hex value preview the colour live;
//! closing the picker commits it once; Escape takes it back and commits nothing.

use std::time::Duration;

use zonus_ui::{
    Colour, ColourAction, ColourSwatch, NamedKey, Point, Progress, Size, WidgetId, accesskit,
};
use zonus_ui_testkit::{Harness, fixed};

fn fx(widget: impl zonus_ui::Widget, w: f32, h: f32) -> (Harness, WidgetId) {
    Harness::single(widget, Size::new(400.0, 400.0), fixed(w, h))
}

#[test]
fn a_progress_bar_shows_how_far_and_animates_only_when_nobody_knows() {
    let (mut h, id) = fx(Progress::new(Some(0.25)), 200.0, 8.0);
    let n = h.access().of(id).unwrap().node;
    assert_eq!(n.role(), accesskit::Role::ProgressIndicator);
    assert_eq!(n.numeric_value(), Some(0.25));
    assert!(
        !h.ui.needs_frame(h.window),
        "a known progress does not animate"
    );
    h.ui.with_widget::<Progress, _>(id, |p, ctx| p.set_progress(ctx, None));
    h.advance(Duration::from_millis(16));
    assert!(h.ui.needs_frame(h.window), "an unknown one moves");
    assert_eq!(h.access().of(id).unwrap().node.numeric_value(), None);
    h.ui.with_widget::<Progress, _>(id, |p, ctx| p.set_progress(ctx, Some(1.0)));
    h.advance(Duration::from_millis(16));
    h.advance(Duration::from_millis(16));
    assert!(!h.ui.needs_frame(h.window), "and stops once known");
}

const RED: Colour = Colour::rgb(0xff0000);
const PALETTE: [Colour; 3] = [
    Colour::rgb(0x5b8def),
    Colour::rgb(0x43c59e),
    Colour::rgb(0xe6b800),
];

fn swatch() -> (Harness, WidgetId) {
    fx(ColourSwatch::new(RED).with_palette(&PALETTE), 28.0, 28.0)
}

fn open(h: &mut Harness) -> WidgetId {
    h.click(Point::new(14.0, 14.0));
    *h.ui.popups(h.window).last().expect("the picker opened")
}

/// The picker's parts by their AccessKit role and label.
fn part(h: &mut Harness, role: accesskit::Role, label: Option<&str>) -> zonus_ui::Rect {
    h.access().get(role, label).bounds.unwrap()
}

#[test]
fn picking_previews_live_and_closing_commits_once() {
    let (mut h, id) = swatch();
    open(&mut h);
    assert_eq!(
        h.access().of(id).unwrap().node.role(),
        accesskit::Role::ColorWell
    );
    // The square: saturation left to right, value bottom to top. Its top right is the hue itself;
    // its bottom is black.
    let sq = part(
        &mut h,
        accesskit::Role::Slider,
        Some("Saturation and brightness"),
    );
    h.drag(
        Point::new(sq.x + 2.0, sq.y + 2.0),
        Point::new(sq.right() - 1.0, sq.bottom() - 1.0),
        1,
    );
    let live = h.actions::<ColourAction>();
    assert!(
        !live.is_empty() && live.iter().all(|a| matches!(a, ColourAction::Changed(_))),
        "live only: {live:?}"
    );
    let ColourAction::Changed(last) = *live.last().unwrap() else {
        unreachable!()
    };
    assert!(
        last.r() < 8 && last.g() < 8 && last.b() < 8,
        "the bottom is black: {last:?}"
    );
    // A palette swatch, then a press outside closes the picker: one commit, of the last colour.
    h.click_on(accesskit::Role::Button, Some("#5B8DEF"));
    assert_eq!(
        h.actions::<ColourAction>(),
        [ColourAction::Changed(PALETTE[0])]
    );
    h.click(Point::new(390.0, 390.0));
    assert!(h.ui.popups(h.window).is_empty());
    assert_eq!(
        h.actions::<ColourAction>(),
        [ColourAction::Committed(PALETTE[0])]
    );
    assert_eq!(
        h.ui.widget::<ColourSwatch>(id).unwrap().colour(),
        PALETTE[0]
    );
}

#[test]
fn escape_takes_the_colour_back_and_commits_nothing() {
    let (mut h, id) = swatch();
    open(&mut h);
    let hue = part(&mut h, accesskit::Role::Slider, Some("Hue"));
    h.click(Point::new(hue.x + hue.w / 3.0, hue.y + hue.h / 2.0));
    assert!(!h.actions::<ColourAction>().is_empty());
    h.key(NamedKey::Escape);
    assert!(h.ui.popups(h.window).is_empty());
    assert_eq!(
        h.actions::<ColourAction>(),
        [ColourAction::Changed(RED)],
        "the preview goes back; no commit"
    );
    assert_eq!(h.ui.widget::<ColourSwatch>(id).unwrap().colour(), RED);
}

#[test]
fn a_typed_hex_value_sets_the_colour() {
    let (mut h, _) = swatch();
    open(&mut h);
    let field = part(&mut h, accesskit::Role::TextInput, None);
    h.click(Point::new(field.x + 4.0, field.y + field.h / 2.0));
    h.type_text("#00ff80");
    h.key(NamedKey::Enter);
    assert_eq!(
        h.actions::<ColourAction>(),
        [ColourAction::Changed(Colour::rgb(0x00ff80))]
    );
}
