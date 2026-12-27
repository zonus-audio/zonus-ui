//! `TextField`: one line of editable text, on parley's `PlainEditor`.
//!
//! It is the field of in-place editing:
//! opened over painted text, it hands the caller raw text and the caller decides what
//! it means. Its rules:
//!
//! - **The only way to lose what was typed is Escape.** Return, Tab and a click away (losing the
//!   focus) commit; Escape cancels.
//! - **One field at a time** follows from the focus: focusing another field takes it from this one,
//!   which commits.
//! - **It sits out the clicks right after it opens** (`FieldOptions::sit_out_clicks`): the
//!   double-click that opened a field over a name lands in it, and must not select one word.
//! - **Keys it knows stay in it; ⌘ shortcuts it does not know go on to the app.**
//!
//! Key handling, undo and the clipboard are in `text_edit.rs`.

use std::time::Instant;

use crate::ctx::{EventCtx, LayoutCtx, MeasureCtx, PaintCtx, WidgetCtx};
use crate::dispatch::MULTI_CLICK_INTERVAL;
use crate::display::{Border, Colour};
use crate::event::{CursorIcon, Phase, PointerButton, PointerEvent, PointerKind};
use crate::geom::{Point, Rect, Size};
use crate::keys::{ImeEvent, KeyEvent};
use crate::text::{TextLayout, TextStyle};
use crate::text_edit::Undo;
use crate::theme::{WidgetState, tokens};
use crate::timer::TimerId;
use crate::widget::Widget;

const CARET_W: f32 = 1.5;
const BLINK: std::time::Duration = std::time::Duration::from_millis(530);

/// How a field behaves.
#[derive(Debug, Clone)]
pub struct FieldOptions {
    /// Select the whole text when the field gets the focus, so typing replaces it.
    pub select_all_on_focus: bool,
    /// Ignore presses within the double-click interval after the focus arrived.
    pub sit_out_clicks: bool,
    /// Only these characters are typed or pasted.
    pub allowed: Option<fn(char) -> bool>,
    /// At most this many characters.
    pub max_length: Option<usize>,
    /// Centre the text while it is narrower than the field (a value), rather than start it at the
    /// left (a name).
    pub centred: bool,
    /// What is being typed, dimmed before the text: "Clip BPM".
    pub caption: Option<String>,
    /// Shown dimmed where the text goes while the field is empty: "Search effects…" (lane G).
    pub placeholder: Option<String>,
    /// The text style token the field types in (the theme's `field.text` by default). A field
    /// opened over a value uses the value's, so nothing changes size when it appears.
    pub text_token: &'static str,
    /// Up and Down go to the app as `FieldAction::Navigate`, not to the caret: a picker's field
    /// that moves through its matches while it filters them.
    pub navigation_keys: bool,
    /// Enter commits and the field stays, its text selected for the next query (a picker that
    /// adds one match after another); Escape and Tab still end it.
    pub stay_open: bool,
}

impl Default for FieldOptions {
    fn default() -> Self {
        Self {
            select_all_on_focus: true,
            sit_out_clicks: false,
            allowed: None,
            max_length: None,
            centred: false,
            caption: None,
            placeholder: None,
            text_token: tokens::FIELD_TEXT,
            navigation_keys: false,
            stay_open: false,
        }
    }
}

/// How a field was committed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitBy {
    Enter,
    /// Tab, or Shift-Tab (`backwards`): the caller may open the next field.
    Tab {
        backwards: bool,
    },
    /// A click away, or the focus going to something else.
    FocusLost,
}

/// What a field reports, through `Ui::take_actions`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldAction {
    /// The text as typed; trimming and checking it is the caller's.
    Committed {
        text: String,
        by: CommitBy,
    },
    Cancelled,
    /// The text changed while being typed (for live filters).
    Edited(String),
    /// Up (-1) or Down (+1), with `FieldOptions::navigation_keys`.
    Navigate(i32),
}

