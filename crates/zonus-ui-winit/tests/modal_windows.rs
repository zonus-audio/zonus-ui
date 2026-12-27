//! Exercise the real popup surface and AppKit view hierarchy on the main thread.
#[cfg(target_os = "macos")]
fn main() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSPopUpMenuWindowLevel};
    use std::time::{Duration, Instant};
    use zonus_ui::{Container, DialogLevel, MessageDialog, Size, WindowKey, tokens};
    use zonus_ui_winit::{App, Shell, WindowSpec};

    #[derive(Default)]
    struct Demo {
        owner: Option<WindowKey>,
        editor: Option<WindowKey>,
        before: Vec<usize>,
        phase: u8,
    }

    impl App for Demo {
        fn start(&mut self, shell: &mut Shell) {
            for (name, pinned) in [
                ("Modal owner", false),
                ("Pinned editor", true),
                ("Settings", false),
            ] {
                let key = shell
                    .open_window(
                        WindowSpec::new(name, Size::new(520.0, 320.0)).always_on_top(pinned),
                        Container::with_background(tokens::PANEL),
                    )
                    .unwrap();
                if pinned {
                    self.editor = Some(key);
                    let host = shell
                        .ui
                        .add_child(shell.ui.root(key).unwrap(), zonus_ui::NativeHost::new())
                        .unwrap();
                    shell.create_native_container(host).unwrap();
                }
                self.owner.get_or_insert(key);
            }
        }

        fn idle(&mut self, shell: &mut Shell) -> Option<Instant> {
            let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
            let windows = app.windows();
            let mut counts = Vec::new();
            let mut covered = true;
            for name in ["Modal owner", "Pinned editor", "Settings"] {
                let win = windows.iter().find(|w| w.title().to_string() == name)?;
                let view = win.contentView()?.subviews().firstObject()?;
                let children = view.subviews();
                covered &= children.lastObject().is_some_and(|top| {
                    let color = top.layer().and_then(|layer| layer.backgroundColor());
                    let alpha = objc2_core_graphics::CGColor::alpha(color.as_deref());
                    top.frame() == view.bounds() && alpha > 0.0 && alpha < 1.0
                });
                counts.push(children.len());
            }
            let editor_popup = windows.iter().find(|w| {
                w.isVisible()
                    && w.parentWindow()
                        .is_some_and(|p| p.title().to_string() == "Pinned editor")
            });
            let popup_dimmed = editor_popup.is_some_and(|w| {
                w.contentView()
                    .and_then(|v| v.subviews().firstObject())
                    .is_some_and(|v| !v.subviews().is_empty())
            });
            let raised = windows.iter().any(|w| {
                w.isVisible()
                    && w.level() > NSPopUpMenuWindowLevel
                    && w.parentWindow()
                        .is_some_and(|p| p.title().to_string() == "Modal owner")
            });
            match self.phase {
                0 => {
                    self.before = counts;
                    let root = shell.ui.root(self.editor.unwrap()).unwrap();
                    shell
                        .ui
                        .open_popup(
                            root,
                            zonus_ui::Button::new("Preset"),
                            zonus_ui::Rect::new(540.0, 40.0, 0.0, 0.0),
                            zonus_ui::Placement::At,
                        )
                        .unwrap();
                    shell
                        .ui
                        .show_dialog(
                            self.owner.unwrap(),
                            MessageDialog::new(
                                DialogLevel::Warning,
                                "Save changes?",
                                "Unsaved changes",
                            ),
                        )
                        .unwrap();
                    self.phase = 1;
                }
                1 if popup_dimmed
                    && raised
                    && covered
                    && counts
                        .iter()
                        .zip(&self.before)
                        .all(|(n, base)| *n == base + 1) =>
                {
                    shell.ui.close_popup(shell.ui.active_dialog().unwrap().1);
                    self.phase = 2;
                }
                2 if !popup_dimmed && !raised && counts == self.before => {
                    println!("Modal raised, all windows dimmed and restored");
                    shell.exit();
                    return None;
                }
                _ => {}
            }
            Some(Instant::now() + Duration::from_millis(50))
        }
    }

    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(45));
        eprintln!("Modal window test timed out");
        std::process::exit(1);
    });
    zonus_ui_winit::run(Demo::default()).unwrap();
}

#[cfg(not(target_os = "macos"))]
fn main() {}
