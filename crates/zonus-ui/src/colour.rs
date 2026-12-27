//! `ColourSwatch`: a colour, and the picker it opens below itself (the C++ app's colour call-out).
//! The picker is `ColourPopup`, which an app also opens on its own (`Ui::open_popup`, from a menu
//! item's "Custom colour…").
//!
//! - **Live, then one commit.** Everything in the picker (the saturation and brightness square,
//!   the hue strip, the app's palette, a typed `#RRGGBB`) reports `ColourAction::Changed`, a
//!   preview that is not an undo step; closing the picker commits the colour once
//!   (`ColourAction::Committed`), when it differs from the one it opened with.
//! - **Escape takes it back**: the colour returns to what it was (`Changed` with it) and nothing is
//!   committed. The C++ call-out committed on every close; there, a pick could not be undone short
//!   of an undo.

use crate::ctx::{Action, EventCtx, LayoutCtx, MeasureCtx, PaintCtx, WidgetCtx};
use crate::display::{Border, Colour, Paint};
use crate::event::{Phase, PointerButton, PointerEvent, PointerKind};
use crate::geom::{Point, Rect, Size};
use crate::keys::{KeyEvent, NamedKey};
use crate::popup::Placement;
use crate::press::Press;
use crate::text_field::{CommitBy, FieldAction, FieldOptions, TextField};
use crate::theme::{WidgetState, tokens};
use crate::widget::{Widget, WidgetId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColourAction {
    /// The colour while it is being picked: a preview.
    Changed(Colour),
    /// The colour to keep: one undo step.
    Committed(Colour),
}

pub struct ColourSwatch {
    colour: Colour,
    palette: Vec<Colour>,
    press: Press,
    open: Option<WidgetId>,
}

impl ColourSwatch {
    pub fn new(colour: Colour) -> Self {
        Self {
            colour,
            palette: Vec::new(),
            press: Press::new(),
            open: None,
        }
    }

    /// The app's colours, offered as swatches in the picker (a track palette).
    pub fn with_palette(mut self, palette: &[Colour]) -> Self {
        self.palette = palette.to_vec();
        self
    }

    pub fn colour(&self) -> Colour {
        self.colour
    }

    /// The app's colour; nothing is reported.
    pub fn set_colour(&mut self, ctx: &mut WidgetCtx, colour: Colour) {
        if colour != self.colour && self.open.is_none() {
            self.colour = colour;
            ctx.request_paint();
            ctx.request_access();
        }
    }

    fn open_picker(&mut self, ctx: &mut WidgetCtx) {
        if self.open.is_some() {
            return;
        }
        let anchor = Rect::from_origin_size(Point::ZERO, ctx.size());
        let picker = ColourPopup::new(self.colour).with_palette(&self.palette);
        self.open = Some(ctx.open_popup(picker, anchor, Placement::Below));
        ctx.request_access();
    }
}

impl Widget for ColourSwatch {
    fn accepts_focus(&self) -> bool {
        true
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if self.press.pointer(ctx, e).is_some() {
            self.open_picker(ctx);
        }
    }

    fn on_key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) {
        if self.press.key(ctx, e) {
            self.open_picker(ctx);
        }
    }

    fn on_access(&mut self, ctx: &mut EventCtx, request: &accesskit::ActionRequest) {
        if self.press.access(request) {
            self.open_picker(ctx);
        }
    }

    /// The picker's report, shown here and passed on as the swatch's own.
    fn on_child_action(&mut self, ctx: &mut EventCtx, action: &Action) -> bool {
        if self.open != Some(action.source) {
            return false;
        }
        match action.get::<ColourAction>() {
            Some(&a) => {
                if let ColourAction::Changed(c) = a {
                    self.colour = c;
                    ctx.request_paint();
                }
                ctx.submit(a);
                true
            }
            None => false,
        }
    }

    fn on_popup_closed(&mut self, ctx: &mut EventCtx, popup: WidgetId) {
        if self.open == Some(popup) {
            self.open = None;
            ctx.request_access();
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
        _: &mut MeasureCtx,
        known: taffy::Size<Option<f32>>,
        _: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        Size::new(known.width.unwrap_or(24.0), known.height.unwrap_or(24.0))
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let s = self.press.state(ctx.state());
        let border = Border {
            width: 1.0,
            colour: ctx.colour(tokens::SWATCH_EDGE, s),
        };
        ctx.bordered(ctx.bounds(), 4.0, self.colour, border);
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::ColorWell
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_value(self.colour.hex());
        node.set_expanded(self.open.is_some());
        self.press.accessibility(node);
    }
}

const SQUARE: Size = Size::new(180.0, 120.0);
const STRIP: f32 = 14.0;
const CHIP: f32 = 18.0;
const FIELD: f32 = 24.0;
const PAD: f32 = 8.0;

/// What the picker's parts tell it.
#[derive(Debug, Clone, Copy)]
enum Part {
    /// Saturation and value.
    Square(f32, f32),
    Hue(f32),
}

/// The colour picker, as a popup: the saturation and brightness square, the hue strip, the app's
/// palette and a `#RRGGBB` field. It reports `ColourAction::Changed` as the colour is picked and
/// `Committed` once when it closes, if the colour changed; Escape takes the colour back
/// (`Changed` with the one it opened with) and commits nothing. A swatch opens it below itself;
/// an app opens it anywhere with `Ui::open_popup` (or `WidgetCtx::open_popup`), its actions
/// reaching the owner and the app as a popup's do.
pub struct ColourPopup {
    h: f32,
    s: f32,
    v: f32,
    /// What it opened with, what it last reported, and whether Escape took it back.
    initial: Colour,
    current: Colour,
    cancelled: bool,
    palette: Vec<Colour>,
    square: Option<WidgetId>,
    strip: Option<WidgetId>,
    chips: Vec<WidgetId>,
    field: Option<WidgetId>,
}

impl ColourPopup {
    pub fn new(colour: Colour) -> Self {
        let (h, s, v) = colour.to_hsv();
        Self {
            h,
            s,
            v,
            initial: colour,
            current: colour,
            cancelled: false,
            palette: Vec::new(),
            square: None,
            strip: None,
            chips: Vec::new(),
            field: None,
        }
    }

    /// The app's colours, offered as swatches (a track palette).
    pub fn with_palette(mut self, palette: &[Colour]) -> Self {
        self.palette = palette.to_vec();
        self
    }

    fn colour(&self) -> Colour {
        Colour::from_hsv(self.h, self.s, self.v)
    }

    /// Tells the parts the new colour, and the owner if it changed.
    fn show(&mut self, ctx: &mut WidgetCtx, from_field: bool) {
        let (h, s, v) = (self.h, self.s, self.v);
        if let Some(q) = self.square {
            crate::passes::with::<SvSquare, _>(ctx, q, |w, c| {
                (w.h, w.s, w.v) = (h, s, v);
                c.request_paint();
                c.request_access();
            });
        }
        if let Some(t) = self.strip {
            crate::passes::with::<HueStrip, _>(ctx, t, |w, c| {
                w.h = h;
                c.request_paint();
                c.request_access();
            });
        }
        if !from_field && let Some(f) = self.field {
            let hex = self.colour().hex();
            crate::passes::with::<TextField, _>(ctx, f, |w, c| w.set_text(c, &hex));
        }
        let c = self.colour();
        if c != self.current {
            self.current = c;
            ctx.submit(ColourAction::Changed(c));
        }
    }

    fn rows(&self) -> usize {
        if self.palette.is_empty() { 0 } else { 1 }
    }
}

impl Widget for ColourPopup {
    fn accepts_focus(&self) -> bool {
        true
    }

    fn on_child_action(&mut self, ctx: &mut EventCtx, action: &Action) -> bool {
        if let Some(&p) = action.get::<Part>() {
            match p {
                Part::Square(s, v) => (self.s, self.v) = (s, v),
                Part::Hue(h) => self.h = h,
            }
            self.show(ctx, false);
            return true;
        }
        if let Some(&Chip(c)) = action.get::<Chip>() {
            (self.h, self.s, self.v) = c.to_hsv();
            self.show(ctx, false);
            return true;
        }
        if let Some(f) = action.get::<FieldAction>() {
            if let FieldAction::Committed { text, by } = f
                && let Some(c) = Colour::from_hex(text)
            {
                (self.h, self.s, self.v) = c.to_hsv();
                self.show(ctx, true);
                if *by == CommitBy::Enter {
                    ctx.request_focus();
                }
            }
            return true;
        }
        false
    }

    fn on_key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) {
        // Escape the field did not take: the whole pick is taken back.
        if ctx.phase() != Phase::Capture && e.is_press() && e.is_named(NamedKey::Escape) {
            ctx.set_handled();
            self.cancelled = true;
            if self.current != self.initial {
                self.current = self.initial;
                ctx.submit(ColourAction::Changed(self.initial));
            }
            let me = ctx.id();
            ctx.close_popup(me);
        }
    }

    /// Its own close: the colour is kept, once, unless Escape took it back.
    fn on_popup_closed(&mut self, ctx: &mut EventCtx, popup: WidgetId) {
        if popup == ctx.id() && !self.cancelled && self.current != self.initial {
            ctx.submit(ColourAction::Committed(self.current));
        }
    }

    fn measure(
        &mut self,
        _: &mut MeasureCtx,
        _: taffy::Size<Option<f32>>,
        _: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        let rows = self.rows() as f32;
        Size::new(
            SQUARE.w + 2.0 * PAD,
            PAD + SQUARE.h + PAD + STRIP + PAD + rows * (CHIP + PAD) + FIELD + PAD,
        )
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, _: Size) {
        if self.square.is_none() {
            let (h, s, v) = (self.h, self.s, self.v);
            self.square = Some(ctx.add_child(SvSquare {
                h,
                s,
                v,
                drag: false,
            }));
            self.strip = Some(ctx.add_child(HueStrip { h, drag: false }));
            for &c in &self.palette {
                self.chips.push(ctx.add_child(PaletteChip {
                    colour: c,
                    press: Press::new(),
                }));
            }
            let options = FieldOptions {
                allowed: Some(|c: char| c == '#' || c.is_ascii_hexdigit()),
                max_length: Some(7),
                sit_out_clicks: true,
                ..FieldOptions::default()
            };
            self.field =
                Some(ctx.add_child(TextField::new(self.colour().hex()).with_options(options)));
        }
        let mut y = PAD;
        if let Some(q) = self.square {
            ctx.place_child(q, Rect::new(PAD, y, SQUARE.w, SQUARE.h));
        }
        y += SQUARE.h + PAD;
        if let Some(t) = self.strip {
            ctx.place_child(t, Rect::new(PAD, y, SQUARE.w, STRIP));
        }
        y += STRIP + PAD;
        if !self.chips.is_empty() {
            for (i, &c) in self.chips.iter().enumerate() {
                ctx.place_child(c, Rect::new(PAD + i as f32 * (CHIP + 4.0), y, CHIP, CHIP));
            }
            y += CHIP + PAD;
        }
        if let Some(f) = self.field {
            ctx.place_child(f, Rect::new(PAD, y, SQUARE.w, FIELD));
        }
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let s = WidgetState::default();
        let border = Border {
            width: 1.0,
            colour: ctx.colour(tokens::MENU_BORDER, s),
        };
        let shadow = ctx.colour(tokens::MENU_SHADOW, s);
        ctx.shadow(
            ctx.bounds().translate(Point::new(0.0, 2.0)),
            6.0,
            6.0,
            shadow,
        );
        ctx.bordered(
            ctx.bounds(),
            6.0,
            ctx.colour(tokens::MENU_BACKGROUND, s),
            border,
        );
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Dialog
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label("Colour");
    }
}

