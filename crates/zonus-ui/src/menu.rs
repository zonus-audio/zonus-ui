//! Menus, drawn by the toolkit in the popup layer, on every platform (the user's decision of
//! 2026-10-19, over native menus through `muda`: one look and one behaviour everywhere, and no
//! GTK on Linux; the cost is that a menu, like every toolkit popup, goes under a native child view).
//!
//! A `Menu` is data: commands (an id the app chose, a label, a shortcut shown, enabled, checked),
//! separators and submenus. `WidgetCtx::show_menu` opens it as a popup owned by the caller; the
//! choice comes back as `MenuAction::Chosen(id)`, bubbling from the menu to its owner and on, so
//! the owner (or the app) handles it like any action. The rules, macOS's:
//!
//! - **Choosing.** A click on an item chooses it. So does press, drag, release: a menu opened on a
//!   press chooses the item the button is released on, once the pointer moved over the menu, so
//!   the release of the opening press itself chooses nothing. Disabled items and separators choose
//!   nothing.
//! - **Submenus** open when their row is hovered (or by Right / Return), beside it; hovering
//!   another row closes them. A choice anywhere closes the whole menu.
//! - **Keys.** Up/Down move over what can be chosen, wrapping; Return or Space chooses; Right
//!   opens a submenu, Left or Escape closes one level.
//! - **Icons and swatches.** A command or a submenu's row may show an icon (tinted with the row's
//!   text colour, as a toolbar's) or a colour swatch (a colour menu's) before its label
//!   (`MenuDecor`). Columns only where needed, and one at most: a menu with an icon or a swatch
//!   keeps their slot in every row, so the labels line up, and the slot is the tick's column too
//!   (the user's choice, 2026-10-22): a checked swatch is ringed, a checked icon sits on a chip,
//!   both in the row's text colour, and a checked row with neither shows its tick in the slot. A
//!   menu with no slot keeps the tick's column only when a row is checkable; with neither, labels
//!   start near the edge.
//! - **Accessibility.** Each row is its own node: a menu item, a checkable item, or a separator,
//!   with its label, its disabled state and a Click action.

use crate::ctx::{Action, EventCtx, LayoutCtx, MeasureCtx, PaintCtx, WidgetCtx};
use crate::display::{Border, Colour};
use crate::event::{Phase, PointerEvent, PointerKind};
use crate::geom::{Point, Rect, Size};
use crate::image::ImageId;
use crate::keys::{Key, KeyEvent, NamedKey};
use crate::popup::Placement;
use crate::shortcut::Shortcut;
use crate::text::TextLayout;
use crate::theme::{Theme, WidgetState, tokens};
use crate::widget::{Widget, WidgetId};

mod scroll;

/// A command in a menu.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuCommand {
    pub id: u32,
    pub label: String,
    /// Shown at the right; the menu does not bind it (the app's shortcut map does).
    pub shortcut: Option<Shortcut>,
    pub enabled: bool,
    /// `Some` for a checkable item.
    pub checked: Option<bool>,
    /// An icon or a colour swatch before the label.
    pub decor: Option<MenuDecor>,
}

/// What a menu row shows before its label.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MenuDecor {
    /// A monochrome icon, tinted with the row's text colour (dimmed when disabled).
    Icon(ImageId),
    /// A colour's swatch: a 14 px rounded square with a faint dark edge.
    Swatch(Colour),
}

impl MenuCommand {
    pub fn new(id: u32, label: impl Into<String>) -> Self {
        Self {
            id,
            label: label.into(),
            shortcut: None,
            enabled: true,
            checked: None,
            decor: None,
        }
    }

    /// An icon before the label, tinted as the label is.
    pub fn icon(mut self, image: ImageId) -> Self {
        self.decor = Some(MenuDecor::Icon(image));
        self
    }

    /// A colour's swatch before the label (a colour menu's choice).
    pub fn swatch(mut self, colour: Colour) -> Self {
        self.decor = Some(MenuDecor::Swatch(colour));
        self
    }

