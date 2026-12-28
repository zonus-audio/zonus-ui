//! On X11, with a window manager and a compositor: a pinned window is above the main one from the
//! moment it opens, a menu of the main window is above it, and a dialog dims every window of the
//! app and shuts it, a plug-in's editor included, until another app is active. Real windows, on the
//! main thread, hence a test binary of its own (`harness = false`), read off the screen. It runs
//! where `ZONUS_UI_TEST_WM` says there is a window manager
//! (`docker/linux-smoke/stacking.sh`), and is skipped elsewhere.

#[cfg(target_os = "linux")]
fn main() {
    if std::env::var_os("ZONUS_UI_TEST_WM").is_none() {
        println!("skipped: ZONUS_UI_TEST_WM is not set");
        return;
    }
    windows::run();
}

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
mod windows {
    use std::process::Command;
    use std::time::{Duration, Instant};

    use winit::raw_window_handle::RawWindowHandle;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{
        ChangeWindowAttributesAux, ConnectionExt as _, CreateWindowAux, ImageFormat, PropMode,
        SubwindowMode, WindowClass,
    };
    use x11rb::rust_connection::RustConnection;
    use x11rb::wrapper::ConnectionExt as _;
    use zonus_ui::{
        Button, Container, DialogAction, DialogLevel, MessageDialog, NativeHost, Placement, Point,
        Rect, Size, WidgetId, WindowKey, taffy, tokens,
    };
    use zonus_ui_winit::{App, Shell, WindowSpec};

    const MAIN: &str = "Stacking main";
    const PINNED: &str = "Stacking pinned";
    const OTHER: &str = "Another app";
    /// The editor's colour, in the pinned window.
    const EDITOR: [u8; 3] = [240, 120, 0];

    /// The display the app is on, and the one its windows are seen and clicked on: the same, but
    /// under a nested Wayland compositor (`ZONUS_UI_TEST_SCREEN`), whose window on the outer one
    /// is the screen.
    struct Screen {
        c: RustConnection,
        root: u32,
        seen: Option<Seen>,
        /// Physical pixels per logical one.
        scale: f32,
    }

    struct Seen {
        c: RustConnection,
        window: u32,
    }

    impl Screen {
        fn physical(&self, (x, y): (i32, i32)) -> (i32, i32) {
            let px = |v: i32| (v as f32 * self.scale).round() as i32;
            (px(x), px(y))
        }

        fn click(&self, at: (i32, i32)) {
            let (x, y) = self.physical(at);
            on_screen("xdotool", &["mousemove", &x.to_string(), &y.to_string()]);
            std::thread::sleep(Duration::from_millis(100));
            on_screen("xdotool", &["click", "1"]);
            // Out of the way: the pointer is on the screen too.
            on_screen("xdotool", &["mousemove", "2", "2"]);
        }

        /// The colour on the screen at a logical point.
        fn at(&self, at: (i32, i32)) -> [u8; 3] {
            self.at_pixel(self.physical(at))
        }

        fn at_pixel(&self, (x, y): (i32, i32)) -> [u8; 3] {
            if let Some(Seen { c, window }) = &self.seen {
                let (x, y) = (x as i16, y as i16);
                let asked = c.get_image(ImageFormat::Z_PIXMAP, *window, x, y, 1, 1, !0);
                let image = asked.unwrap().reply().unwrap().data;
                return [image[2], image[1], image[0]];
            }
            let (w, h) = (1, 1);
            let copy = self.c.generate_id().unwrap();
            let gc = self.c.generate_id().unwrap();
            // Through a copy that includes the windows, the compositor's own among them.
            let depth = self.c.setup().roots[0].root_depth;
            self.c.create_pixmap(depth, copy, self.root, w, h).unwrap();
            let all = x11rb::protocol::xproto::CreateGCAux::new()
                .subwindow_mode(SubwindowMode::INCLUDE_INFERIORS);
            self.c.create_gc(gc, self.root, &all).unwrap();
            self.c
                .copy_area(self.root, copy, gc, x as i16, y as i16, 0, 0, w, h)
                .unwrap();
            let image = self
                .c
                .get_image(ImageFormat::Z_PIXMAP, copy, 0, 0, w, h, !0)
                .unwrap()
                .reply()
                .unwrap()
                .data;
            self.c.free_gc(gc).unwrap();
            self.c.free_pixmap(copy).unwrap();
            [image[2], image[1], image[0]]
        }

        fn atom(&self, name: &str) -> u32 {
            let asked = self.c.intern_atom(false, name.as_bytes()).unwrap();
            asked.reply().unwrap().atom
        }

