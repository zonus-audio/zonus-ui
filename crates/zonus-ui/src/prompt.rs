//! `Prompt`: a popup asking for one line of text. A title, a message, a field
//! holding the text all selected, OK and Cancel. Enter is OK; Escape, Cancel and a press outside
//! are Cancel. The answer reaches the owner once, as `PromptAction`, and the prompt closes; what
//! the text means, and refusing it, is the app's.

use crate::buttons::{Button, ButtonAction};
use crate::ctx::{Action, EventCtx, LayoutCtx, MeasureCtx, PaintCtx, WidgetCtx};
use crate::display::Border;
use crate::event::Phase;
use crate::geom::{Point, Rect, Size};
use crate::keys::{KeyEvent, NamedKey};
use crate::text::TextLayout;
use crate::text_field::{CommitBy, FieldAction, FieldOptions, TextField};
use crate::theme::{WidgetState, tokens};
use crate::widget::{Widget, WidgetId};

const WIDTH: f32 = 280.0;
const PAD: f32 = 12.0;
const LINE: f32 = 18.0;
const FIELD: f32 = 26.0;
const BUTTON: Size = Size::new(76.0, 26.0);

/// What a prompt answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptAction {
    /// The text as typed, on Enter or OK.
    Committed(String),
    /// The text as typed, on Tab or Shift-Tab (`backwards`), from a prompt that asks for it
    /// (`tab_commits`): a rename going on to the next row's (lane G).
    Tabbed {
        text: String,
        backwards: bool,
    },
    Cancelled,
}

pub struct Prompt {
    title: String,
    message: String,
    text: String,
    field: Option<WidgetId>,
    ok: Option<WidgetId>,
    cancel: Option<WidgetId>,
    answered: bool,
    texts: Option<(TextLayout, TextLayout)>,
    /// Tab answers (`tab_commits`).
    tab: bool,
}

impl Prompt {
    /// A prompt titled `title`, saying `message`, its field holding `text`. Opened as a popup
    /// (`WidgetCtx::open_popup`).
    pub fn new(
        title: impl Into<String>,
        message: impl Into<String>,
        text: impl Into<String>,
    ) -> Self {
        Self {
            title: title.into(),
            message: message.into(),
            text: text.into(),
            field: None,
            ok: None,
            cancel: None,
            answered: false,
            texts: None,
            tab: false,
        }
    }

    /// Tab and Shift-Tab answer `PromptAction::Tabbed` and close it, rather than move the focus
    /// to its buttons.
    pub fn tab_commits(mut self) -> Self {
        self.tab = true;
        self
    }

    /// Answers once and closes.
    fn answer(&mut self, ctx: &mut WidgetCtx, a: PromptAction) {
        if std::mem::replace(&mut self.answered, true) {
            return;
        }
        ctx.submit(a);
        let me = ctx.id();
        ctx.close_popup(me);
    }

    fn field_text(&self, ctx: &mut WidgetCtx) -> String {
        self.field
            .and_then(|f| crate::passes::with::<TextField, _>(ctx, f, |t, _| t.text()))
            .unwrap_or_default()
    }
}

impl Widget for Prompt {
    fn accepts_focus(&self) -> bool {
        true
    }

    fn on_child_action(&mut self, ctx: &mut EventCtx, action: &Action) -> bool {
        if let Some(f) = action.get::<FieldAction>() {
            match f {
                FieldAction::Committed {
                    text,
                    by: CommitBy::Enter,
                } => self.answer(ctx, PromptAction::Committed(text.clone())),
                FieldAction::Committed {
                    text,
                    by: CommitBy::Tab { backwards },
                } if self.tab => {
                    let a = PromptAction::Tabbed {
                        text: text.clone(),
                        backwards: *backwards,
                    };
                    self.answer(ctx, a);
                }
                FieldAction::Cancelled => self.answer(ctx, PromptAction::Cancelled),
                _ => {}
            }
            return true;
        }
        if action.get::<ButtonAction>().is_some() {
            if Some(action.source) == self.ok {
                let text = self.field_text(ctx);
                self.answer(ctx, PromptAction::Committed(text));
            } else if Some(action.source) == self.cancel {
                self.answer(ctx, PromptAction::Cancelled);
            }
            return true;
        }
        false
    }

    fn on_key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) {
        if ctx.phase() != Phase::Capture && e.is_press() && e.is_named(NamedKey::Escape) {
            ctx.set_handled();
            self.answer(ctx, PromptAction::Cancelled);
        }
    }

    /// Closed by a press outside: Cancel.
    fn on_popup_closed(&mut self, ctx: &mut EventCtx, popup: WidgetId) {
        if popup == ctx.id() && !self.answered {
            self.answered = true;
            ctx.submit(PromptAction::Cancelled);
        }
    }

    fn measure(
        &mut self,
        _: &mut MeasureCtx,
        _: taffy::Size<Option<f32>>,
        _: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        Size::new(
            WIDTH,
            PAD + LINE + 4.0 + LINE + 8.0 + FIELD + PAD + BUTTON.h + PAD,
        )
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        if self.field.is_none() {
            let options = FieldOptions {
                select_all_on_focus: true,
                sit_out_clicks: true,
                ..FieldOptions::default()
            };
            let field = ctx.add_child(TextField::new(self.text.clone()).with_options(options));
            self.field = Some(field);
            self.cancel = Some(ctx.add_child(Button::new("Cancel")));
            self.ok = Some(ctx.add_child(Button::new("OK")));
            ctx.focus_widget(field);
        }
        let y = PAD + LINE + 4.0 + LINE + 8.0;
        if let Some(f) = self.field {
            ctx.place_child(f, Rect::new(PAD, y, size.w - 2.0 * PAD, FIELD));
        }
        let by = y + FIELD + PAD;
        let right = size.w - PAD;
        if let Some(ok) = self.ok {
            ctx.place_child(ok, Rect::new(right - BUTTON.w, by, BUTTON.w, BUTTON.h));
        }
        if let Some(c) = self.cancel {
            ctx.place_child(
                c,
                Rect::new(right - 2.0 * BUTTON.w - 8.0, by, BUTTON.w, BUTTON.h),
            );
        }
        let s = WidgetState::default();
        let mut title = ctx.theme().text(tokens::TEXT_BODY, s);
        title.weight = 600.0;
        let body = ctx.theme().text(tokens::TEXT_BODY, s);
        let max = Some(size.w - 2.0 * PAD);
        self.texts = Some((
            ctx.text_layout(&self.title, &title, max),
            ctx.text_layout(&self.message, &body, max),
        ));
        ctx.request_paint();
    }

    fn theme_changed(&mut self, ctx: &mut WidgetCtx) {
        self.texts = None;
        ctx.request_layout();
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
        if let Some((title, message)) = &self.texts {
            ctx.text(title, Point::new(PAD, PAD));
            ctx.text(message, Point::new(PAD, PAD + LINE + 4.0));
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Dialog
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label(self.title.as_str());
        node.set_description(self.message.as_str());
    }
}
