//! A menu bar: a row of titles, each opening its menu below it, as a native menu bar behaves. The
//! titles are flat text that lights while its menu is open, not push buttons.
//!
//! - a title opens on the PRESS, so press, drag and release chooses (the menu's own rule);
//! - while a menu is open, the pointer coming over another title moves the open menu there;
//! - a press on the open title closes it (the popup layer's light dismiss), as on macOS.
//!
//! The menus are the app's and are made as they open, so their names and ticks are the app's
//! state at that moment: the bar reports `MenuBarAction::Opening(i)` and the app answers with
//! `MenuBar::open`. A choice comes back as `MenuAction::Chosen` through the bar, its owner.

use crate::ctx::{Action, EventCtx, LayoutCtx, MeasureCtx, PaintCtx, WidgetCtx};
use crate::event::{PointerButton, PointerEvent, PointerKind};
use crate::geom::{Point, Rect, Size};
use crate::menu::Menu;
use crate::popup::Placement;
use crate::text::TextLayout;
use crate::theme::{WidgetState, tokens};
use crate::widget::{Widget, WidgetId};

/// What a menu bar reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuBarAction {
    /// Title `i` wants its menu: answer with `MenuBar::open`.
    Opening(usize),
}

/// A title's horizontal padding.
const PAD: f32 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TitleMsg {
    Pressed(usize),
    Entered(usize),
}

pub struct MenuBar {
    titles: Vec<String>,
    items: Vec<WidgetId>,
    /// Each title's place, in the bar's coordinates.
    places: Vec<Rect>,
    /// The title whose menu is open, and the menu.
    open: Option<(usize, WidgetId)>,
}

impl MenuBar {
    pub fn new<S: AsRef<str>>(titles: &[S]) -> Self {
        Self {
            titles: titles.iter().map(|t| t.as_ref().to_owned()).collect(),
            items: Vec::new(),
            places: Vec::new(),
            open: None,
        }
    }

    /// The title whose menu is open.
    pub fn open_index(&self) -> Option<usize> {
        self.open.map(|(i, _)| i)
    }

    /// Opens `menu` under title `index`, closing the one that was open.
    pub fn open(&mut self, ctx: &mut WidgetCtx, index: usize, menu: Menu) {
        if index >= self.items.len() {
            return;
        }
        if let Some((_, popup)) = self.open.take() {
            ctx.close_popup(popup);
        }
        self.light(ctx, None);
        let anchor = self.places.get(index).copied().unwrap_or(Rect::ZERO);
        let popup = ctx.show_menu(menu, anchor, Placement::Below);
        self.open = Some((index, popup));
        self.light(ctx, Some(index));
    }

    /// Lights title `index` (or none).
    fn light(&mut self, ctx: &mut WidgetCtx, index: Option<usize>) {
        for (i, &item) in self.items.iter().enumerate() {
            let on = Some(i) == index;
            crate::passes::with::<Title, _>(ctx, item, |t, c| t.set_open(c, on));
        }
    }
}

impl Widget for MenuBar {
    /// A press on the bar leaves the focus where it was: its menus act on what had it.
    fn leaves_focus(&self) -> bool {
        true
    }

    fn measure(
        &mut self,
        ctx: &mut MeasureCtx,
        known: taffy::Size<Option<f32>>,
        _: taffy::Size<taffy::AvailableSpace>,
    ) -> Size {
        let style = ctx.theme().text(tokens::MENU_TEXT, WidgetState::default());
        let mut w: f32 = 0.0;
        let mut h: f32 = 0.0;
        for t in &self.titles {
            let l = ctx.text_layout(t, &style, None);
            w += l.width() + 2.0 * PAD;
            h = h.max(l.height() + 6.0);
        }
        Size::new(
            known.width.unwrap_or(w.ceil()),
            known.height.unwrap_or(h.ceil()),
        )
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        if self.items.is_empty() {
            for (i, t) in self.titles.iter().enumerate() {
                let title = Title {
                    index: i,
                    label: t.clone(),
                    open: false,
                    text: None,
                };
                self.items.push(ctx.add_child(title));
            }
        }
        let style = ctx.theme().text(tokens::MENU_TEXT, WidgetState::default());
        let mut x = 0.0;
        self.places.clear();
        for (i, t) in self.titles.iter().enumerate() {
            let w = (ctx.text_layout(t, &style, None).width() + 2.0 * PAD).ceil();
            let r = Rect::new(x, 0.0, w, size.h);
            ctx.place_child(self.items[i], r);
            self.places.push(r);
            x += w;
        }
    }

