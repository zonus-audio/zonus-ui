//! Themes: every colour, metric and text style a widget draws with is a named token of the active
//! theme, looked up for the widget's state. A colour written into a widget is a bug (a test scans
//! the sources for one); this file holds the toolkit's own neutral theme, the only place besides
//! an app's theme module where colours are spelled out.
//!
//! **States.** A token may have a value per state, written `token:state`: `field.border:focused`.
//! A lookup tries the widget's active states in priority order (disabled, pressed, checked,
//! selected, focused, hovered) and falls back to the plain token.
//!
//! **Switching** at run time (`Ui::set_theme`) repaints every widget once, and lays out again only
//! when a metric or a text style changed.
//!
//! The toolkit knows no app's token names: it defines the tokens of its own widgets (below) and a
//! neutral theme for its gallery and tests. Zonus's token set and its built-in themes (Dark,
//! Light, High Contrast) live in `zonus-theme`.
//!
//! **Files.** A theme can be read from and written to JSON, over a base theme (`theme_file.rs`).
//!
//! **Contrast** of a theme's token pairs is checked against WCAG minimums (`contrast.rs`).
//!
//! **The OS's appearance** (`Appearance`) is reported by the platform adapter; an app that follows it
//! switches between a dark and a light theme. **The global UI scale** lives in `ui_scale.rs`.

use std::collections::HashMap;

use crate::display::Colour;
use crate::text::TextStyle;

/// The OS's appearance, which an app may follow by switching between a dark and a light theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Appearance {
    Light,
    Dark,
}

/// What a widget is doing, for looking up its tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WidgetState {
    pub hovered: bool,
    pub pressed: bool,
    pub focused: bool,
    pub disabled: bool,
    pub selected: bool,
    pub checked: bool,
}

