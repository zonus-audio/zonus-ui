//! The catalogue's push button and toggle switch. Both press as `press.rs` says; the button
//! reports each press, the switch flips and reports its new state. A value the app sets is not
//! reported back to it.
//!
//! A **latching** button (`Button::latching`) is a push button that stays on: each press flips it
//! and it reports `ToggleAction::Changed`, as the switch does, while it is drawn as a button, its
//! face lit in a colour token while on (C++ `TextButton` with `setClickingTogglesState`): an FX
//! panel's Bypass, a strip's Dry. The label's ink is whichever of the window's and the button's
//! own reads better on that colour.
//!
//! A **compact** button (`Button::compact`) is the dense one of a device panel or a strip: its
//! label at `button.compact.size`, less padding, and no 28 px minimum height, so "Bypass" fits
//! a button 20 px high. A button may take a **face colour** of its own
//! (`face_token`: a Remove on the danger colour), drawn flat with the readable ink. The label (and
//! the icon beside it) is centred in a button laid out wider than its content.
//!
//! The app may swap the icon while it runs (`set_icon`: Play drawn as Pause while the transport
//! rolls) and draw the icon and label in an **ink token** of its own while the face stays as it is
//! (`set_ink_token`: the paused Play button's glyph flashing into its lit face). The ink token is
//! read in the button's state, so its `:hovered` variant shows under the pointer.
//!
//! A **badge** (`set_badge`) is a short string drawn on the icon, centred in it, bold, in the
//! icon's ink and about half its height: the icons that carry one are rings with an open centre,
//! so it sits in the hole (Zonus's Count-In says how many bars it counts, C++ `ToolbarButton`'s
//! `setBadge`). It is drawn, not named: the label says the same to assistive technologies.

use crate::ctx::{EventCtx, LayoutCtx, MeasureCtx, PaintCtx, WidgetCtx};
use crate::display::{Border, Paint};
use crate::event::{Phase, PointerButton, PointerEvent, PointerKind};
use crate::geom::{Point, Rect, Size};
use crate::image::ImageId;
use crate::keys::KeyEvent;
use crate::press::Press;
use crate::text::TextLayout;
use crate::theme::{WidgetState, tokens};
use crate::widget::Widget;

/// What a button reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonAction {
    /// `clicks`: 2 for the second press of a double click, and so on; 1 from the keyboard.
    Pressed { clicks: u8 },
    /// A secondary (right) press, on the press, from a button that asks for it
    /// (`reports_secondary`): the Inspector's Solo making a track solo-safe (lane G).
    SecondaryPressed,
}

const PAD: f32 = 12.0;
/// A compact button's padding either side.
const COMPACT_PAD: f32 = 6.0;
const ICON: f32 = 16.0;
const GAP: f32 = 8.0;
/// Around the icon of an icon-only button.
const ICON_PAD: f32 = 6.0;

/// A push button: a label, an optional icon tinted like the text, an optional tooltip.
pub struct Button {
    label: String,
    icon: Option<ImageId>,
    tip: Option<String>,
    /// The label is not drawn, only named (to assistive technologies, and as the tooltip).
    icon_only: bool,
    /// The icon's side: `ICON` unless the app says (`with_icon_size`).
    icon_size: f32,
    /// Reports a secondary press (`reports_secondary`).
    secondary: bool,
    /// No face at rest: a toolbar's.
    flat: bool,
    /// A latching button's state; `None` for a push button.
    latched: Option<bool>,
    /// The colour token of a latching button's face while it is on.
    on_token: String,
    /// A face colour of its own, at rest (and while a latching one is off).
    face_token: Option<String>,
    /// Dense: the smaller label, less padding, no minimum height.
    compact: bool,
    /// Drawn pressed while the app says (`set_held`): its menu is open.
    held: bool,
    /// The icon's and the label's ink, while the app says (`set_ink_token`).
    ink_token: Option<String>,
    /// Drawn on the icon (`set_badge`); empty for none.
    badge: String,
    press: Press,
    text: Option<TextLayout>,
    /// The badge laid out, in the icon's ink.
    badge_text: Option<TextLayout>,
}

