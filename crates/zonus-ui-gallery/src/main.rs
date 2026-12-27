//! The toolkit's gallery. It grows with every step of the work plan; for now it shows the core:
//! buttons (hover, press, capture, multi-click), a slider (drag capture, cursor, accessibility),
//! meters that animate and repaint only themselves, timer-driven lights, synced scroll views over
//! virtual lists with a zooming scroll bar, tooltips, a context menu, and a second window.
//!
//! `zonus-ui-gallery` opens the window. `ZONUS_UI_TRACE=1` prints every frame's work: when nothing
//! runs, nothing prints. `zonus-ui-gallery --snapshot out.ppm [WxH]` renders the window headless into a
//! file instead; a fourth argument shows a state on top: `menu` (the lanes' context menu) `drag` (a clip dragged) `dock`
//! (the second window, a tab dragged over the bin) `lists` (its table, three rows chosen)
//! or `colour` (its colour picker open). `zonus-ui-gallery --catalog DIR` writes the widget
//! catalog (`docs/widgets/`: every widget in every state and theme, and its README).

mod catalog;
mod clips;
mod docking;
mod lanes;
mod platform;
mod signals;
mod snapshot;
mod switcher;
mod theme;
mod widgets;

use std::time::Duration;

use widgets::{Blinker, Picture};
use zonus_ui::taffy::{self, prelude::*};
use zonus_ui::{
    Action, Button, ButtonAction, Container, DockAction, FieldAction, FieldOptions, ImageId, Label,
    Menu, MenuAction, MenuBar, MenuBarAction, MenuCommand, Meter, NumberAction, NumberEntry,
    PointerButton, PointerKind, Raster, ScrollAction, ScrollBarAction, ShortcutMap, Size, Slider,
    TextField, Ui, ValueAction, ValueRange, Vector, WidgetId, WindowKey, tokens,
};
use zonus_ui_winit::{App, Shell, WindowSpec};

const SIZE: Size = Size::new(640.0, 520.0);
const METERS: usize = 32;
const BLINKERS: usize = 8;

fn root() -> Container {
    Container::with_background(tokens::PANEL)
}

/// A flex column or row with even padding and gaps.
fn flex(direction: FlexDirection, padding: f32, gap: f32) -> Style {
    Style {
        display: Display::Flex,
        flex_direction: direction,
        gap: taffy::Size {
            width: length(gap),
            height: length(gap),
        },
        padding: taffy::Rect {
            left: length(padding),
            right: length(padding),
            top: length(padding),
            bottom: length(padding),
        },
        ..Style::DEFAULT
    }
}

/// A fixed size in logical pixels.
fn fixed(w: f32, h: f32) -> Style {
    Style {
        size: taffy::Size {
            width: length(w),
            height: length(h),
        },
        flex_shrink: 0.0,
        ..Style::DEFAULT
    }
}

/// A button of the top row: 36 high, at least 140 wide.
fn button_style() -> Style {
    Style {
        min_size: taffy::Size {
            width: length(140.0),
            height: auto(),
        },
        ..height(36.0)
    }
}

fn height(h: f32) -> Style {
    Style {
        size: taffy::Size {
            width: auto(),
            height: length(h),
        },
        flex_shrink: 0.0,
        ..Style::DEFAULT
    }
}

fn grow() -> Style {
    Style {
        flex_grow: 1.0,
        flex_basis: length(0.0),
        ..Style::DEFAULT
    }
}

/// The ids the app talks to.
struct Gallery {
    /// A menu bar whose menus are made as they open; its View menu changes the UI scale.
    menu_bar: WidgetId,
    meters_button: WidgetId,
    blink_button: WidgetId,
    window_button: WidgetId,
    ceiling: WidgetId,
    meters: Vec<WidgetId>,
    blinkers: Vec<WidgetId>,
    lanes: lanes::Lanes,
    /// What feeds the meters, as an audio thread would.
    signals: signals::Signals,
}

// The gallery's own icons, 16x16, drawn in black: buttons tint them.
const PLAY: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><path d="M4 2 L13 8 L4 14 Z"/></svg>"#;
const LIGHT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><circle cx="8" cy="7" r="5"/><rect x="6" y="12" width="4" height="3" rx="1"/></svg>"#;
/// A ring with an open centre, where a badge sits (Zonus's Count-In).
const RING: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><circle cx="8" cy="8" r="6.5" fill="none" stroke="black" stroke-width="1.5"/></svg>"#;
const WINDOW: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><path fill-rule="evenodd" d="M1 2 H15 V14 H1 Z M3 6 V12 H13 V6 Z"/></svg>"#;

