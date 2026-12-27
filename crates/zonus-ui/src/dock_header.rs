//! A tab group's header: a tab per panel, then the float and close buttons of the active one.
//! A tab chosen reports `DockAction::Activate`, a secondary click on one `DockAction::TabMenu`; a tab dragged starts a dock drag (`DockDrag`),
//! which a `Dock` (in any of the app's windows) takes as a drop. In a floating dock the header is
//! its window's chrome: a pin comes before the float button, which docks back, and a press on the
//! header's own background moves the window.

use crate::ctx::{EventCtx, LayoutCtx, PaintCtx, WidgetCtx};
use crate::dock::{DockAction, DockDrag, HEADER};
use crate::drag::{DRAG_DISTANCE, DragData, DragPreview, DropEffect};
use crate::event::{Phase, PointerButton, PointerEvent, PointerKind};
use crate::geom::{Point, Rect, Size};
use crate::text::TextLayout;
use crate::theme::{WidgetState, tokens};
use crate::widget::{Widget, WidgetId};

/// A header's buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockButton {
    /// Keeps a floating dock's window above the others; only in a floating dock.
    Pin,
    /// Into a window of its own (or back, the app decides).
    Float,
    Close,
}

/// What a header shows of its dock's window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Chrome {
    pub floating: bool,
    pub pinned: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TabInfo {
    pub id: String,
    pub title: String,
    pub closable: bool,
}

const TAB_PAD: f32 = 10.0;
/// The narrowest tab, room for a short title.
pub(crate) const MIN_TAB: f32 = 48.0;

pub(crate) struct TabHeader {
    dock: String,
    path: Vec<usize>,
    tabs: Vec<TabInfo>,
    active: usize,
    /// The tabs' own strip (role TabList), so the buttons are not among the tabs.
    strip: Option<WidgetId>,
    tab_widgets: Vec<WidgetId>,
    buttons: Vec<(DockButton, WidgetId)>,
    chrome: Chrome,
}

impl TabHeader {
    pub fn new(
        dock: String,
        path: Vec<usize>,
        tabs: Vec<TabInfo>,
        active: usize,
        chrome: Chrome,
    ) -> Self {
        Self {
            dock,
            path,
            chrome,
            active: active.min(tabs.len().saturating_sub(1)),
            tabs,
            strip: None,
            tab_widgets: Vec::new(),
            buttons: Vec::new(),
        }
    }

    pub fn tab_widget(&self, panel: &str) -> Option<WidgetId> {
        let i = self.tabs.iter().position(|t| t.id == panel)?;
        self.tab_widgets.get(i).copied()
    }

    pub fn active_panel(&self) -> Option<&str> {
        self.tabs.get(self.active).map(|t| t.id.as_str())
    }

    pub fn button_widget(&self, b: DockButton) -> Option<WidgetId> {
        self.buttons.iter().find(|x| x.0 == b).map(|x| x.1)
    }
}

impl Widget for TabHeader {
    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        if self.strip.is_none() {
            let strip = ctx.add_child(TabStrip(self.chrome));
            self.strip = Some(strip);
            for (i, t) in self.tabs.iter().enumerate() {
                let tab = DockTab {
                    dock: self.dock.clone(),
                    path: self.path.clone(),
                    index: i,
                    panel: t.id.clone(),
                    title: t.title.clone(),
                    selected: i == self.active,
                    press: None,
                    text: None,
                };
                let id = crate::passes::add_child_in_layout(ctx.base.tree, strip, Box::new(tab));
                self.tab_widgets.push(id);
            }
            if let Some(active) = self.tabs.get(self.active).cloned() {
                let mut kinds = Vec::new();
                if self.chrome.floating {
                    kinds.push(DockButton::Pin);
                }
                kinds.push(DockButton::Float);
                if active.closable {
                    kinds.push(DockButton::Close);
                }
                for kind in kinds {
                    let b = HeaderButton::new(kind, &active, &self.dock, self.chrome);
                    self.buttons.push((kind, ctx.add_child(b)));
                }
            }
        }
        let mut right = size.w;
        for &(_, b) in self.buttons.iter().rev() {
            right -= HEADER;
            ctx.place_child(b, Rect::new(right, 0.0, HEADER, size.h));
        }
        if let Some(strip) = self.strip {
            ctx.place_child(strip, Rect::new(0.0, 0.0, right.max(0.0), size.h));
        }
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        move_window_on_press(ctx, e, self.chrome);
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let c = ctx.colour(tokens::DOCK_HEADER, WidgetState::default());
        ctx.fill(ctx.bounds(), c);
    }
}

impl TabHeader {
    /// The window was pinned or unpinned: the pin shows it.
    pub fn set_pinned(&mut self, pinned: bool) -> Option<WidgetId> {
        self.chrome.pinned = pinned;
        self.button_widget(DockButton::Pin)
    }
}