impl Button {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            tip: None,
            icon_only: false,
            icon_size: ICON,
            secondary: false,
            flat: false,
            latched: None,
            on_token: tokens::BUTTON_LATCHED.to_string(),
            face_token: None,
            compact: false,
            held: false,
            ink_token: None,
            badge: String::new(),
            press: Press::new(),
            text: None,
            badge_text: None,
        }
    }

    /// Shows the icon alone, square: the label still names the button to assistive technologies,
    /// and is its tooltip when it has no other. A toolbar of icons is made of these.
    pub fn icon_only(mut self) -> Self {
        self.icon_only = true;
        self
    }

    /// Flat: no face, edge or shadow at rest, only a tint under the pointer and while pressed
    /// (`button.flat`). A toolbar's buttons are these, so a row of them does not shout; a push
    /// button anywhere else keeps its raised face.
    pub fn flat(mut self) -> Self {
        self.flat = true;
        self
    }

    /// For a button that opens a menu: pressed on the pointer's press, as a pop-up button, so
    /// press, drag and release on an item choose it in one gesture (lane G). Space, Return and an
    /// assistive technology's Click press it as before; hold it drawn pressed with `set_held`.
    pub fn opens_menu(mut self) -> Self {
        self.press.on_down = true;
        self
    }

    /// Reports a secondary (right) press as `ButtonAction::SecondaryPressed`, on the press as a
    /// context click is. Off by default, so code that takes any `ButtonAction` for a press never
    /// sees one.
    pub fn reports_secondary(mut self) -> Self {
        self.secondary = true;
        self
    }

    /// Makes it latch, starting `on`: each press flips it and reports `ToggleAction::Changed`
    /// instead of `ButtonAction::Pressed`.
    pub fn latching(mut self, on: bool) -> Self {
        self.latched = Some(on);
        self
    }

    /// The colour token its face is lit in while on (`button.latched` unless named).
    pub fn on_token(mut self, token: impl Into<String>) -> Self {
        self.on_token = token.into();
        self
    }

    /// Dense: the label at `button.compact.size`, 6 px of padding, no minimum height.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// A face colour of its own (a token), drawn flat with whichever ink reads on it; a latching
    /// button's lit face still wins while it is on.
    pub fn face_token(mut self, token: impl Into<String>) -> Self {
        self.face_token = Some(token.into());
        self
    }

    /// Another face colour while the app says, or the usual one again (`None`): lane G's sidechain
    /// button turns orange while its input listens to nothing. The label takes the readable ink.
    pub fn set_face_token(&mut self, ctx: &mut WidgetCtx, token: Option<String>) {
        if self.face_token != token {
            self.face_token = token;
            // The label's ink follows the face.
            self.text = None;
            ctx.request_layout();
            ctx.request_paint();
        }
    }

    /// Another icon, or none, while the app says: lane A's Play drawn as Pause while the transport
    /// rolls. A button that gains or loses an icon is laid out again.
    pub fn set_icon(&mut self, ctx: &mut WidgetCtx, icon: Option<ImageId>) {
        if self.icon != icon {
            if self.icon.is_some() != icon.is_some() {
                ctx.request_layout();
            }
            self.icon = icon;
            ctx.request_paint();
        }
    }

    /// The icon and the label in an ink of their own (a token, read in the button's state, its
    /// `:hovered` variant under the pointer), or the usual readable ink again (`None`); the face
    /// stays as it is. Lane A's paused Play button flashes its glyph into its lit face so.
    pub fn set_ink_token(&mut self, ctx: &mut WidgetCtx, token: Option<String>) {
        if self.ink_token != token {
            self.ink_token = token;
            self.text = None;
            ctx.request_layout();
            ctx.request_paint();
        }
    }

    /// A short string drawn on the icon, centred in it (`""` for none): Count-In's bar count.
    /// Only a button with an icon shows it.
    pub fn set_badge(&mut self, ctx: &mut WidgetCtx, badge: impl Into<String>) {
        let badge = badge.into();
        if self.badge != badge {
            self.badge = badge;
            ctx.request_layout();
            ctx.request_paint();
        }
    }

    /// What the badge says; empty for none.
    pub fn badge(&self) -> &str {
        &self.badge
    }

    /// The ink token's colour in state `s`, when the app gave one.
    fn own_ink(&self, theme: &crate::theme::Theme, s: WidgetState) -> Option<crate::Colour> {
        self.ink_token.as_ref().map(|t| theme.colour(t, s))
    }

    /// Whether a latching button is on; a push button never is.
    pub fn is_on(&self) -> bool {
        self.latched == Some(true)
    }

    /// Sets a latching button's state, as the app knows it; nothing is reported. A push button
    /// ignores it.
    pub fn set_on(&mut self, ctx: &mut WidgetCtx, on: bool) {
        if let Some(l) = self.latched.as_mut()
            && *l != on
        {
            *l = on;
            self.text = None;
            ctx.request_layout();
            ctx.request_paint();
            ctx.request_access();
        }
    }

    /// A press: a push button reports it, a latching one flips and reports its state.
    fn pressed(&mut self, ctx: &mut EventCtx, clicks: u8) {
        let Some(on) = self.latched.as_mut() else {
            ctx.submit(ButtonAction::Pressed { clicks });
            return;
        };
        *on = !*on;
        ctx.submit(ToggleAction::Changed(*on));
        self.text = None;
        ctx.request_layout();
        ctx.request_paint();
        ctx.request_access();
    }

    /// A solid face (lit, or the button's own) and the ink that reads on it; `None` for the theme's
    /// ordinary face.
    fn lit(
        &self,
        theme: &crate::theme::Theme,
        s: WidgetState,
    ) -> Option<(crate::Colour, crate::Colour)> {
        let token = if self.is_on() {
            &self.on_token
        } else {
            self.face_token.as_ref()?
        };
        let face = theme.colour(token, s);
        let dark = theme.colour(tokens::WINDOW, WidgetState::default());
        let light = theme
            .text(tokens::BUTTON_TEXT, WidgetState::default())
            .colour;
        Some((face, crate::readable_ink(face, dark, light)))
    }

    pub fn with_icon(mut self, icon: ImageId) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The icon `side` px square instead of the 16 it is drawn at: a toolbar's icons follow its
    /// thickness (C++ `ToolbarStrip` draws its glyphs from the button's height).
    pub fn with_icon_size(mut self, side: f32) -> Self {
        self.icon_size = side.max(1.0);
        self
    }

    pub fn with_tooltip(mut self, tip: impl Into<String>) -> Self {
        self.tip = Some(tip.into());
        self
    }

    pub fn disabled(mut self) -> Self {
        self.press.enabled = false;
        self
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn set_enabled(&mut self, ctx: &mut WidgetCtx, enabled: bool) {
        if self.press.enabled != enabled {
            self.press.enabled = enabled;
            if !enabled {
                ctx.resign_focus();
            }
            self.text = None;
            ctx.request_layout();
            ctx.request_paint();
            ctx.request_access();
        }
    }

    pub fn set_label(&mut self, ctx: &mut WidgetCtx, label: impl Into<String>) {
        self.label = label.into();
        self.text = None;
        ctx.request_layout();
        ctx.request_access();
    }

    /// Draws the button pressed, or not, while the app says: a push button whose menu is open,
    /// as a macOS pop-up button stays down. Not latching, and nothing is reported.
    pub fn set_held(&mut self, ctx: &mut WidgetCtx, held: bool) {
        if self.held != held {
            self.held = held;
            ctx.request_paint();
        }
    }

    /// Its state: the press's, pressed while held.
    fn state(&self, base: WidgetState) -> WidgetState {
        let mut s = self.press.state(base);
        s.pressed |= self.held;
        s
    }

    /// The state the label and icon are drawn in: a flat button's are not inverted while pressed
    /// (that is for a raised face's pressed colour; a flat one only tints).
    fn ink_state(&self, s: WidgetState) -> WidgetState {
        if self.flat {
            WidgetState {
                pressed: false,
                ..s
            }
        } else {
            s
        }
    }

    fn pad(&self) -> f32 {
        if self.compact { COMPACT_PAD } else { PAD }
    }

    /// The label's style: `button.text`, at the compact size for a compact button.
    fn text_style(&self, theme: &crate::theme::Theme, s: WidgetState) -> crate::TextStyle {
        let mut style = theme.text(tokens::BUTTON_TEXT, s);
        if self.compact {
            style.size = theme.metric(tokens::BUTTON_COMPACT_SIZE, s);
        }
        style
    }

    /// The icon's ink in state `s`: the app's ink token, else a lit face's readable ink (`lit`),
    /// else the theme's.
    fn icon_ink(
        &self,
        theme: &crate::theme::Theme,
        s: WidgetState,
        lit: Option<crate::Colour>,
    ) -> crate::Colour {
        self.own_ink(theme, self.ink_state(s))
            .or(lit)
            .unwrap_or_else(|| theme.colour(tokens::BUTTON_ICON, self.ink_state(s)))
    }

    /// How wide the icon and the label are together.
    fn content_w(&self) -> f32 {
        let icon = if self.icon.is_some() {
            self.icon_size
        } else {
            0.0
        };
        match &self.text {
            Some(t) if self.icon.is_some() => icon + GAP + t.width(),
            Some(t) => t.width(),
            None => icon,
        }
    }

    /// Where the content starts: centred in the face, never closer to the edge than the padding.
    fn content_x(&self, w: f32) -> f32 {
        ((w - self.content_w()) / 2.0)
            .round()
            .max(self.pad().min(w / 2.0))
    }
}