fn icon(ui: &mut Ui, svg: &[u8]) -> ImageId {
    ui.add_image(Vector::from_svg(svg).expect("the gallery's icons parse"))
}

/// A 64x64 raster made in code, so the gallery needs no image files.
fn swatch(ui: &mut Ui) -> ImageId {
    let pixels = (0..64u32 * 64)
        .flat_map(|i| {
            let (x, y) = (i % 64, i / 64);
            [(x * 4) as u8, (y * 4) as u8, 160, 255]
        })
        .collect();
    ui.add_image(Raster::from_rgba(64, 64, pixels).expect("64x64 pixels"))
}

/// A number as somebody typed it, or nothing. The app's rule lives in its model
/// (`model/TypedValue` in the C++ app); the gallery mimics it: a sign, digits, one decimal point
/// (a comma serving as one), and anything after the number ignored, so "120 bpm" and "12,5" read.
fn typed_number(text: &str) -> Option<f64> {
    let t = text.trim().replace(',', ".");
    let mut end = 0;
    let mut digits = 0;
    let mut point = false;
    for (i, c) in t.char_indices() {
        match c {
            '+' | '-' if i == 0 => {}
            '0'..='9' => digits += 1,
            '.' if !point => point = true,
            _ => break,
        }
        end = i + c.len_utf8();
    }
    if digits == 0 {
        return None;
    }
    t[..end].trim_end_matches('.').parse().ok()
}

/// The gallery under `root`, a `Container`: a column of a button row, the slider, the meters
/// (which take the spare height and width) and the lights.
fn build(ui: &mut Ui, root: WidgetId, themes: &mut switcher::Switcher) -> Gallery {
    ui.set_style(root, flex(FlexDirection::Column, 16.0, 16.0));
    let row = |gap| flex(FlexDirection::Row, 0.0, gap);
    let menu_bar = ui
        .add_child_styled(root, MenuBar::new(&["File", "Edit", "View"]), height(24.0))
        .expect("alive");
    // A heading whose height comes from its text: taffy measures the label.
    ui.add_child(
        root,
        Label::new("zonus-ui gallery: Žluťoučký kůň úpěl ďábelské ódy").with_token(theme::HEADING),
    )
    .expect("alive");
    let buttons = ui
        .add_child_styled(root, Container::new(), height_row(row(12.0), 36.0))
        .expect("alive");
    let (play, light, window) = (icon(ui, PLAY), icon(ui, LIGHT), icon(ui, WINDOW));
    let meters_button = ui
        .add_child_styled(
            buttons,
            Button::new("Start meters")
                .with_icon(play)
                .with_tooltip("Animate the 32 meters (Cmd+M)"),
            button_style(),
        )
        .expect("alive");
    let blink_button = ui
        .add_child_styled(
            buttons,
            Button::new("Blink")
                .with_icon(light)
                .with_tooltip("Blink the lights on timers (Cmd+B)"),
            button_style(),
        )
        .expect("alive");
    let window_button = ui
        .add_child_styled(
            buttons,
            Button::new("Open a second window").with_icon(window),
            button_style(),
        )
        .expect("alive");
    let image = swatch(ui);
    ui.add_child_styled(buttons, Picture { image }, fixed(36.0, 36.0))
        .expect("alive");
    // Pressed and pulled: a cable over every window and the desktop (the screen overlay).
    ui.add_child_styled(buttons, widgets::CableSocket::default(), fixed(28.0, 28.0))
        .expect("alive");
    // In-place editing: a name, a number dragged or typed, and a free text field.
    let edits = ui
        .add_child_styled(root, Container::new(), height_row(row(12.0), 28.0))
        .expect("alive");
    ui.add_child_styled(
        edits,
        widgets::EditableName::new("Track 1"),
        fixed(200.0, 28.0),
    )
    .expect("alive");
    let tempo = NumberEntry::new(120.0, 20.0, 300.0)
        .with_label("Tempo")
        .with_drag_step(0.5)
        .with_parse(typed_number);
    ui.add_child_styled(edits, tempo, fixed(80.0, 28.0))
        .expect("alive");
    let free = TextField::new("Type here").with_options(FieldOptions {
        caption: Some("Note".into()),
        ..FieldOptions::default()
    });
    ui.add_child_styled(edits, free, fixed(150.0, 28.0))
        .expect("alive");
    // The theme, switched at run time.
    themes.add_combo(ui, edits, fixed(140.0, 28.0));
    let ceiling = ui
        .add_child_styled(
            root,
            Slider::horizontal("Meter ceiling", ValueRange::new(0.0, 1.0, 1.0), 1.0),
            height(24.0),
        )
        .expect("alive");
    let meter_row = ui
        .add_child_styled(
            root,
            Container::new(),
            Style {
                flex_grow: 1.0,
                ..row(4.0)
            },
        )
        .expect("alive");
    let signals = signals::Signals::new(METERS);
    let meters = signals
        .sources
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let meter = Meter::new(s.clone()).with_label(format!("Meter {}", i + 1));
            ui.add_child_styled(meter_row, meter, grow())
                .expect("alive")
        })
        .collect();
    let blink_row = ui
        .add_child_styled(root, Container::new(), height_row(row(8.0), 24.0))
        .expect("alive");
    let blinkers = (0..BLINKERS)
        .map(|i| {
            let light = Blinker::new(theme::LIGHTS[i]);
            ui.add_child_styled(blink_row, light, fixed(24.0, 24.0))
                .expect("alive")
        })
        .collect();
    // Scrolling: synced headers and lanes, the lanes' bar zooming.
    let lane_row = ui
        .add_child_styled(root, Container::new(), height_row(row(0.0), 132.0))
        .expect("alive");
    let lanes = lanes::build(ui, lane_row);
    Gallery {
        menu_bar,
        lanes,
        meters_button,
        blink_button,
        window_button,
        ceiling,
        meters,
        blinkers,
        signals,
    }
}