pub struct TextField {
    pub(crate) editor: parley::PlainEditor<Colour>,
    /// The text style and padding, from the theme at the last layout.
    pub(crate) style: TextStyle,
    pad: f32,
    pub(crate) options: FieldOptions,
    pub(crate) undo: Undo,
    pub(crate) style_dirty: bool,
    /// Committed or cancelled: the field ignores input until the caller takes it away.
    pub(crate) done: bool,
    focused: bool,
    focused_at: Option<Instant>,
    dragging: bool,
    caret_on: bool,
    blink: Option<TimerId>,
    /// How far the text is scrolled left to keep the caret in view.
    scroll: f32,
    caption: Option<TextLayout>,
    placeholder: Option<TextLayout>,
}

impl TextField {
    pub fn new(text: impl Into<String>) -> Self {
        let style = TextStyle::default();
        let mut editor = parley::PlainEditor::new(style.size);
        editor.set_text(&text.into());
        editor.set_width(None);
        Self {
            editor,
            style,
            pad: 4.0,
            options: FieldOptions::default(),
            undo: Undo::default(),
            style_dirty: true,
            done: false,
            focused: false,
            focused_at: None,
            dragging: false,
            caret_on: false,
            blink: None,
            scroll: 0.0,
            caption: None,
            placeholder: None,
        }
    }

    pub fn with_options(mut self, options: FieldOptions) -> Self {
        self.options = options;
        self
    }

    /// The text, without anything still being composed.
    pub fn text(&self) -> String {
        match self.editor.raw_compose() {
            Some(range) => {
                let raw = self.editor.raw_text();
                format!("{}{}", &raw[..range.start], &raw[range.end..])
            }
            None => self.editor.raw_text().to_owned(),
        }
    }

    pub fn is_composing(&self) -> bool {
        self.editor.is_composing()
    }

    /// Replaces the text, as the caller's model changed it; not an undo step.
    pub fn set_text(&mut self, ctx: &mut WidgetCtx, text: &str) {
        self.editor.set_text(text);
        ctx.shared.text.refresh(&mut self.editor);
        self.changed(ctx, false);
    }

    /// The text's top left inside the field.
    pub(crate) fn origin(&self, size: Size) -> Point {
        let line = self
            .editor
            .try_layout()
            .map_or(self.style.size, |l| l.height());
        let caption = self.caption.as_ref().map_or(0.0, |c| c.width() + 6.0);
        let width = self.editor.try_layout().map_or(0.0, |l| l.width());
        let room = size.w - 2.0 * self.pad - caption;
        let x = if self.options.centred && width < room {
            self.pad + caption + (room - width) / 2.0
        } else {
            self.pad + caption - self.scroll
        };
        Point::new(x, ((size.h - line) / 2.0).round())
    }

    /// The caret's box in the field's coordinates.
    pub(crate) fn caret_rect(&self, size: Size) -> Option<Rect> {
        let b = self.editor.cursor_geometry(CARET_W)?;
        let o = self.origin(size);
        Some(Rect::new(
            o.x + b.x0 as f32,
            o.y + b.y0 as f32,
            (b.x1 - b.x0) as f32,
            (b.y1 - b.y0) as f32,
        ))
    }

    /// After an edit or a caret move: keep the caret in view, show it, tell the IME where it is,
    /// and repaint. `edited` also reports the new text.
    pub(crate) fn changed(&mut self, ctx: &mut WidgetCtx, edited: bool) {
        self.caret_on = true;
        self.follow_caret(ctx);
        if edited {
            ctx.submit(FieldAction::Edited(self.text()));
        }
        ctx.request_paint();
        ctx.request_access();
    }

    /// Scrolls just enough to show the caret, and tells the IME where it is. Before the field's
    /// first layout it has no size, and both would be computed against nothing: a field focused as
    /// it opens (in place, over a name) scrolled its whole text out of view. They wait for
    /// `layout`, which calls this again.
    fn follow_caret(&mut self, ctx: &mut WidgetCtx) {
        let size = ctx.size();
        if size.w <= 0.0 || size.h <= 0.0 {
            return;
        }
        let caption = self.caption.as_ref().map_or(0.0, |c| c.width() + 6.0);
        let room = (size.w - 2.0 * self.pad - caption).max(0.0);
        if let Some(b) = self.editor.cursor_geometry(CARET_W) {
            let (x0, x1) = (b.x0 as f32, b.x1 as f32);
            if x1 - self.scroll > room {
                self.scroll = x1 - room;
            }
            if x0 - self.scroll < 0.0 {
                self.scroll = x0;
            }
        }
        // Never scroll further than the text needs: a short text always starts at the padding.
        let width = self.editor.try_layout().map_or(0.0, |l| l.width());
        self.scroll = self.scroll.clamp(0.0, (width + CARET_W - room).max(0.0));
        if self.focused && !self.done {
            let area = self.caret_rect(size);
            ctx.set_ime_area(area);
        }
    }

