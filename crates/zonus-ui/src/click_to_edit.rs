//! When a click on painted text opens the in-place field (the C++ app's
//! `src/app/ClickToEdit.h`).
//!
//! A click on a name *selects*, and that is the commonest click it gets. Opening a field on every
//! one would put the keyboard into a text box at each selection: Delete would erase the name
//! rather than the track. So the rule is the file browsers': **a plain click on the text of an
//! object that was already selected, which never became a drag**. The first click selects, the
//! second edits, and a double-click is both in quick succession, needing no handler of its own.
//!
//! Text that is not an object to select (a layout name, a read-out) passes `was_selected = true`,
//! which leaves "a click that was not a drag".
//!
//! The press is recorded on the press, before the view applies its own selection: afterwards
//! whatever was clicked is selected and the question has no answer any more.

use crate::ctx::WidgetCtx;
use crate::dispatch::MULTI_CLICK_INTERVAL;
use crate::event::{PointerButton, PointerEvent, PointerKind};
use crate::timer::TimerId;

/// A press, recorded when it happens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EditPress {
    /// The press landed inside the painted text.
    pub on_text: bool,
    /// The object was selected before this press changed anything.
    pub was_selected: bool,
    /// The primary button with no modifier: ⌘ and ⇧ extend a selection, ⌥ duplicates, and a
    /// ctrl-click on macOS is the context menu. None of them asks to type.
    pub plain: bool,
}

impl EditPress {
    pub fn new(e: &PointerEvent, on_text: bool, was_selected: bool) -> Self {
        let m = e.modifiers;
        let plain = e.kind == PointerKind::Down(PointerButton::Primary)
            && !(m.shift || m.ctrl || m.alt || m.meta);
        Self {
            on_text,
            was_selected,
            plain,
        }
    }
}

/// Whether the release that ends `press` opens the field. `dragged` is the view's own answer: a
/// view may start its drag sooner than any generic threshold, and something that moved was not
/// clicked.
pub fn opens_field(press: &EditPress, dragged: bool) -> bool {
    press.plain && press.on_text && press.was_selected && !dragged
}

/// The opening click where a double-click means something else (a preset row's double-click
/// inserts it). A field opened at once would sit under the pointer when the second click came. So
/// the opening waits out the double-click interval, and any press cancels it: the file browsers'
/// slow second click. A one-shot timer, never a poll.
#[derive(Debug, Default)]
pub struct DeferredOpen {
    timer: Option<TimerId>,
}

impl DeferredOpen {
    /// Starts waiting; call on the release of a single click.
    pub fn arm(&mut self, ctx: &mut WidgetCtx) {
        self.cancel(ctx);
        self.timer = Some(ctx.start_timer(MULTI_CLICK_INTERVAL));
    }

    /// Stops waiting; call on every press.
    pub fn cancel(&mut self, ctx: &mut WidgetCtx) {
        if let Some(t) = self.timer.take() {
            ctx.cancel_timer(t);
        }
    }

    /// Whether `timer` (from `on_timer`) is this one firing: then open the field.
    pub fn fired(&mut self, timer: TimerId) -> bool {
        if self.timer == Some(timer) {
            self.timer = None;
            true
        } else {
            false
        }
    }
}