/// A press on a floating header's own background (not a tab, not a button) moves its window.
fn move_window_on_press(ctx: &mut EventCtx, e: &PointerEvent, chrome: Chrome) {
    if chrome.floating
        && ctx.phase() == Phase::Target
        && e.kind == PointerKind::Down(PointerButton::Primary)
    {
        ctx.move_window();
        ctx.set_handled();
    }
}

/// The tabs, side by side, each as wide as its title.
struct TabStrip(Chrome);

impl Widget for TabStrip {
    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        let mut x = 0.0;
        for w in ctx.children() {
            let width = crate::passes::with::<DockTab, _>(&mut ctx.base, w, |t, c| {
                let style = c
                    .theme()
                    .text(tokens::DOCK_TAB_TEXT, WidgetState::default());
                (c.text_layout(&t.title, &style, None).width() + 2.0 * TAB_PAD)
                    .ceil()
                    .max(MIN_TAB)
            })
            .unwrap_or(MIN_TAB);
            ctx.place_child(w, Rect::new(x, 0.0, width, size.h));
            x += width;
        }
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        move_window_on_press(ctx, e, self.0);
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::TabList
    }
}

/// One tab: chosen by a click, dragged to move its panel.
struct DockTab {
    dock: String,
    path: Vec<usize>,
    index: usize,
    panel: String,
    title: String,
    selected: bool,
    press: Option<Point>,
    text: Option<TextLayout>,
}

impl DockTab {
    fn activate(&self, ctx: &mut WidgetCtx) {
        ctx.submit(DockAction::Activate {
            dock: self.dock.clone(),
            path: self.path.clone(),
            index: self.index,
        });
    }
}

impl Widget for DockTab {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if ctx.phase() != Phase::Target {
            return;
        }
        match e.kind {
            PointerKind::Down(PointerButton::Primary) => {
                self.press = Some(e.pos);
                ctx.capture_pointer();
                ctx.set_handled();
            }
            PointerKind::Down(PointerButton::Secondary) => {
                // On the press, as a menu opens (C++ `mouseDown`); the tab is not selected.
                ctx.submit(DockAction::TabMenu {
                    panel: self.panel.clone(),
                    at: e.pos,
                });
                ctx.set_handled();
            }
            PointerKind::Move => {
                if let Some(from) = self.press
                    && from.distance(e.pos) >= DRAG_DISTANCE
                {
                    self.press = None;
                    let data = DragData::new(DockDrag {
                        panel: self.panel.clone(),
                    })
                    .allow(&[DropEffect::Move]);
                    // The tab itself follows the pointer, held where it was grabbed.
                    let ghost = TabGhost(ctx.size());
                    let offset = Point::ZERO.minus(ctx.local(from));
                    ctx.start_drag(data, Some(DragPreview::new(ghost).offset(offset)));
                }
            }
            PointerKind::Up(PointerButton::Primary) => {
                if self.press.take().is_some() && ctx.is_hovered() {
                    self.activate(ctx);
                }
                ctx.set_handled();
            }
            _ => {}
        }
    }

    fn on_hover(&mut self, ctx: &mut EventCtx, _: bool) {
        ctx.request_paint();
    }

    fn on_access(&mut self, ctx: &mut EventCtx, request: &accesskit::ActionRequest) {
        if request.action == accesskit::Action::Click {
            self.activate(ctx);
        }
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, _: Size) {
        let s = WidgetState {
            selected: self.selected,
            ..WidgetState::default()
        };
        let style = ctx.theme().text(tokens::DOCK_TAB_TEXT, s);
        self.text = Some(ctx.text_layout(&self.title, &style, None));
        ctx.request_paint();
    }

    fn theme_changed(&mut self, ctx: &mut WidgetCtx) {
        self.text = None;
        ctx.request_layout();
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let s = WidgetState {
            selected: self.selected,
            ..ctx.state()
        };
        let bg = ctx.colour(tokens::DOCK_TAB, s);
        ctx.fill(ctx.bounds(), bg);
        if let Some(t) = &self.text {
            let y = ((ctx.size().h - t.height()) / 2.0).round();
            ctx.text(t, Point::new(TAB_PAD, y));
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Tab
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label(self.title.as_str());
        node.set_selected(self.selected);
        node.add_action(accesskit::Action::Click);
    }
}

/// A dragged tab's preview.
pub(crate) struct TabGhost(pub Size);

impl Widget for TabGhost {
    fn measure(
        &mut self,
        _: &mut crate::ctx::MeasureCtx,
        _: taffy::Size<Option<f32>>,
        _: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        self.0
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let s = WidgetState {
            selected: true,
            ..WidgetState::default()
        };
        let c = ctx.colour(tokens::DOCK_TAB, s).with_alpha(0xc0);
        ctx.rounded(ctx.bounds(), 3.0, c);
    }
}

