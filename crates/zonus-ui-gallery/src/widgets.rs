//! The gallery's own widgets, where the catalogue has none yet: timer-driven lights, a picture,
//! and a name typed over in place. The rest of the gallery is the catalogue's (step 12).

use std::time::Duration;

use crate::theme as t;
use zonus_ui::{Action, EditPress, FieldAction, FieldOptions, TextField, WidgetId, opens_field};
use zonus_ui::{
    CursorIcon, EventCtx, ImageId, LayoutCtx, PaintCtx, Phase, Point, PointerEvent, PointerKind,
    Rect, Size, TextLayout, TextStyle, TimerId, Widget, accesskit,
};
use zonus_ui::{KeyEvent, NamedKey, Theme, WidgetState};

/// A light that toggles on a timer while enabled: the loop wakes for it and for nothing else.
pub struct Blinker {
    pub on: bool,
    pub enabled: bool,
    /// The theme's colour token for the light when it is on.
    pub token: &'static str,
    timer: Option<TimerId>,
}

impl Blinker {
    pub fn new(token: &'static str) -> Self {
        Self {
            on: false,
            enabled: false,
            token,
            timer: None,
        }
    }

    /// Starts blinking after `first`, or stops.
    pub fn set_enabled(&mut self, ctx: &mut zonus_ui::WidgetCtx, enabled: bool, first: Duration) {
        self.enabled = enabled;
        if let Some(t) = self.timer.take() {
            ctx.cancel_timer(t);
        }
        if enabled {
            self.timer = Some(ctx.start_timer(first));
        } else {
            self.on = false;
            ctx.request_paint();
        }
    }
}

impl Widget for Blinker {
    fn on_timer(&mut self, ctx: &mut EventCtx, _timer: TimerId) {
        self.on = !self.on;
        ctx.request_paint();
        self.timer = Some(ctx.start_timer(Duration::from_millis(500)));
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let b = ctx.bounds();
        let colour = ctx.colour(if self.on { self.token } else { t::GROOVE }, ctx.state());
        ctx.rounded(b, b.w / 2.0, colour);
    }
}

/// A raster image with rounded corners.
pub struct Picture {
    pub image: ImageId,
}

impl Widget for Picture {
    fn paint(&mut self, ctx: &mut PaintCtx) {
        ctx.rounded_image(ctx.bounds(), self.image, 6.0);
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Image
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label("A colour swatch, decoded from a PNG");
    }
}

/// A name painted as text and typed over in place: a plain click that did not drag opens a field
/// over it (text that is not an object to select needs no selection first). Reports `Renamed`.
pub struct EditableName {
    name: String,
    press: Option<EditPress>,
    field: Option<WidgetId>,
    text: Option<TextLayout>,
}

#[derive(Debug)]
pub struct Renamed(pub String);

impl EditableName {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            press: None,
            field: None,
            text: None,
        }
    }

    fn style(theme: &Theme) -> TextStyle {
        theme.text(t::NAME, WidgetState::default())
    }
}

impl EditableName {
    fn open(&mut self, ctx: &mut zonus_ui::WidgetCtx) {
        if self.field.is_some() {
            return;
        }
        let options = FieldOptions {
            text_token: t::NAME,
            sit_out_clicks: true,
            ..FieldOptions::default()
        };
        let field = ctx.add_child(TextField::new(self.name.clone()).with_options(options));
        self.field = Some(field);
        ctx.focus_widget(field);
        ctx.request_layout();
    }
}

impl Widget for EditableName {
    fn accepts_focus(&self) -> bool {
        true
    }

    /// Return on a focused name opens the field, as a click does.
    fn on_key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) {
        if ctx.phase() == Phase::Target && e.is_press() && e.is_named(NamedKey::Enter) {
            self.open(ctx);
            ctx.set_handled();
        }
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if ctx.phase() != Phase::Target {
            return;
        }
        ctx.set_cursor(Some(CursorIcon::Text));
        match e.kind {
            PointerKind::Down(_) => self.press = Some(EditPress::new(e, true, true)),
            PointerKind::Up(_) => {
                let press = self.press.take();
                if press.is_some_and(|p| opens_field(&p, false)) {
                    self.open(ctx);
                }
            }
            _ => {}
        }
    }

    fn on_child_action(&mut self, ctx: &mut EventCtx, action: &Action) -> bool {
        if Some(action.source) != self.field {
            return false;
        }
        let done = match action.get::<FieldAction>() {
            Some(FieldAction::Committed { text, .. }) => {
                // The name rule (trimmed, never empty) is the app model's; the gallery mimics it.
                let name = text.trim();
                if !name.is_empty() && name != self.name {
                    self.name = name.to_owned();
                    self.text = None;
                    ctx.submit(Renamed(self.name.clone()));
                }
                true
            }
            Some(FieldAction::Cancelled) => true,
            _ => false,
        };
        if done && let Some(f) = self.field.take() {
            ctx.remove_child(f);
            ctx.request_layout();
            // Tab moves on, as Tab does; Return and Escape keep the focus on the name. A click
            // away went somewhere else, and keeps it.
            match action.get::<FieldAction>() {
                Some(FieldAction::Committed {
                    by: zonus_ui::CommitBy::Tab { backwards },
                    ..
                }) => ctx.focus_next(*backwards),
                Some(FieldAction::Committed {
                    by: zonus_ui::CommitBy::FocusLost,
                    ..
                }) => {}
                _ => ctx.request_focus(),
            }
        }
        true
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        if let Some(f) = self.field {
            ctx.place_child(f, Rect::new(0.0, 0.0, size.w, size.h));
        }
        if self.text.is_none() {
            let style = Self::style(ctx.theme());
            self.text = Some(ctx.text_layout(&self.name, &style, None));
            ctx.request_paint();
        }
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        if let Some(t) = &self.text {
            let y = ((ctx.size().h - t.height()) / 2.0).round();
            // On the field's text pixel, so nothing jumps when the field opens.
            ctx.text(t, Point::new(4.0, y));
        }
    }

    fn theme_changed(&mut self, ctx: &mut zonus_ui::WidgetCtx) {
        self.text = None;
        ctx.request_layout();
    }

    /// A button named by the name: pressing it, Return, a click, or an assistive technology's
    /// Click, opens the field that renames it.
    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Button
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label(self.name.as_str());
        node.set_description("Rename");
        node.add_action(accesskit::Action::Click);
    }

    fn on_access(&mut self, ctx: &mut EventCtx, request: &accesskit::ActionRequest) {
        if request.action == accesskit::Action::Click {
            self.open(ctx);
        }
    }
}