    pub(crate) fn finish(&mut self, ctx: &mut WidgetCtx, action: FieldAction, resign: bool) {
        if self.done {
            return;
        }
        if self.editor.is_composing() {
            ctx.shared.text.driver(&mut self.editor).finish_compose();
        }
        self.done = true;
        ctx.submit(action);
        if resign {
            ctx.resign_focus();
        }
    }

    fn restart_blink(&mut self, ctx: &mut WidgetCtx) {
        if let Some(t) = self.blink.take() {
            ctx.cancel_timer(t);
        }
        self.caret_on = true;
        self.blink = Some(ctx.start_timer(BLINK));
    }

    fn local_text_point(&self, ctx: &EventCtx, pos: Point) -> (f32, f32) {
        let local = ctx.local(pos);
        let o = self.origin(ctx.size());
        (local.x - o.x, local.y - o.y)
    }
}

impl Widget for TextField {
    fn accepts_focus(&self) -> bool {
        true
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if ctx.phase() != Phase::Target || self.done {
            return;
        }
        ctx.set_cursor(Some(CursorIcon::Text));
        match e.kind {
            PointerKind::Down(PointerButton::Primary) => {
                ctx.set_handled();
                let sitting_out = self.options.sit_out_clicks
                    && self.focused_at.is_some_and(|t| {
                        ctx.now().saturating_duration_since(t) < MULTI_CLICK_INTERVAL
                    });
                if sitting_out {
                    return;
                }
                if !ctx.has_focus() {
                    ctx.request_focus();
                }
                let (x, y) = self.local_text_point(ctx, e.pos);
                let mut d = ctx.shared.text.driver(&mut self.editor);
                match e.click_count {
                    1 if e.modifiers.shift => d.shift_click_extension(x, y),
                    1 => d.move_to_point(x, y),
                    2 => d.select_word_at_point(x, y),
                    _ => d.select_all(),
                }
                self.dragging = true;
                ctx.capture_pointer();
                self.changed(ctx, false);
            }
            PointerKind::Move if self.dragging => {
                let (x, y) = self.local_text_point(ctx, e.pos);
                ctx.shared
                    .text
                    .driver(&mut self.editor)
                    .extend_selection_to_point(x, y);
                self.changed(ctx, false);
            }
            PointerKind::Up(PointerButton::Primary) => self.dragging = false,
            _ => {}
        }
    }

