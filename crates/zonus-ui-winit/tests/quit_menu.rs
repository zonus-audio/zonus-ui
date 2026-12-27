//! The system menu bar's Quit (or ⌘Q) must run the app's quit flow, not end the app at once.
//!
//! winit's default macOS menu ends the app through `terminate:`, closing the windows and exiting
//! before any question about unsaved changes can be asked. The runner points that item at
//! `App::quit_requested` instead (`platform/quit_menu.rs`), so the app asks first -- the same path
//! its own menu's Quit takes. This fires the menu item's action for real and checks the hook runs.
//! macOS only, and on the main thread, hence a test binary of its own (`harness = false`).

#[cfg(target_os = "macos")]
fn main() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use objc2::MainThreadMarker;
    use objc2::rc::Retained;
    use objc2::sel;
    use objc2_app_kit::{NSApplication, NSMenu, NSMenuItem};
    use zonus_ui::{Container, Size, tokens};
    use zonus_ui_winit::{App, Shell, WindowSpec};

    /// The loop settles first: the menu is made at launch and repointed before `start`, so it is
    /// ready by the time the item is fired.
    const SETTLE: Duration = Duration::from_millis(300);
    /// How often to poll after firing, while the quit is delivered.
    const POLL: Duration = Duration::from_millis(100);
    /// How many polls before giving up on the delivery (about two seconds).
    const POLLS: u32 = 20;
    /// The whole test, from `start`, must finish within this.
    const LIMIT: Duration = Duration::from_secs(30);

    #[derive(Default)]
    struct QuitMenu {
        /// 0: settle; 1: fire; 2 and beyond: wait for the quit to be delivered.
        phase: u8,
        polls: u32,
        asked: Arc<AtomicBool>,
    }

    impl App for QuitMenu {
        // A window, or the runner ends the loop at once: an app with none has nothing to show.
        fn start(&mut self, shell: &mut Shell) {
            // A quit that is never delivered would otherwise wait forever. Counted from here, not
            // from `main`: a new binary's launch alone can take over 10 s (Gatekeeper).
            let asked = self.asked.clone();
            std::thread::spawn(move || {
                std::thread::sleep(LIMIT);
                if !asked.load(Ordering::SeqCst) {
                    eprintln!("FAIL: the system menu's Quit did not reach App::quit_requested");
                    std::process::exit(1);
                }
            });
            let spec = WindowSpec::new("quit menu", Size::new(200.0, 120.0));
            shell
                .open_window(spec, Container::with_background(tokens::PANEL))
                .expect("a window");
        }

        fn idle(&mut self, shell: &mut Shell) -> Option<Instant> {
            match self.phase {
                0 => {
                    self.phase = 1;
                    Some(Instant::now() + SETTLE)
                }
                1 => {
                    self.phase = 2;
                    fire_the_menu_quit();
                    Some(Instant::now() + POLL)
                }
                _ => {
                    self.polls += 1;
                    if self.asked.load(Ordering::SeqCst) {
                        // The hook ran and ended the app; it should not get here, but be sure.
                        shell.exit();
                        return None;
                    }
                    if self.polls >= POLLS {
                        eprintln!(
                            "FAIL: the system menu's Quit did not reach App::quit_requested"
                        );
                        std::process::exit(1);
                    }
                    Some(Instant::now() + POLL)
                }
            }
        }

        fn quit_requested(&mut self, shell: &mut Shell) {
            self.asked.store(true, Ordering::SeqCst);
            shell.exit();
        }
    }

    /// Fires the main menu's Quit item, checking it was repointed at the app's quit flow. Fails the
    /// test if the item still ends the app (`terminate:`), or cannot be found or delivered.
    fn fire_the_menu_quit() {
        let Some(mtm) = MainThreadMarker::new() else {
            eprintln!("FAIL: the menu was not fired from the main thread");
            std::process::exit(1);
        };
        let app = NSApplication::sharedApplication(mtm);
        let Some(bar) = app.mainMenu() else {
            eprintln!("FAIL: the app has no menu bar");
            std::process::exit(1);
        };
        let Some(item) = find_quit_item(&bar) else {
            eprintln!("FAIL: the menu has no Quit item");
            std::process::exit(1);
        };
        match item.action() {
            Some(action) if action == sel!(zonusQuit:) => {}
            Some(_) => {
                eprintln!(
                    "FAIL: the menu's Quit still ends the app (its action is not zonusQuit:)"
                );
                std::process::exit(1);
            }
            None => {
                eprintln!("FAIL: the menu's Quit item has no action");
                std::process::exit(1);
            }
        }
        let target = item.target();
        let sent = unsafe { app.sendAction_to_from(sel!(zonusQuit:), target.as_deref(), None) };
        if !sent {
            eprintln!("FAIL: the menu's Quit action was not delivered");
            std::process::exit(1);
        }
    }

    /// The first item of `menu`, or of a submenu below it, whose action is the Quit item's:
    /// `terminate:` before the repoint, `zonusQuit:` after.
    fn find_quit_item(menu: &NSMenu) -> Option<Retained<NSMenuItem>> {
        let items = menu.itemArray();
        for i in 0..items.count() {
            let item = items.objectAtIndex(i);
            let action = item.action();
            if action == Some(sel!(terminate:)) || action == Some(sel!(zonusQuit:)) {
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

    // A launch that never reaches the app: a new test binary can take Gatekeeper ~10 s to start,
    // which is not what this test measures (the delivery watchdog starts in `start`).
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(60));
        eprintln!("FAIL: the app did not start in 60 s");
        std::process::exit(1);
    });
    let app = QuitMenu::default();
    let asked = app.asked.clone();
    zonus_ui_winit::run(app).expect("the loop runs");
    assert!(
        asked.load(Ordering::SeqCst),
        "the loop ended without the system menu's Quit reaching App::quit_requested"
    );
    println!("ok: the system menu's Quit ran the app's quit flow");
}

#[cfg(not(target_os = "macos"))]
fn main() {}