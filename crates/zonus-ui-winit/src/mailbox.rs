//! Events for the loop from elsewhere: AccessKit's handlers (on the platform's accessibility
//! thread on Linux) and the settings portal's thread. winit 0.31 carries no user events, only a
//! wake-up; so they wait in a queue, and the loop drains it when the proxy wakes it
//! (`ApplicationHandler::proxy_wake_up`).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use winit::event_loop::EventLoopProxy;
use winit::window::WindowId;

/// What an accessibility client asked of a window.
#[derive(Debug)]
pub(crate) enum AccessEvent {
    /// The client wants the whole tree: send it on the loop, not from the handler.
    InitialTreeRequested,
    ActionRequested(accesskit::ActionRequest),
    /// No client is listening any more.
    Deactivated,
}

#[derive(Debug)]
pub(crate) enum UserEvent {
    Access {
        window: WindowId,
        event: AccessEvent,
    },
    /// The settings portal's appearance, sent only on Linux and the BSDs (`platform/portal.rs`).
    #[allow(dead_code)]
    Appearance(Option<zonus_ui::Appearance>),
    /// The system menu's Quit item, or ⌘Q, was pressed (macOS, `platform/quit_menu.rs`): the app's
    /// quit flow runs on the loop (`App::quit_requested`), so unsaved changes can be asked about
    /// before the app ends, as they are when its own menu quits. Made only on macOS.
    #[allow(dead_code)]
    Quit,
}

/// The sending end, for any thread.
#[derive(Clone)]
pub(crate) struct Mailbox {
    queue: Arc<Mutex<VecDeque<UserEvent>>>,
    proxy: EventLoopProxy,
}

impl Mailbox {
    pub(crate) fn new(proxy: EventLoopProxy) -> Self {
        Self {
            queue: Arc::default(),
            proxy,
        }
    }

    pub(crate) fn send(&self, event: UserEvent) {
        self.queue
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push_back(event);
        self.proxy.wake_up();
    }

    /// A waker for the app's own threads (`Shell::waker`).
    pub(crate) fn waker(&self) -> crate::LoopWaker {
        crate::LoopWaker(self.proxy.clone())
    }

    /// Everything sent since the last time, in order.
    pub(crate) fn take(&self) -> Vec<UserEvent> {
        self.queue
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain(..)
            .collect()
    }
}
