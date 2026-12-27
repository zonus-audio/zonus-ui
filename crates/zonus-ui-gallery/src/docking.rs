//! Docking in the gallery: the second window is a dock, and a panel floated from it gets a window
//! of its own. The layout model here is the gallery's: just enough tree editing to answer the
//! dock's actions (a tab chosen, a divider moved, a panel dropped, closed or floated). The app's
//! real model is the C++ `DockLayout`, ported in P6; this is not it, and nothing else uses it.

use zonus_ui::taffy::Style;
use zonus_ui::taffy::prelude::*;
use zonus_ui::{
    Axis, Button, CheckState, Checkbox, ColourSwatch, Column, Combo, Container, Dock, DockAction,
    DockNode, DropPlace, DropZone, Knob, Label, List, NativeHost, NativePlace, PanelInfo, Point,
    Progress, RadioGroup, Rect, Size, Slider, Table, Tabs, Toggle, Tree, TreeItem, ValueRange,
    WidgetId, WindowKey, tokens,
};
use zonus_ui_winit::{Shell, WindowSpec};

use crate::clips::{Bin, Model};
use crate::platform::Editor;

/// Every dock window's tree, by the dock's name.
#[derive(Debug, Clone, Default)]
pub struct Layout {
    pub docks: Vec<(String, DockNode)>,
    pub closed: Vec<String>,
    floats: usize,
}

/// What the gallery must do after an action: which docks to show again, which window to open for
/// a floated panel, which docks are empty now.
#[derive(Debug, Default)]
pub struct Effects {
    pub changed: Vec<String>,
    pub new_dock: Option<String>,
    pub emptied: Vec<String>,
}

fn tabs(panels: Vec<String>) -> DockNode {
    DockNode::Tabs { panels, active: 0 }
}

impl Layout {
    pub fn tree(&self, dock: &str) -> Option<&DockNode> {
        self.docks.iter().find(|d| d.0 == dock).map(|d| &d.1)
    }

    fn tree_mut(&mut self, dock: &str) -> Option<&mut DockNode> {
        self.docks
            .iter_mut()
            .find(|d| d.0 == dock)
            .map(|d| &mut d.1)
    }

    pub fn apply(&mut self, action: &DockAction) -> Effects {
        let mut fx = Effects::default();
        match action {
            DockAction::Activate { dock, path, index } => {
                if let Some(DockNode::Tabs { active, .. }) =
                    self.tree_mut(dock).and_then(|t| node_mut(t, path))
                {
                    *active = *index;
                    fx.changed.push(dock.clone());
                }
            }
            DockAction::Resized { dock, path, ratios } => {
                if let Some(DockNode::Split { ratios: r, .. }) =
                    self.tree_mut(dock).and_then(|t| node_mut(t, path))
                {
                    *r = ratios.clone();
                    fx.changed.push(dock.clone());
                }
            }
            DockAction::Drop { panel, dock, place } => {
                // Mark the panel where it is, insert it at the target (whose path still holds),
                // then take the marked one out: dropping a lone panel onto its own leaf loses
                // nothing.
                const OLD: &str = "\u{0}old";
                for (_, t) in &mut self.docks {
                    rename(t, panel, OLD);
                }
                if let Some(t) = self.tree_mut(dock) {
                    insert(t, panel, place);
                }
                self.remove_everywhere(OLD, &mut fx);
                fx.changed.push(dock.clone());
            }
            // The window's level is the app's, not the layout's (`DockWindows::act`).
            DockAction::Pin { .. } => {}
            // The app's menu for a tab (the gallery has none).
            DockAction::TabMenu { .. } => {}
            DockAction::Close { panel } => {
                self.remove_everywhere(panel, &mut fx);
                self.closed.push(panel.clone());
            }
            // From a float window: back into the second window's dock, beside what is there.
            DockAction::Float { panel } if self.is_floating(panel) => {
                self.remove_everywhere(panel, &mut fx);
                if let Some(t) = self.tree_mut("main") {
                    insert(t, panel, &DropPlace::Wall(DropZone::Right));
                    fx.changed.push("main".into());
                }
            }
            DockAction::Float { panel } => {
                self.remove_everywhere(panel, &mut fx);
                self.floats += 1;
                let name = format!("float-{}", self.floats);
                self.docks.push((name.clone(), tabs(vec![panel.clone()])));
                fx.new_dock = Some(name);
            }
        }
        fx.changed.sort();
        fx.changed.dedup();
        fx
    }