fn height_row(row: Style, h: f32) -> Style {
    Style {
        size: taffy::Size {
            width: auto(),
            height: length(h),
        },
        flex_shrink: 0.0,
        ..row
    }
}

const BAR_QUIT: u32 = 1000;
const BAR_LARGER: u32 = 1001;
const BAR_SMALLER: u32 = 1002;
const BAR_ACTUAL: u32 = 1003;
const BAR_REVEAL: u32 = 1012;

/// The menu bar's menu `i`, made as it opens: the View menu ticks the UI scale in use.
fn bar_menu(i: usize, scale: f32) -> Menu {
    let key = |s: &str| s.parse::<zonus_ui::Shortcut>().expect("a shortcut");
    match i {
        0 => Menu::new()
            .command(MenuCommand::new(1010, "New").shortcut(key("Cmd+N")))
            .command(MenuCommand::new(1011, "Open\u{2026}").shortcut(key("Cmd+O")))
            .command(MenuCommand::new(BAR_REVEAL, "Show the Gallery's File"))
            .separator()
            .command(MenuCommand::new(BAR_QUIT, "Quit").shortcut(key("Cmd+Q"))),
        1 => Menu::new()
            .command(MenuCommand::new(1020, "Undo").shortcut(key("Cmd+Z")))
            .command(MenuCommand::new(1021, "Redo").shortcut(key("Cmd+Shift+Z")))
            .separator()
            .command(MenuCommand::new(1022, "Nothing to paste").disabled()),
        _ => Menu::new()
            .command(MenuCommand::new(BAR_LARGER, "Larger").shortcut(key("Cmd+=")))
            .command(MenuCommand::new(BAR_SMALLER, "Smaller").shortcut(key("Cmd+-")))
            .command(
                MenuCommand::new(BAR_ACTUAL, "Actual Size")
                    .shortcut(key("Cmd+0"))
                    .checked((scale - 1.0).abs() < 1e-3),
            ),
    }
}

/// The gallery's commands, bound to shortcuts: the toolkit routes the keys no widget took here.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Command {
    ToggleMeters,
    ToggleBlink,
    /// The UI scale, a quarter at a time, and back to 1.
    Larger,
    Smaller,
    ActualSize,
}

/// `ZONUS_UI_SCALE=1.5` starts the gallery (and a snapshot) at another UI scale.
fn env_ui_scale(ui: &mut Ui) {
    if let Some(s) = std::env::var("ZONUS_UI_SCALE")
        .ok()
        .and_then(|s| s.parse().ok())
    {
        ui.set_ui_scale(s);
    }
}