impl WidgetState {
    /// The suffixes to try, most specific first.
    fn suffixes(self) -> impl Iterator<Item = &'static str> {
        [
            (self.disabled, ":disabled"),
            (self.pressed, ":pressed"),
            (self.checked, ":checked"),
            (self.selected, ":selected"),
            (self.focused, ":focused"),
            (self.hovered, ":hovered"),
        ]
        .into_iter()
        .filter_map(|(on, s)| on.then_some(s))
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Theme {
    pub name: String,
    pub(crate) colours: HashMap<String, Colour>,
    pub(crate) metrics: HashMap<String, f32>,
    pub(crate) text: HashMap<String, TextStyle>,
    /// What each variant changes (`variant`): a floating window a step lighter, say.
    pub(crate) variants: std::collections::BTreeMap<String, Theme>,
}

/// The tokens the toolkit's own widgets read. An app's theme must define them (the neutral theme
/// does), or extend the neutral theme.
pub mod tokens {
    /// What a window is cleared to under its widgets (seen while it resizes).
    pub const WINDOW: &str = "window";
    /// A window without the platform's frame (a floating dock): its corners' radius and the
    /// 1 px edge drawn round it, by the platform adapter.
    pub const FRAMELESS_RADIUS: &str = "window.frameless.radius";
    pub const FRAMELESS_EDGE: &str = "window.frameless.edge";
    /// The variant the app shows floating windows in (`Ui::set_window_variant`), by convention.
    pub const FLOATING: &str = "floating";
    /// A container's background, when it is given one by name.
    pub const PANEL: &str = "panel";
    pub const TEXT_BODY: &str = "text.body";
    pub const FIELD_BACKGROUND: &str = "field.background";
    pub const FIELD_BORDER: &str = "field.border";
    pub const FIELD_SELECTION: &str = "field.selection";
    pub const FIELD_CARET: &str = "field.caret";
    pub const FIELD_TEXT: &str = "field.text";
    pub const FIELD_CAPTION: &str = "field.caption";
    pub const FIELD_RADIUS: &str = "field.radius";
    pub const FIELD_PADDING: &str = "field.padding";
    pub const NUMBER_BACKGROUND: &str = "number.background";
    pub const NUMBER_BORDER: &str = "number.border";
    pub const NUMBER_TEXT: &str = "number.text";
    pub const FOCUS_RING: &str = "focus.ring";
    pub const FOCUS_RING_WIDTH: &str = "focus.ring.width";
    pub const SCROLL_TRACK: &str = "scroll.track";
    pub const SCROLL_THUMB: &str = "scroll.thumb";
    /// The marks on a zoomable thumb's ends.
    pub const SCROLL_GRIP: &str = "scroll.grip";
    /// A scroll bar's thickness.
    pub const SCROLL_SIZE: &str = "scroll.size";
    /// How far one mouse-wheel notch scrolls.
    pub const SCROLL_LINE: &str = "scroll.line";
    pub const TOOLTIP_BACKGROUND: &str = "tooltip.background";
    pub const TOOLTIP_BORDER: &str = "tooltip.border";
    pub const TOOLTIP_TEXT: &str = "tooltip.text";
    pub const TOOLTIP_RADIUS: &str = "tooltip.radius";
    pub const TOOLTIP_PADDING: &str = "tooltip.padding";
    /// How long the pointer rests before a tooltip shows, in seconds.
    pub const TOOLTIP_DELAY: &str = "tooltip.delay";
    pub const MENU_BACKGROUND: &str = "menu.background";
    pub const MENU_BORDER: &str = "menu.border";
    pub const MENU_SHADOW: &str = "menu.shadow";
    /// The highlighted item's background.
    pub const MENU_HIGHLIGHT: &str = "menu.highlight";
    /// A menu bar's title under the pointer while no menu is open (an open one is `menu.highlight`).
    pub const MENU_BAR_HOVER: &str = "menu.bar.hover";
    /// An item's label; `menu.text:selected` when highlighted, `menu.text:disabled`.
    pub const MENU_TEXT: &str = "menu.text";
    pub const MENU_SHORTCUT: &str = "menu.shortcut";
    /// The edge of a colour swatch in a menu row (`MenuCommand::swatch`).
    pub const MENU_SWATCH_EDGE: &str = "menu.swatch.edge";
    pub const MENU_SEPARATOR_LINE: &str = "menu.separator.line";
    /// An item's height.
    pub const MENU_ROW: &str = "menu.row";
    /// A separator's height.
    pub const MENU_SEPARATOR: &str = "menu.separator";
    pub const MENU_RADIUS: &str = "menu.radius";
    pub const MENU_PADDING: &str = "menu.padding";
    pub const DOCK_DIVIDER: &str = "dock.divider";
    pub const DOCK_HEADER: &str = "dock.header";
    /// A tab; `dock.tab:selected` for the active one.
    pub const DOCK_TAB: &str = "dock.tab";
    pub const DOCK_TAB_TEXT: &str = "dock.tab.text";
    pub const DOCK_BUTTON: &str = "dock.button";
    pub const DOCK_BUTTON_TEXT: &str = "dock.button.text";
    /// A floating dock's pin while its window is pinned on top (unpinned it is the button text's).
    pub const DOCK_PIN: &str = "dock.pin";
    /// A bar's grip dots; `dock.grip:hovered` under the pointer.
    pub const DOCK_GRIP: &str = "dock.grip";
    /// The area a dragged tab would take.
    pub const DOCK_OVERLAY: &str = "dock.overlay";
    pub const DOCK_OVERLAY_EDGE: &str = "dock.overlay.edge";
    /// A push button's face, a gradient from top to bottom.
    pub const BUTTON_TOP: &str = "button.top";
    pub const BUTTON_BOTTOM: &str = "button.bottom";
    pub const BUTTON_EDGE: &str = "button.edge";
    pub const BUTTON_TEXT: &str = "button.text";
    /// The tint of a button's icon.
    pub const BUTTON_ICON: &str = "button.icon";
    pub const BUTTON_SHADOW: &str = "button.shadow";
    pub const BUTTON_RADIUS: &str = "button.radius";
    /// A flat button's face (`Button::flat`, a toolbar's): `:hovered` and `:pressed`; none at rest.
    pub const BUTTON_FLAT: &str = "button.flat";
    /// A latching button's face while it is on (`Button::latching`), unless the button names a
    /// token of its own (`Button::on_token`).
    pub const BUTTON_LATCHED: &str = "button.latched";
    /// A message dialog's scrim over its window, and its mark's colour by level.
    pub const DIALOG_SCRIM: &str = "dialog.scrim";
    pub const DIALOG_INFO: &str = "dialog.info";
    pub const DIALOG_WARNING: &str = "dialog.warning";
    pub const DIALOG_ERROR: &str = "dialog.error";
    /// A compact button's text size (`Button::compact`): its label is `button.text` at this size,
    /// so it keeps each theme's colours.
    pub const BUTTON_COMPACT_SIZE: &str = "button.compact.size";
    /// A toggle's, checkbox's or radio option's label.
    pub const CONTROL_TEXT: &str = "control.text";
    /// The muted line under a radio option's label (lane G's Export Audio: "12.3 s").
    pub const CONTROL_DETAIL: &str = "control.detail";
    /// A switch's track; `:checked` when on.
    pub const TOGGLE_TRACK: &str = "toggle.track";
    pub const TOGGLE_THUMB: &str = "toggle.thumb";
    /// A checkbox's or radio option's box; `:checked` when on.
    pub const CHECK_BOX: &str = "check.box";
    pub const CHECK_BORDER: &str = "check.border";
    /// The check mark, a text style.
    pub const CHECK_MARK: &str = "check.mark";
    pub const RADIO_DOT: &str = "radio.dot";
    pub const SLIDER_GROOVE: &str = "slider.groove";
    /// The groove from the minimum to the value.
    pub const SLIDER_FILL: &str = "slider.fill";
    pub const SLIDER_THUMB: &str = "slider.thumb";
    pub const SLIDER_THUMB_EDGE: &str = "slider.thumb.edge";
    /// A scale's marks beside the groove (`Slider::with_scale`, `SliderLook`).
    pub const SLIDER_SCALE: &str = "slider.scale";
    /// The default's mark while the value is off it (on it, the mark is `slider.fill`).
    pub const SLIDER_DETENT_OFF: &str = "slider.detent.off";
    /// A knob's ticks between the arc's origin and the value.
    /// The large knob (a device editor's, `Knob::new`), after the person's reference of
    /// 2026-10-30: its value in a well above, the travel as a ring (unlit, lit), the gap between
    /// ring and cap, the cap lit from the upper left to its shade, the needle, and the detent dot
    /// on the default while the knob is off it (on it, the dot is the lit ring's colour).
    pub const KNOB_WELL: &str = "knob.well";
    pub const KNOB_RING: &str = "knob.ring";
    pub const KNOB_RING_LIT: &str = "knob.ring.lit";
    pub const KNOB_GAP: &str = "knob.gap";
    pub const KNOB_CAP: &str = "knob.cap";
    pub const KNOB_CAP_SHADE: &str = "knob.cap.shade";
    pub const KNOB_NEEDLE: &str = "knob.needle";
    pub const KNOB_DETENT_OFF: &str = "knob.detent.off";
    /// A console fader (`paint_fader`): its groove and the groove's edge, the groove lit to the
    /// value and the default's mark on it (the knob's lit ring), the scale's marks, the default's
    /// mark off the value, the cap and its edge (and grip lines), and the cap's index line (and a
    /// second value's mark).
    pub const FADER_GROOVE: &str = "fader.groove";
    pub const FADER_GROOVE_EDGE: &str = "fader.groove.edge";
    pub const FADER_FILL: &str = "fader.fill";
    pub const FADER_TICK: &str = "fader.tick";
    pub const FADER_DETENT_OFF: &str = "fader.detent.off";
    pub const FADER_CAP: &str = "fader.cap";
    pub const FADER_CAP_EDGE: &str = "fader.cap.edge";
    pub const FADER_INDEX: &str = "fader.index";
    pub const METER_BACKGROUND: &str = "meter.background";
    /// The level's gradient, from the floor up.
    pub const METER_LOW: &str = "meter.low";
    pub const METER_HIGH: &str = "meter.high";
    pub const METER_HOLD: &str = "meter.hold";
    pub const METER_CLIP: &str = "meter.clip";
    /// A list's, tree's or table's row text; `:selected` on a chosen row.
    pub const ROW_TEXT: &str = "row.text";
    pub const ROW_SELECTED: &str = "row.selected";
    /// Every other row's stripe.
    pub const ROW_ALT: &str = "row.alt";
    pub const TABLE_HEADER: &str = "table.header";
    pub const TABLE_HEADER_TEXT: &str = "table.header.text";
    pub const TABLE_RULE: &str = "table.rule";
    pub const TAB: &str = "tab";
    pub const TAB_TEXT: &str = "tab.text";
    pub const TAB_STRIP: &str = "tab.strip";
    pub const PROGRESS_TRACK: &str = "progress.track";
    pub const PROGRESS_FILL: &str = "progress.fill";
    /// The edge of a colour swatch.
    pub const SWATCH_EDGE: &str = "swatch.edge";
    /// The colour picker's marks on its square and strip.
    pub const PICKER_MARK: &str = "picker.mark";
}

impl Theme {
    /// What a missing colour token draws: loud on purpose, so it is seen, not hidden.
    pub const MISSING: Colour = Colour::rgb(0xff00ff);

    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// The toolkit's neutral dark theme: what its gallery and tests draw with.
    pub fn neutral() -> Self {
        use tokens::*;
        let text = Colour::rgb(0xd8dbe0);
        let body = TextStyle {
            size: 13.0,
            weight: 400.0,
            colour: text,
            line_height: 1.25,
            tabular_figures: false,
        };
        Self::new("neutral")
            .with_colour(WINDOW, Colour::rgb(0x1b1d21))
            .with_colour(FRAMELESS_EDGE, Colour::rgb(0x4a4d57))
            .with_metric(FRAMELESS_RADIUS, 10.0)
            .with_colour(PANEL, Colour::rgb(0x24272c))
            .with_text(TEXT_BODY, body.clone())
            .with_colour(FIELD_BACKGROUND, Colour::rgb(0x15171a))
            .with_colour(FIELD_BORDER, Colour::rgb(0x3a3f46))
            .with_colour("field.border:focused", Colour::rgb(0x2f87d8))
            .with_colour(FIELD_SELECTION, Colour::rgba(0x2f87_d880))
            .with_colour(FIELD_CARET, Colour::rgb(0xffffff))
            .with_text(FIELD_TEXT, body.clone())
            .with_text(
                FIELD_CAPTION,
                TextStyle {
                    colour: text.with_alpha(0x90),
                    ..body.clone()
                },
            )
            .with_metric(FIELD_RADIUS, 3.0)
            .with_metric(FIELD_PADDING, 4.0)
            .with_colour(NUMBER_BACKGROUND, Colour::rgb(0x1f2226))
            .with_colour(NUMBER_BORDER, Colour::rgb(0x3a3f46))
            .with_colour("number.border:hovered", Colour::rgb(0x5f6670))
            .with_text(
                NUMBER_TEXT,
                TextStyle {
                    size: 12.0,
                    ..body.clone()
                },
            )
            // A disabled number (a greyed knob's read-out) as `control.text:disabled` dims it.
            .with_text(
                "number.text:disabled",
                TextStyle {
                    size: 12.0,
                    colour: text.with_alpha(0x78),
                    ..body
                },
            )
            .with_colour(FOCUS_RING, Colour::rgb(0x2f87d8))
            .with_metric(FOCUS_RING_WIDTH, 2.0)
            .with_colour(SCROLL_TRACK, Colour::rgb(0x1b1d21))
            .with_colour(SCROLL_THUMB, Colour::rgb(0x737a84))
            .with_colour("scroll.thumb:hovered", Colour::rgb(0x8a9099))
            .with_colour("scroll.thumb:pressed", Colour::rgb(0xa0a6ae))
            .with_colour(SCROLL_GRIP, Colour::rgb(0xc8ccd2))
            .with_colour("scroll.grip:hovered", Colour::rgb(0xd8dbe0))
            .with_metric(SCROLL_SIZE, 12.0)
            .with_metric(SCROLL_LINE, 40.0)
            .with_colour(TOOLTIP_BACKGROUND, Colour::rgb(0x31353b))
            .with_colour(TOOLTIP_BORDER, Colour::rgb(0x4a5059))
            .with_text(
                TOOLTIP_TEXT,
                TextStyle {
                    size: 12.0,
                    ..body.clone()
                },
            )
            .with_metric(TOOLTIP_RADIUS, 4.0)
            .with_metric(TOOLTIP_PADDING, 4.0)
            .with_metric(TOOLTIP_DELAY, 0.6)
            .with_colour(MENU_BACKGROUND, Colour::rgb(0x2b2f34))
            .with_colour(MENU_BORDER, Colour::rgb(0x454b53))
            .with_colour(MENU_SHADOW, Colour::rgba(0x0000_0080))
            .with_colour(MENU_HIGHLIGHT, Colour::rgb(0x2f6fb0))
            .with_colour(MENU_BAR_HOVER, Colour::rgba(0xffff_ff18))
            .with_text(MENU_TEXT, body.clone())
            .with_text(
                "menu.text:selected",
                TextStyle {
                    colour: Colour::rgb(0xffffff),
                    ..body.clone()
                },
            )
            .with_text(
                "menu.text:disabled",
                TextStyle {
                    colour: text.with_alpha(0x78),
                    ..body.clone()
                },
            )
            .with_text(
                MENU_SHORTCUT,
                TextStyle {
                    colour: text.with_alpha(0xa8),
                    ..body.clone()
                },
            )
            .with_text(
                "menu.shortcut:selected",
                TextStyle {
                    colour: Colour::rgb(0xffffff),
                    ..body.clone()
                },
            )
            .with_colour(MENU_SEPARATOR_LINE, Colour::rgb(0x454b53))
            .with_colour(MENU_SWATCH_EDGE, Colour::rgba(0x0000_004d))
            .with_metric(MENU_ROW, 24.0)
            .with_metric(MENU_SEPARATOR, 9.0)
            .with_metric(MENU_RADIUS, 6.0)
            .with_metric(MENU_PADDING, 4.0)
            .with_colour(DOCK_DIVIDER, Colour::rgb(0x15171a))
            .with_colour(DOCK_GRIP, Colour::rgb(0x5d636c))
            .with_colour("dock.grip:hovered", Colour::rgb(0xb4bac3))
            .with_colour(DOCK_HEADER, Colour::rgb(0x1f2226))
            .with_colour(DOCK_TAB, Colour::rgb(0x1f2226))
            .with_colour("dock.tab:hovered", Colour::rgb(0x2b2f34))
            .with_colour("dock.tab:selected", Colour::rgb(0x31353b))
            .with_text(
                DOCK_TAB_TEXT,
                TextStyle {
                    colour: text.with_alpha(0xa0),
                    ..body.clone()
                },
            )
            .with_text("dock.tab.text:selected", body.clone())
            .with_colour(DOCK_BUTTON, Colour::TRANSPARENT)
            .with_colour("dock.button:hovered", Colour::rgb(0x3a3f46))
            .with_colour("dock.button:pressed", Colour::rgb(0x4a5059))
            .with_text(DOCK_BUTTON_TEXT, body.clone())
            .with_colour(DOCK_PIN, Colour::rgb(0x2f87d8))
            .with_colour(DOCK_OVERLAY, Colour::rgba(0x2f87_d840))
            .with_colour(DOCK_OVERLAY_EDGE, Colour::rgb(0x2f87d8))
            .with_colour(BUTTON_TOP, Colour::rgb(0x4a5059))
            .with_colour(BUTTON_BOTTOM, Colour::rgb(0x3b4047))
            .with_colour("button.top:hovered", Colour::rgb(0x58606a))
            .with_colour("button.bottom:hovered", Colour::rgb(0x464c54))
            .with_colour("button.top:pressed", Colour::rgb(0x2563a8))
            .with_colour("button.bottom:pressed", Colour::rgb(0x2a6fbc))
            .with_colour("button.top:disabled", Colour::rgb(0x2f3338))
            .with_colour("button.bottom:disabled", Colour::rgb(0x2b2e33))
            .with_colour(BUTTON_EDGE, Colour::rgb(0x5f6670))
            .with_colour("button.edge:disabled", Colour::rgb(0x3a3f46))
            .with_text(
                BUTTON_TEXT,
                TextStyle {
                    weight: 500.0,
                    ..body.clone()
                },
            )
            .with_text(
                "button.text:pressed",
                TextStyle {
                    weight: 500.0,
                    colour: Colour::rgb(0xffffff),
                    ..body.clone()
                },
            )
            .with_text(
                "button.text:disabled",
                TextStyle {
                    weight: 500.0,
                    colour: text.with_alpha(0x78),
                    ..body.clone()
                },
            )
            .with_colour(BUTTON_ICON, text)
            .with_colour("button.icon:pressed", Colour::rgb(0xffffff))
            .with_colour("button.icon:disabled", text.with_alpha(0x78))
            .with_colour(BUTTON_SHADOW, Colour::rgba(0x0000_0099))
            .with_colour("button.shadow:disabled", Colour::TRANSPARENT)
            .with_metric(BUTTON_RADIUS, 6.0)
            .with_colour(BUTTON_FLAT, Colour::TRANSPARENT)
            .with_colour("button.flat:hovered", Colour::rgba(0xffff_ff18))
            .with_colour("button.flat:pressed", Colour::rgba(0xffff_ff30))
            .with_colour("button.flat:disabled", Colour::TRANSPARENT)
            .with_colour(BUTTON_LATCHED, Colour::rgb(0x2f87d8))
            .with_colour(DIALOG_SCRIM, Colour::rgba(0x0000_0080))
            .with_colour(DIALOG_INFO, Colour::rgb(0x2f87d8))
            .with_colour(DIALOG_WARNING, Colour::rgb(0xe0a030))
            .with_colour(DIALOG_ERROR, Colour::rgb(0xd9534f))
            .with_metric(BUTTON_COMPACT_SIZE, 11.0)
            .with_text(CONTROL_TEXT, body.clone())
            .with_text(
                "control.text:disabled",
                TextStyle {
                    colour: text.with_alpha(0x78),
                    ..body.clone()
                },
            )
            .with_text(
                CONTROL_DETAIL,
                TextStyle {
                    size: 11.0,
                    colour: text.with_alpha(0x90),
                    ..body.clone()
                },
            )
            .with_text(
                "control.detail:disabled",
                TextStyle {
                    size: 11.0,
                    colour: text.with_alpha(0x50),
                    ..body.clone()
                },
            )
            .with_colour(TOGGLE_TRACK, Colour::rgb(0x3a3f46))
            .with_colour("toggle.track:hovered", Colour::rgb(0x4a5059))
            .with_colour("toggle.track:checked", Colour::rgb(0x2f87d8))
            .with_colour("toggle.track:disabled", Colour::rgb(0x2b2e33))
            .with_colour(TOGGLE_THUMB, Colour::rgb(0xe6e8eb))
            .with_colour("toggle.thumb:disabled", Colour::rgb(0x6a7079))
            .with_colour(CHECK_BOX, Colour::rgb(0x15171a))
            .with_colour("check.box:checked", Colour::rgb(0x2f87d8))
            .with_colour("check.box:disabled", Colour::rgb(0x1f2226))
            .with_colour(CHECK_BORDER, Colour::rgb(0x737a84))
            .with_colour("check.border:hovered", Colour::rgb(0x8a9099))
            .with_colour("check.border:checked", Colour::rgb(0x2f87d8))
            .with_colour("check.border:disabled", Colour::rgb(0x3a3f46))
            .with_text(
                CHECK_MARK,
                TextStyle {
                    size: 12.0,
                    weight: 700.0,
                    colour: Colour::rgb(0xffffff),
                    ..body.clone()
                },
            )
            .with_colour(RADIO_DOT, Colour::rgb(0xffffff))
            .with_colour(SLIDER_GROOVE, Colour::rgb(0x15171a))
            .with_colour(SLIDER_FILL, Colour::rgb(0x2ea8f5))
            .with_colour(SLIDER_THUMB, Colour::rgb(0xc8ccd2))
            .with_colour("slider.thumb:hovered", Colour::rgb(0xdfe2e6))
            .with_colour("slider.thumb:pressed", Colour::rgb(0xffffff))
            .with_colour(SLIDER_THUMB_EDGE, Colour::rgb(0x8a9099))
            .with_colour("slider.fill:disabled", Colour::rgb(0x4a5059))
            .with_colour("slider.thumb:disabled", Colour::rgb(0x6a7079))
            .with_colour("slider.thumb.edge:disabled", Colour::rgb(0x3a3f46))
            .with_colour(SLIDER_SCALE, Colour::rgb(0x45484f))
            .with_colour(SLIDER_DETENT_OFF, Colour::rgb(0x5a5d65))
            .with_colour(KNOB_WELL, Colour::rgb(0x0b0b0d))
            .with_colour(KNOB_RING, Colour::rgb(0x17181b))
            .with_colour(KNOB_RING_LIT, Colour::rgb(0x2ea8f5))
            .with_colour("knob.ring.lit:disabled", Colour::rgb(0x4a5059))
            .with_colour(KNOB_GAP, Colour::rgb(0x141518))
            .with_colour(KNOB_CAP, Colour::rgb(0x4a4d54))
            .with_colour("knob.cap:hovered", Colour::rgb(0x55585f))
            .with_colour("knob.cap:pressed", Colour::rgb(0x5a5d65))
            .with_colour(KNOB_CAP_SHADE, Colour::rgb(0x26282c))
            .with_colour(KNOB_NEEDLE, Colour::rgb(0xffffff))
            .with_colour(KNOB_DETENT_OFF, Colour::rgb(0x5a5d65))
            .with_colour(FADER_GROOVE, Colour::rgb(0x121316))
            .with_colour(FADER_GROOVE_EDGE, Colour::rgb(0x3c3e46))
            .with_colour(FADER_FILL, Colour::rgb(0x2ea8f5))
            .with_colour("fader.fill:disabled", Colour::rgb(0x4a5059))
            .with_colour(FADER_TICK, Colour::rgb(0x6e7078))
            .with_colour(FADER_DETENT_OFF, Colour::rgb(0x5a5d65))
            .with_colour(FADER_CAP, Colour::rgb(0x3c3e46))
            .with_colour(FADER_CAP_EDGE, Colour::rgb(0x121316))
            .with_colour(FADER_INDEX, Colour::rgb(0x2ea8f5))
            .with_colour("fader.index:disabled", Colour::rgb(0x4a5059))
            .with_colour(METER_BACKGROUND, Colour::rgb(0x15171a))
            .with_colour(METER_LOW, Colour::rgb(0x4cc46a))
            .with_colour(METER_HIGH, Colour::rgb(0xe0b03a))
            .with_colour(METER_HOLD, Colour::rgb(0xe6e8eb))
            .with_colour(METER_CLIP, Colour::rgb(0xe05a5a))
            .with_text(ROW_TEXT, body.clone())
            // A table's cell that is not edited (`Table::editable`).
            .with_text(
                "row.text:disabled",
                TextStyle {
                    colour: text.with_alpha(0x78),
                    ..body.clone()
                },
            )
            .with_text(
                "row.text:selected",
                TextStyle {
                    colour: Colour::rgb(0xffffff),
                    ..body.clone()
                },
            )
            .with_colour(ROW_SELECTED, Colour::rgb(0x2f6fb0))
            .with_colour(ROW_ALT, Colour::rgba(0xffff_ff08))
            .with_colour(TABLE_HEADER, Colour::rgb(0x2b2f34))
            .with_colour("table.header:hovered", Colour::rgb(0x31353b))
            .with_text(
                TABLE_HEADER_TEXT,
                TextStyle {
                    weight: 600.0,
                    ..body.clone()
                },
            )
            .with_colour(TABLE_RULE, Colour::rgb(0x3a3f46))
            .with_colour(TAB, Colour::TRANSPARENT)
            .with_colour("tab:hovered", Colour::rgb(0x2b2f34))
            .with_colour("tab:selected", Colour::rgb(0x31353b))
            .with_text(
                TAB_TEXT,
                TextStyle {
                    colour: text.with_alpha(0xa0),
                    ..body.clone()
                },
            )
            .with_text("tab.text:selected", body.clone())
            .with_colour(TAB_STRIP, Colour::rgb(0x1f2226))
            .with_colour(PROGRESS_TRACK, Colour::rgb(0x15171a))
            .with_colour(PROGRESS_FILL, Colour::rgb(0x2f87d8))
            .with_colour(SWATCH_EDGE, Colour::rgba(0xffff_ff40))
            .with_colour("swatch.edge:hovered", Colour::rgba(0xffff_ffa0))
            .with_colour(PICKER_MARK, Colour::rgb(0xffffff))
            // A floating window a step lighter than the main one (lane G's mockup, about 35 %).
            .with_variant(FLOATING, |v| {
                v.with_colour(WINDOW, Colour::rgb(0x24272c))
                    .with_colour(PANEL, Colour::rgb(0x31353b))
                    .with_colour(DOCK_HEADER, Colour::rgb(0x2a2e33))
                    .with_colour(DOCK_TAB, Colour::rgb(0x2a2e33))
                    // The active tab still a step above the panel, as in the main window.
                    .with_colour("dock.tab:hovered", Colour::rgb(0x363a41))
                    .with_colour("dock.tab:selected", Colour::rgb(0x3d424a))
                    // Edges still 3:1 on the lighter panel (lane I's check found 2.85:1).
                    .with_colour(CHECK_BORDER, Colour::rgb(0x80868f))
                    .with_colour("check.border:hovered", Colour::rgb(0x959ba4))
                    .with_colour(DOCK_DIVIDER, Colour::rgb(0x1c1f23))
                    .with_colour(TAB_STRIP, Colour::rgb(0x2a2e33))
            })
    }