        /// A window of another app over the main window's left edge, and its colour green.
        fn open_other_app(&self) -> u32 {
            let c = &self.c;
            let id = c.generate_id().unwrap();
            let look = CreateWindowAux::new().background_pixel(0x0000_c000);
            let class = WindowClass::INPUT_OUTPUT;
            c.create_window(0, id, self.root, 60, 200, 200, 200, 0, class, 0, &look)
                .unwrap();
            let name = x11rb::protocol::xproto::AtomEnum::WM_NAME;
            let string = x11rb::protocol::xproto::AtomEnum::STRING;
            c.change_property8(PropMode::REPLACE, id, name, string, OTHER.as_bytes())
                .unwrap();
            // Placed where it asks to be (WM_NORMAL_HINTS: USPosition).
            let hints = x11rb::protocol::xproto::AtomEnum::WM_NORMAL_HINTS;
            let kind = x11rb::protocol::xproto::AtomEnum::WM_SIZE_HINTS;
            let mut wanted = [0u32; 18];
            wanted[0] = 1;
            c.change_property32(PropMode::REPLACE, id, hints, kind, &wanted)
                .unwrap();
            c.map_window(id).unwrap().check().unwrap();
            id
        }
    }

    fn xdotool(args: &[&str]) {
        let ran = Command::new("xdotool").args(args).status();
        assert!(ran.expect("xdotool runs").success(), "xdotool {args:?}");
    }

    /// `tool` on the display the windows are seen on.
    fn on_screen(tool: &str, args: &[&str]) {
        let mut tool = Command::new(tool);
        if let Ok(screen) = std::env::var("ZONUS_UI_TEST_SCREEN") {
            tool.env("DISPLAY", screen);
        }
        assert!(tool.args(args).status().unwrap().success(), "{args:?}");
    }

    /// The screen into `$ZONUS_UI_TEST_PICTURES-<name>.png`, where that is set.
    fn picture(name: &str) {
        if let Ok(stem) = std::env::var("ZONUS_UI_TEST_PICTURES") {
            let to = format!("{stem}-{name}.png");
            on_screen("import", &["-window", "root", &to]);
        }
    }

    fn activate(name: &str) {
        xdotool(&["search", "--name", &format!("^{name}$"), "windowactivate"]);
    }

    fn near(a: [u8; 3], b: [u8; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 3)
    }

    fn darker(a: [u8; 3], than: [u8; 3]) -> bool {
        let sum = |c: [u8; 3]| c.iter().map(|&v| u32::from(v)).sum::<u32>();
        sum(a) * 10 < sum(than) * 9
    }

    struct Demo {
        screen: Screen,
        main: Option<WindowKey>,
        pinned: Option<WindowKey>,
        button: Option<WidgetId>,
        menu: Option<WidgetId>,
        step: usize,
        since: Instant,
        /// The colours before the dialog: the main window, the pinned one, its editor.
        lit: [[u8; 3]; 3],
        dimmed: [[u8; 3]; 3],
        presses: Vec<WidgetId>,
        answers: Vec<Option<usize>>,
        /// The pinned window lies clear of the main one.
        clear: bool,
        native_clicks: bool,
        composited: bool,
    }

    impl Demo {
        fn origin(&self, shell: &Shell, key: Option<WindowKey>) -> (i32, i32) {
            let f = shell.window_frame(key.unwrap()).unwrap().content;
            (f.x as i32, f.y as i32)
        }

        /// A point of the main window, one of the pinned window beside its editor, one in that.
        fn points(&self, shell: &Shell) -> [(i32, i32); 3] {
            let (m, p) = (
                self.origin(shell, self.main),
                self.origin(shell, self.pinned),
            );
            [
                (m.0 + 300, m.1 + 300),
                (p.0 + 220, p.1 + 240),
                (p.0 + 180, p.1 + 80),
            ]
        }

        fn colours(&self, shell: &Shell) -> [[u8; 3]; 3] {
            self.points(shell).map(|p| self.screen.at(p))
        }

        fn say(&self, what: &str) {
            println!("ok: {what}");
        }

        fn next(&mut self) {
            self.step += 1;
            self.since = Instant::now();
        }
    }

