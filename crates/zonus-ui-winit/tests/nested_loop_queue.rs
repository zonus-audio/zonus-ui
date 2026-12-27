//! An event queued while a handler runs, then a nested run loop in the default mode inside that
//! handler: what a drag-tracking session does (`-[NSRunLoop runUntilDate:]` under
//! `NSCoreDragTrackingProc`, a file dragged from Finder over a window while a panel is up). winit
//! queued the event as a block in the default mode, the nested loop ran it, and it called the
//! handler again, which panicked; the patched `winit-appkit` (vendor/README.md) keeps it for after.
//! Without the patch this panics every run; with it the event arrives after the nested loop.
//! macOS only, and on the main thread, hence a test binary of its own (`harness = false`).

#[cfg(target_os = "macos")]
fn main() {
    use std::time::{Duration, Instant};

    use objc2_core_foundation::{CFRunLoop, kCFRunLoopDefaultMode};
    use zonus_ui::{Container, Size, tokens};
    use zonus_ui_winit::{App, Shell, WindowSpec};

    const NESTED: Duration = Duration::from_millis(500);
    /// The loop settles first: a nested loop during the launch would take its stop for its own.
    const SETTLE: Duration = Duration::from_millis(300);

    #[derive(Default)]
    struct Nested {
        window: Option<zonus_ui::WindowKey>,
        settled: bool,
        nested_done: bool,
        called_after: bool,
    }

    impl App for Nested {
        fn start(&mut self, shell: &mut Shell) {
            // A loop that never calls the app again would wait forever. Counted from here, not
            // from `main`: a new binary's launch alone took over 10 s (Gatekeeper), and this
            // failed though the loop was never reached.
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_secs(10));
                eprintln!("FAIL: the app was not called again after the nested loop in 10 s");
                std::process::exit(1);
            });
            let spec = WindowSpec::new("nested loop", Size::new(200.0, 150.0));
            self.window = Some(
                shell
                    .open_window(spec, Container::with_background(tokens::PANEL))
                    .expect("a window"),
            );
        }

        fn idle(&mut self, shell: &mut Shell) -> Option<Instant> {
            if !self.settled {
                self.settled = true;
                return Some(Instant::now() + SETTLE);
            }
            if !self.nested_done {
                // AppKit reports the resize while this handler runs: winit queues the event.
                shell.set_window_size(self.window.expect("open"), Size::new(320.0, 240.0));
                let mode = unsafe { kCFRunLoopDefaultMode };
                CFRunLoop::run_in_mode(mode, NESTED.as_secs_f64(), false);
                self.nested_done = true;
                return Some(Instant::now() + SETTLE);
            }
            if !std::mem::replace(&mut self.called_after, true) {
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
    zonus_ui_winit::run(Nested::default()).expect("the loop runs");
    println!("ok: an event queued before a nested loop did not panic in it");
}

#[cfg(not(target_os = "macos"))]
fn main() {}