impl Widget for Button {
    fn accepts_focus(&self) -> bool {
        self.press.enabled
    }

    fn tooltip(&self) -> Option<String> {
        self.tip
            .clone()
            .or_else(|| (self.icon_only && !self.label.is_empty()).then(|| self.label.clone()))
    }

    fn opens_menu(&self) -> bool {
        self.press.on_down
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if self.secondary
            && self.press.enabled
            && ctx.phase() == Phase::Target
            && e.kind == PointerKind::Down(PointerButton::Secondary)
        {
            ctx.set_handled();
            ctx.submit(ButtonAction::SecondaryPressed);
            return;
        }
        if let Some(clicks) = self.press.pointer(ctx, e) {
            self.pressed(ctx, clicks);
        }
    }

    fn on_key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) {
        if self.press.key(ctx, e) {
            self.pressed(ctx, 1);
        }
    }

    fn on_access(&mut self, ctx: &mut EventCtx, request: &accesskit::ActionRequest) {
        if self.press.access(request) {
            self.pressed(ctx, 1);
        }
    }

    fn on_hover(&mut self, ctx: &mut EventCtx, _: bool) {
        // The label's ink token and the badge's icon ink are read in the hovered state too.
        if self.ink_token.is_some() || !self.badge.is_empty() {
            ctx.request_layout();
        }
        ctx.request_paint();
    }

    fn on_capture_lost(&mut self, ctx: &mut EventCtx) {
        self.press.capture_lost(ctx);
    }

    fn measure(
        &mut self,
        ctx: &mut MeasureCtx,
        known: taffy::Size<Option<f32>>,
        _: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        let style = self.text_style(ctx.theme(), WidgetState::default());
        let text = ctx.text_layout(&self.label, &style, None);
        if self.icon_only && self.icon.is_some() {
            let side = self.icon_size + 2.0 * ICON_PAD;
            return Size::new(known.width.unwrap_or(side), known.height.unwrap_or(side));
        }
        let icon = if self.icon.is_some() {
            self.icon_size + GAP
        } else {
            0.0
        };
        let w = (2.0 * self.pad() + icon + text.width()).ceil();
        let h = if self.compact {
            (text.height() + 6.0).ceil()
        } else {
            (text.height() + 2.0 * GAP).ceil().max(28.0)
        };
        Size::new(known.width.unwrap_or(w), known.height.unwrap_or(h))
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, _: Size) {
        // The press's, not `held`: a held button looks as a pressed one does, whose label is
        // not laid out again.
        let s = self.ink_state(self.press.state(WidgetState::default()));
        let mut style = self.text_style(ctx.theme(), s);
        if let Some((_, ink)) = self.lit(ctx.theme(), s) {
            style.colour = ink;
        }
        // An ink token is read as painted, under the pointer too (`on_hover` lays it out again).
        if let Some(ink) = self.own_ink(ctx.theme(), self.ink_state(self.state(ctx.state()))) {
            style.colour = ink;
        }
        self.text = Some(ctx.text_layout(&self.label, &style, None));
        self.badge_text = (!self.badge.is_empty() && self.icon.is_some()).then(|| {
            let s = self.state(ctx.state());
            let lit = self.lit(ctx.theme(), s).map(|(_, ink)| ink);
            let ink = self.icon_ink(ctx.theme(), s, lit);
            let badge = crate::TextStyle {
                size: (self.icon_size * 0.48).max(8.0),
                weight: 700.0,
                colour: ink,
                ..self.text_style(ctx.theme(), s)
            };
            ctx.text_layout(&self.badge, &badge, None)
        });
        ctx.request_paint();
    }

    fn theme_changed(&mut self, ctx: &mut WidgetCtx) {
        self.text = None;
        ctx.request_layout();
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let s = self.state(ctx.state());
        let b = ctx.bounds();
        let radius = ctx.theme().metric(tokens::BUTTON_RADIUS, s);
        let lit = self.lit(ctx.theme(), s);
        if let Some((face, _)) = lit {
            let border = Border {
                width: 1.0,
                colour: ctx.colour(tokens::BUTTON_EDGE, s),
            };
            ctx.bordered(b, radius, face, border);
        } else if self.flat {
            // Always one primitive, so hovering rewrites it in place.
            let face = ctx.colour(tokens::BUTTON_FLAT, s);
            ctx.rounded(b, radius, face);
        } else {
            // The shadow falls below the button, outside its rectangle.
            let shadow = ctx.colour(tokens::BUTTON_SHADOW, s);
            ctx.shadow(b.translate(Point::new(0.0, 2.0)), radius, 3.0, shadow);
            let fill = Paint::Linear {
                from: Point::new(0.0, 0.0),
                to: Point::new(0.0, b.h),
                start: ctx.colour(tokens::BUTTON_TOP, s),
                end: ctx.colour(tokens::BUTTON_BOTTOM, s),
            };
            let border = Border {
                width: 1.0,
                colour: ctx.colour(tokens::BUTTON_EDGE, s),
            };
            ctx.bordered(b, radius, fill, border);
        }
        if let Some(icon) = self.icon {
            let ink = self.icon_ink(ctx.theme(), s, lit.map(|(_, ink)| ink));
            let x = if self.icon_only {
                ((b.w - self.icon_size) / 2.0).round()
            } else {
                self.content_x(b.w)
            };
            let at = Rect::new(
                x,
                ((b.h - self.icon_size) / 2.0).round(),
                self.icon_size,
                self.icon_size,
            );
            ctx.icon(at, icon, ink);
            // In the icon's open centre, not over its strokes.
            if let Some(t) = &self.badge_text {
                let c = Point::new(at.x + at.w / 2.0, at.y + at.h / 2.0);
                ctx.text(t, Point::new(c.x - t.width() / 2.0, c.y - t.height() / 2.0));
            }
            if self.icon_only {
                return;
            }
        }
        if let Some(t) = &self.text {
            let icon = if self.icon.is_some() {
                self.icon_size + GAP
            } else {
                0.0
            };
            ctx.text(
                t,
                Point::new(
                    self.content_x(b.w) + icon,
                    ((b.h - t.height()) / 2.0).round(),
                ),
            );
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Button
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label(self.label.as_str());
        if let Some(on) = self.latched {
            node.set_toggled(if on {
                accesskit::Toggled::True
            } else {
                accesskit::Toggled::False
            });
        }
        self.press.accessibility(node);
    }
}

