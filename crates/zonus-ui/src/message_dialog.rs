//! `MessageDialog`: the toolkit's own alert (lane A, 2026-10-24, the user: "draw our own dialogs,
//! not the system's"). A level (info, warning, error), a title, wrapped text and one to three
//! buttons on a panel centred over its window, on a scrim that covers the window and takes every
//! press, wheel and key (but Tab, which goes round the dialog's buttons) until it answers.
//! Return is the default button (the right one), whatever has the focus; Escape, or the dialog
//! closed by the app, is no button. The answer reaches the owner once, as
//! `DialogAction::Answered`, and the dialog closes.
//!
//! It answers by an action, not by returning: the event loop cannot be run again from inside one
//! of its handlers, so a toolkit-drawn dialog cannot be waited for (`Shell::alert`'s platform
//! dialog can, as the platform runs its own modal loop).

use crate::buttons::{Button, ButtonAction};
use crate::ctx::{Action, EventCtx, LayoutCtx, MeasureCtx, PaintCtx, WidgetCtx};
use crate::display::Border;
use crate::event::{Phase, PointerEvent};
use crate::geom::{Point, Rect, Size};
use crate::keys::{KeyEvent, NamedKey};
use crate::popup::Placement;
use crate::text::TextLayout;
use crate::theme::{WidgetState, tokens};
use crate::ui::{Ui, WindowKey};
use crate::widget::{Widget, WidgetId};

const WIDTH: f32 = 400.0;
const PAD: f32 = 16.0;
const MARK: f32 = 28.0;
const GAP: f32 = 12.0;
const BUTTON: Size = Size::new(96.0, 28.0);
const BUTTON_GAP: f32 = 8.0;

/// What a dialog is about: its mark's colour and glyph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogLevel {
    Info,
    Warning,
    Error,
}

/// What a dialog answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogAction {
    /// The button chosen (by its index, left to right), or `None`: Escape, or the dialog closed.
    Answered(Option<usize>),
}

pub struct MessageDialog {
    level: DialogLevel,
    title: String,
    body: String,
    labels: Vec<String>,
    default: usize,
    buttons: Vec<WidgetId>,
    answered: bool,
    native_scrim: bool,
    texts: Option<(TextLayout, TextLayout, TextLayout)>,
    panel: Rect,
}

impl MessageDialog {
    /// A dialog with one OK button.
    pub fn new(level: DialogLevel, title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            level,
            title: title.into(),
            body: body.into(),
            labels: vec!["OK".into()],
            default: 0,
            buttons: Vec::new(),
            answered: false,
            native_scrim: false,
            texts: None,
            panel: Rect::ZERO,
        }
    }

    /// One to three buttons, left to right; the last (the right one) is the default.
    pub fn with_buttons(mut self, labels: &[&str]) -> Self {
        self.labels = labels.iter().take(3).map(|l| l.to_string()).collect();
        if self.labels.is_empty() {
            self.labels.push("OK".into());
        }
        self.default = self.labels.len() - 1;
        self
    }

    /// Another default button than the right one.
    pub fn with_default(mut self, index: usize) -> Self {
        self.default = index.min(self.labels.len() - 1);
        self
    }

    /// Answers once and closes.
    fn answer(&mut self, ctx: &mut WidgetCtx, a: Option<usize>) {
        if std::mem::replace(&mut self.answered, true) {
            return;
        }
        ctx.submit(DialogAction::Answered(a));
        let me = ctx.id();
        ctx.close_popup(me);
    }

    fn level_token(&self) -> &'static str {
        match self.level {
            DialogLevel::Info => tokens::DIALOG_INFO,
            DialogLevel::Warning => tokens::DIALOG_WARNING,
            DialogLevel::Error => tokens::DIALOG_ERROR,
        }
    }
}

impl Ui {
    /// The newest live dialog across the application's windows, including its owner.
    pub fn active_dialog(&self) -> Option<(WindowKey, WidgetId)> {
        self.shared
            .popups
            .iter()
            .rev()
            .find_map(|p| self.widget::<MessageDialog>(p.id).map(|_| (p.window, p.id)))
    }

    /// The panel of dialog `id`, in its window's coordinates; None for any other widget.
    pub(crate) fn dialog_panel(&self, id: WidgetId) -> Option<Rect> {
        let dialog = self.widget::<MessageDialog>(id)?;
        Some(dialog.panel.translate(self.tree.get(id)?.rect.origin()))
    }

    /// The adapter draws the scrim in each native window, underneath the floating panel.
    pub fn set_native_scrim(&mut self, id: WidgetId, native: bool) {
        if self
            .widget::<MessageDialog>(id)
            .is_some_and(|d| d.native_scrim != native)
        {
            self.with_widget(id, |d: &mut MessageDialog, ctx| {
                d.native_scrim = native;
                ctx.request_paint();
            });
        }
    }

    /// Shows `dialog` over `window`, owned by its root, so its answer reaches the app
    /// (`Ui::take_actions`). The dialog's id; `None` if there is no such window.
    pub fn show_dialog(&mut self, window: WindowKey, dialog: MessageDialog) -> Option<WidgetId> {
        let root = self.root(window)?;
        self.open_popup(root, dialog, Rect::ZERO, Placement::At)
    }
}

impl Widget for MessageDialog {
    fn modal(&self) -> bool {
        true
    }

    fn on_child_action(&mut self, ctx: &mut EventCtx, action: &Action) -> bool {
        if action.get::<ButtonAction>().is_some() {
            if let Some(i) = self.buttons.iter().position(|&b| b == action.source) {
                self.answer(ctx, Some(i));
            }
            return true;
        }
        false
    }