fn shortcuts() -> ShortcutMap<Command> {
    let mut map = ShortcutMap::new();
    map.bind("Cmd+M".parse().expect("a shortcut"), Command::ToggleMeters);
    map.bind("Cmd+B".parse().expect("a shortcut"), Command::ToggleBlink);
    map.bind("Cmd+=".parse().expect("a shortcut"), Command::Larger);
    map.bind("Cmd+-".parse().expect("a shortcut"), Command::Smaller);
    map.bind("Cmd+0".parse().expect("a shortcut"), Command::ActualSize);
    map
}

struct GalleryApp {
    shortcuts: ShortcutMap<Command>,
    gallery: Option<Gallery>,
    meters_running: bool,
    blinking: bool,
    /// The dock windows: the second window and floated panels.
    docks: docking::DockWindows,
    themes: switcher::Switcher,
}

impl GalleryApp {
    fn new() -> Self {
        Self::with_theme(None)
    }

    /// The gallery on `theme`, not following the OS; on the starting theme when `None`.
    fn with_theme(theme: Option<&str>) -> Self {
        Self {
            shortcuts: shortcuts(),
            gallery: None,
            meters_running: false,
            blinking: false,
            docks: Default::default(),
            themes: switcher::Switcher::new(theme),
        }
    }

    /// The "Follow the system" toggle shows whether the theme still follows: choosing or loading
    /// one stops it.
    fn show_following(&self, ui: &mut Ui) {
        if let Some(t) = self.docks.control(docking::DockControl::FollowSystem) {
            let on = self.themes.follows();
            ui.with_widget::<zonus_ui::Toggle, _>(t, |w, ctx| w.set_on(ctx, on));
        }
    }

    /// A control of the dock windows that asks the app for something.
    fn dock_control(&mut self, shell: &mut Shell, source: WidgetId, button: docking::DockControl) {
        let Some(win) = shell.ui.window_of(source) else {
            return;
        };
        match button {
            docking::DockControl::OpenFiles => {
                let dialog = zonus_ui_winit::FileDialog::new()
                    .title("Open audio files")
                    .filter("Audio", &["wav", "aiff", "flac", "mp3"]);
                println!("picked {:?}", shell.pick_files(win, &dialog));
            }
            docking::DockControl::LoadTheme => {
                self.themes.load(shell, win);
                self.show_following(shell.ui);
            }
            docking::DockControl::FollowSystem => {}
        }
    }

    fn set_meters(&mut self, ui: &mut Ui, running: bool) {
        let Some(g) = &self.gallery else { return };
        self.meters_running = running;
        g.signals.set_running(running);
        for &m in &g.meters {
            ui.with_widget::<Meter, _>(m, |w, ctx| w.set_active(ctx, running));
        }
    }

    fn set_blinking(&mut self, ui: &mut Ui, on: bool) {
        let Some(g) = &self.gallery else { return };
        self.blinking = on;
        for (i, &b) in g.blinkers.iter().enumerate() {
            // Staggered, so the lights do not all wake the loop at the same instant.
            let delay = Duration::from_millis(60 * i as u64);
            ui.with_widget::<Blinker, _>(b, |w, ctx| w.set_enabled(ctx, on, delay));
        }
    }
}

/// The gallery's icon in the Dock or on its windows.
const ICON: &[u8] = include_bytes!("../icon.svg");

impl App for GalleryApp {
    fn start(&mut self, shell: &mut Shell) {
        shell.ui.set_theme(self.themes.current());
        env_ui_scale(shell.ui);
        let icon = zonus_ui::Vector::from_svg(ICON).expect("the gallery's icon parses");
        shell.set_app_icon(&icon);
        match shell.open_window(WindowSpec::new("zonus-ui gallery", SIZE), root()) {
            Ok(win) => {
                let root = shell.ui.root(win).expect("just opened");
                let gallery = build(shell.ui, root, &mut self.themes);
                if let Some(a) = shell.appearance() {
                    self.themes.appearance(shell.ui, a);
                }
                gallery.signals.spawn();
                self.gallery = Some(gallery);
            }
            Err(e) => eprintln!("zonus-ui-gallery: {e}"),
        }
    }