    impl App for Demo {
        fn start(&mut self, shell: &mut Shell) {
            let main = shell
                .open_window(
                    WindowSpec::new(MAIN, Size::new(600.0, 420.0)).at(Point::new(100.0, 120.0)),
                    Container::with_background(tokens::PANEL),
                )
                .unwrap();
            let x = if self.clear { 760.0 } else { 520.0 };
            let pinned = shell
                .open_window(
                    WindowSpec::new(PINNED, Size::new(240.0, 260.0))
                        .at(Point::new(x, 200.0))
                        .decorations(false)
                        .always_on_top(true),
                    Container::with_background(tokens::DIALOG_ERROR),
                )
                .unwrap();
            let root = shell.ui.root(pinned).unwrap();
            let ui = &mut *shell.ui;
            ui.set_style(root, column());
            let button = Button::new("In the pinned one");
            let button = ui.add_child_styled(root, button, sized(160.0, 30.0));
            let host = ui.add_child_styled(root, NativeHost::new(), sized(160.0, 120.0));
            let (button, host) = (button.unwrap(), host.unwrap());
            let view = match shell.create_native_container(host).unwrap() {
                RawWindowHandle::Xlib(h) => h.window as u32,
                RawWindowHandle::Xcb(h) => h.window.get(),
                other => panic!("{other:?}"),
            };
            let [r, g, b] = EDITOR.map(u32::from);
            let orange = ChangeWindowAttributesAux::new()
                .background_pixel(r << 16 | g << 8 | b)
                .event_mask(x11rb::protocol::xproto::EventMask::BUTTON_PRESS);
            (self.screen.c.change_window_attributes(view, &orange))
                .unwrap()
                .check()
                .unwrap();
            self.screen.c.clear_area(false, view, 0, 0, 0, 0).unwrap();
            self.screen.c.flush().unwrap();
            self.button = Some(button);
            self.main = Some(main);
            self.pinned = Some(pinned);
        }

        fn actions(&mut self, _: &mut Shell, actions: Vec<zonus_ui::Action>) {
            for a in actions {
                if a.get::<zonus_ui::ButtonAction>().is_some() {
                    self.presses.push(a.source);
                }
                if let Some(DialogAction::Answered(b)) = a.get::<DialogAction>() {
                    self.answers.push(*b);
                }
            }
        }

        fn idle(&mut self, shell: &mut Shell) -> Option<Instant> {
            while let Ok(Some(e)) = self.screen.c.poll_for_event() {
                self.native_clicks |= matches!(e, x11rb::protocol::Event::ButtonPress(_));
            }
            let soon = Some(Instant::now() + Duration::from_millis(30));
            if self.since.elapsed() < Duration::from_millis(900) {
                return soon;
            }
            self.screen.scale = shell.ui.scale(self.main.unwrap()).unwrap();
            let [.., editor] = self.points(shell);
            // Where the pinned window covers the main one, near its left edge.
            let p = self.origin(shell, self.pinned);
            let over = (p.0 + 20, p.1 + 220);
            match self.step {
                0 => activate(MAIN),
                1 => {
                    self.lit = self.colours(shell);
                    println!("lit {:?}", self.lit);
                    println!("at {:?}", self.points(shell));
                    picture("open");
                    assert!(near(self.lit[2], EDITOR), "the editor is on the screen");
                    assert!(!near(self.lit[0], self.lit[1]), "told apart by colour");
                    self.say("a pinned window is above the main one as it opens");
                    let m = self.origin(shell, self.main);
                    // Its middle under the pinned window's edge.
                    let at =
                        Rect::new((over.0 - m.0 - 100) as f32, (over.1 - m.1) as f32, 0.0, 0.0);
                    if !self.clear {
                        let root = shell.ui.root(self.main.unwrap()).unwrap();
                        let menu = Button::new("A menu's item, long enough");
                        self.menu = shell.ui.open_popup(root, menu, at, Placement::At);
                    }
                }
                2 if !self.clear => {
                    let here = (over.0 + 4, over.1 + 10);
                    let seen = self.screen.at(here);
                    picture("menu");
                    assert!(!near(seen, self.lit[1]), "a menu above it: {seen:?}");
                    self.screen.click(here);
                }
                3 if !self.clear => {
                    assert_eq!(
                        self.presses,
                        [self.menu.unwrap()],
                        "the menu took the click"
                    );
                    assert!(!shell.ui.popups(self.main.unwrap()).is_empty());
                    self.say("a menu is above the pinned window and takes the click");
                    self.presses.clear();
                    shell.ui.close_popup(self.menu.unwrap());
                }
                4 => {
                    assert!(near(self.screen.at(over), self.lit[1]), "the menu went");
                    // From the pinned window's editor, which has the keyboard.
                    activate(PINNED);
                }
                5 => {
                    let ask = MessageDialog::new(DialogLevel::Warning, "Save changes?", "Unsaved.")
                        .with_buttons(&["Save", "Don't Save", "Cancel"]);
                    shell.ui.show_dialog(self.main.unwrap(), ask).unwrap();
                }
                6 => {
                    self.dimmed = self.colours(shell);
                    println!("dimmed {:?}", self.dimmed);
                    picture("dialog");
                    if self.composited {
                        for (d, l) in self.dimmed.iter().zip(self.lit) {
                            assert!(darker(*d, l), "{l:?} dimmed: {d:?}");
                            assert!(d.iter().any(|&v| v > 12), "and still seen: {d:?}");
                        }
                        self.say("a dialog dims every window, an editor in one too");
                    } else {
                        assert!(near(self.dimmed[1], self.lit[1]), "seen beside the dialog");
                    }
                    self.screen.click((p.0 + 120, p.1 + 25));
                    if self.composited {
                        self.screen.click(editor);
                    }
                }
                7 => {
                    assert!(self.presses.is_empty(), "the pinned window took a click");
                    assert!(!self.native_clicks, "its editor took a click");
                    assert!(self.answers.is_empty());
                    self.say("the windows under a dialog take no clicks");
                    let other = self.screen.open_other_app();
                    println!("another app's window {other}");
                }
                8 => activate(OTHER),
                9 => {
                    let m = self.origin(shell, self.main);
                    let seen = self.screen.at_pixel((160, 300));
                    assert!(
                        near(seen, [0, 0xc0, 0]),
                        "another app is not dimmed: {seen:?}"
                    );
                    let beside = self.screen.at((m.0 + 560, m.1 + 20));
                    println!("the main window beside it {beside:?}");
                    assert!(shell.ui.active_dialog().is_some(), "the dialog waits");
                    self.say("another app's window is above the dimming");
                    activate(MAIN);
                }
                10 => {
                    let now = self.colours(shell);
                    println!("back {now:?}");
                    assert!(near(now[1], self.dimmed[1]) && near(now[2], self.dimmed[2]));
                    self.say("the dimming comes back with the app");
                    on_screen("xdotool", &["key", "Return"]);
                }
                11 => {
                    assert_eq!(self.answers, [Some(2)], "Return is the default button");
                    let now = self.colours(shell);
                    println!("after {now:?}");
                    assert!(near(now[1], self.lit[1]) && near(now[2], self.lit[2]));
                    self.say("the answer lifts the dimming");
                    self.screen.click((p.0 + 120, p.1 + 25));
                }
                12 => {
                    assert_eq!(self.presses, [self.button.unwrap()]);
                    self.say("the pinned window takes clicks again");
                    shell.exit();
                    return None;
                }
                _ => {}
            }
            self.next();
            soon
        }
    }