    pub fn shortcut(mut self, shortcut: Shortcut) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum MenuItem {
    Command(MenuCommand),
    Separator,
    Submenu {
        label: String,
        menu: Menu,
        /// An icon or swatch on the submenu's own row ("Colour" showing the current one).
        decor: Option<MenuDecor>,
    },
}

impl MenuItem {
    fn decor(&self) -> Option<MenuDecor> {
        match self {
            MenuItem::Command(c) => c.decor,
            MenuItem::Submenu { decor, .. } => *decor,
            MenuItem::Separator => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Menu {
    pub items: Vec<MenuItem>,
}

impl Menu {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn command(mut self, command: MenuCommand) -> Self {
        self.items.push(MenuItem::Command(command));
        self
    }

    pub fn separator(mut self) -> Self {
        self.items.push(MenuItem::Separator);
        self
    }

    pub fn submenu(mut self, label: impl Into<String>, menu: Menu) -> Self {
        self.items.push(MenuItem::Submenu {
            label: label.into(),
            menu,
            decor: None,
        });
        self
    }

    /// A submenu whose row shows an icon or a swatch.
    pub fn submenu_with(mut self, label: impl Into<String>, decor: MenuDecor, menu: Menu) -> Self {
        self.items.push(MenuItem::Submenu {
            label: label.into(),
            menu,
            decor: Some(decor),
        });
        self
    }

    /// The columns before the labels that some row needs, so every row keeps them.
    fn columns(&self) -> Columns {
        let slot = self.items.iter().any(|i| i.decor().is_some());
        let checkable = self
            .items
            .iter()
            .any(|i| matches!(i, MenuItem::Command(c) if c.checked.is_some()));
        // The slot holds the ticks too: never two columns.
        Columns {
            tick: checkable && !slot,
            slot,
        }
    }
}

/// What a menu reports to its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Chosen(u32),
}

impl WidgetCtx<'_> {
    /// Opens `menu` beside `anchor` (in this widget's coordinates). The choice comes back as
    /// `MenuAction::Chosen`, through `on_child_action` and on to the app.
    pub fn show_menu(&mut self, menu: Menu, anchor: Rect, placement: Placement) -> WidgetId {
        self.open_popup(MenuPopup::new(menu), anchor, placement)
    }
}

/// What a row tells its menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowMsg {
    Hovered(usize),
    /// The pointer moved over the row: the gesture is under way, a release may choose.
    Moved(usize),
    Pressed(usize),
    Released(usize),
    Activate(usize),
}

fn choosable(item: &MenuItem) -> bool {
    match item {
        MenuItem::Command(c) => c.enabled,
        MenuItem::Submenu { .. } => true,
        MenuItem::Separator => false,
    }
}

fn row_height(theme: &Theme, item: &MenuItem) -> f32 {
    let s = WidgetState::default();
    match item {
        MenuItem::Separator => theme.metric(tokens::MENU_SEPARATOR, s),
        _ => theme.metric(tokens::MENU_ROW, s),
    }
}

/// A menu: its rows as children, the highlight drawn behind them.
pub struct MenuPopup {
    menu: Menu,
    rows: Vec<WidgetId>,
    places: Vec<Rect>,
    highlight: Option<usize>,
    sub: Option<(usize, WidgetId)>,
    armed: bool,
    /// Opened by the keyboard: the first item is highlighted once the rows exist.
    highlight_first: bool,
    /// At least this wide (a combo's list is as wide as the combo).
    min_width: f32,
    /// The row lit when the menu opens (a combo's choice).
    lit: Option<usize>,
    /// Scrolling, when its rows do not fit (`scroll.rs`).
    scroll: scroll::Scroll,
}

impl MenuPopup {
    pub fn new(menu: Menu) -> Self {
        Self {
            menu,
            rows: Vec::new(),
            places: Vec::new(),
            highlight: None,
            sub: None,
            armed: false,
            highlight_first: false,
            min_width: MIN_WIDTH,
            lit: None,
            scroll: Default::default(),
        }
    }

    /// At least `width` wide.
    pub(crate) fn at_least(mut self, width: f32) -> Self {
        self.min_width = width.max(MIN_WIDTH);
        self
    }

    /// Opens with row `index` lit, for the keyboard to go on from.
    pub(crate) fn lit(mut self, index: usize) -> Self {
        self.lit = Some(index);
        self
    }