    fn on_key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) {
        if ctx.phase() != Phase::Target || self.done || !e.is_press() {
            return;
        }
        if self.handle_key(ctx, e) {
            ctx.set_handled();
            self.restart_blink(ctx);
        }
    }

    fn on_ime(&mut self, ctx: &mut EventCtx, e: &ImeEvent) {
        if self.done {
            return;
        }
        let mut d = ctx.shared.text.driver(&mut self.editor);
        match e {
            ImeEvent::Preedit { text, cursor } if !text.is_empty() => d.set_compose(text, *cursor),
            ImeEvent::Preedit { .. } | ImeEvent::Enabled | ImeEvent::Disabled => d.clear_compose(),
            ImeEvent::Commit(text) => {
                d.clear_compose();
                self.insert(ctx, text);
                return;
            }
        }
        self.changed(ctx, false);
    }

    fn on_focus(&mut self, ctx: &mut EventCtx, focused: bool) {
        self.focused = focused;
        if focused {
            self.focused_at = Some(ctx.now());
            if self.options.select_all_on_focus {
                ctx.shared.text.driver(&mut self.editor).select_all();
            }
            self.restart_blink(ctx);
            self.changed(ctx, false);
        } else {
            if let Some(t) = self.blink.take() {
                ctx.cancel_timer(t);
            }
            self.caret_on = false;
            self.dragging = false;
            let text = self.text();
            self.finish(
                ctx,
                FieldAction::Committed {
                    text,
                    by: CommitBy::FocusLost,
                },
                false,
            );
            ctx.request_paint();
        }
    }

    fn theme_changed(&mut self, ctx: &mut WidgetCtx) {
        self.style_dirty = true;
        ctx.request_layout();
    }

    fn on_timer(&mut self, ctx: &mut EventCtx, _timer: TimerId) {
        if ctx.has_focus() && !self.done {
            self.caret_on = !self.caret_on;
            self.blink = Some(ctx.start_timer(BLINK));
            ctx.request_paint();
        }
    }

    fn measure(
        &mut self,
        ctx: &mut MeasureCtx,
        known: taffy::Size<Option<f32>>,
        _available: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        let state = WidgetState::default();
        let style = ctx.theme().text(self.options.text_token, state);
        let pad = ctx.theme().metric(tokens::FIELD_PADDING, state);
        let line = ctx.text_layout("Ag", &style, None).height();
        Size::new(
            known.width.unwrap_or(120.0),
            known.height.unwrap_or((line + 2.0 * pad).ceil()),
        )
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, _size: Size) {
        if self.style_dirty {
            let state = WidgetState::default();
            self.style = ctx.theme().text(self.options.text_token, state);
            self.pad = ctx.theme().metric(tokens::FIELD_PADDING, state);
            let caption_style = TextStyle {
                size: self.style.size,
                ..ctx.theme().text(tokens::FIELD_CAPTION, state)
            };
            ctx.shared.text.style_editor(&mut self.editor, &self.style);
            self.editor.set_scale(1.0);
            self.style_dirty = false;
            self.caption = self
                .options
                .caption
                .as_deref()
                .map(|c| ctx.shared.text.layout(c, &caption_style, None));
            self.placeholder = self
                .options
                .placeholder
                .as_deref()
                .map(|p| ctx.shared.text.layout(p, &caption_style, None));
        }
        ctx.shared.text.refresh(&mut self.editor);
        self.follow_caret(ctx);
        ctx.request_paint();
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let b = ctx.bounds();
        // The accent edge says where typing goes; a resting field has a quiet one.
        let state = WidgetState {
            focused: self.focused && !self.done,
            ..ctx.state()
        };
        let radius = ctx.theme().metric(tokens::FIELD_RADIUS, state);
        let edge = Border {
            width: 1.0,
            colour: ctx.colour(tokens::FIELD_BORDER, state),
        };
        ctx.bordered(b, radius, ctx.colour(tokens::FIELD_BACKGROUND, state), edge);
        let Some(layout) = self.editor.try_layout() else {
            return;
        };
        let origin = self.origin(ctx.size());
        if let Some(caption) = &self.caption {
            ctx.text(caption, Point::new(self.pad, origin.y));
        }
        ctx.push_clip(b.inset(1.0), (radius - 1.0).max(0.0));
        for (r, _) in self.editor.selection_geometry() {
            let r = Rect::new(
                origin.x + r.x0 as f32,
                origin.y + r.y0 as f32,
                (r.x1 - r.x0) as f32,
                (r.y1 - r.y0) as f32,
            );
            ctx.fill(r, ctx.colour(tokens::FIELD_SELECTION, state));
        }
        ctx.text(&TextLayout::from_parley(layout.clone()), origin);
        if let Some(p) = &self.placeholder
            && self.editor.raw_text().is_empty()
        {
            // A centred field centres it too, as its text would be.
            let x = if self.options.centred {
                origin.x - p.width() / 2.0
            } else {
                origin.x
            };
            ctx.text(p, Point::new(x, origin.y));
        }
        // Always one caret primitive, transparent while blinked off, so the count stays the same.
        let caret = if self.caret_on && !self.done && self.editor.raw_selection().is_collapsed() {
            ctx.colour(tokens::FIELD_CARET, state)
        } else {
            Colour::TRANSPARENT
        };
        if let Some(c) = self.caret_rect(ctx.size()) {
            ctx.fill(c, caret);
        }
        ctx.pop_clip();
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::TextInput
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_value(self.text());
        if let Some(c) = &self.options.caption {
            node.set_label(c.as_str());
        }
        if let Some(p) = &self.options.placeholder {
            node.set_placeholder(p.as_str());
        }
    }
}
