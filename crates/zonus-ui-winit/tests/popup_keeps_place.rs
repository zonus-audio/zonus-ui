//! An open menu stays where it is on the screen while a submenu that reaches above it opens and
//! closes: the popup window's top moved at once and the frame for it came later, so the menu
//! jumped for a frame. The window server's picture of the popup window, taken all the while by
//! another thread, says where the menu is. Real windows, on the main thread, hence a test binary
//! of its own (`harness = false`). macOS only.

#[cfg(target_os = "macos")]
fn main() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSFloatingWindowLevel};
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::time::{Duration, Instant};
    use zonus_ui::{Button, Container, Placement, Point, Rect, Size, WidgetId, WindowKey, tokens};
    use zonus_ui_winit::{App, Shell, WindowSpec};

    /// How often the submenu opens and closes, and how long each stays.
    const TOGGLES: usize = 60;
    const HELD: Duration = Duration::from_millis(110);

    static POPUP: AtomicU32 = AtomicU32::new(0);
    static DONE: AtomicBool = AtomicBool::new(false);

    #[derive(Default)]
    struct Demo {
        main: Option<WindowKey>,
        menu: Option<WidgetId>,
        submenu: Option<WidgetId>,
        toggles: usize,
        since: Option<Instant>,
        watch: Option<std::thread::JoinHandle<Vec<Option<usize>>>>,
    }

    impl App for Demo {
        fn start(&mut self, shell: &mut Shell) {
            let spec =
                WindowSpec::new("Main", Size::new(300.0, 320.0)).at(Point::new(100.0, 160.0));
            let main = shell
                .open_window(spec, Container::with_background(tokens::PANEL))
                .unwrap();
            self.main = Some(main);
        }

        fn idle(&mut self, shell: &mut Shell) -> Option<Instant> {
            let next = Some(Instant::now() + Duration::from_millis(10));
            let since = *self.since.get_or_insert_with(Instant::now);
            // Another app came to the front: the popups close then, as they must. Again from the
            // start, this one in front.
            let gone = self
                .menu
                .is_some_and(|m| !shell.ui.popups(self.main.unwrap()).contains(&m));
            if gone {
                let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
                assert!(!app.isActive(), "the menu closed by itself");
                println!("again: another app came to the front");
                DONE.store(true, Ordering::Relaxed);
                if let Some(watch) = self.watch.take() {
                    watch.join().unwrap();
                }
                DONE.store(false, Ordering::Relaxed);
                *self = Self {
                    main: self.main,
                    ..Self::default()
                };
                shell.raise_window(self.main.unwrap());
                return next;
            }
            let settle = if self.watch.is_some() { HELD } else { HELD * 5 };
            if since.elapsed() < settle || DONE.load(Ordering::Relaxed) {
                return next;
            }
            self.since = Some(Instant::now());
            // Past the window's right edge, so on a window of its own.
            let root = shell.ui.root(self.main.unwrap()).unwrap();
            let Some(menu) = self.menu else {
                // A window wholly under another app's draws nothing.
                shell.raise_window(self.main.unwrap());
                let at = Rect::new(280.0, 160.0, 0.0, 0.0);
                self.menu = shell
                    .ui
                    .open_popup(root, Button::new("Menu"), at, Placement::At);
                assert!(self.menu.is_some(), "the menu opened");
                return next;
            };
            if self.watch.is_none() {
                let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
                let popup = app
                    .windows()
                    .iter()
                    .find(|w| w.isVisible() && w.level() > NSFloatingWindowLevel)
                    .map(|w| w.windowNumber());
                let Some(popup) = popup else {
                    return next;
                };
                POPUP.store(popup as u32, Ordering::Relaxed);
                self.watch = Some(std::thread::spawn(|| {
                    let mut tops = Vec::new();
                    while !DONE.load(Ordering::Relaxed) {
                        // The strip of the screen the menu's left part is in.
                        tops.push(screen::first_row(
                            POPUP.load(Ordering::Relaxed),
                            [390.0, 180.0, 4.0, 260.0],
                        ));
                    }
                    tops
                }));
                return next;
            }
            match self.submenu.take() {
                Some(submenu) => shell.ui.close_popup(submenu),
                None => {
                    let at = Rect::new(420.0, 100.0, 0.0, 0.0);
                    self.submenu =
                        shell
                            .ui
                            .open_popup(menu, Button::new("Submenu"), at, Placement::At);
                }
            }
            self.toggles += 1;
            if self.toggles < TOGGLES {
                return next;
            }
            DONE.store(true, Ordering::Relaxed);
            let tops = self.watch.take().unwrap().join().unwrap();
            let seen: Vec<usize> = tops.iter().flatten().copied().collect();
            let home = *seen
                .first()
                .expect("the menu in the window server's picture");
            let away: Vec<usize> = seen.iter().copied().filter(|&t| t != home).collect();
            println!(
                "{} pictures, the menu at row {home}, elsewhere in {}: {away:?}",
                tops.len(),
                away.len()
            );
            // Runs of pictures without the menu: [first, how many].
            let mut gaps: Vec<[usize; 2]> = Vec::new();
            for (i, _) in tops.iter().enumerate().filter(|(_, t)| t.is_none()) {
                match gaps.last_mut() {
                    Some([first, n]) if *first + *n == i => *n += 1,
                    _ => gaps.push([i, 1]),
                }
            }
            println!("without the menu, from and for how many: {gaps:?}");
            if tops.len() < TOGGLES * 4 || seen.len() * 100 < tops.len() * 99 {
                eprintln!(
                    "FAIL: {} of {} pictures show the menu",
                    seen.len(),
                    tops.len()
                );
                std::process::exit(1);
            }
            if !away.is_empty() {
                eprintln!("FAIL: the menu jumped as its submenu opened or closed");
                std::process::exit(1);
            }
            println!("ok: the menu kept its place");
            shell.exit();
            None
        }
    }

    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(90));
        eprintln!("FAIL: the menu took over 90 s");
        std::process::exit(1);
    });
    zonus_ui_winit::run(Demo::default()).unwrap();
}

