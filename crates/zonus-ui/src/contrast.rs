//! Contrast checks: a theme's token pairs against WCAG 2 contrast ratios.
//!
//! A pair is an ink (a colour token, or a text style token's colour) over layers of colour tokens,
//! bottom first, all looked up in one widget state. Translucent layers and inks are composited in
//! order, over black when the bottom layer is itself translucent, so a selection or a stripe is
//! judged as it is seen. The minimums are WCAG's: 4.5:1 for text (`ContrastPair::text`), 3:1 for
//! the parts of a control and for disabled text (`ContrastPair::ui`), which WCAG leaves out but
//! which must still be readable. A pair whose tokens a theme lacks is skipped: a missing token is
//! another test's business.

use std::fmt;

use crate::display::Colour;
use crate::theme::{Theme, WidgetState, tokens::*};

pub const TEXT_MINIMUM: f32 = 4.5;
pub const UI_MINIMUM: f32 = 3.0;

/// What is read in a pair.
#[derive(Debug, Clone, PartialEq)]
pub enum Ink {
    Colour(String),
    Text(String),
}

impl Ink {
    pub fn token(&self) -> &str {
        match self {
            Ink::Colour(t) | Ink::Text(t) => t,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContrastPair {
    pub ink: Ink,
    /// The colour tokens under the ink, bottom first.
    pub layers: Vec<String>,
    pub state: WidgetState,
    pub minimum: f32,
}

impl ContrastPair {
    /// A text style token's colour over `layers`, at 4.5:1.
    pub fn text(ink: &str, layers: &[&str]) -> Self {
        Self::new(Ink::Text(ink.into()), layers, TEXT_MINIMUM)
    }

    /// A colour token over `layers`, at 3:1: a control's part, a focus ring, a mark.
    pub fn ui(ink: &str, layers: &[&str]) -> Self {
        Self::new(Ink::Colour(ink.into()), layers, UI_MINIMUM)
    }

    fn new(ink: Ink, layers: &[&str], minimum: f32) -> Self {
        Self {
            ink,
            layers: layers.iter().map(|l| (*l).to_owned()).collect(),
            state: WidgetState::default(),
            minimum,
        }
    }

    pub fn in_state(mut self, state: WidgetState) -> Self {
        self.state = state;
        self
    }

    /// A disabled control's text: looked up disabled, held to 3:1.
    pub fn disabled(mut self) -> Self {
        self.state.disabled = true;
        self.minimum = UI_MINIMUM;
        self
    }

    /// `ink on layer + layer`, with the state when there is one: how issues name the pair.
    pub fn name(&self) -> String {
        let s = self.state;
        let state: Vec<&str> = [
            (s.disabled, "disabled"),
            (s.pressed, "pressed"),
            (s.checked, "checked"),
            (s.selected, "selected"),
            (s.focused, "focused"),
            (s.hovered, "hovered"),
        ]
        .into_iter()
        .filter_map(|(on, n)| on.then_some(n))
        .collect();
        let pair = format!("{} on {}", self.ink.token(), self.layers.join(" + "));
        if state.is_empty() {
            pair
        } else {
            format!("{pair} ({})", state.join(", "))
        }
    }

    /// The ratio in `theme`; `None` when the theme lacks one of the tokens.
    pub fn ratio(&self, theme: &Theme) -> Option<f32> {
        let mut layers = self.layers.iter();
        let mut back = theme.find_colour(layers.next()?, self.state)?;
        back = over(back, Colour::BLACK);
        for l in layers {
            back = over(theme.find_colour(l, self.state)?, back);
        }
        let ink = match &self.ink {
            Ink::Colour(t) => theme.find_colour(t, self.state)?,
            Ink::Text(t) => theme.find_text(t, self.state)?.colour,
        };
        Some(contrast_ratio(over(ink, back), back))
    }
}

/// A pair below its minimum.
#[derive(Debug, Clone, PartialEq)]
pub struct ContrastFailure {
    pub pair: ContrastPair,
    pub ratio: f32,
}

impl fmt::Display for ContrastFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {:.2}:1, needs {}:1",
            self.pair.name(),
            self.ratio,
            self.pair.minimum
        )
    }
}

/// The pairs of `pairs` that `theme` fails, in order.
pub fn check_contrast(theme: &Theme, pairs: &[ContrastPair]) -> Vec<ContrastFailure> {
    pairs
        .iter()
        .filter_map(|p| {
            let ratio = p.ratio(theme)?;
            (ratio < p.minimum).then(|| ContrastFailure {
                pair: p.clone(),
                ratio,
            })
        })
        .collect()
}

/// WCAG 2's contrast ratio of two opaque colours, 1 to 21, in either order.
pub fn contrast_ratio(a: Colour, b: Colour) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Whichever of two inks reads better on `fill`, by WCAG contrast; `dark` when they tie. For text
/// over a fill the app picks (a lit pad, a track's colour): one fixed ink is unreadable on half of
/// any palette -- white on yellow, black on dark blue.
pub fn readable_ink(fill: Colour, dark: Colour, light: Colour) -> Colour {
    if contrast_ratio(dark, fill) >= contrast_ratio(light, fill) {
        dark
    } else {
        light
    }
}