    /// The theme as the variant `name` has it: the tokens the variant names, the rest the
    /// theme's. An unknown variant is the theme. The result has no variants of its own.
    pub fn variant(&self, name: &str) -> Theme {
        let mut t = self.clone();
        t.variants.clear();
        if let Some(v) = self.variants.get(name) {
            t.colours
                .extend(v.colours.iter().map(|(k, c)| (k.clone(), *c)));
            t.metrics
                .extend(v.metrics.iter().map(|(k, m)| (k.clone(), *m)));
            t.text
                .extend(v.text.iter().map(|(k, s)| (k.clone(), s.clone())));
        }
        t
    }

    /// The variant `name`, changed by `f` (given what it has so far: `with_colour` and the like
    /// on it name what the variant changes).
    pub fn with_variant(mut self, name: &str, f: impl FnOnce(Theme) -> Theme) -> Self {
        let v = self.variants.remove(name).unwrap_or_default();
        self.variants.insert(name.to_owned(), f(v));
        self
    }

    /// The variants' names, in order.
    pub fn variant_names(&self) -> impl Iterator<Item = &str> {
        self.variants.keys().map(String::as_str)
    }

    pub fn with_colour(mut self, token: &str, colour: Colour) -> Self {
        self.colours.insert(token.to_owned(), colour);
        self
    }