/// What a toggle switch reports: its new state, after the user flipped it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToggleAction {
    Changed(bool),
}

const TRACK_W: f32 = 32.0;
const TRACK_H: f32 = 18.0;

/// A switch with a label beside it: on or off.
pub struct Toggle {
    label: String,
    on: bool,
    press: Press,
    text: Option<TextLayout>,
    tooltip: Option<String>,
}

impl Toggle {
    pub fn new(label: impl Into<String>, on: bool) -> Self {
        Self {
            label: label.into(),
            on,
            press: Press::new(),
            text: None,
            tooltip: None,
        }
    }

    pub fn disabled(mut self) -> Self {
        self.press.enabled = false;
        self
    }

    /// The text shown when the pointer rests on it: what the switch keeps or does.
    pub fn with_tooltip(mut self, tip: impl Into<String>) -> Self {
        self.tooltip = Some(tip.into());
        self
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Sets the state, as the app knows it; nothing is reported.
    pub fn set_on(&mut self, ctx: &mut WidgetCtx, on: bool) {
        if self.on != on {
            self.on = on;
            ctx.request_paint();
            ctx.request_access();
        }
    }

    pub fn set_enabled(&mut self, ctx: &mut WidgetCtx, enabled: bool) {
        if self.press.enabled != enabled {
            self.press.enabled = enabled;
            self.text = None;
            ctx.request_layout();
            ctx.request_access();
        }
    }

    fn flip(&mut self, ctx: &mut EventCtx) {
        self.on = !self.on;
        ctx.submit(ToggleAction::Changed(self.on));
        ctx.request_paint();
        ctx.request_access();
    }
}

/// Measures a control drawn as a mark (`mark_w` wide) and a label beside it.
pub(crate) fn measure_marked(
    ctx: &mut MeasureCtx,
    label: &str,
    mark_w: f32,
    known: taffy::Size<Option<f32>>,
) -> Size {
    let style = ctx
        .theme()
        .text(tokens::CONTROL_TEXT, WidgetState::default());
    let text = ctx.text_layout(label, &style, None);
    let w = (mark_w + GAP + text.width()).ceil();
    let h = text.height().ceil().max(TRACK_H + 4.0);
    Size::new(known.width.unwrap_or(w), known.height.unwrap_or(h))
}

impl Widget for Toggle {
    fn accepts_focus(&self) -> bool {
        self.press.enabled
    }