    fn set_highlight(&mut self, ctx: &mut WidgetCtx, at: Option<usize>) {
        let at = at.filter(|&i| self.menu.items.get(i).is_some_and(choosable));
        if at == self.highlight {
            return;
        }
        for i in [self.highlight, at].into_iter().flatten() {
            let on = Some(i) == at;
            if let Some(&row) = self.rows.get(i) {
                crate::passes::with::<MenuRow, _>(ctx, row, |r, c| {
                    r.highlighted = on;
                    c.request_paint();
                });
            }
        }
        self.highlight = at;
        ctx.request_paint();
    }

    /// The keyboard's highlight: set, and kept in view (a hovered row already is).
    fn key_highlight(&mut self, ctx: &mut WidgetCtx, at: Option<usize>) {
        self.set_highlight(ctx, at);
        if let Some(i) = self.highlight {
            self.keep_in_view(ctx, i);
        }
    }

    fn close_sub(&mut self, ctx: &mut WidgetCtx) {
        if let Some((_, sub)) = self.sub.take() {
            ctx.close_popup(sub);
        }
    }

    fn open_sub(&mut self, ctx: &mut WidgetCtx, i: usize, focus: bool) {
        if self.sub.is_some_and(|(at, _)| at == i) {
            if focus && let Some((_, s)) = self.sub {
                ctx.focus_widget(s);
            }
            return;
        }
        self.close_sub(ctx);
        let Some(MenuItem::Submenu { menu, .. }) = self.menu.items.get(i) else {
            return;
        };
        // The row across the whole menu, so the submenu starts at the menu's edge.
        let anchor = self
            .places
            .get(i)
            .map_or(Rect::ZERO, |r| Rect::new(0.0, r.y, r.right() + r.x, r.h));
        let mut popup = MenuPopup::new(menu.clone());
        if focus {
            popup.highlight_first = true;
        }
        let sub = ctx.open_popup(popup, anchor, Placement::Right);
        self.sub = Some((i, sub));
        if !focus {
            // Hovering opens it; the keyboard stays here until Right.
            ctx.request_focus();
        }
    }

    /// Chooses row `i`: a command reports and closes the menu; a submenu opens.
    fn activate(&mut self, ctx: &mut WidgetCtx, i: usize) {
        match self.menu.items.get(i) {
            Some(MenuItem::Command(c)) if c.enabled => {
                ctx.submit(MenuAction::Chosen(c.id));
                {
                    let me = ctx.id();
                    ctx.close_popup(me)
                };
            }
            Some(MenuItem::Submenu { .. }) => {
                self.set_highlight(ctx, Some(i));
                self.open_sub(ctx, i, true);
            }
            _ => {}
        }
    }

    /// The next row that can be chosen after `from` (`back`: before it), wrapping.
    fn step(&self, from: Option<usize>, back: bool) -> Option<usize> {
        let n = self.menu.items.len();
        if n == 0 {
            return None;
        }
        let start = match (from, back) {
            (Some(i), false) => i + 1,
            (Some(i), true) => i + n - 1,
            (None, false) => 0,
            (None, true) => n - 1,
        };
        let step = if back { n - 1 } else { 1 };
        (0..n)
            .map(|k| (start + k * step) % n)
            .find(|&i| choosable(&self.menu.items[i]))
    }
}

impl Widget for MenuPopup {
    fn accepts_focus(&self) -> bool {
        true
    }

    fn scrolls_in_popup(&self) -> bool {
        true
    }

    fn shows_focus_ring(&self) -> bool {
        false
    }