    pub fn with_metric(mut self, token: &str, value: f32) -> Self {
        self.metrics.insert(token.to_owned(), value);
        self
    }

    pub fn with_text(mut self, token: &str, style: TextStyle) -> Self {
        self.text.insert(token.to_owned(), style);
        self
    }

    fn lookup<'a, T>(
        map: &'a HashMap<String, T>,
        token: &str,
        state: WidgetState,
    ) -> Option<&'a T> {
        state
            .suffixes()
            .find_map(|s| map.get(&format!("{token}{s}")))
            .or_else(|| map.get(token))
    }

    pub(crate) fn find_colour(&self, token: &str, state: WidgetState) -> Option<Colour> {
        Self::lookup(&self.colours, token, state).copied()
    }

    pub(crate) fn find_text(&self, token: &str, state: WidgetState) -> Option<&TextStyle> {
        Self::lookup(&self.text, token, state)
    }

    /// The window's clear colour, 0xRRGGBB.
    pub fn window_background(&self) -> u32 {
        self.colour(tokens::WINDOW, WidgetState::default()).0 >> 8
    }

    pub fn colour(&self, token: &str, state: WidgetState) -> Colour {
        Self::lookup(&self.colours, token, state)
            .copied()
            .unwrap_or(Self::MISSING)
    }

    /// A metric in logical pixels (or seconds, for a duration); zero when missing.
    pub fn metric(&self, token: &str, state: WidgetState) -> f32 {
        Self::lookup(&self.metrics, token, state)
            .copied()
            .unwrap_or(0.0)
    }

    /// A text style; the default style in the missing colour when missing.
    pub fn text(&self, token: &str, state: WidgetState) -> TextStyle {
        Self::lookup(&self.text, token, state)
            .cloned()
            .unwrap_or(TextStyle {
                colour: Self::MISSING,
                ..TextStyle::default()
            })
    }

    /// Whether switching from `other` to this theme changes anything a layout depends on.
    pub(crate) fn changes_metrics_of(&self, other: &Theme) -> bool {
        self.metrics != other.metrics
            || self
                .text
                .iter()
                .any(|(k, v)| other.text.get(k).is_none_or(|o| !same_metrics(o, v)))
            || other.text.keys().any(|k| !self.text.contains_key(k))
    }
}

/// Two text styles that differ at most in colour lay out the same.
fn same_metrics(a: &TextStyle, b: &TextStyle) -> bool {
    a.size == b.size && a.weight == b.weight && a.line_height == b.line_height
}
