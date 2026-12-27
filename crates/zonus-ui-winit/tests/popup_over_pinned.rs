//! A popup goes on a window of its own where a pinned window covers it, never drawn under that
//! window first, and stays in its window where only a window behind is in the way: a menu of the
//! main window was drawn under a pinned FX window, then jumped above it. Real windows, on the main
//! thread, hence a test binary of its own (`harness = false`), run as a child so that the trace
//! says what each window drew. macOS only.

#[cfg(target_os = "macos")]
const CHILD: &str = "ZONUS_UI_TEST_CHILD";
#[cfg(target_os = "macos")]
const CASE: &str = "case: ";

#[cfg(target_os = "macos")]
struct Case {
    what: &'static str,
    /// Where each popup opens in the main window, the next one once the last is on the screen.
    at: &'static [f32],
    /// The pinned window is shown.
    pinned: bool,
    /// The popups go on a window of their own.
    leaves: bool,
    /// The main window draws the first popup until that window has presented.
    inside_first: bool,
}

/// The pinned window covers x 420 to 580 of the main one, the window behind 220 to 380.
#[cfg(target_os = "macos")]
const CASES: [Case; 4] = [
    Case {
        what: "over a window behind the main one",
        at: &[240.0],
        pinned: false,
        leaves: false,
        inside_first: false,
    },
    Case {
        what: "clear of the pinned window",
        at: &[40.0],
        pinned: true,
        leaves: true,
        inside_first: true,
    },
    Case {
        what: "under the pinned window",
        at: &[440.0],
        pinned: true,
        leaves: true,
        inside_first: false,
    },
    Case {
        what: "opened under the pinned window from a menu clear of it",
        at: &[40.0, 440.0],
        pinned: true,
        leaves: true,
        inside_first: true,
    },
];

#[cfg(target_os = "macos")]
fn main() {
    if std::env::var_os(CHILD).is_some() {
        return windows::run();
    }
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .env(CHILD, "1")
        .env("ZONUS_UI_TRACE", "1")
        .output()
        .unwrap();
    let trace = String::from_utf8_lossy(&out.stderr);
    let check = |ok: bool, what: &str| {
        if !ok {
            eprintln!("{trace}\nFAIL: {what}");
            std::process::exit(1);
        }
    };
    check(out.status.success(), "the windows' run");
    let runs: Vec<&str> = trace.split(CASE).skip(1).collect();
    check(runs.len() >= CASES.len(), "every case ran");
    for (case, run) in CASES.iter().zip(runs) {
        let what = case.what;
        let line = |part: &str| run.lines().position(|l| l.contains(part));
        let inside = line("still drawn in their window");
        let presented = run
            .lines()
            .position(|l| l.contains("popup window of") && l.contains("presented"));
        check(
            presented.is_some() == case.leaves,
            &format!("a popup {what}: on a window of its own: {}", case.leaves),
        );
        check(
            inside.is_some() == case.inside_first,
            &format!(
                "a popup {what}: drawn in its window first: {}",
                case.inside_first
            ),
        );
        // Never back in the window once out of it: the open menu would double or jump.
        let last_inside = run
            .lines()
            .enumerate()
            .filter(|(_, l)| l.contains("still drawn in their window"))
            .last()
            .map(|(i, _)| i);
        check(
            last_inside < presented || last_inside.is_none(),
            &format!("a popup {what}: drawn in its window after its own had it"),
        );
        println!("ok: a popup {what}");
    }
}

#[cfg(target_os = "macos")]
mod windows {
    use super::{CASE, CASES};
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSFloatingWindowLevel, NSWindowOrderingMode};
    use std::time::{Duration, Instant};
    use zonus_ui::{Button, Container, Placement, Point, Rect, Size, WidgetId, WindowKey, tokens};
    use zonus_ui_winit::{App, Shell, WindowSpec};

    /// How long the windows settle, and how long each popup is watched.
    const WATCHED: Duration = Duration::from_millis(500);

    #[derive(Default)]
    struct Demo {
        main: Option<WindowKey>,
        case: usize,
        popups: Vec<WidgetId>,
        since: Option<Instant>,
    }

    impl App for Demo {
        fn start(&mut self, shell: &mut Shell) {
            // The main window from x 100 to 700; the others cover a strip of it each.
            for (name, x, w, pinned) in [
                ("Behind", 320.0, 160.0, false),
                ("Main", 100.0, 600.0, false),
                ("Pinned", 520.0, 160.0, true),
            ] {
                let key = shell
                    .open_window(
                        WindowSpec::new(name, Size::new(w, 320.0))
                            .at(Point::new(x, 120.0))
                            .always_on_top(pinned),
                        Container::with_background(tokens::PANEL),
                    )
                    .unwrap();
                if name == "Main" {
                    self.main = Some(key);
                }
            }
        }

        fn idle(&mut self, shell: &mut Shell) -> Option<Instant> {
            let next = Some(Instant::now() + Duration::from_millis(50));
            let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
            let windows = app.windows();
            let named = |name: &str| windows.iter().find(|w| w.title().to_string() == name);
            let (Some(main), Some(behind), Some(pinned)) =
                (named("Main"), named("Behind"), named("Pinned"))
            else {
                return next;
            };
            let case = CASES.get(self.case)?;
            let Some(since) = self.since else {
                if main.isVisible() && behind.isVisible() && pinned.isVisible() {
                    behind.orderWindow_relativeTo(NSWindowOrderingMode::Below, main.windowNumber());
                    if case.pinned {
                        pinned.orderFront(None);
                    } else {
                        pinned.orderOut(None);
                    }
                    self.since = Some(Instant::now());
                }
                return next;
            };
            if since.elapsed() < WATCHED {
                return next;
            }
            self.since = Some(Instant::now());
            if let Some(&x) = case.at.get(self.popups.len()) {
                if self.popups.is_empty() {
                    eprintln!("{CASE}{}", case.what);
                }
                let root = shell.ui.root(self.main.unwrap()).unwrap();
                let owner = self.popups.last().copied().unwrap_or(root);
                let popup = shell.ui.open_popup(
                    owner,
                    Button::new("Item"),
                    Rect::new(x, 100.0, 0.0, 0.0),
                    Placement::At,
                );
                self.popups.push(popup.expect("the popup opened"));
                return next;
            }
            let above = windows.iter().any(|w| {
                w.isVisible()
                    && w.level() > NSFloatingWindowLevel
                    && w.parentWindow().is_some_and(|p| p == main)
            });
            assert_eq!(above, case.leaves, "a popup {} above", case.what);
            assert!(shell.ui.popups(self.main.unwrap()).len() == case.at.len());
            for popup in self.popups.drain(..).rev() {
                shell.ui.close_popup(popup);
            }
            self.case += 1;
            if self.case == CASES.len() {
                shell.exit();
                return None;
            }
            // The next case's windows, given time to settle.
            if CASES[self.case].pinned {
                pinned.orderFront(None);
            }
            next
        }
    }

    pub fn run() {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(45));
            eprintln!("FAIL: the popups took over 45 s");
            std::process::exit(1);
        });
        zonus_ui_winit::run(Demo::default()).unwrap();
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {}