    fn measure(
        &mut self,
        ctx: &mut MeasureCtx,
        _: taffy::Size<Option<f32>>,
        _: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        let theme = ctx.theme().clone();
        let s = WidgetState::default();
        let pad = theme.metric(tokens::MENU_PADDING, s);
        let text = theme.text(tokens::MENU_TEXT, s);
        let key = theme.text(tokens::MENU_SHORTCUT, s);
        let mut width: f32 = 0.0;
        let mut height = 2.0 * pad;
        for item in &self.menu.items {
            height += row_height(&theme, item);
            let w = match item {
                MenuItem::Command(c) => {
                    let label = ctx.text_layout(&c.label, &text, None).width();
                    let keys = c
                        .shortcut
                        .as_ref()
                        .map(|k| ctx.text_layout(&k.to_string(), &key, None).width() + GAP)
                        .unwrap_or(0.0);
                    label + keys
                }
                MenuItem::Submenu { label, .. } => {
                    ctx.text_layout(label, &text, None).width() + GAP
                }
                MenuItem::Separator => 0.0,
            };
            width = width.max(w);
        }
        Size::new(
            (width + self.menu.columns().label_x() + TAIL + 2.0 * pad)
                .ceil()
                .max(self.min_width),
            height,
        )
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        if self.rows.is_empty() {
            let cols = self.menu.columns();
            for (i, item) in self.menu.items.iter().enumerate() {
                let row = MenuRow {
                    index: i,
                    item: item.clone(),
                    cols,
                    highlighted: false,
                    texts: None,
                };
                self.rows.push(ctx.add_child(row));
            }
            if let Some(i) = self.lit.take() {
                self.key_highlight(&mut ctx.base, Some(i));
            }
            if std::mem::take(&mut self.highlight_first) {
                let first = self.step(None, false);
                self.key_highlight(&mut ctx.base, first);
            }
        }
        let theme = ctx.theme().clone();
        let pad = theme.metric(tokens::MENU_PADDING, WidgetState::default());
        let heights: Vec<f32> = self
            .menu
            .items
            .iter()
            .map(|item| row_height(&theme, item))
            .collect();
        self.place_rows(ctx, size, pad, &heights);
    }

    fn theme_changed(&mut self, ctx: &mut WidgetCtx) {
        self.scroll.drop_arrows();
        ctx.request_layout();
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let s = WidgetState::default();
        let radius = ctx.theme().metric(tokens::MENU_RADIUS, s);
        let shadow = ctx.colour(tokens::MENU_SHADOW, s);
        ctx.shadow(
            ctx.bounds().translate(Point::new(0.0, 2.0)),
            radius,
            6.0,
            shadow,
        );
        let border = crate::display::Border {
            width: 1.0,
            colour: ctx.colour(tokens::MENU_BORDER, s),
        };
        let bg = ctx.colour(tokens::MENU_BACKGROUND, s);
        ctx.bordered(ctx.bounds(), radius, bg, border);
        // Always one highlight primitive, so moving it rewrites in place.
        let hl = self
            .highlight
            .and_then(|i| self.places.get(i).copied())
            .unwrap_or(Rect::ZERO);
        let colour = ctx.colour(tokens::MENU_HIGHLIGHT, s);
        ctx.rounded(hl, (radius - 2.0).max(0.0), colour);
        self.paint_arrows(ctx);
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        self.scroll_pointer(ctx, e);
    }

    fn on_hover(&mut self, ctx: &mut EventCtx, hovered: bool) {
        if !hovered {
            self.scroll_left(ctx);
        }
    }

    fn on_timer(&mut self, ctx: &mut EventCtx, timer: crate::timer::TimerId) {
        self.scroll_timer(ctx, timer);
    }

    fn on_child_action(&mut self, ctx: &mut EventCtx, action: &Action) -> bool {
        if let Some(&msg) = action.get::<RowMsg>() {
            match msg {
                RowMsg::Hovered(i) => {
                    self.set_highlight(ctx, Some(i));
                    if matches!(self.menu.items.get(i), Some(MenuItem::Submenu { .. })) {
                        self.open_sub(ctx, i, false);
                    } else {
                        self.close_sub(ctx);
                    }
                }
                RowMsg::Moved(_) | RowMsg::Pressed(_) => self.armed = true,
                RowMsg::Released(i) if self.armed => self.activate(ctx, i),
                RowMsg::Released(_) => {}
                RowMsg::Activate(i) => self.activate(ctx, i),
            }
            return true;
        }
        // A choice in a submenu closes this menu too, and goes on to the owner.
        if action.get::<MenuAction>().is_some() {
            {
                let me = ctx.id();
                ctx.close_popup(me)
            };
        }
        false
    }

    fn on_popup_closed(&mut self, _: &mut EventCtx, popup: WidgetId) {
        if self.sub.is_some_and(|(_, s)| s == popup) {
            self.sub = None;
        }
    }