    /// Takes `panel` out of every tree; trees left empty are dropped (their windows close).
    /// Whether `panel` is in a float window's dock.
    fn is_floating(&self, panel: &str) -> bool {
        self.docks
            .iter()
            .any(|(name, t)| name.starts_with("float-") && contains(t, panel))
    }

    fn remove_everywhere(&mut self, panel: &str, fx: &mut Effects) {
        for (name, t) in &mut self.docks {
            if contains(t, panel) {
                remove(t, panel);
                fx.changed.push(name.clone());
            }
        }
        let (empty, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.docks)
            .into_iter()
            .map(|(n, t)| (n, normalize(t)))
            .partition(|(_, t)| t.is_none());
        self.docks = kept
            .into_iter()
            .map(|(n, t)| (n, t.expect("kept")))
            .collect();
        fx.emptied.extend(empty.into_iter().map(|(n, _)| n));
        fx.changed.retain(|c| !fx.emptied.contains(c));
    }
}

fn node_mut<'a>(node: &'a mut DockNode, path: &[usize]) -> Option<&'a mut DockNode> {
    let mut at = node;
    for &i in path {
        let DockNode::Split { children, .. } = at else {
            return None;
        };
        at = children.get_mut(i)?;
    }
    Some(at)
}

fn contains(node: &DockNode, panel: &str) -> bool {
    match node {
        DockNode::Tabs { panels, .. } => panels.iter().any(|p| p == panel),
        DockNode::Split { children, .. } => children.iter().any(|c| contains(c, panel)),
    }
}

fn rename(node: &mut DockNode, from: &str, to: &str) {
    match node {
        DockNode::Tabs { panels, .. } => {
            for p in panels.iter_mut().filter(|p| *p == from) {
                *p = to.to_owned();
            }
        }
        DockNode::Split { children, .. } => children.iter_mut().for_each(|c| rename(c, from, to)),
    }
}

fn remove(node: &mut DockNode, panel: &str) {
    match node {
        DockNode::Tabs { panels, active } => {
            if let Some(i) = panels.iter().position(|p| p == panel) {
                panels.remove(i);
                if *active >= i && *active > 0 {
                    *active -= 1;
                }
            }
        }
        DockNode::Split { children, .. } => children.iter_mut().for_each(|c| remove(c, panel)),
    }
}

/// Drops empty tab groups, folds a split of one child into that child; `None` if nothing is left.
fn normalize(node: DockNode) -> Option<DockNode> {
    match node {
        DockNode::Tabs { panels, active } if !panels.is_empty() => Some(DockNode::Tabs {
            active: active.min(panels.len() - 1),
            panels,
        }),
        DockNode::Tabs { .. } => None,
        DockNode::Split {
            axis,
            children,
            ratios,
        } => {
            let (kids, rs): (Vec<DockNode>, Vec<f32>) = children
                .into_iter()
                .zip(ratios.into_iter().chain(std::iter::repeat(1.0)))
                .filter_map(|(c, r)| normalize(c).map(|c| (c, r)))
                .unzip();
            match kids.len() {
                0 => None,
                1 => kids.into_iter().next(),
                _ => {
                    let sum: f32 = rs.iter().sum::<f32>().max(1e-6);
                    Some(DockNode::Split {
                        axis,
                        children: kids,
                        ratios: rs.iter().map(|r| r / sum).collect(),
                    })
                }
            }
        }
    }
}

