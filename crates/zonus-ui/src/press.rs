//! What every pressable control shares: a press is a primary click released over the control it
//! started on (the control captures the pointer, so a press dragged off and released elsewhere is
//! no press), Space or Return while focused, or an assistive technology's Click. A disabled control
//! takes none of them. A control that opens a menu presses on the pointer's press instead
//! (`on_down`), as a pop-up button does: it does not capture the pointer, so the menu gets the
//! drag and the release that choose its item.

use crate::ctx::EventCtx;
use crate::event::{Phase, PointerButton, PointerEvent, PointerKind};
use crate::keys::{KeyEvent, NamedKey};
use crate::theme::WidgetState;

#[derive(Debug, Default)]
pub(crate) struct Press {
    down: bool,
    pub enabled: bool,
    /// Pressed on the pointer's press, not its release.
    pub on_down: bool,
}

impl Press {
    pub fn new() -> Self {
        Self {
            down: false,
            enabled: true,
            on_down: false,
        }
    }

    /// Pressed on the pointer's press: a control that opens a menu.
    pub fn on_down() -> Self {
        Self {
            on_down: true,
            ..Self::new()
        }
    }

    /// A pointer event; `Some(clicks)` when it completed a press.
    pub fn pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) -> Option<u8> {
        if ctx.phase() != Phase::Target || !self.enabled {
            return None;
        }
        match e.kind {
            PointerKind::Down(PointerButton::Primary) if self.on_down => {
                ctx.set_handled();
                Some(e.click_count.max(1))
            }
            PointerKind::Down(PointerButton::Primary) => {
                self.down = true;
                ctx.capture_pointer();
                ctx.set_handled();
                ctx.request_paint();
                None
            }
            PointerKind::Up(PointerButton::Primary) if self.down => {
                self.down = false;
                ctx.set_handled();
                ctx.request_paint();
                ctx.is_hovered().then_some(e.click_count.max(1))
            }
            _ => None,
        }
    }

    /// A key; whether it pressed the control.
    pub fn key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) -> bool {
        if ctx.phase() != Phase::Target || !self.enabled || !e.is_press() {
            return false;
        }
        if e.is_named(NamedKey::Space) || e.is_named(NamedKey::Enter) {
            ctx.set_handled();
            return true;
        }
        false
    }

    /// An assistive technology's request; whether it pressed the control.
    pub fn access(&self, request: &accesskit::ActionRequest) -> bool {
        self.enabled && request.action == accesskit::Action::Click
    }

    pub fn capture_lost(&mut self, ctx: &mut EventCtx) {
        self.down = false;
        ctx.request_paint();
    }

    /// The control's state for its tokens: pressed while held over it, disabled.
    pub fn state(&self, base: WidgetState) -> WidgetState {
        WidgetState {
            pressed: self.down && base.hovered,
            disabled: !self.enabled,
            hovered: base.hovered && self.enabled,
            ..base
        }
    }

    /// The common AccessKit bits: Click when enabled, disabled otherwise.
    pub fn accessibility(&self, node: &mut accesskit::Node) {
        if self.enabled {
            node.add_action(accesskit::Action::Click);
        } else {
            node.set_disabled();
        }
    }
}