    fn actions(&mut self, shell: &mut Shell, actions: Vec<Action>) {
        for action in actions {
            let Some(g) = &self.gallery else { return };
            let (meters_button, blink_button, window_button, ceiling) =
                (g.meters_button, g.blink_button, g.window_button, g.ceiling);
            if let Some(widgets::Renamed(name)) = action.get::<widgets::Renamed>() {
                println!("renamed to {name:?}");
                continue;
            }
            if let Some(&ScrollBarAction::Zoom {
                factor,
                anchor_start,
            }) = action.get::<ScrollBarAction>()
            {
                g.lanes.zoom(shell.ui, factor, anchor_start);
                continue;
            }
            if let Some(ScrollAction::Scrolled(p)) = action.get::<ScrollAction>() {
                println!("scrolled to ({}, {})", p.x, p.y);
                continue;
            }
            if let Some(&zonus_ui::ToggleAction::Changed(on)) =
                action.get::<zonus_ui::ToggleAction>()
                && self.docks.button(action.source) == Some(docking::DockControl::FollowSystem)
            {
                self.themes.set_follow(shell.ui, on);
                continue;
            }
            if let Some(a) = action.get::<zonus_ui::ToggleAction>() {
                println!("toggle {a:?}");
                continue;
            }
            if let Some(a) = action.get::<zonus_ui::CheckAction>() {
                println!("checkbox {a:?}");
                continue;
            }
            if let Some(a) = action.get::<zonus_ui::ColourAction>() {
                println!("colour {a:?}");
                continue;
            }
            if let Some(&zonus_ui::ComboAction::Selected(i)) = action.get::<zonus_ui::ComboAction>()
                && self.themes.is_combo(action.source)
            {
                self.themes.choose(shell.ui, i);
                self.show_following(shell.ui);
                continue;
            }
            if let Some(a) = action.get::<zonus_ui::ComboAction>() {
                println!("combo {a:?}");
                continue;
            }
            if let Some(a) = action.get::<zonus_ui::ListAction>() {
                println!("list {a:?}");
                continue;
            }
            if let Some(a) = action.get::<zonus_ui::TreeAction>() {
                println!("tree {a:?}");
                continue;
            }
            if let Some(a) = action.get::<zonus_ui::TableAction>() {
                println!("table {a:?}");
                continue;
            }
            if let Some(a) = action.get::<zonus_ui::TabsAction>() {
                println!("tabs {a:?}");
                continue;
            }
            if let Some(a) = action.get::<zonus_ui::RadioAction>() {
                println!("radio {a:?}");
                continue;
            }
            if let Some(d) = action.get::<DockAction>() {
                self.docks.act(shell, d);
                continue;
            }
            if let Some(&MenuBarAction::Opening(i)) = action.get::<MenuBarAction>() {
                let bar = g.menu_bar;
                let menu = bar_menu(i, shell.ui.ui_scale());
                shell
                    .ui
                    .with_widget::<MenuBar, _>(bar, |b, ctx| b.open(ctx, i, menu));
                continue;
            }
            if let Some(MenuAction::Chosen(id)) = action.get::<MenuAction>() {
                match *id {
                    BAR_LARGER => shell.ui.set_ui_scale(shell.ui.ui_scale() + 0.25),
                    BAR_SMALLER => shell.ui.set_ui_scale(shell.ui.ui_scale() - 0.25),
                    BAR_ACTUAL => shell.ui.set_ui_scale(1.0),
                    BAR_QUIT => shell.exit(),
                    BAR_REVEAL => {
                        // `Shell::reveal`: the file manager opens on the gallery's own binary.
                        let shown = std::env::current_exe()
                            .map_err(|e| e.to_string())
                            .and_then(|exe| shell.reveal(&exe));
                        println!("reveal: {shown:?}");
                    }
                    id if id >= 1000 => println!("menu bar chose {id}"),
                    id => println!("menu chose {}", lanes::command_name(id)),
                }
                continue;
            }
            if let Some(n) = action.get::<NumberAction>() {
                println!("tempo {n:?}");
                continue;
            }
            if let Some(f) = action.get::<FieldAction>() {
                if let FieldAction::Committed { text, by } = f {
                    println!("field committed {text:?} by {by:?}");
                }
                continue;
            }
            if action.get::<ButtonAction>().is_some()
                && let Some(b) = self.docks.button(action.source)
            {
                self.dock_control(shell, action.source, b);
                continue;
            }
            if let Some(ButtonAction::Pressed { clicks }) = action.get::<ButtonAction>() {
                println!(
                    "pressed {:?} ({} click{})",
                    shell.ui.debug_name(action.source),
                    clicks,
                    if *clicks == 1 { "" } else { "s" }
                );
                if action.source == meters_button {
                    self.set_meters(shell.ui, !self.meters_running);
                } else if action.source == blink_button {
                    self.set_blinking(shell.ui, !self.blinking);
                } else if action.source == window_button && self.docks.is_open() {
                    println!("second window raised");
                    self.docks.raise(shell);
                } else if action.source == window_button {
                    let clips = g.lanes.clips.clone();
                    self.docks.open(shell, &clips, self.themes.follows());
                }
            } else if let Some(&ValueAction::Changed(v) | &ValueAction::Committed(v)) =
                action.get::<ValueAction>()
                && action.source == ceiling
            {
                g.signals.set_ceiling(v as f32);
            } else if let Some(v) = action.get::<ValueAction>() {
                println!("value {:?}: {v:?}", shell.ui.debug_name(action.source));
            }
        }
    }