/// A send cable's socket, for the screen overlay: pressed and pulled, a cable runs from it to the
/// pointer over every window and the desktop between them, until the release (Zonus's send cable
/// between a mixer strip and a track header, in two windows).
#[derive(Default)]
pub struct CableSocket {
    pulling: bool,
}

/// The cable on the overlay, in screen coordinates.
struct Cable {
    from: Point,
    to: Point,
}

impl zonus_ui::ScreenPaint for Cable {
    fn paint(&mut self, ctx: &mut PaintCtx) {
        let colour = ctx.colour(t::CLIP, WidgetState::default());
        ctx.line(self.from, self.to, 3.0, colour);
        let end = Rect::new(self.to.x - 5.0, self.to.y - 5.0, 10.0, 10.0);
        ctx.rounded(end, 5.0, colour);
    }
}

impl Widget for CableSocket {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        let at = ctx.to_screen(ctx.local(e.pos));
        match e.kind {
            PointerKind::Down(zonus_ui::PointerButton::Primary) => {
                let s = ctx.size();
                let Some(from) = ctx.to_screen(Point::new(s.w / 2.0, s.h / 2.0)) else {
                    return;
                };
                ctx.show_screen_overlay(Cable {
                    from,
                    to: at.unwrap_or(from),
                });
                ctx.capture_pointer();
                self.pulling = true;
                ctx.set_handled();
            }
            PointerKind::Move if self.pulling => {
                if let Some(to) = at {
                    ctx.with_screen_overlay(|c: &mut Cable| c.to = to);
                }
            }
            PointerKind::Up(_) if self.pulling => {
                self.pulling = false;
                ctx.hide_screen_overlay();
                ctx.release_pointer();
                if let Some(p) = at {
                    println!("cable let go at {:.0},{:.0}", p.x, p.y);
                }
            }
            _ => {}
        }
    }

    fn on_capture_lost(&mut self, ctx: &mut EventCtx) {
        if std::mem::take(&mut self.pulling) {
            ctx.hide_screen_overlay();
        }
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let b = ctx.bounds();
        let ring = ctx.colour(t::CLIP, ctx.state());
        ctx.rounded(b, b.w / 2.0, ring);
        let inner = ctx.colour(t::GROOVE, ctx.state());
        ctx.rounded(b.inset(6.0), (b.w - 12.0) / 2.0, inner);
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Button
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label("Send cable");
    }
}

/// A button that opens a menu below it on its press, as `Button::opens_menu` does: a device's
/// preset menu. The choice is printed.
pub struct MenuButton {
    label: String,
    text: Option<TextLayout>,
}

impl MenuButton {
    pub fn new(label: &str) -> Self {
        Self {
            label: label.to_owned(),
            text: None,
        }
    }
}

impl Widget for MenuButton {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if e.kind == PointerKind::Down(zonus_ui::PointerButton::Primary) {
            let mut menu = zonus_ui::Menu::new();
            for (i, name) in ["Init", "Warm", "Bright", "Wide", "Tight", "Dark"]
                .iter()
                .enumerate()
            {
                menu = menu.command(zonus_ui::MenuCommand::new(i as u32, *name));
            }
            let s = ctx.size();
            ctx.show_menu(
                menu,
                Rect::new(0.0, 0.0, s.w, s.h),
                zonus_ui::Placement::Below,
            );
            ctx.set_handled();
        }
    }

    fn on_child_action(&mut self, _: &mut EventCtx, action: &Action) -> bool {
        if let Some(zonus_ui::MenuAction::Chosen(i)) = action.get::<zonus_ui::MenuAction>() {
            println!("preset chosen {i}");
            return true;
        }
        false
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, _: Size) {
        let style = ctx
            .theme()
            .text(zonus_ui::tokens::BUTTON_TEXT, WidgetState::default());
        self.text = Some(ctx.text_layout(&self.label, &style, None));
    }

    fn theme_changed(&mut self, ctx: &mut zonus_ui::WidgetCtx) {
        self.text = None;
        ctx.request_layout();
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let b = ctx.bounds();
        let face = ctx.colour(zonus_ui::tokens::BUTTON_TOP, ctx.state());
        ctx.rounded(b, 4.0, face);
        if let Some(t) = &self.text {
            let at = Point::new(
                ((b.w - t.width()) / 2.0).round(),
                ((b.h - t.height()) / 2.0).round(),
            );
            ctx.text(t, at);
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Button
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label(self.label.as_str());
    }
}