/// The window server's picture of a window of this process, which needs no permission.
#[cfg(target_os = "macos")]
mod screen {
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    use std::ffi::c_void;

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGWindowListCreateImage(r: NSRect, list: u32, window: u32, image: u32) -> *mut c_void;
        fn CGImageGetHeight(image: *mut c_void) -> usize;
        fn CGImageGetBytesPerRow(image: *mut c_void) -> usize;
        fn CGImageGetDataProvider(image: *mut c_void) -> *mut c_void;
        fn CGDataProviderCopyData(provider: *mut c_void) -> *mut c_void;
        fn CGImageRelease(image: *mut c_void);
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFDataGetBytePtr(data: *mut c_void) -> *const u8;
        fn CFDataGetLength(data: *mut c_void) -> isize;
        fn CFRelease(data: *mut c_void);
    }

    /// The first row of `[x, y, w, h]` of the screen (points from its top left) that `window` draws
    /// opaque.
    pub fn first_row(window: u32, [x, y, w, h]: [f64; 4]) -> Option<usize> {
        const INCLUDING_WINDOW: u32 = 1 << 3;
        const IGNORE_FRAMING: u32 = 1;
        let rect = NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
        // SAFETY: CoreGraphics' C functions with the types they declare; what they create is
        // released here, and the bytes are read within their length.
        unsafe {
            let image = CGWindowListCreateImage(rect, INCLUDING_WINDOW, window, IGNORE_FRAMING);
            if image.is_null() {
                return None;
            }
            let (rows, stride) = (CGImageGetHeight(image), CGImageGetBytesPerRow(image));
            let data = CGDataProviderCopyData(CGImageGetDataProvider(image));
            let mut top = None;
            if !data.is_null() {
                let bytes = std::slice::from_raw_parts(
                    CFDataGetBytePtr(data),
                    CFDataGetLength(data) as usize,
                );
                // The alpha of each row's first pixel (BGRA).
                top = (0..rows).find(|r| bytes.get(r * stride + 3).is_some_and(|&a| a > 200));
                CFRelease(data);
            }
            CGImageRelease(image);
            top
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {}
