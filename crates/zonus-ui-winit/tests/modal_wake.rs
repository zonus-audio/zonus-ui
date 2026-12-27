//! A wake from another thread while a modal run loop runs inside a handler: what a file panel or
//! an alert opened from a menu choice does (`NSOpenPanel::runModal` turns the run loop inside the
//! handler). winit's proxy source fired there and called the handler again, which panicked; the
//! patched `winit-appkit` (vendor/README.md) keeps the wake for after. Without the patch this
//! panics every run; with it the loop goes on and the app is called again. macOS only, and on the
//! main thread, hence a test binary of its own (`harness = false`).

#[cfg(target_os = "macos")]
fn main() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use objc2_core_foundation::{CFRunLoop, CFString};
    use zonus_ui::{Container, Size, tokens};
    use zonus_ui_winit::{App, Shell, WindowSpec};

    /// How long the nested loop turns, and how long the other thread wakes the loop in it.
    const MODAL: Duration = Duration::from_millis(600);
    const WAKING: Duration = Duration::from_millis(300);
    /// The loop settles first: a nested loop during the launch would take its stop for its own.
    const SETTLE: Duration = Duration::from_millis(200);

    #[derive(Default)]
    struct Modal {
        settled: bool,
        waking: Arc<AtomicBool>,
        modal_done: bool,
        delivered: Arc<AtomicBool>,
    }

    impl App for Modal {
        // A window, or the runner ends the loop at once: an app with none has nothing to show.
        fn start(&mut self, shell: &mut Shell) {
            // A loop that never calls the app again would wait forever. Counted from here, not
            // from `main`: a new binary's launch alone took over 10 s (Gatekeeper), and this
            // failed though the loop was never reached.
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_secs(10));
                eprintln!("FAIL: the app was not called again after the modal loop in 10 s");
                std::process::exit(1);
            });
            let spec = WindowSpec::new("modal wake", Size::new(200.0, 120.0));
            shell
                .open_window(spec, Container::with_background(tokens::PANEL))
                .expect("a window");
        }

        fn idle(&mut self, shell: &mut Shell) -> Option<Instant> {
            if !self.settled {
                self.settled = true;
                return Some(Instant::now() + SETTLE);
            }
            if !self.modal_done {
                let waker = shell.waker();
                let waking = self.waking.clone();
                waking.store(true, Ordering::SeqCst);
                std::thread::spawn(move || {
                    let end = Instant::now() + WAKING;
                    while Instant::now() < end {
                        waker.wake();
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    waking.store(false, Ordering::SeqCst);
                });
                // The handler turns the run loop itself, as a modal panel does, while the other
                // thread's wakes arrive.
                // The mode AppKit's modal panels run their loop in (`NSModalPanelRunLoopMode`).
                let mode = CFString::from_static_str("NSModalPanelRunLoopMode");
                CFRunLoop::run_in_mode(Some(&mode), MODAL.as_secs_f64(), false);
                assert!(
                    !self.waking.load(Ordering::SeqCst),
                    "the waking outlasted the modal loop"
                );
                self.modal_done = true;
                return None;
            }
            if !self.delivered.swap(true, Ordering::SeqCst) {
                shell.exit();
            }
            None
        }
    }

    // A launch that never reaches the app: a new test binary can take Gatekeeper ~10 s to start,
    // which is not what this test measures (the stage watchdog starts in `start`).
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(60));
        eprintln!("FAIL: the app did not start in 60 s");
        std::process::exit(1);
    });
    let app = Modal::default();
    let delivered = app.delivered.clone();
    zonus_ui_winit::run(app).expect("the loop runs");
    assert!(
        delivered.load(Ordering::SeqCst),
        "the loop ended without calling the app after the modal loop"
    );
    println!("ok: wakes during the modal loop did not panic, and the loop went on after it");
}

#[cfg(not(target_os = "macos"))]
fn main() {}
