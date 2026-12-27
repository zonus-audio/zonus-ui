//! `Tabs`: pages, one shown at a time, chosen by a strip of tabs above them. The pages are the
//! widget's children, in the order the app adds them, one per title. A click on a tab, or Left and
//! Right while the tabs have the focus, chooses another (wrapping) and reports
//! `TabsAction::Selected`; the pages not shown take no room, no input, and are hidden from
//! assistive technologies. (The dock's tab groups are the dock's own: their tabs are panels.)
//!
//! Tabs that do not fit wait behind a "»" button at the strip's right end, whose menu lists them
//! (Zonus's settings have ten tabs in 660 px). The selected tab is
//! always in the strip: it takes the last place that fits when it would not.

use crate::ctx::{Action, EventCtx, LayoutCtx, PaintCtx, WidgetCtx};
use crate::event::PointerEvent;
use crate::geom::{Point, Rect, Size};
use crate::keys::{Key, KeyEvent, NamedKey};
use crate::menu::{Menu, MenuAction, MenuCommand};
use crate::popup::Placement;
use crate::press::Press;
use crate::text::TextLayout;
use crate::theme::{WidgetState, tokens};
use crate::widget::{Widget, WidgetId};

const STRIP: f32 = 28.0;
const PAD: f32 = 12.0;
/// The "»" button's width.
const MORE: f32 = 28.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabsAction {
    Selected(usize),
}

#[derive(Debug, Clone, Copy)]
struct TabPressed(usize);

pub struct Tabs {
    titles: Vec<String>,
    selected: usize,
    strip: Option<WidgetId>,
    tabs: Vec<WidgetId>,
}

impl Tabs {
    pub fn new(titles: &[&str], selected: usize) -> Self {
        Self {
            titles: titles.iter().map(|s| s.to_string()).collect(),
            selected: selected.min(titles.len().saturating_sub(1)),
            strip: None,
            tabs: Vec::new(),
        }
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Shows page `index`, as the app knows it; nothing is reported.
    pub fn set_selected(&mut self, ctx: &mut WidgetCtx, index: usize) {
        if index < self.titles.len() && index != self.selected {
            self.selected = index;
            self.refresh(ctx);
        }
    }

    fn refresh(&self, ctx: &mut WidgetCtx) {
        for (i, &t) in self.tabs.iter().enumerate() {
            let on = i == self.selected;
            crate::passes::with::<Tab, _>(ctx, t, |tab, c| {
                if tab.selected != on {
                    tab.selected = on;
                    tab.text = None;
                    c.request_layout();
                    c.request_access();
                }
            });
        }
        if let Some(strip) = self.strip {
            crate::passes::with::<TabStrip, _>(ctx, strip, |_, c| c.request_layout());
        }
        ctx.request_arrange();
    }

    fn choose(&mut self, ctx: &mut WidgetCtx, index: usize) {
        if index < self.titles.len() && index != self.selected {
            self.selected = index;
            ctx.submit(TabsAction::Selected(index));
            self.refresh(ctx);
        }
    }
}

impl Widget for Tabs {
    fn accepts_focus(&self) -> bool {
        true
    }

    fn on_child_action(&mut self, ctx: &mut EventCtx, action: &Action) -> bool {
        if let Some(&TabPressed(i)) = action.get::<TabPressed>() {
            self.choose(ctx, i);
            ctx.request_focus();
            return true;
        }
        false
    }