    fn key(&mut self, shell: &mut Shell, _window: WindowKey, event: &zonus_ui::KeyEvent) -> bool {
        let Some(&command) = self.shortcuts.find(event) else {
            return false;
        };
        println!(
            "shortcut {} -> {command:?}",
            self.shortcuts.shortcuts_for(&command)[0]
        );
        match command {
            Command::ToggleMeters => self.set_meters(shell.ui, !self.meters_running),
            Command::ToggleBlink => self.set_blinking(shell.ui, !self.blinking),
            Command::Larger | Command::Smaller | Command::ActualSize => {
                let now = shell.ui.ui_scale();
                let scale = match command {
                    Command::Larger => now + 0.25,
                    Command::Smaller => now - 0.25,
                    _ => 1.0,
                };
                shell.ui.set_ui_scale(scale);
                println!("ui scale {}", shell.ui.ui_scale());
            }
        }
        true
    }

    fn native_placed(&mut self, _shell: &mut Shell, place: &zonus_ui::NativePlace) {
        self.docks.native_placed(place);
    }

    fn appearance_changed(&mut self, shell: &mut Shell, appearance: zonus_ui::Appearance) {
        self.themes.appearance(shell.ui, appearance);
    }

    fn close_requested(&mut self, shell: &mut Shell, window: WindowKey) {
        if !self.docks.close(shell, window) {
            shell.exit();
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let result = match args.get(1).map(String::as_str) {
        Some("--snapshot") => {
            // An optional third argument is the window size, `WIDTHxHEIGHT` in logical pixels.
            let size = args
                .get(3)
                .and_then(|s| s.split_once('x'))
                .and_then(|(w, h)| Some(Size::new(w.parse().ok()?, h.parse().ok()?)))
                .unwrap_or(SIZE);
            let state = args.get(4).map(String::as_str);
            snapshot::write(
                args.get(2).map_or("gallery.ppm", String::as_str),
                size,
                state,
            )
        }
        // The widget catalog: its pictures and README into the directory given.
        Some("--catalog") => catalog::write(args.get(2).map_or("docs/widgets", String::as_str)),
        _ => zonus_ui_winit::run(GalleryApp::new()),
    };
    if let Err(e) = result {
        eprintln!("zonus-ui-gallery: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::typed_number;

    #[test]
    fn the_shortcuts_parse() {
        assert_eq!(
            super::shortcuts()
                .shortcuts_for(&super::Command::Larger)
                .len(),
            1
        );
    }

    #[test]
    fn the_icon_is_a_square_drawing_opaque_in_its_middle() {
        let icon = zonus_ui::Vector::from_svg(super::ICON).expect("parses");
        let s = icon.natural_size();
        assert_eq!(s.w, s.h, "square: {s:?}");
        let r = icon.rasterize(64, 64);
        assert_eq!(r.pixel(32, 32)[3], 255, "the middle drawn");
        assert_eq!(
            r.pixel(0, 0)[3],
            0,
            "the corner clear, outside the rounding"
        );
    }

    #[test]
    fn a_typed_number_reads_as_the_cpp_apps_rule_reads_it() {
        assert_eq!(typed_number("120"), Some(120.0));
        assert_eq!(typed_number(" -6.5 "), Some(-6.5));
        assert_eq!(typed_number("+3"), Some(3.0));
        assert_eq!(
            typed_number("12,5"),
            Some(12.5),
            "a comma is a decimal point"
        );
        assert_eq!(typed_number("120 bpm"), Some(120.0));
        assert_eq!(typed_number("-6 dB"), Some(-6.0));
        assert_eq!(typed_number("32s"), Some(32.0));
        assert_eq!(typed_number("0"), Some(0.0), "a typed zero is still zero");
        for nothing in ["", "abc", "-", "."] {
            assert_eq!(typed_number(nothing), None, "{nothing:?} is not a number");
        }
    }
}
