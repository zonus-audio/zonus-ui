//! The text field's keys, its undo, and the clipboard.
//!
//! Keys follow each platform's conventions (`platform/`): the word modifier is Option on macOS and
//! Ctrl elsewhere; ⌘-arrows go to the line's ends on macOS; redo is ⇧⌘Z, and also Ctrl+Y off macOS.
//! Undo in the field is the field's own and never reaches the project: a run of typing is one step,
//! a run of deleting another, and anything else (a paste, a cut, a word deleted) a step of its own.

use crate::ctx::WidgetCtx;
use crate::keys::{Key, KeyEvent, NamedKey};
use crate::platform::{REDO_WITH_Y, WORD_MODIFIER_IS_ALT};
use crate::text_field::{CommitBy, FieldAction, TextField};

/// What an edit was, for grouping undo steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditKind {
    Typing,
    Deleting,
    Other,
}

#[derive(Debug, Clone, PartialEq)]
struct Snapshot {
    text: String,
    anchor: usize,
    focus: usize,
}

#[derive(Debug, Default)]
pub(crate) struct Undo {
    back: Vec<Snapshot>,
    forward: Vec<Snapshot>,
    last: Option<EditKind>,
}

impl TextField {
    fn snapshot(&self) -> Snapshot {
        let s = self.editor.raw_selection();
        Snapshot {
            text: self.editor.raw_text().to_owned(),
            anchor: s.anchor().index(),
            focus: s.focus().index(),
        }
    }

    /// Records the state before an edit of `kind`, unless it continues a run of the same kind.
    fn before_edit(&mut self, kind: EditKind) {
        if kind == EditKind::Other || self.undo.last != Some(kind) {
            let snap = self.snapshot();
            self.undo.back.push(snap);
        }
        self.undo.forward.clear();
        self.undo.last = Some(kind);
    }

    fn restore(&mut self, ctx: &mut WidgetCtx, snap: Snapshot) {
        self.editor.set_text(&snap.text);
        ctx.shared.text.refresh(&mut self.editor);
        ctx.shared
            .text
            .driver(&mut self.editor)
            .select_byte_range(snap.anchor, snap.focus);
        self.undo.last = None;
        self.changed(ctx, true);
    }

    fn undo(&mut self, ctx: &mut WidgetCtx) {
        if let Some(snap) = self.undo.back.pop() {
            let now = self.snapshot();
            self.undo.forward.push(now);
            self.restore(ctx, snap);
        }
    }

    fn redo(&mut self, ctx: &mut WidgetCtx) {
        if let Some(snap) = self.undo.forward.pop() {
            let now = self.snapshot();
            self.undo.back.push(now);
            self.restore(ctx, snap);
        }
    }

    /// Inserts typed, pasted or composed text over the selection, keeping only the allowed
    /// characters, no line breaks (a line break becomes a space), and no more than the maximum
    /// length.
    pub(crate) fn insert(&mut self, ctx: &mut WidgetCtx, text: &str) {
        self.insert_as(ctx, text, EditKind::Typing);
    }

    fn insert_as(&mut self, ctx: &mut WidgetCtx, text: &str, kind: EditKind) {
        let one_line = text.replace("\r\n", " ").replace(['\n', '\r'], " ");
        let mut clean: String = one_line
            .chars()
            .filter(|c| !c.is_control() && self.options.allowed.is_none_or(|ok| ok(*c)))
            .collect();
        if let Some(max) = self.options.max_length {
            let selected = self.editor.selected_text().map_or(0, |s| s.chars().count());
            let room = max.saturating_sub(self.text().chars().count() - selected);
            clean = clean.chars().take(room).collect();
        }
        if clean.is_empty() {
            return;
        }
        self.before_edit(kind);
        ctx.shared
            .text
            .driver(&mut self.editor)
            .insert_or_replace_selection(&clean);
        self.changed(ctx, true);
    }

    fn copy(&mut self, ctx: &mut WidgetCtx) -> bool {
        match self.editor.selected_text().map(str::to_owned) {
            Some(t) if !t.is_empty() => {
                ctx.set_clipboard_text(&t);
                true
            }
            _ => false,
        }
    }