    /// The scrim takes every press and wheel that its buttons do not, and a press on it keeps the
    /// keyboard in the dialog.
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if ctx.phase() == Phase::Capture {
            return;
        }
        ctx.set_handled();
        if ctx.phase() == Phase::Target
            && matches!(e.kind, crate::event::PointerKind::Down(_))
            && let Some(&b) = self.buttons.get(self.default)
        {
            ctx.focus_widget(b);
        }
    }

    fn on_key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) {
        if !e.is_press() {
            if ctx.phase() != Phase::Capture {
                ctx.set_handled();
            }
            return;
        }
        if ctx.phase() == Phase::Capture {
            // Return is the default button and Escape no button, whatever has the focus.
            if e.is_named(NamedKey::Enter) {
                ctx.set_handled();
                self.answer(ctx, Some(self.default));
            } else if e.is_named(NamedKey::Escape) {
                ctx.set_handled();
                self.answer(ctx, None);
            }
            return;
        }
        // Nothing gets past it, shortcuts included; Tab still moves the focus among its buttons.
        if !e.is_named(NamedKey::Tab) {
            ctx.set_handled();
        }
    }

    /// Closed by the app: no button.
    fn on_popup_closed(&mut self, ctx: &mut EventCtx, popup: WidgetId) {
        if popup == ctx.id() && !self.answered {
            self.answered = true;
            ctx.submit(DialogAction::Answered(None));
        }
    }

    /// The whole window: the popup layer keeps it inside the window.
    fn measure(
        &mut self,
        _: &mut MeasureCtx,
        _: taffy::Size<Option<f32>>,
        _: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        Size::new(1.0e6, 1.0e6)
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        if self.buttons.is_empty() {
            for (i, label) in self.labels.iter().enumerate() {
                let mut b = Button::new(label.clone());
                if i == self.default {
                    b = b.face_token(tokens::BUTTON_LATCHED);
                }
                self.buttons.push(ctx.add_child(b));
            }
            ctx.focus_widget(self.buttons[self.default]);
        }
        let s = WidgetState::default();
        let mut title = ctx.theme().text(tokens::TEXT_BODY, s);
        title.weight = 700.0;
        let body = ctx.theme().text(tokens::TEXT_BODY, s);
        let mut glyph = title.clone();
        glyph.colour = crate::readable_ink(
            ctx.theme().colour(self.level_token(), s),
            ctx.theme().colour(tokens::WINDOW, s),
            body.colour,
        );
        // Each button as wide as its label needs, never narrower than the usual one, and the panel
        // wide enough for the row of them: a long label is not cut ("One After Another").
        let fit = taffy::Size {
            width: taffy::AvailableSpace::MaxContent,
            height: taffy::AvailableSpace::MaxContent,
        };
        let widths: Vec<f32> = (self.buttons.clone().into_iter())
            .map(|id| ctx.measure_child(id, fit).w.ceil().max(BUTTON.w))
            .collect();
        let row = widths.iter().sum::<f32>() + BUTTON_GAP * widths.len().saturating_sub(1) as f32;
        let width = WIDTH
            .max(row + 2.0 * PAD)
            .min(size.w - 2.0 * PAD)
            .max(BUTTON.w + 2.0 * PAD);
        let text_w = (width - 3.0 * PAD - MARK).max(40.0);
        let t = ctx.text_layout(&self.title, &title, Some(text_w));
        let b = ctx.text_layout(&self.body, &body, Some(text_w));
        let mark = match self.level {
            DialogLevel::Info => "i",
            DialogLevel::Warning | DialogLevel::Error => "!",
        };
        let g = ctx.text_layout(mark, &glyph, None);
        let words = (t.height() + 6.0 + b.height()).max(MARK);
        let height = PAD + words + GAP + BUTTON.h + PAD;
        self.panel = Rect::new(
            ((size.w - width) / 2.0).round(),
            ((size.h - height) / 2.0).round(),
            width,
            height,
        );
        let mut right = self.panel.right() - PAD;
        let y = self.panel.bottom() - PAD - BUTTON.h;
        for (&id, &w) in self.buttons.clone().iter().zip(&widths).rev() {
            ctx.place_child(id, Rect::new(right - w, y, w, BUTTON.h));
            right -= w + BUTTON_GAP;
        }
        self.texts = Some((t, b, g));
        ctx.request_paint();
    }

    fn theme_changed(&mut self, ctx: &mut WidgetCtx) {
        self.texts = None;
        ctx.request_layout();
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let s = WidgetState::default();
        if !self.native_scrim {
            ctx.fill(ctx.bounds(), ctx.colour(tokens::DIALOG_SCRIM, s));
        }
        let p = self.panel;
        let shadow = ctx.colour(tokens::MENU_SHADOW, s);
        ctx.shadow(p.translate(Point::new(0.0, 4.0)), 8.0, 12.0, shadow);
        let border = Border {
            width: 1.0,
            colour: ctx.colour(tokens::MENU_BORDER, s),
        };
        ctx.bordered(p, 8.0, ctx.colour(tokens::MENU_BACKGROUND, s), border);
        let mark = Rect::new(p.x + PAD, p.y + PAD, MARK, MARK);
        ctx.rounded(mark, MARK / 2.0, ctx.colour(self.level_token(), s));
        if let Some((title, body, glyph)) = &self.texts {
            ctx.text(
                glyph,
                Point::new(
                    (mark.x + (MARK - glyph.width()) / 2.0).round(),
                    (mark.y + (MARK - glyph.height()) / 2.0).round(),
                ),
            );
            let x = mark.right() + PAD;
            ctx.text(title, Point::new(x, p.y + PAD));
            ctx.text(body, Point::new(x, p.y + PAD + title.height() + 6.0));
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Dialog
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label(self.title.as_str());
        node.set_description(self.body.as_str());
        node.set_modal();
    }
}