/// Saturation left to right, value bottom to top, at the picker's hue.
struct SvSquare {
    h: f32,
    s: f32,
    v: f32,
    drag: bool,
}

impl SvSquare {
    fn pick(&self, ctx: &mut EventCtx, e: &PointerEvent) {
        let p = ctx.local(e.pos);
        let size = ctx.size();
        let s = (p.x / size.w.max(1.0)).clamp(0.0, 1.0);
        let v = 1.0 - (p.y / size.h.max(1.0)).clamp(0.0, 1.0);
        ctx.submit(Part::Square(s, v));
    }
}

impl Widget for SvSquare {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if ctx.phase() != Phase::Target {
            return;
        }
        match e.kind {
            PointerKind::Down(PointerButton::Primary) => {
                self.drag = true;
                ctx.capture_pointer();
                ctx.set_handled();
                self.pick(ctx, e);
            }
            PointerKind::Move if self.drag => self.pick(ctx, e),
            PointerKind::Up(PointerButton::Primary) => self.drag = false,
            _ => {}
        }
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let b = ctx.bounds();
        let hue = Colour::from_hsv(self.h, 1.0, 1.0);
        ctx.rounded(b, 3.0, hue);
        // White to the hue, left to right; then clear to black, top to bottom. These are the
        // colour space's own, not the theme's.
        let white = Colour::from_hsv(0.0, 0.0, 1.0);
        let white = Paint::Linear {
            from: Point::new(0.0, 0.0),
            to: Point::new(b.w, 0.0),
            start: white,
            end: white.with_alpha(0),
        };
        ctx.rounded(b, 3.0, white);
        let black = Paint::Linear {
            from: Point::new(0.0, 0.0),
            to: Point::new(0.0, b.h),
            start: Colour::BLACK.with_alpha(0),
            end: Colour::BLACK,
        };
        ctx.rounded(b, 3.0, black);
        let at = Point::new(self.s * b.w, (1.0 - self.v) * b.h);
        let ring = Border {
            width: 2.0,
            colour: ctx.colour(tokens::PICKER_MARK, WidgetState::default()),
        };
        ctx.stroke(Rect::new(at.x - 5.0, at.y - 5.0, 10.0, 10.0), 5.0, ring);
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Slider
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label("Saturation and brightness");
        node.set_value(format!("{:.0} %, {:.0} %", self.s * 100.0, self.v * 100.0));
    }
}

