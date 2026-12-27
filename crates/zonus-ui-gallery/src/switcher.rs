//! Switching themes at run time: a combo of the gallery's themes, user theme files loaded through
//! the platform's file dialog, and following the OS's appearance (Dark when it is dark, Light when
//! it is light), which the gallery does until a theme is chosen or loaded by hand.
//! `ZONUS_UI_THEME=<name>` starts the gallery (and a snapshot) on another built-in theme, not
//! following.

use zonus_ui::taffy::Style;
use zonus_ui::{Appearance, Combo, Theme, ThemeSet, Ui, WidgetId, WindowKey};
use zonus_ui_winit::{FileDialog, Shell};

use crate::theme;

pub struct Switcher {
    pub set: ThemeSet,
    combo: Option<WidgetId>,
    current: String,
    /// Whether the theme follows the OS, and what the OS last said.
    follow: bool,
    os: Option<Appearance>,
}

impl Switcher {
    /// The switcher on `theme`, or on `ZONUS_UI_THEME`'s, not following the OS; else following.
    pub fn new(theme: Option<&str>) -> Self {
        let set = theme::themes();
        let chosen = theme
            .map(str::to_owned)
            .or_else(|| std::env::var("ZONUS_UI_THEME").ok())
            .filter(|n| set.get(n).is_some());
        let follow = chosen.is_none();
        let current = chosen.unwrap_or_else(|| set.default_theme().name.clone());
        Self {
            set,
            combo: None,
            current,
            follow,
            os: None,
        }
    }

    pub fn follows(&self) -> bool {
        self.follow
    }

    /// The OS's appearance, now or as it changed.
    pub fn appearance(&mut self, ui: &mut Ui, appearance: Appearance) {
        self.os = Some(appearance);
        if self.follow {
            self.follow_os(ui);
        }
    }

    /// The "Follow the system" toggle.
    pub fn set_follow(&mut self, ui: &mut Ui, on: bool) {
        self.follow = on;
        if on {
            self.follow_os(ui);
        }
    }

    fn follow_os(&mut self, ui: &mut Ui) {
        let name = match self.os {
            Some(Appearance::Dark) => "Dark",
            Some(Appearance::Light) => "Light",
            None => return,
        };
        if name != self.current {
            println!("theme {name:?}, following the system");
            self.current = name.to_owned();
            ui.set_theme(self.current());
            let index = self.index();
            if let Some(combo) = self.combo {
                ui.with_widget::<Combo, _>(combo, |c, ctx| c.set_selected(ctx, index));
            }
        }
    }

    pub fn current(&self) -> Theme {
        self.set
            .get(&self.current)
            .unwrap_or(self.set.default_theme())
            .clone()
    }

    fn names(&self) -> Vec<&str> {
        self.set.names().collect()
    }

    fn index(&self) -> usize {
        self.names()
            .iter()
            .position(|n| *n == self.current)
            .unwrap_or(0)
    }

    /// The combo that chooses the theme, under `parent`.
    pub fn add_combo(&mut self, ui: &mut Ui, parent: WidgetId, style: Style) {
        let combo = Combo::new(&self.names(), self.index()).with_label("Theme");
        self.combo = ui.add_child_styled(parent, combo, style);
    }

    pub fn is_combo(&self, id: WidgetId) -> bool {
        self.combo == Some(id)
    }

    /// The combo chose `index`; the theme no longer follows the OS.
    pub fn choose(&mut self, ui: &mut Ui, index: usize) {
        self.follow = false;
        if let Some(name) = self.names().get(index).map(|n| n.to_string()) {
            println!("theme {name:?}");
            self.current = name;
            ui.set_theme(self.current());
        }
    }

    /// Asks for a theme file, loads it, prints what it got wrong and switches to it.
    pub fn load(&mut self, shell: &mut Shell, window: WindowKey) {
        let dialog = FileDialog::new()
            .title("Load a theme")
            .filter("Theme", &["json"]);
        let Some(path) = shell.pick_file(window, &dialog) else {
            return;
        };
        match self.set.load_file(&path) {
            Ok(loaded) => {
                println!("theme {:?} loaded from {}", loaded.name, path.display());
                for issue in &loaded.issues {
                    println!("  {issue}");
                }
                self.follow = false;
                self.current = loaded.name;
                let (names, index) = (self.names(), self.index());
                if let Some(combo) = self.combo {
                    shell
                        .ui
                        .with_widget::<Combo, _>(combo, |c, ctx| c.set_items(ctx, &names, index));
                }
                shell.ui.set_theme(self.current());
            }
            Err(e) => println!("theme not loaded from {}: {e}", path.display()),
        }
    }
}