fn insert(tree: &mut DockNode, panel: &str, place: &DropPlace) {
    let new = || tabs(vec![panel.to_owned()]);
    let split = |zone: DropZone, existing: DockNode, share: f32| {
        let axis = match zone {
            DropZone::Left | DropZone::Right => Axis::Horizontal,
            _ => Axis::Vertical,
        };
        let first = matches!(zone, DropZone::Left | DropZone::Top);
        let (children, ratios) = if first {
            (vec![new(), existing], vec![share, 1.0 - share])
        } else {
            (vec![existing, new()], vec![1.0 - share, share])
        };
        DockNode::Split {
            axis,
            children,
            ratios,
        }
    };
    match place {
        DropPlace::Wall(zone) => {
            let old = std::mem::replace(tree, tabs(Vec::new()));
            *tree = split(*zone, old, 0.25);
        }
        DropPlace::Leaf { path, zone } => {
            let Some(leaf) = node_mut(tree, path) else {
                return;
            };
            match (zone, leaf) {
                (DropZone::Centre, DockNode::Tabs { panels, active }) => {
                    panels.push(panel.to_owned());
                    *active = panels.len() - 1;
                }
                (zone, leaf) => {
                    let old = std::mem::replace(leaf, tabs(Vec::new()));
                    *leaf = split(*zone, old, 0.5);
                }
            }
        }
    }
}

/// A pan position as a mixer writes it: L50, C, R25.
fn pan_label(v: f64) -> String {
    let p = (v * 100.0).round();
    if p == 0.0 {
        "C".into()
    } else if p < 0.0 {
        format!("L{}", -p)
    } else {
        format!("R{p}")
    }
}

/// Registers the second window's panels (once: they outlive its windows) and returns its first
/// tree: the slider and notes tabbed, the clip bin beside them.
/// What a control of the dock windows asks the app for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockControl {
    OpenFiles,
    LoadTheme,
    /// A toggle: the theme follows the OS's appearance.
    FollowSystem,
}