    fn on_key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) {
        if ctx.phase() != Phase::Target || !e.is_press() {
            return;
        }
        match &e.key {
            Key::Named(NamedKey::ArrowDown) => {
                let next = self.step(self.highlight, false);
                self.key_highlight(ctx, next);
            }
            Key::Named(NamedKey::ArrowUp) => {
                let next = self.step(self.highlight, true);
                self.key_highlight(ctx, next);
            }
            Key::Named(NamedKey::ArrowRight) => {
                if let Some(i) = self.highlight
                    && matches!(self.menu.items.get(i), Some(MenuItem::Submenu { .. }))
                {
                    self.open_sub(ctx, i, true);
                }
            }
            Key::Named(NamedKey::Enter | NamedKey::Space) => {
                if let Some(i) = self.highlight {
                    self.activate(ctx, i);
                }
            }
            Key::Named(NamedKey::ArrowLeft | NamedKey::Escape) => {
                let me = ctx.id();
                ctx.close_popup(me)
            }
            // Tab does not leave an open menu.
            Key::Named(NamedKey::Tab) => {}
            _ => return,
        }
        ctx.set_handled();
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Menu
    }
}

/// Space before the label (the check mark's column) and after it (the submenu arrow's), and
/// between a label and its shortcut.
const LEAD: f32 = 22.0;
/// Before the first column a menu has (a label's, when it has neither a tick nor a slot).
const EDGE: f32 = 10.0;
const TAIL: f32 = 18.0;
const GAP: f32 = 24.0;
const MIN_WIDTH: f32 = 120.0;
/// The icon or swatch slot before a label, when a menu has one: the icon's 16 px and a gap.
const SLOT: f32 = 22.0;
const ICON: f32 = 16.0;
const SWATCH: f32 = 14.0;
/// A checked swatch's ring and the gap inside it; a checked icon's chip around it, and its alpha.
const RING: f32 = 2.0;
const RING_GAP: f32 = 1.5;
const CHIP_PAD: f32 = 2.0;
const CHIP_ALPHA: u8 = 0x38;

/// The columns a menu keeps before its labels: the tick's, then the icon or swatch slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Columns {
    tick: bool,
    slot: bool,
}

impl Columns {
    fn slot_x(self) -> f32 {
        if self.tick { LEAD } else { EDGE }
    }

    fn label_x(self) -> f32 {
        self.slot_x() + if self.slot { SLOT } else { 0.0 }
    }
}

struct RowTexts {
    label: Option<TextLayout>,
    keys: Option<TextLayout>,
    mark: Option<TextLayout>,
}

/// One row of a menu: a command, a separator or a submenu's entry.
struct MenuRow {
    index: usize,
    item: MenuItem,
    /// The columns the menu keeps before its labels.
    cols: Columns,
    highlighted: bool,
    texts: Option<RowTexts>,
}

impl MenuRow {
    fn state(&self) -> WidgetState {
        WidgetState {
            selected: self.highlighted,
            disabled: matches!(&self.item, MenuItem::Command(c) if !c.enabled),
            ..WidgetState::default()
        }
    }
}