    fn paint(&mut self, _: &mut PaintCtx) {}

    fn on_child_action(&mut self, ctx: &mut EventCtx, action: &Action) -> bool {
        let Some(&msg) = action.get::<TitleMsg>() else {
            return false;
        };
        match msg {
            TitleMsg::Pressed(i) => ctx.submit(MenuBarAction::Opening(i)),
            // Along the bar while a menu is open: that menu moves to the title under the pointer.
            TitleMsg::Entered(i) if self.open.is_some_and(|(j, _)| j != i) => {
                ctx.submit(MenuBarAction::Opening(i))
            }
            TitleMsg::Entered(_) => {}
        }
        true
    }

    fn on_popup_closed(&mut self, ctx: &mut EventCtx, popup: WidgetId) {
        if self.open.is_some_and(|(_, p)| p == popup) {
            self.open = None;
            self.light(ctx, None);
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::MenuBar
    }
}

/// One title of the bar.
struct Title {
    index: usize,
    label: String,
    open: bool,
    text: Option<TextLayout>,
}

impl Title {
    fn state(&self) -> WidgetState {
        WidgetState {
            selected: self.open,
            ..WidgetState::default()
        }
    }

    fn set_open(&mut self, ctx: &mut WidgetCtx, open: bool) {
        if self.open != open {
            self.open = open;
            self.text = None;
            ctx.request_layout();
            ctx.request_paint();
            ctx.request_access();
        }
    }
}

impl Widget for Title {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if e.kind == PointerKind::Down(PointerButton::Primary) {
            ctx.set_handled();
            ctx.submit(TitleMsg::Pressed(self.index));
        }
    }

    fn on_hover(&mut self, ctx: &mut EventCtx, hovered: bool) {
        if hovered {
            ctx.submit(TitleMsg::Entered(self.index));
        }
        ctx.request_paint();
    }

    fn on_access(&mut self, ctx: &mut EventCtx, request: &accesskit::ActionRequest) {
        if request.action == accesskit::Action::Click {
            ctx.submit(TitleMsg::Pressed(self.index));
        }
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, _: Size) {
        let style = ctx.theme().text(tokens::MENU_TEXT, self.state());
        self.text = Some(ctx.text_layout(&self.label, &style, None));
        ctx.request_paint();
    }

    fn theme_changed(&mut self, ctx: &mut WidgetCtx) {
        self.text = None;
        ctx.request_layout();
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let b = ctx.bounds();
        let lit = Rect::new(0.0, 1.0, b.w, b.h - 2.0);
        let radius = ctx
            .theme()
            .metric(tokens::MENU_RADIUS, WidgetState::default());
        if self.open {
            let c = ctx.colour(tokens::MENU_HIGHLIGHT, self.state());
            ctx.rounded(lit, radius, c);
        } else if ctx.is_hovered() {
            let c = ctx.colour(tokens::MENU_BAR_HOVER, WidgetState::default());
            ctx.rounded(lit, radius, c);
        }
        if let Some(t) = &self.text {
            ctx.text(t, Point::new(PAD, ((b.h - t.height()) / 2.0).round()));
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::MenuItem
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label(self.label.as_str());
        node.add_action(accesskit::Action::Click);
        node.set_expanded(self.open);
    }
}