/// The first layout, and the panels on their first call. The second is the controls that ask the
/// app for something, the first time only; `follow` is whether the theme follows the OS.
pub fn first_tree(
    ui: &mut zonus_ui::Ui,
    dock: WidgetId,
    clips: &Model,
    follow: bool,
) -> (DockNode, Vec<(WidgetId, DockControl)>) {
    let mut buttons = Vec::new();
    // A toolbar: a bar, sized by its buttons, moved by its grip.
    if ui.dock_panel("tools").is_none() {
        let bar = PanelInfo {
            bar: true,
            ..PanelInfo::new("Tools")
        };
        if let Some(panel) = ui.add_dock_panel(dock, "tools", Container::new(), bar) {
            let row = Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::CENTER,
                gap: zonus_ui::taffy::Size {
                    width: length(4.0),
                    height: length(0.0),
                },
                padding: zonus_ui::taffy::Rect {
                    left: length(2.0),
                    right: length(4.0),
                    top: length(0.0),
                    bottom: length(0.0),
                },
                size: zonus_ui::taffy::Size {
                    width: auto(),
                    height: length(30.0),
                },
                ..Style::DEFAULT
            };
            ui.set_style(panel, row);
            for label in ["Cut", "Copy", "Paste"] {
                let h = Style {
                    size: zonus_ui::taffy::Size {
                        width: auto(),
                        height: length(24.0),
                    },
                    ..Style::DEFAULT
                };
                ui.add_child_styled(panel, Button::new(label).flat(), h);
            }
            // At the bar's right end, over the editor: its menu opens down into the editor, on
            // a window of its own (a plug-in's preset menu, lane G).
            let presets = Style {
                margin: zonus_ui::taffy::Rect {
                    left: zonus_ui::taffy::LengthPercentageAuto::auto(),
                    right: length(0.0),
                    top: length(0.0),
                    bottom: length(0.0),
                },
                size: zonus_ui::taffy::Size {
                    width: length(90.0),
                    height: length(24.0),
                },
                ..Style::DEFAULT
            };
            ui.add_child_styled(panel, crate::widgets::MenuButton::new("Presets"), presets);
        }
    }
    if ui.dock_panel("slider").is_none() {
        // A slider is a row, not a pane: it sits in a padded column.
        if let Some(panel) = ui.add_dock_panel(dock, "slider", Container::new(), info("Slider")) {
            let column = Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                padding: zonus_ui::taffy::Rect {
                    left: length(16.0),
                    right: length(16.0),
                    top: length(16.0),
                    bottom: length(16.0),
                },
                ..Style::DEFAULT
            };
            ui.set_style(panel, column);
            let row = Style {
                size: zonus_ui::taffy::Size {
                    width: auto(),
                    height: length(24.0),
                },
                ..Style::DEFAULT
            };
            ui.add_child_styled(
                panel,
                Slider::horizontal("Second window slider", ValueRange::new(0.0, 1.0, 0.5), 0.5),
                row,
            );
        }
        ui.add_dock_panel(
            dock,
            "notes",
            Label::new("Drag a tab onto another group, an edge or a wall; ↗ floats a panel."),
            info("Notes"),
        );
        // The catalogue's buttons, in a padded column.
        if let Some(panel) = ui.add_dock_panel(dock, "controls", Container::new(), info("Controls"))
        {
            let column = Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                gap: zonus_ui::taffy::Size {
                    width: length(8.0),
                    height: length(8.0),
                },
                padding: zonus_ui::taffy::Rect {
                    left: length(16.0),
                    right: length(16.0),
                    top: length(16.0),
                    bottom: length(16.0),
                },
                ..Style::DEFAULT
            };
            ui.set_style(panel, column);
            let row = || Style {
                flex_shrink: 0.0,
                align_self: Some(AlignSelf::FLEX_START),
                ..Style::DEFAULT
            };
            ui.add_child_styled(panel, Toggle::new("Loop", false), row());
            ui.add_child_styled(
                panel,
                Checkbox::new("Snap (some clips on)", CheckState::Mixed),
                row(),
            );
            ui.add_child_styled(panel, RadioGroup::new(&["Bar", "Beat", "1/16"], 1), row());
            ui.add_child_styled(
                panel,
                Combo::new(&["44.1 kHz", "48 kHz", "88.2 kHz", "96 kHz"], 1)
                    .with_label("Sample rate"),
                row(),
            );
            ui.add_child_styled(panel, Button::new("Disabled").disabled(), row());
            // The platform's file dialog, modal to this window, and a user's theme file.
            for (label, b) in [
                ("Open files\u{2026}", DockControl::OpenFiles),
                ("Load a theme\u{2026}", DockControl::LoadTheme),
            ] {
                if let Some(id) = ui.add_child_styled(panel, Button::new(label), row()) {
                    buttons.push((id, b));
                }
            }
            let toggle = Toggle::new("Follow the system", follow);
            if let Some(id) = ui.add_child_styled(panel, toggle, row()) {
                buttons.push((id, DockControl::FollowSystem));
            }
            // A colour, picked from the C++ app's palette or anywhere, and a progress that
            // nobody knows the end of.
            let palette = crate::theme::palette();
            ui.add_child_styled(
                panel,
                ColourSwatch::new(palette[0]).with_palette(&palette),
                row(),
            );
            let bar = Style {
                size: zonus_ui::taffy::Size {
                    width: length(160.0),
                    height: length(6.0),
                },
                flex_shrink: 0.0,
                ..Style::DEFAULT
            };
            if let Some(p) = ui.add_child_styled(panel, Progress::new(Some(0.4)), bar) {
                ui.with_widget::<Progress, _>(p, |w, ctx| w.set_progress(ctx, None));
            }
            // A knob and a fader, side by side.
            let pair = Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Row,
                gap: zonus_ui::taffy::Size {
                    width: length(16.0),
                    height: length(0.0),
                },
                flex_shrink: 0.0,
                ..Style::DEFAULT
            };
            if let Some(r) = ui.add_child_styled(panel, Container::new(), pair) {
                let pan = Knob::new("Pan", ValueRange::new(-1.0, 1.0, 0.0), 0.0)
                    .bipolar()
                    .with_format(pan_label);
                ui.add_child(r, pan);
                let fader = Style {
                    size: zonus_ui::taffy::Size {
                        width: length(24.0),
                        height: length(96.0),
                    },
                    ..Style::DEFAULT
                };
                let volume = ValueRange::new(0.0, 1.0, 0.8).with_mid(0.25);
                ui.add_child_styled(r, Slider::vertical("Volume", volume, 0.8), fader);
            }
        }
        // The catalogue's lists: a list, a tree and a table, on tabs.
        if let Some(panel) = ui.add_dock_panel(
            dock,
            "browser",
            Tabs::new(&["List", "Tree", "Table"], 0),
            info("Browser"),
        ) {
            ui.add_child(
                panel,
                List::new(2000, |i| format!("Track {}", i + 1)).multi(),
            );
            let item = |id, label: &str, children| TreeItem {
                id,
                label: label.into(),
                children,
            };
            let tree = vec![
                item(
                    1,
                    "Drums",
                    vec![
                        item(11, "Kick", vec![]),
                        item(12, "Snare", vec![]),
                        item(13, "Hats", vec![]),
                    ],
                ),
                item(2, "Bass", vec![item(21, "Sub", vec![])]),
                item(
                    3,
                    "Keys",
                    vec![
                        item(31, "Piano", vec![]),
                        item(32, "Pad", vec![item(321, "Layer A", vec![])]),
                    ],
                ),
            ];
            ui.add_child(panel, Tree::new(tree));
            let columns = vec![
                Column::new("Track", 140.0),
                Column::new("Gain", 80.0),
                Column::new("Pan", 60.0),
            ];
            ui.add_child(
                panel,
                Table::new(columns, 200, |r, c| match c {
                    0 => format!("Track {}", r + 1),
                    1 => format!("{:.1} dB", -((r % 24) as f32) * 0.5 + 0.0),
                    _ => pan_label(((r % 9) as f64 - 4.0) / 4.0),
                })
                .multi(),
            );
        }
        // Where a device's editor goes: a native child view the toolkit moves with this panel.
        ui.add_dock_panel(dock, "editor", NativeHost::new(), info("Editor"));
        if let Some(bin) = ui.add_dock_panel(dock, "bin", Bin::new(clips.clone()), info("Bin")) {
            ui.add_child(bin, Label::new("Drop clips here to delete them"));
        }
    }
    let panels = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let tree = DockNode::Split {
        axis: Axis::Vertical,
        children: vec![
            tabs(panels(&["tools"])),
            DockNode::Split {
                axis: Axis::Horizontal,
                children: vec![
                    tabs(panels(&["slider", "notes", "controls"])),
                    tabs(panels(&["editor", "bin", "browser"])),
                ],
                ratios: vec![0.5, 0.5],
            },
        ],
        ratios: vec![0.1, 0.9],
    };
    (tree, buttons)
}