    /// Handles a key press; returns whether the field took it.
    pub(crate) fn handle_key(&mut self, ctx: &mut WidgetCtx, e: &KeyEvent) -> bool {
        let m = e.modifiers;
        let command = m.command();
        let word = if WORD_MODIFIER_IS_ALT { m.alt } else { m.ctrl };
        // ⌘-arrows go to the line's ends on macOS, where ⌘ is not the word modifier.
        let line = command && WORD_MODIFIER_IS_ALT;
        let extend = m.shift;
        match &e.key {
            Key::Named(k @ (NamedKey::ArrowUp | NamedKey::ArrowDown))
                if self.options.navigation_keys =>
            {
                let step = if *k == NamedKey::ArrowUp { -1 } else { 1 };
                ctx.submit(FieldAction::Navigate(step));
            }
            Key::Named(NamedKey::Enter) if self.options.stay_open => {
                let text = self.text();
                ctx.submit(FieldAction::Committed {
                    text,
                    by: CommitBy::Enter,
                });
                ctx.shared.text.driver(&mut self.editor).select_all();
                self.changed(ctx, false);
            }
            Key::Named(NamedKey::Enter) => {
                let text = self.text();
                self.finish(
                    ctx,
                    FieldAction::Committed {
                        text,
                        by: CommitBy::Enter,
                    },
                    true,
                );
            }
            Key::Named(NamedKey::Escape) => self.finish(ctx, FieldAction::Cancelled, true),
            Key::Named(NamedKey::Tab) => {
                let text = self.text();
                self.finish(
                    ctx,
                    FieldAction::Committed {
                        text,
                        by: CommitBy::Tab { backwards: m.shift },
                    },
                    true,
                );
            }
            Key::Named(NamedKey::Backspace) | Key::Named(NamedKey::Delete) => {
                let back = e.is_named(NamedKey::Backspace);
                let kind = if word || line {
                    EditKind::Other
                } else {
                    EditKind::Deleting
                };
                self.before_edit(kind);
                let mut d = ctx.shared.text.driver(&mut self.editor);
                match (back, word, line) {
                    (true, _, true) => {
                        d.select_to_line_start();
                        d.delete_selection();
                    }
                    (false, _, true) => {
                        d.select_to_line_end();
                        d.delete_selection();
                    }
                    (true, true, _) => d.backdelete_word(),
                    (false, true, _) => d.delete_word(),
                    (true, false, _) => d.backdelete(),
                    (false, false, _) => d.delete(),
                }
                self.changed(ctx, true);
            }
            Key::Named(k @ (NamedKey::ArrowLeft | NamedKey::ArrowRight)) => {
                let left = *k == NamedKey::ArrowLeft;
                let mut d = ctx.shared.text.driver(&mut self.editor);
                match (left, line, word, extend) {
                    (true, true, _, false) => d.move_to_line_start(),
                    (true, true, _, true) => d.select_to_line_start(),
                    (false, true, _, false) => d.move_to_line_end(),
                    (false, true, _, true) => d.select_to_line_end(),
                    (true, _, true, false) => d.move_word_left(),
                    (true, _, true, true) => d.select_word_left(),
                    (false, _, true, false) => d.move_word_right(),
                    (false, _, true, true) => d.select_word_right(),
                    (true, _, _, false) => d.move_left(),
                    (true, _, _, true) => d.select_left(),
                    (false, _, _, false) => d.move_right(),
                    (false, _, _, true) => d.select_right(),
                }
                self.undo.last = None;
                self.changed(ctx, false);
            }
            Key::Named(
                k @ (NamedKey::Home | NamedKey::ArrowUp | NamedKey::End | NamedKey::ArrowDown),
            ) => {
                let start = matches!(k, NamedKey::Home | NamedKey::ArrowUp);
                let mut d = ctx.shared.text.driver(&mut self.editor);
                match (start, extend) {
                    (true, false) => d.move_to_text_start(),
                    (true, true) => d.select_to_text_start(),
                    (false, false) => d.move_to_text_end(),
                    (false, true) => d.select_to_text_end(),
                }
                self.undo.last = None;
                self.changed(ctx, false);
            }
            Key::Character(_) if command => {
                if e.is_char("a") {
                    ctx.shared.text.driver(&mut self.editor).select_all();
                    self.changed(ctx, false);
                } else if e.is_char("c") {
                    self.copy(ctx);
                } else if e.is_char("x") {
                    if self.copy(ctx) {
                        self.before_edit(EditKind::Other);
                        ctx.shared.text.driver(&mut self.editor).delete_selection();
                        self.changed(ctx, true);
                    }
                } else if e.is_char("v") {
                    if let Some(t) = ctx.clipboard_text() {
                        self.insert_as(ctx, &t, EditKind::Other);
                    }
                } else if e.is_char("z") && m.shift || (REDO_WITH_Y && e.is_char("y")) {
                    self.redo(ctx);
                } else if e.is_char("z") {
                    self.undo(ctx);
                } else {
                    // A shortcut the field does not know (⌘S): it goes on to the app.
                    return false;
                }
            }
            // A modifier alone is not the field's: the app may watch it (a modifier changing a
            // tool, say).
            Key::Named(NamedKey::Shift | NamedKey::Control | NamedKey::Alt | NamedKey::Meta) => {
                return false;
            }
            _ => {
                // Text, unless an input method is composing (its text arrives as IME events) or a
                // Ctrl chord off macOS (a shortcut, not a character).
                let chord = m.ctrl && !WORD_MODIFIER_IS_ALT;
                match &e.text {
                    Some(t) if !self.editor.is_composing() && !chord => self.insert(ctx, t),
                    _ => {}
                }
            }
        }
        true
    }
}
