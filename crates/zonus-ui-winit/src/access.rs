//! A window's AccessKit adapter, straight on the platform adapters: `accesskit_winit` exists for
//! winit 0.30 only, and what it does for a window is small -- make the platform's adapter, hand
//! its requests to the loop, and tell it of focus and (on Linux) where the window is.
//!
//! The handlers answer nothing themselves: the initial tree is asked for on the platform's
//! accessibility thread (Linux) or inside an AppKit call (macOS), where the `Ui` cannot be
//! reached, so they post to the loop (`Mailbox`) and the loop sends the tree.
//!
//! The adapter must exist before the window is shown for the first time. Each platform's part is
//! `AccessInner` in `platform/`.

use accesskit::{ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, TreeUpdate};
use winit::event::WindowEvent;
use winit::window::{Window, WindowId};

use crate::mailbox::{AccessEvent, Mailbox, UserEvent};

/// Posts what a handler hears to the loop.
pub(crate) struct Post {
    window: WindowId,
    mailbox: Mailbox,
}

impl Post {
    fn send(&self, event: AccessEvent) {
        self.mailbox.send(UserEvent::Access {
            window: self.window,
            event,
        });
    }
}

impl ActivationHandler for Post {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.send(AccessEvent::InitialTreeRequested);
        None
    }
}

impl ActionHandler for Post {
    fn do_action(&mut self, request: ActionRequest) {
        self.send(AccessEvent::ActionRequested(request));
    }
}

impl DeactivationHandler for Post {
    fn deactivate_accessibility(&mut self) {
        self.send(AccessEvent::Deactivated);
    }
}

pub(crate) struct Adapter {
    inner: crate::platform::AccessInner,
}

impl Adapter {
    pub(crate) fn new(window: &dyn Window, mailbox: &Mailbox) -> Self {
        let post = || Post {
            window: window.id(),
            mailbox: mailbox.clone(),
        };
        Self {
            inner: crate::platform::AccessInner::new(window, post(), post(), post()),
        }
    }

    pub(crate) fn update_if_active(&mut self, updater: impl FnOnce() -> TreeUpdate) {
        self.inner.update_if_active(updater);
    }

    pub(crate) fn process_event(&mut self, window: &dyn Window, event: &WindowEvent) {
        self.inner.process_event(window, event);
    }
}