/// The dock windows: the gallery's second window and the ones floated panels get.
#[derive(Default)]
pub struct DockWindows {
    pub layout: Layout,
    /// Each dock's name, window and widget.
    windows: Vec<(String, WindowKey, WidgetId)>,
    /// The device editor stand-in in the "editor" panel, and that panel's host.
    editor: Option<(Editor, WidgetId)>,
    /// The controls' buttons that ask the app for something.
    buttons: Vec<(WidgetId, DockControl)>,
}

fn info(title: &str) -> PanelInfo {
    PanelInfo {
        title: title.into(),
        closable: true,
        central: false,
        bar: false,
    }
}

impl DockWindows {
    pub fn is_open(&self) -> bool {
        !self.windows.is_empty()
    }

    /// The second window to the front, as an app raises a window asked for again
    /// (`Shell::raise_window`).
    pub fn raise(&self, shell: &mut Shell) {
        if let Some(&(_, key, _)) = self.windows.iter().find(|w| w.0 == "main") {
            shell.raise_window(key);
        }
    }

    /// The second window: a dock with the slider and notes tabbed, and the clip bin beside them.
    pub fn open(&mut self, shell: &mut Shell, clips: &Model, follow: bool) {
        let spec = WindowSpec::new("zonus-ui gallery: second window", Size::new(480.0, 400.0));
        let Some((_, dock)) = self.open_window(shell, "main", spec) else {
            return;
        };
        let (tree, buttons) = first_tree(shell.ui, dock, clips, follow);
        if !buttons.is_empty() {
            self.buttons = buttons;
        }
        self.layout.docks = vec![("main".into(), tree)];
        self.show(shell, "main");
        self.open_editor(shell);
    }