impl Widget for MenuRow {
    fn on_hover(&mut self, ctx: &mut EventCtx, hovered: bool) {
        if hovered {
            ctx.submit(RowMsg::Hovered(self.index));
        }
    }

    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if ctx.phase() != Phase::Target {
            return;
        }
        let msg = match e.kind {
            PointerKind::Move => RowMsg::Moved(self.index),
            PointerKind::Down(_) => RowMsg::Pressed(self.index),
            PointerKind::Up(_) => RowMsg::Released(self.index),
            PointerKind::Wheel { .. } => return,
        };
        ctx.set_handled();
        ctx.submit(msg);
    }

    fn on_access(&mut self, ctx: &mut EventCtx, request: &accesskit::ActionRequest) {
        if request.action == accesskit::Action::Click {
            ctx.submit(RowMsg::Activate(self.index));
        }
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, _: Size) {
        let s = self.state();
        let theme = ctx.theme().clone();
        let text = theme.text(tokens::MENU_TEXT, s);
        let keys = theme.text(tokens::MENU_SHORTCUT, s);
        let mut lay = |t: &str, style| Some(ctx.text_layout(t, style, None));
        self.texts = Some(match &self.item {
            MenuItem::Command(c) => RowTexts {
                label: lay(&c.label, &text),
                keys: c.shortcut.as_ref().and_then(|k| lay(&k.to_string(), &keys)),
                // A checked icon or swatch shows it by its chip or ring, not by a tick.
                mark: (c.checked == Some(true) && c.decor.is_none())
                    .then(|| lay("\u{2713}", &text))
                    .flatten(),
            },
            MenuItem::Submenu { label, .. } => RowTexts {
                label: lay(label, &text),
                keys: None,
                mark: lay("\u{203a}", &text),
            },
            MenuItem::Separator => RowTexts {
                label: None,
                keys: None,
                mark: None,
            },
        });
        ctx.request_paint();
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let size = ctx.size();
        if matches!(self.item, MenuItem::Separator) {
            let c = ctx.colour(tokens::MENU_SEPARATOR_LINE, WidgetState::default());
            ctx.fill(
                Rect::new(6.0, (size.h / 2.0).floor(), size.w - 12.0, 1.0),
                c,
            );
            return;
        }
        let label_x = self.cols.label_x();
        let slot_x = self.cols.slot_x();
        let checked = matches!(&self.item, MenuItem::Command(c) if c.checked == Some(true));
        match self.item.decor() {
            Some(MenuDecor::Icon(image)) => {
                let tint = ctx.theme().text(tokens::MENU_TEXT, self.state()).colour;
                let y = ((size.h - ICON) / 2.0).round();
                let at = Rect::new(slot_x, y, ICON, ICON);
                if checked {
                    // A chip under it, as a toolbar's button that is on.
                    ctx.rounded(at.inset(-CHIP_PAD), 4.0, tint.with_alpha(CHIP_ALPHA));
                }
                ctx.icon(at, image, tint);
            }
            Some(MenuDecor::Swatch(colour)) => {
                let disabled = self.state().disabled;
                let fill = if disabled {
                    colour.with_alpha(0x80)
                } else {
                    colour
                };
                let y = ((size.h - SWATCH) / 2.0).round();
                let x = slot_x + ((ICON - SWATCH) / 2.0).round();
                let edge = Border {
                    width: 1.0,
                    colour: ctx.colour(tokens::MENU_SWATCH_EDGE, WidgetState::default()),
                };
                let at = Rect::new(x, y, SWATCH, SWATCH);
                ctx.bordered(at, 3.0, fill, edge);
                if checked {
                    // A ring around it, a gap away, as a colour picker marks its choice.
                    let ink = ctx.theme().text(tokens::MENU_TEXT, self.state()).colour;
                    let ring = Border {
                        width: RING,
                        colour: ink,
                    };
                    let r = at.inset(-(RING_GAP + RING));
                    ctx.bordered(r, 3.0 + RING_GAP + RING, Colour::TRANSPARENT, ring);
                }
            }
            None => {}
        }
        let Some(t) = &self.texts else { return };
        let mid = |l: &TextLayout| ((size.h - l.height()) / 2.0).round();
        if let Some(l) = &t.label {
            ctx.text(l, Point::new(label_x, mid(l)));
        }
        if let Some(l) = &t.keys {
            ctx.text(l, Point::new(size.w - TAIL - l.width(), mid(l)));
        }
        if let Some(l) = &t.mark {
            let x = if matches!(self.item, MenuItem::Submenu { .. }) {
                size.w - TAIL + 4.0
            } else if self.cols.slot {
                // The tick in the slot, where an icon would be.
                slot_x + ((ICON - l.width()) / 2.0).round()
            } else {
                6.0
            };
            ctx.text(l, Point::new(x, mid(l)));
        }
    }

    fn theme_changed(&mut self, ctx: &mut WidgetCtx) {
        self.texts = None;
        ctx.request_layout();
    }

    fn accessibility_role(&self) -> accesskit::Role {
        match &self.item {
            MenuItem::Separator => accesskit::Role::Splitter,
            MenuItem::Command(c) if c.checked.is_some() => accesskit::Role::MenuItemCheckBox,
            _ => accesskit::Role::MenuItem,
        }
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        match &self.item {
            MenuItem::Command(c) => {
                node.set_label(c.label.as_str());
                if !c.enabled {
                    node.set_disabled();
                } else {
                    node.add_action(accesskit::Action::Click);
                }
                if let Some(on) = c.checked {
                    node.set_toggled(if on {
                        accesskit::Toggled::True
                    } else {
                        accesskit::Toggled::False
                    });
                }
                if let Some(k) = &c.shortcut {
                    node.set_keyboard_shortcut(k.to_string());
                }
            }
            MenuItem::Submenu { label, .. } => {
                node.set_label(label.as_str());
                node.set_has_popup(accesskit::HasPopup::Menu);
                node.add_action(accesskit::Action::Click);
            }
            MenuItem::Separator => {}
        }
    }
}
