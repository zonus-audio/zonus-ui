//! The system menu bar's Quit, sent to the app instead of `terminate:`.
//!
//! winit's default macOS menu ends the app through `terminate:`, which closes the windows and
//! exits before any question about unsaved changes can be asked (`App::quit_requested` is never
//! reached, and ⌘Q is taken by the item's key equivalent). The Quit item is repointed here once
//! the loop runs: its action becomes a method on this target, which posts `UserEvent::Quit` to the
//! mailbox; the runner answers it with `App::quit_requested`, and the app asks before it ends --
//! the same path its own menu's Quit takes.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{ClassType, DefinedClass, MainThreadMarker, define_class, msg_send, sel};
use objc2_app_kit::{NSApplication, NSMenu, NSMenuItem};
use objc2_foundation::NSObject;

use crate::mailbox::{Mailbox, UserEvent};

// The menu item does not retain its target, so the one made here is kept for the app's lifetime
// (it is made once, when the menu is repointed, on the main thread the loop runs on).
thread_local! {
    static QUIT_TARGET: RefCell<Option<Retained<QuitTarget>>> = const { RefCell::new(None) };
}

/// What the target carries: the mailbox the Quit item's action posts to.
struct QuitState {
    mailbox: Mailbox,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = QuitState]
    #[name = "ZonusQuitTarget"]
    struct QuitTarget;

    impl QuitTarget {
        /// The Quit item's action: the app's quit flow runs on the loop, so it can ask about
        /// unsaved changes before the app ends.
        #[unsafe(method(zonusQuit:))]
        fn zonus_quit(&self, _sender: &AnyObject) {
            self.ivars().mailbox.send(UserEvent::Quit);
        }
    }
);

impl QuitTarget {
    fn new(mailbox: Mailbox, mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc().set_ivars(QuitState { mailbox });
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        this
    }
}

/// Points the main menu's Quit item -- the one whose action is `terminate:` -- at this module's
/// target, so pressing it, or ⌘Q, runs the app's quit flow instead of ending the app at once.
/// Does nothing where there is no such item (no default menu, or one already repointed), or off
/// the main thread (where the menu cannot be reached).
pub(crate) fn retarget_quit_menu(mailbox: &Mailbox) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    let Some(bar) = app.mainMenu() else { return };
    let Some(quit_item) = find_quit_item(&bar) else {
        return;
    };
    let target = QuitTarget::new(mailbox.clone(), mtm);
    // SAFETY: the target is a live `QuitTarget`, kept in `QUIT_TARGET` just below, and `zonusQuit:`
    // is a method it implements; the item holds the target weakly, so it must outlive the call.
    let obj: &AnyObject = target.as_super();
    unsafe {
        quit_item.setTarget(Some(obj));
        quit_item.setAction(Some(sel!(zonusQuit:)));
    }
    QUIT_TARGET.with(|cell| *cell.borrow_mut() = Some(target));
}

/// The first item of `menu`, or of a submenu below it, whose action is `terminate:`: the Quit item
/// winit's default menu makes in the app menu.
fn find_quit_item(menu: &NSMenu) -> Option<Retained<NSMenuItem>> {
    let items = menu.itemArray();
    for i in 0..items.count() {
        let item = items.objectAtIndex(i);
        if item.action() == Some(sel!(terminate:)) {
            return Some(item);
        }
        if let Some(submenu) = item.submenu()
            && let Some(quit) = find_quit_item(&submenu)
        {
            return Some(quit);
        }
    }
    None
}