    /// The editor stand-in, opened into a native container at the editor panel's host.
    fn open_editor(&mut self, shell: &mut Shell) {
        let Some(host) = shell.ui.dock_panel("editor") else {
            return;
        };
        match Editor::open(shell, host, Size::new(200.0, 150.0)) {
            Ok(editor) => self.editor = Some((editor, host)),
            Err(e) => eprintln!("zonus-ui-gallery: no editor stand-in: {e}"),
        }
    }

    /// The toolkit placed the editor: it takes the host's size.
    pub fn native_placed(&mut self, place: &NativePlace) {
        if let Some((editor, host)) = &mut self.editor
            && *host == place.host
        {
            editor.resize(place.rect.size());
        }
    }

    /// Just right of the second window, in the platform's logical pixels.
    fn beside_second(&self, shell: &Shell) -> Option<Point> {
        let &(_, win, _) = self.windows.iter().find(|w| w.0 == "main")?;
        let (at, size) = (shell.ui.window_position(win)?, shell.ui.window_size(win)?);
        let scale = shell.ui.ui_scale();
        Some(Point::new((at.x + size.w) * scale + 16.0, at.y * scale))
    }

    fn open_window(
        &mut self,
        shell: &mut Shell,
        name: &str,
        spec: WindowSpec,
    ) -> Option<(WindowKey, WidgetId)> {
        let spec_frameless = !spec.decorations;
        let win = shell
            .open_window(spec, Container::with_background(tokens::PANEL))
            .ok()?;
        let root = shell.ui.root(win)?;
        let grow = Style {
            flex_grow: 1.0,
            ..Style::DEFAULT
        };
        let dock = if spec_frameless {
            Dock::new(name).floating()
        } else {
            Dock::new(name)
        };
        let dock = shell.ui.add_child_styled(root, dock, grow)?;
        self.windows.push((name.to_owned(), win, dock));
        Some((win, dock))
    }

    fn show(&mut self, shell: &mut Shell, name: &str) {
        let (Some(tree), Some(&(_, _, dock))) = (
            self.layout.tree(name).cloned(),
            self.windows.iter().find(|w| w.0 == name),
        ) else {
            return;
        };
        shell.ui.set_dock_tree(dock, tree);
    }

    /// Applies what the user did in a dock, and shows the result in every window it touched.
    /// The widget of a control, once the dock windows have been opened.
    pub fn control(&self, which: DockControl) -> Option<WidgetId> {
        self.buttons
            .iter()
            .find(|(_, c)| *c == which)
            .map(|&(id, _)| id)
    }

    /// What a control of the dock windows asks for, if `source` is one of theirs.
    pub fn button(&self, source: WidgetId) -> Option<DockControl> {
        self.buttons
            .iter()
            .find(|(id, _)| *id == source)
            .map(|&(_, b)| b)
    }