/// The hue, red to red across.
struct HueStrip {
    h: f32,
    drag: bool,
}

impl Widget for HueStrip {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if ctx.phase() != Phase::Target {
            return;
        }
        let pick = |ctx: &mut EventCtx| {
            let x = ctx.local(e.pos).x / ctx.size().w.max(1.0);
            ctx.submit(Part::Hue(x.clamp(0.0, 0.999)));
        };
        match e.kind {
            PointerKind::Down(PointerButton::Primary) => {
                self.drag = true;
                ctx.capture_pointer();
                ctx.set_handled();
                pick(ctx);
            }
            PointerKind::Move if self.drag => pick(ctx),
            PointerKind::Up(PointerButton::Primary) => self.drag = false,
            _ => {}
        }
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let b = ctx.bounds();
        let seg = b.w / 6.0;
        for i in 0..6 {
            let fill = Paint::Linear {
                from: Point::new(i as f32 * seg, 0.0),
                to: Point::new((i + 1) as f32 * seg, 0.0),
                start: Colour::from_hsv(i as f32 / 6.0, 1.0, 1.0),
                end: Colour::from_hsv((i + 1) as f32 / 6.0, 1.0, 1.0),
            };
            ctx.rounded(Rect::new(i as f32 * seg, 0.0, seg + 0.5, b.h), 0.0, fill);
        }
        let x = self.h * b.w;
        let mark = ctx.colour(tokens::PICKER_MARK, WidgetState::default());
        ctx.fill(Rect::new(x - 1.5, -2.0, 3.0, b.h + 4.0), mark);
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Slider
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label("Hue");
        node.set_numeric_value(f64::from(self.h * 360.0));
        node.set_min_numeric_value(0.0);
        node.set_max_numeric_value(360.0);
    }
}

#[derive(Debug, Clone, Copy)]
struct Chip(Colour);

/// One of the app's palette colours.
struct PaletteChip {
    colour: Colour,
    press: Press,
}

impl Widget for PaletteChip {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if self.press.pointer(ctx, e).is_some() {
            ctx.submit(Chip(self.colour));
        }
    }

    fn on_access(&mut self, ctx: &mut EventCtx, request: &accesskit::ActionRequest) {
        if self.press.access(request) {
            ctx.submit(Chip(self.colour));
        }
    }

    fn on_capture_lost(&mut self, ctx: &mut EventCtx) {
        self.press.capture_lost(ctx);
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let border = Border {
            width: 1.0,
            colour: ctx.colour(tokens::SWATCH_EDGE, ctx.state()),
        };
        ctx.bordered(ctx.bounds(), 3.0, self.colour, border);
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Button
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label(self.colour.hex());
        self.press.accessibility(node);
    }
}