fn luminance(c: Colour) -> f32 {
    let lin = |v: u8| {
        let s = f32::from(v) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

/// `top` over the opaque `under`, in sRGB as the renderer blends.
fn over(top: Colour, under: Colour) -> Colour {
    let a = f32::from(top.alpha()) / 255.0;
    let mix = |t: u8, u: u8| (f32::from(t) * a + f32::from(u) * (1.0 - a)).round() as u32;
    let (r, g, b) = (
        mix(top.r(), under.r()),
        mix(top.g(), under.g()),
        mix(top.b(), under.b()),
    );
    Colour((r << 24) | (g << 16) | (b << 8) | 0xff)
}

/// The pairs of the toolkit's own widgets.
pub fn toolkit_contrast_pairs() -> Vec<ContrastPair> {
    let st = |f: fn(&mut WidgetState)| {
        let mut s = WidgetState::default();
        f(&mut s);
        s
    };
    let hovered = st(|s| s.hovered = true);
    let pressed = st(|s| s.pressed = true);
    let selected = st(|s| s.selected = true);
    let checked = st(|s| s.checked = true);
    let focused = st(|s| s.focused = true);
    let text = ContrastPair::text;
    let ui = ContrastPair::ui;
    let mut pairs = vec![
        text(TEXT_BODY, &[PANEL]),
        text(CONTROL_TEXT, &[PANEL]),
        text(CONTROL_TEXT, &[PANEL]).disabled(),
        // A control's secondary text (a knob's name, a caption), held to 3:1, the toolkit's own
        // detail grey being a quiet one: what it catches is a theme that left the style out and
        // inherited a dark base's grey on a light panel (1.2:1 in Zonus's Light, 2026-10-30).
        ContrastPair {
            minimum: UI_MINIMUM,
            ..text(CONTROL_DETAIL, &[PANEL])
        },
        text(FIELD_TEXT, &[FIELD_BACKGROUND]),
        text(FIELD_TEXT, &[FIELD_BACKGROUND, FIELD_SELECTION]),
        text(FIELD_CAPTION, &[FIELD_BACKGROUND]),
        text(NUMBER_TEXT, &[NUMBER_BACKGROUND]),
        text(TOOLTIP_TEXT, &[TOOLTIP_BACKGROUND]),
        text(MENU_TEXT, &[MENU_BACKGROUND]),
        text(MENU_TEXT, &[MENU_HIGHLIGHT]).in_state(selected),
        text(MENU_TEXT, &[MENU_BACKGROUND]).disabled(),
        text(MENU_SHORTCUT, &[MENU_BACKGROUND]),
        text(MENU_SHORTCUT, &[MENU_HIGHLIGHT]).in_state(selected),
        text(DOCK_TAB_TEXT, &[DOCK_HEADER, DOCK_TAB]),
        text(DOCK_TAB_TEXT, &[DOCK_HEADER, DOCK_TAB]).in_state(selected),
        text(DOCK_BUTTON_TEXT, &[DOCK_HEADER, DOCK_BUTTON]),
        text(ROW_TEXT, &[PANEL]),
        text(ROW_TEXT, &[PANEL, ROW_ALT]),
        text(ROW_TEXT, &[PANEL, ROW_SELECTED]).in_state(selected),
        text(TABLE_HEADER_TEXT, &[TABLE_HEADER]),
        text(TAB_TEXT, &[TAB_STRIP, TAB]),
        text(TAB_TEXT, &[TAB_STRIP, TAB]).in_state(selected),
        ui(FOCUS_RING, &[PANEL]),
        ui(FIELD_BORDER, &[PANEL]).in_state(focused),
        ui(CHECK_BORDER, &[PANEL]),
        ui(TOGGLE_TRACK, &[PANEL]).in_state(checked),
        ui(TOGGLE_THUMB, &[TOGGLE_TRACK]),
        ui(TOGGLE_THUMB, &[TOGGLE_TRACK]).in_state(checked),
        ui(RADIO_DOT, &[CHECK_BOX]).in_state(checked),
        ui(SLIDER_FILL, &[SLIDER_GROOVE]),
        // A thumb is told from the panel by its edge: a light theme's thumb is white.
        ui(SLIDER_THUMB_EDGE, &[PANEL]),
        // The large knob: its value in its well, the lit ring told from its track and from the
        // panel, the needle on the cap.
        text(NUMBER_TEXT, &[KNOB_WELL]),
        ui(KNOB_RING_LIT, &[KNOB_RING]),
        ui(KNOB_RING_LIT, &[PANEL]),
        ui(KNOB_NEEDLE, &[KNOB_CAP]),
        ui(KNOB_NEEDLE, &[KNOB_CAP_SHADE]),
        ui(PROGRESS_FILL, &[PROGRESS_TRACK]),
        ui(SCROLL_THUMB, &[SCROLL_TRACK]),
        ui(METER_HOLD, &[METER_BACKGROUND]),
        ui(DOCK_PIN, &[DOCK_HEADER, DOCK_BUTTON]),
    ];
    // A button's text over both ends of its face, in each state it is pressed in.
    for state in [WidgetState::default(), hovered, pressed] {
        for face in [BUTTON_TOP, BUTTON_BOTTOM] {
            pairs.push(text(BUTTON_TEXT, &[face]).in_state(state));
        }
    }
    for face in [BUTTON_TOP, BUTTON_BOTTOM] {
        pairs.push(text(BUTTON_TEXT, &[face]).disabled());
    }
    // The check mark is drawn as text, but it is a mark: 3:1.
    let mut mark = text(CHECK_MARK, &[CHECK_BOX]).in_state(checked);
    mark.minimum = UI_MINIMUM;
    pairs.push(mark);
    pairs
}