    fn tooltip(&self) -> Option<String> {
        self.tooltip.clone()
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if self.press.pointer(ctx, e).is_some() {
            self.flip(ctx);
        }
    }

    fn on_key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) {
        if self.press.key(ctx, e) {
            self.flip(ctx);
        }
    }

    fn on_access(&mut self, ctx: &mut EventCtx, request: &accesskit::ActionRequest) {
        if self.press.access(request) {
            self.flip(ctx);
        }
    }

    fn on_hover(&mut self, ctx: &mut EventCtx, _: bool) {
        ctx.request_paint();
    }

    fn on_capture_lost(&mut self, ctx: &mut EventCtx) {
        self.press.capture_lost(ctx);
    }

    fn measure(
        &mut self,
        ctx: &mut MeasureCtx,
        known: taffy::Size<Option<f32>>,
        _: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        measure_marked(ctx, &self.label, TRACK_W, known)
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, _: Size) {
        let style = ctx.theme().text(
            tokens::CONTROL_TEXT,
            self.press.state(WidgetState::default()),
        );
        self.text = Some(ctx.text_layout(&self.label, &style, None));
        ctx.request_paint();
    }

    fn theme_changed(&mut self, ctx: &mut WidgetCtx) {
        self.text = None;
        ctx.request_layout();
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let s = WidgetState {
            checked: self.on,
            ..self.press.state(ctx.state())
        };
        let h = ctx.size().h;
        let track = Rect::new(0.0, ((h - TRACK_H) / 2.0).round(), TRACK_W, TRACK_H);
        ctx.rounded(track, TRACK_H / 2.0, ctx.colour(tokens::TOGGLE_TRACK, s));
        let d = TRACK_H - 4.0;
        let x = if self.on {
            track.right() - 2.0 - d
        } else {
            track.x + 2.0
        };
        let thumb = Rect::new(x, track.y + 2.0, d, d);
        ctx.rounded(thumb, d / 2.0, ctx.colour(tokens::TOGGLE_THUMB, s));
        if let Some(t) = &self.text {
            ctx.text(
                t,
                Point::new(TRACK_W + GAP, ((h - t.height()) / 2.0).round()),
            );
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Switch
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label(self.label.as_str());
        node.set_toggled(if self.on {
            accesskit::Toggled::True
        } else {
            accesskit::Toggled::False
        });
        self.press.accessibility(node);
    }
}