    pub fn act(&mut self, shell: &mut Shell, action: &DockAction) {
        println!("dock {action:?}");
        let fx = self.layout.apply(action);
        if let Some(name) = &fx.new_dock {
            let title = format!("zonus-ui gallery: {name}");
            // A floating panel opens beside the second window, pinned above the others, as the
            // Zonus app's FX panel opens beside its track.
            // Without a frame: its dock's headers move it, pin it and dock its panels back.
            let spec = WindowSpec::new(title, Size::new(480.0, 400.0))
                .always_on_top(true)
                .decorations(false);
            // Kept on the work area of the monitor it would open on, as an app must: neither
            // winit nor the platform keeps a window placed `at` a point on the screen.
            let spec = match self.beside_second(shell) {
                Some(at) => {
                    let place = Rect::from_origin_size(at, spec.size);
                    let place = match shell.work_area_at(at) {
                        Some(area) => place.kept_inside(area),
                        None => place,
                    };
                    spec.at(place.origin())
                }
                None => spec,
            };
            if let Some((win, dock)) = self.open_window(shell, name, spec) {
                // A step lighter than the main window, so it stands off the dark desktop.
                shell
                    .ui
                    .set_window_variant(win, Some(zonus_ui::tokens::FLOATING));
                shell.ui.set_dock_pinned(dock, true);
                self.show(shell, name);
            }
        }
        if let DockAction::Pin { dock, on } = action
            && let Some(&(_, win, d)) = self.windows.iter().find(|w| &w.0 == dock)
        {
            shell.set_always_on_top(win, *on);
            shell.ui.set_dock_pinned(d, *on);
        }
        for name in &fx.changed {
            self.show(shell, name);
        }
        for name in &fx.emptied {
            if let Some(i) = self.windows.iter().position(|w| &w.0 == name) {
                let (_, win, _) = self.windows.remove(i);
                shell.close_window(win);
            }
        }
    }

    /// A dock window's close button: its panels close (and wait to be shown again), the window
    /// goes. `false` if the window is not a dock window.
    pub fn close(&mut self, shell: &mut Shell, window: WindowKey) -> bool {
        let Some(i) = self.windows.iter().position(|w| w.1 == window) else {
            return false;
        };
        let (name, win, _) = self.windows.remove(i);
        self.layout.docks.retain(|d| d.0 != name);
        if self.windows.is_empty()
            && let Some((editor, host)) = self.editor.take()
        {
            // The last dock window goes, and the editor with it: closed before its container goes.
            editor.close();
            shell.detach_native(host);
        }
        shell.close_window(win);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        Layout {
            docks: vec![(
                "main".into(),
                DockNode::Split {
                    axis: Axis::Horizontal,
                    children: vec![
                        tabs(vec!["slider".into(), "notes".into()]),
                        tabs(vec!["bin".into()]),
                    ],
                    ratios: vec![0.6, 0.4],
                },
            )],
            ..Layout::default()
        }
    }

    #[test]
    fn a_lone_panel_dropped_beside_itself_moves_and_leaves_no_empty_leaf() {
        let mut l = layout();
        let fx = l.apply(&DockAction::Drop {
            panel: "bin".into(),
            dock: "main".into(),
            place: DropPlace::Leaf {
                path: vec![0],
                zone: DropZone::Bottom,
            },
        });
        assert_eq!(fx.changed, ["main"]);
        let DockNode::Split { axis, .. } = l.tree("main").unwrap() else {
            panic!()
        };
        assert_eq!(
            *axis,
            Axis::Vertical,
            "the bin went under the tab group, and the old leaf folded away: {:?}",
            l.tree("main")
        );
    }

    #[test]
    fn floating_the_last_panel_of_a_window_empties_it() {
        let mut l = layout();
        l.apply(&DockAction::Float {
            panel: "bin".into(),
        });
        let fx = l.apply(&DockAction::Drop {
            panel: "bin".into(),
            dock: "main".into(),
            place: DropPlace::Leaf {
                path: vec![],
                zone: DropZone::Centre,
            },
        });
        assert_eq!(fx.emptied, ["float-1"], "the float window has nothing left");
        assert!(l.tree("float-1").is_none());
    }

    #[test]
    fn the_float_button_of_a_float_window_docks_the_panel_back() {
        let mut l = layout();
        l.apply(&DockAction::Float {
            panel: "bin".into(),
        });
        let fx = l.apply(&DockAction::Float {
            panel: "bin".into(),
        });
        assert_eq!(fx.new_dock, None, "no new window");
        assert_eq!(fx.emptied, ["float-1"]);
        assert!(
            contains(l.tree("main").unwrap(), "bin"),
            "{:?}",
            l.tree("main")
        );
    }
}