    /// The pinned window's column: the button from (40, 10), the editor from (40, 60).
    fn column() -> taffy::Style {
        use taffy::style_helpers::{length, zero};
        taffy::Style {
            display: taffy::Display::Flex,
            flex_direction: taffy::FlexDirection::Column,
            padding: taffy::Rect {
                left: length(40.0),
                top: length(10.0),
                right: zero(),
                bottom: zero(),
            },
            gap: length(20.0),
            ..Default::default()
        }
    }

    fn sized(w: f32, h: f32) -> taffy::Style {
        use taffy::style_helpers::length;
        let size = taffy::Size {
            width: length(w),
            height: length(h),
        };
        taffy::Style {
            size,
            flex_shrink: 0.0,
            ..Default::default()
        }
    }

    pub fn run() {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(45));
            eprintln!("FAIL: the windows took over 45 s");
            std::process::exit(1);
        });
        let (c, screen) = x11rb::connect(None).expect("a display");
        let root = c.setup().roots[screen].root;
        let seen = std::env::var("ZONUS_UI_TEST_SCREEN").ok().map(|outer| {
            let (c, _) = x11rb::connect(Some(&outer)).expect("the outer display");
            let top = c.setup().roots[0].root;
            let children = c.query_tree(top).unwrap().reply().unwrap().children;
            // The compositor's window: the big one.
            let window = (children.into_iter())
                .find(|&w| c.get_geometry(w).unwrap().reply().unwrap().width > 1000)
                .expect("the compositor's window");
            let at = c.translate_coordinates(window, top, 0, 0).unwrap().reply();
            let at = at.unwrap();
            assert_eq!((at.dst_x, at.dst_y), (0, 0), "in the corner");
            Seen { c, window }
        });
        let screen = Screen {
            c,
            root,
            seen,
            scale: 1.0,
        };
        let manager = screen.atom("_NET_WM_CM_S0");
        let owner = screen.c.get_selection_owner(manager).unwrap().reply();
        let nested = std::env::var_os("WAYLAND_DISPLAY").is_some();
        let composited = owner.unwrap().owner != 0 || nested;
        println!("composited: {composited}");
        zonus_ui_winit::run(Demo {
            screen,
            main: None,
            pinned: None,
            button: None,
            menu: None,
            step: 0,
            since: Instant::now(),
            lit: Default::default(),
            dimmed: Default::default(),
            presses: Vec::new(),
            answers: Vec::new(),
            clear: std::env::var_os("ZONUS_UI_TEST_CLEAR").is_some(),
            native_clicks: false,
            composited,
        })
        .unwrap();
        println!("the windows are stacked as they should be");
    }
}