    fn on_key(&mut self, ctx: &mut EventCtx, e: &KeyEvent) {
        if ctx.phase() != crate::event::Phase::Target || !e.is_press() || self.titles.is_empty() {
            return;
        }
        let n = self.titles.len();
        let next = match &e.key {
            Key::Named(NamedKey::ArrowRight) => (self.selected + 1) % n,
            Key::Named(NamedKey::ArrowLeft) => (self.selected + n - 1) % n,
            _ => return,
        };
        ctx.set_handled();
        self.choose(ctx, next);
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        if self.strip.is_none() {
            let strip = ctx.add_child(TabStrip { more: None });
            for (i, t) in self.titles.iter().enumerate() {
                let tab = Tab {
                    index: i,
                    title: t.clone(),
                    selected: i == self.selected,
                    press: Press::new(),
                    text: None,
                };
                let id = crate::passes::add_child_in_layout(ctx.base.tree, strip, Box::new(tab));
                self.tabs.push(id);
            }
            self.strip = Some(strip);
        }
        let strip = self.strip.expect("made above");
        ctx.place_child(strip, Rect::new(0.0, 0.0, size.w, STRIP));
        let page = Rect::new(0.0, STRIP, size.w, (size.h - STRIP).max(0.0));
        let pages: Vec<WidgetId> = ctx.children().into_iter().filter(|&c| c != strip).collect();
        for (i, p) in pages.into_iter().enumerate() {
            let shown = i == self.selected;
            ctx.place_child(p, if shown { page } else { Rect::ZERO });
            ctx.hide_child(p, !shown);
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::GenericContainer
    }
}

/// The tabs, side by side, each as wide as its title; those that do not fit behind `more`.
struct TabStrip {
    more: Option<WidgetId>,
}

/// Which of the tabs, `widths` wide, fit in `room` (with the button's room taken when not all
/// do), the `selected` one always among them, taking the last place that fits when it would not.
fn fitting(widths: &[f32], room: f32, selected: usize) -> Vec<bool> {
    if widths.iter().sum::<f32>() <= room {
        return vec![true; widths.len()];
    }
    let room = room - MORE;
    let mut fit = vec![false; widths.len()];
    let mut used = 0.0;
    for (i, &w) in widths.iter().enumerate() {
        if used + w > room {
            break;
        }
        fit[i] = true;
        used += w;
    }
    if !fit.get(selected).copied().unwrap_or(true) {
        // Free room for the selected tab from the end of the fitted ones.
        let need = widths[selected];
        while used + need > room {
            let Some(last) = fit.iter().rposition(|&f| f) else {
                break;
            };
            fit[last] = false;
            used -= widths[last];
        }
        fit[selected] = true;
    }
    fit
}

impl Widget for TabStrip {
    fn layout(&mut self, ctx: &mut LayoutCtx, size: Size) {
        let more = *self
            .more
            .get_or_insert_with(|| ctx.add_child(MoreTabs::new()));
        let tabs: Vec<WidgetId> = ctx.children().into_iter().filter(|&c| c != more).collect();
        let mut info = Vec::new();
        for &w in &tabs {
            let i = crate::passes::with::<Tab, _>(&mut ctx.base, w, |t, c| {
                let style = c.theme().text(tokens::TAB_TEXT, WidgetState::default());
                let width = (c.text_layout(&t.title, &style, None).width() + 2.0 * PAD).ceil();
                (width, t.selected, t.index, t.title.clone())
            });
            info.extend(i);
        }
        let widths: Vec<f32> = info.iter().map(|i| i.0).collect();
        let selected = info.iter().position(|i| i.1).unwrap_or(0);
        let fit = fitting(&widths, size.w, selected);
        let mut x = 0.0;
        let mut waiting = Vec::new();
        for (k, &w) in tabs.iter().enumerate() {
            if fit[k] {
                ctx.place_child(w, Rect::new(x, 0.0, widths[k], size.h));
                x += widths[k];
            } else {
                ctx.place_child(w, Rect::ZERO);
                waiting.push((info[k].2, info[k].3.clone()));
            }
            ctx.hide_child(w, !fit[k]);
        }
        let any = !waiting.is_empty();
        crate::passes::with::<MoreTabs, _>(&mut ctx.base, more, |m, c| {
            m.waiting = waiting;
            c.request_access();
        });
        ctx.place_child(
            more,
            if any {
                Rect::new(size.w - MORE, 0.0, MORE, size.h)
            } else {
                Rect::ZERO
            },
        );
        ctx.hide_child(more, !any);
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let c = ctx.colour(tokens::TAB_STRIP, WidgetState::default());
        ctx.fill(ctx.bounds(), c);
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::TabList
    }
}

/// The "»" button: a menu of the tabs that do not fit, which chooses one.
struct MoreTabs {
    /// The waiting tabs' indices and titles.
    waiting: Vec<(usize, String)>,
    press: Press,
    text: Option<TextLayout>,
}

impl MoreTabs {
    fn new() -> Self {
        Self {
            waiting: Vec::new(),
            press: Press::new(),
            text: None,
        }
    }