/// The pin, float or close button of a header.
pub(crate) struct HeaderButton {
    kind: DockButton,
    panel: String,
    title: String,
    dock: String,
    chrome: Chrome,
    down: bool,
    glyph: Option<TextLayout>,
}

impl HeaderButton {
    fn new(kind: DockButton, tab: &TabInfo, dock: &str, chrome: Chrome) -> Self {
        Self {
            kind,
            panel: tab.id.clone(),
            title: tab.title.clone(),
            dock: dock.to_owned(),
            chrome,
            down: false,
            glyph: None,
        }
    }

    pub fn set_pinned(&mut self, pinned: bool) {
        self.chrome.pinned = pinned;
    }

    fn press(&self, ctx: &mut WidgetCtx) {
        let panel = self.panel.clone();
        ctx.submit(match self.kind {
            DockButton::Pin => DockAction::Pin {
                dock: self.dock.clone(),
                on: !self.chrome.pinned,
            },
            DockButton::Float => DockAction::Float { panel },
            DockButton::Close => DockAction::Close { panel },
        });
    }
}

impl Widget for HeaderButton {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if ctx.phase() != Phase::Target {
            return;
        }
        match e.kind {
            PointerKind::Down(PointerButton::Primary) => {
                self.down = true;
                ctx.capture_pointer();
                ctx.set_handled();
                ctx.request_paint();
            }
            PointerKind::Up(PointerButton::Primary) => {
                if std::mem::take(&mut self.down) && ctx.is_hovered() {
                    self.press(ctx);
                }
                ctx.set_handled();
                ctx.request_paint();
            }
            _ => {}
        }
    }

    fn on_hover(&mut self, ctx: &mut EventCtx, _: bool) {
        ctx.request_paint();
    }

    fn on_access(&mut self, ctx: &mut EventCtx, request: &accesskit::ActionRequest) {
        if request.action == accesskit::Action::Click {
            self.press(ctx);
        }
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, _: Size) {
        let style = ctx
            .theme()
            .text(tokens::DOCK_BUTTON_TEXT, WidgetState::default());
        let glyph = match self.kind {
            // Drawn, not a glyph.
            DockButton::Pin => None,
            // Back to the dock, the other way from floating out.
            DockButton::Float if self.chrome.floating => Some("\u{2199}"),
            DockButton::Float => Some("\u{2197}"),
            DockButton::Close => Some("\u{00d7}"),
        };
        self.glyph = glyph.map(|g| ctx.text_layout(g, &style, None));
        ctx.request_paint();
    }

    fn theme_changed(&mut self, ctx: &mut WidgetCtx) {
        self.glyph = None;
        ctx.request_layout();
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let s = WidgetState {
            pressed: self.down,
            ..ctx.state()
        };
        let bg = ctx.colour(tokens::DOCK_BUTTON, s);
        let r = ctx.bounds().inset(3.0);
        ctx.rounded(r, 3.0, bg);
        if let Some(g) = &self.glyph {
            let size = ctx.size();
            let at = Point::new(
                ((size.w - g.width()) / 2.0).round(),
                ((size.h - g.height()) / 2.0).round(),
            );
            ctx.text(g, at);
        }
        if self.kind == DockButton::Pin {
            let colour = if self.chrome.pinned {
                ctx.colour(tokens::DOCK_PIN, WidgetState::default())
            } else {
                ctx.theme()
                    .text(tokens::DOCK_BUTTON_TEXT, WidgetState::default())
                    .colour
            };
            paint_pin(ctx, colour);
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Button
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        let what = match self.kind {
            DockButton::Pin => "Pin",
            DockButton::Float if self.chrome.floating => "Dock",
            DockButton::Float => "Float",
            DockButton::Close => "Close",
        };
        node.set_label(format!("{what} {}", self.title));
        if self.kind == DockButton::Pin {
            node.set_toggled(if self.chrome.pinned {
                accesskit::Toggled::True
            } else {
                accesskit::Toggled::False
            });
        }
        node.add_action(accesskit::Action::Click);
    }
}

/// A push pin, tilted 45 degrees: a round head at the top right, its collar across, and the
/// needle down to the left.
fn paint_pin(ctx: &mut PaintCtx, colour: crate::Colour) {
    let b = ctx.bounds();
    let (x, y) = (b.x + b.w / 2.0, b.y + b.h / 2.0);
    ctx.rounded(Rect::new(x - 0.5, y - 6.5, 6.0, 6.0), 3.0, colour);
    ctx.line(
        Point::new(x - 3.5, y - 2.5),
        Point::new(x + 2.5, y + 3.5),
        2.0,
        colour,
    );
    ctx.line(Point::new(x, y), Point::new(x - 5.0, y + 5.0), 1.5, colour);
}