    fn open(&self, ctx: &mut EventCtx) {
        let mut menu = Menu::new();
        for (i, title) in &self.waiting {
            menu = menu.command(MenuCommand::new(*i as u32, title.clone()));
        }
        let b = Rect::from_origin_size(Point::ZERO, ctx.size());
        ctx.show_menu(menu, b, Placement::Below);
    }
}

impl Widget for MoreTabs {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if self.press.pointer(ctx, e).is_some() {
            self.open(ctx);
        }
    }

    fn on_access(&mut self, ctx: &mut EventCtx, request: &accesskit::ActionRequest) {
        if self.press.access(request) {
            self.open(ctx);
        }
    }

    fn on_child_action(&mut self, ctx: &mut EventCtx, action: &Action) -> bool {
        if let Some(&MenuAction::Chosen(i)) = action.get::<MenuAction>() {
            ctx.submit(TabPressed(i as usize));
            return true;
        }
        false
    }

    fn on_hover(&mut self, ctx: &mut EventCtx, _: bool) {
        ctx.request_paint();
    }

    fn on_capture_lost(&mut self, ctx: &mut EventCtx) {
        self.press.capture_lost(ctx);
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, _: Size) {
        let style = ctx.theme().text(tokens::TAB_TEXT, WidgetState::default());
        self.text = Some(ctx.text_layout("\u{bb}", &style, None));
        ctx.request_paint();
    }

    fn theme_changed(&mut self, ctx: &mut WidgetCtx) {
        self.text = None;
        ctx.request_layout();
    }

    fn paint(&mut self, ctx: &mut PaintCtx) {
        let s = ctx.state();
        ctx.fill(ctx.bounds(), ctx.colour(tokens::TAB, s));
        if let Some(t) = &self.text {
            let size = ctx.size();
            let at = Point::new(
                ((size.w - t.width()) / 2.0).round(),
                ((size.h - t.height()) / 2.0).round(),
            );
            ctx.text(t, at);
        }
    }

    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Button
    }

    fn accessibility(&self, node: &mut accesskit::Node) {
        node.set_label("More tabs");
        node.add_action(accesskit::Action::Click);
    }
}

struct Tab {
    index: usize,
    title: String,
    selected: bool,
    press: Press,
    text: Option<TextLayout>,
}

impl Widget for Tab {
    fn on_pointer(&mut self, ctx: &mut EventCtx, e: &PointerEvent) {
        if self.press.pointer(ctx, e).is_some() {
            ctx.submit(TabPressed(self.index));
        }
    }

    fn on_access(&mut self, ctx: &mut EventCtx, request: &accesskit::ActionRequest) {
        if self.press.access(request) {
            ctx.submit(TabPressed(self.index));
        }
    }

    fn on_hover(&mut self, ctx: &mut EventCtx, _: bool) {
        ctx.request_paint();
    }

    fn on_capture_lost(&mut self, ctx: &mut EventCtx) {
        self.press.capture_lost(ctx);
    }

    fn layout(&mut self, ctx: &mut LayoutCtx, _: Size) {
        let s = WidgetState {
            selected: self.selected,
            ..WidgetState::default()
        };
        let style = ctx.theme().text(tokens::TAB_TEXT, s);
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
        ctx.fill(ctx.bounds(), ctx.colour(tokens::TAB, s));
        if let Some(t) = &self.text {
            let y = ((ctx.size().h - t.height()) / 2.0).round();
            ctx.text(t, Point::new(PAD, y));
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
