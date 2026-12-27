//! `Ui`: the widget tree of every window, and the entry points a platform adapter drives.
//!
//! The loop a platform adapter runs:
//!
//! 1. translate each OS event and pass it in (`pointer_event`, `pointer_left`, `resize_window`,
//!    `access_action`, ...);
//! 2. let the app read `take_actions` and change widgets through `with_widget`;
//! 3. `fire_timers` when `next_deadline` has passed;
//! 4. for every window where `needs_frame` is true, request a redraw, and on the redraw call
//!    `frame` and draw what it reports;
//! 5. sleep until `next_deadline`, or until the next OS event when there is none.
//!
//! Nothing here reads the clock: every call that needs the time takes `now`.

use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

use crate::ctx::{Action, Shared, WidgetCtx};
use crate::damage::Damage;
use crate::display::DisplayList;
use crate::event::{CursorIcon, PointerButton, PointerButtons};
use crate::geom::{Point, Rect, Size};
use crate::image::{ImageId, ImageSource};
use crate::keys::MemoryClipboard;
use crate::passes;
use crate::text::{TextLayout, TextStyle, TextSystem};
use crate::theme::Theme;
use crate::timer::Timers;
use crate::tree::{Need, Node, Tree};
use crate::widget::{Widget, WidgetId};

/// A window known to the `Ui`. The platform adapter keeps the map to its own window handles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowKey(pub(crate) u32);

pub(crate) struct WindowState {
    /// The window's own top node (`popup::Frame`, internal): the app's root and, above it, the
    /// popup layer. Every walk over the window starts here.
    pub frame: WidgetId,
    /// The app's root widget, what `Ui::root` returns.
    pub root: WidgetId,
    /// The popup layer (`popup::Layer`, internal), the frame's last child.
    pub layer: WidgetId,
    /// The window's size in toolkit pixels, and the scale it is drawn at: the platform's, divided
    /// and multiplied by the UI scale.
    pub size: Size,
    pub scale: f32,
    /// The size and scale the platform gave, in its own logical pixels.
    pub platform: (Size, f32),
    pub pointer: Option<Point>,
    pub buttons: PointerButtons,
    /// The hovered widgets, from the root down. Every one of them has `hovered` set.
    pub hovered: Vec<WidgetId>,
    pub capture: Option<WidgetId>,
    pub cursor: CursorIcon,
    pub damage: Damage,
    /// Widgets an early layout (`Ui::layout`) moved, for the frame's report.
    pub moved: Vec<WidgetId>,
    pub last_click: Option<LastClick>,
    pub last_anim: Option<Instant>,
    pub focus: Option<WidgetId>,
    /// The last input was a key, not a press: a focus moved now shows its ring.
    pub keyboard: bool,
    /// Where popups may go beyond the window, in its coordinates (`Ui::set_popup_room`).
    pub popup_room: Option<Rect>,
    /// The focus the last AccessKit update reported.
    pub access_focus: Option<accesskit::NodeId>,
    /// The focused widget's text-input area, in its own coordinates.
    pub ime: Option<(WidgetId, Rect)>,
    pub tip: crate::tooltip::TipState,
    /// A layer of the screen overlay (`Ui::add_screen_layer`): never a drag's target.
    pub overlay: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct LastClick {
    pub at: Instant,
    pub pos: Point,
    pub button: PointerButton,
    pub count: u8,
}

/// What a frame changed, for the renderer.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FrameReport {
    /// Window regions to present again. Never merged into one bounding box.
    pub damage: Vec<Rect>,
    /// Widgets whose display list was recorded again.
    pub repainted: Vec<WidgetId>,
    /// Widgets whose window rectangle or clip changed, with or without a repaint.
    pub moved: Vec<WidgetId>,
    /// Whether widgets were added or removed since the previous frame of this window.
    pub structure_changed: bool,
}

pub struct Ui {
    pub(crate) tree: Tree,
    pub(crate) shared: Shared,
    pub(crate) windows: Vec<Option<WindowState>>,
    pub(crate) drag: Option<crate::drag::DragSession>,
    pub(crate) native: crate::native::NativeState,
    /// Each registered image, with how many times it was replaced (`replace_image`).
    images: HashMap<ImageId, (ImageSource, u64)>,
    /// Images drawn in their own colours even as an icon (`set_image_keeps_colours`).
    own_colours: std::collections::HashSet<ImageId>,
    next_image: u64,
    /// The global UI scale (`ui_scale.rs`).
    pub(crate) ui_scale: f32,
    /// The last surface id handed out (`surface.rs`).
    pub(crate) next_surface: u32,
}

impl Default for Ui {
    fn default() -> Self {
        Self::new(Instant::now())
    }
}

impl Ui {
    pub fn new(now: Instant) -> Self {
        Self {
            tree: Tree::default(),
            shared: Shared {
                now,
                timers: Timers::default(),
                actions: Vec::new(),
                removals: Vec::new(),
                removals_in_layout: Vec::new(),
                in_layout: false,
                press_target: None,
                anim: Vec::new(),
                scale: 1.0,
                text: TextSystem::new(),
                theme: Theme::neutral(),
                clipboard: Box::new(MemoryClipboard::default()),
                pending_actions: Vec::new(),
                focus_ops: Vec::new(),
                ime_ops: Vec::new(),
                scroll_groups: Default::default(),
                popups: Vec::new(),
                cursor_changed: false,
                popup_closes: Vec::new(),
                drag_start: None,
                window_moves: Vec::new(),
                modifiers: Default::default(),
                dock: Default::default(),
                window_positions: HashMap::new(),
                window_themes: HashMap::new(),
                overlay: Default::default(),
            },
            windows: Vec::new(),
            drag: None,
            native: Default::default(),
            images: HashMap::new(),
            own_colours: Default::default(),
            next_image: 0,
            ui_scale: 1.0,
            next_surface: 0,
        }
    }

    // --- text ------------------------------------------------------------------------------

    /// Lays out `text`, wrapped at `max_width` if given.
    pub fn text_layout(
        &mut self,
        text: &str,
        style: &TextStyle,
        max_width: Option<f32>,
    ) -> TextLayout {
        self.shared.text.layout(text, style, max_width)
    }

    /// The fonts: register the app's own, or change the default family.
    pub fn text_system(&mut self) -> &mut TextSystem {
        &mut self.shared.text
    }

    // --- themes ----------------------------------------------------------------------------

    pub fn theme(&self) -> &Theme {
        &self.shared.theme
    }

    /// Switches the theme. Every widget hears `theme_changed` (to drop what it derived from the
    /// old one) and repaints once; layout runs again only when a metric or a text size changed.
    pub fn set_theme(&mut self, theme: Theme) {
        let relayout = theme.changes_metrics_of(&self.shared.theme);
        for (name, t) in self.shared.window_themes.values_mut() {
            *t = theme.variant(name);
        }
        self.shared.theme = theme;
        let roots: Vec<WidgetId> = self.windows.iter().flatten().map(|w| w.frame).collect();
        for root in roots {
            self.retheme(root, relayout);
        }
        self.flush_removals();
    }

    /// Shows `window` in the theme's variant `name` (a floating dock window a step lighter), or
    /// in the theme itself with `None`. Every token its widgets read resolves through the variant,
    /// and it stays with the variant when the theme changes. The platform adapter reads its clear
    /// colour and its frame from `window_theme`.
    pub fn set_window_variant(&mut self, window: WindowKey, name: Option<&str>) {
        let Some(frame) = self.window(window).map(|w| w.frame) else {
            return;
        };
        let old = self.shared.theme_of(window).clone();
        match name {
            Some(n) => {
                let t = self.shared.theme.variant(n);
                self.shared.window_themes.insert(window, (n.to_owned(), t));
            }
            None => {
                self.shared.window_themes.remove(&window);
            }
        }
        let relayout = self.shared.theme_of(window).changes_metrics_of(&old);
        self.retheme(frame, relayout);
        self.flush_removals();
    }

    /// The theme `window`'s widgets resolve their tokens in: the app's, or its variant's.
    pub fn window_theme(&self, window: WindowKey) -> &Theme {
        self.shared.theme_of(window)
    }

    /// Every widget under `root` hears `theme_changed` and repaints; with `relayout`, lays out.
    fn retheme(&mut self, root: WidgetId, relayout: bool) {
        let mut ids = Vec::new();
        passes::paint_order(&self.tree, root, &mut ids);
        for &id in &ids {
            passes::call(&mut self.tree, &mut self.shared, id, |w, mut ctx| {
                w.theme_changed(&mut ctx)
            });
        }
        self.tree.mark_subtree(root, Need::Paint);
        if relayout {
            for &id in &ids {
                crate::layout::invalidate(&mut self.tree, id);
            }
            self.tree.mark_subtree(root, Need::Layout);
        }
    }

    // --- images ----------------------------------------------------------------------------

    /// Registers an image for widgets to draw by its id.
    pub fn add_image(&mut self, image: impl Into<ImageSource>) -> ImageId {
        self.next_image += 1;
        let id = ImageId(self.next_image);
        self.images.insert(id, (image.into(), 0));
        id
    }

    /// Gives `id` new content, keeping the id: a picture that changes from frame to frame (a
    /// plug-in's software view streaming its frames) is one image replaced, not a new image each
    /// frame. The image's version goes up by one, so a renderer's cache keyed by the id uploads it
    /// again (the GPU atlas into the same texels while the size stays), and every widget drawing
    /// it repaints. False, and nothing changed, when `id` is not registered (never was, or removed).
    pub fn replace_image(&mut self, id: ImageId, image: impl Into<ImageSource>) -> bool {
        let Some((source, version)) = self.images.get_mut(&id) else {
            return false;
        };
        *source = image.into();
        *version += 1;
        // A renderer looks at an image again only for a widget it rebuilds, so the widgets whose
        // display lists draw it repaint (their lists are the same; their pixels are not).
        let drawing: Vec<WidgetId> = self
            .tree
            .nodes()
            .filter(|(_, node)| {
                node.display.items().iter().any(
                    |p| matches!(p, crate::display::Primitive::Image { image, .. } if *image == id),
                )
            })
            .map(|(w, _)| w)
            .collect();
        for w in drawing {
            self.tree.mark(w, Need::Paint);
        }
        true
    }

    /// How many times `id` was replaced: 0 when added, one more after each `replace_image`. A
    /// renderer caching an image's pixels compares it with the version it cached. `None` for an
    /// image that is not registered.
    pub fn image_version(&self, id: ImageId) -> Option<u64> {
        self.images.get(&id).map(|(_, v)| *v)
    }

    /// Forgets an image. Widgets still drawing it draw nothing; the renderer drops its pixels.
    pub fn remove_image(&mut self, id: ImageId) {
        self.images.remove(&id);
        self.own_colours.remove(&id);
    }

    /// Draws `id` in its own colours wherever it is drawn, an icon's tint ignored: a picture the
    /// user brought (lane I's imported toolbar icon), not a glyph that takes the text's ink. Set
    /// it when registering the image; widgets already showing it pick it up when they repaint.
    pub fn set_image_keeps_colours(&mut self, id: ImageId, keep: bool) {
        if keep {
            self.own_colours.insert(id);
        } else {
            self.own_colours.remove(&id);
        }
    }

    pub fn image_keeps_colours(&self, id: ImageId) -> bool {
        self.own_colours.contains(&id)
    }

    pub fn image(&self, id: ImageId) -> Option<&ImageSource> {
        self.images.get(&id).map(|(source, _)| source)
    }

    // --- windows -------------------------------------------------------------------------

    /// Adds a window whose content is `root`, `size` in the platform's logical pixels and `scale`
    /// its pixels per logical pixel.
    pub fn add_window(
        &mut self,
        root: impl Widget,
        platform_size: Size,
        platform_scale: f32,
    ) -> WindowKey {
        let u = self.ui_scale;
        let (size, scale) = (
            Size::new(platform_size.w / u, platform_size.h / u),
            platform_scale * u,
        );
        let key = WindowKey(u32::try_from(self.windows.len()).expect("too many windows"));
        let frame = self
            .tree
            .insert(Node::new(Box::new(crate::popup::Frame), None, key));
        if let Some(node) = self.tree.get_mut(frame) {
            node.size = size;
            node.internal = true;
        }
        let id = passes::add_child(&mut self.tree, frame, Box::new(root));
        let layer = passes::add_child(&mut self.tree, frame, Box::new(crate::popup::Layer));
        if let Some(node) = self.tree.get_mut(layer) {
            node.internal = true;
        }
        self.windows.push(Some(WindowState {
            frame,
            root: id,
            layer,
            size,
            scale,
            platform: (platform_size, platform_scale),
            pointer: None,
            buttons: PointerButtons::default(),
            hovered: Vec::new(),
            capture: None,
            cursor: CursorIcon::Default,
            damage: Damage::default(),
            moved: Vec::new(),
            last_click: None,
            last_anim: None,
            focus: None,
            keyboard: false,
            popup_room: None,
            access_focus: None,
            ime: None,
            tip: Default::default(),
            overlay: false,
        }));
        self.tree.structure_changed.insert(key);
        key
    }

    pub fn remove_window(&mut self, key: WindowKey) {
        if self.window(key).is_none() {
            return;
        }
        // Dock panels outlive the window they are in.
        self.rescue_dock_panels(key);
        let Some(win) = self.windows.get_mut(key.0 as usize).and_then(Option::take) else {
            return;
        };
        let freed = self.tree.remove_subtree(win.frame);
        self.forget(&freed);
        self.shared.window_positions.remove(&key);
        self.shared.window_themes.remove(&key);
    }

    /// The window's new size, in the platform's logical pixels, and its scale.
    /// The room popups may take beyond `key`'s window, in the window's coordinates (toolkit
    /// pixels, its content's top left at 0, 0): the monitor's work area, given by an adapter that
    /// shows popups past a window's edge on windows of their own (macOS, Windows). Popups are then
    /// placed, painted and hit within it and the window; with `None` (the default, and on
    /// Wayland and X11) they stay inside the window.
    pub fn set_popup_room(&mut self, key: WindowKey, room: Option<Rect>) {
        let Some(win) = self.window_mut(key) else {
            return;
        };
        if win.popup_room == room {
            return;
        }
        win.popup_room = room;
        self.place_popup_room(key);
    }

    /// The popup layer's room: the window and the room beyond it.
    fn place_popup_room(&mut self, key: WindowKey) {
        let Some(win) = self.window(key) else {
            return;
        };
        let (layer, window) = (win.layer, Rect::from_origin_size(Point::ZERO, win.size));
        let room = win.popup_room.map(|r| r.union(&window));
        if let Some(n) = self.tree.get_mut(layer)
            && n.free_clip != room
        {
            n.free_clip = room;
            self.tree.mark(layer, Need::Layout);
        }
    }

    pub fn resize_window(&mut self, key: WindowKey, platform_size: Size, platform_scale: f32) {
        let u = self.ui_scale;
        let Some(win) = self.window_mut(key) else {
            return;
        };
        win.platform = (platform_size, platform_scale);
        let (size, scale) = (
            Size::new(platform_size.w / u, platform_size.h / u),
            platform_scale * u,
        );
        if win.size == size && win.scale == scale {
            // Platforms repeat resize events; an unchanged window needs no frame.
            return;
        }
        let rescaled = win.scale != scale;
        win.size = size;
        win.scale = scale;
        win.damage.add(Rect::from_origin_size(Point::ZERO, size));
        let root = win.frame;
        passes::set_place(
            &mut self.tree,
            root,
            Rect::from_origin_size(Point::ZERO, size),
        );
        self.tree.mark(root, Need::Layout);
        self.place_popup_room(key);
        if rescaled {
            // Pixel snapping and text rasterising depend on the scale.
            self.tree.mark_subtree(root, Need::Paint);
            self.tree.mark_subtree(root, Need::Access);
        }
    }

    /// Sets a widget's layout style (see `WidgetCtx::set_style`).
    pub fn set_style(&mut self, id: WidgetId, style: taffy::Style) {
        passes::set_style(&mut self.tree, id, style);
    }

    /// Adds a child with its layout style.
    pub fn add_child_styled(
        &mut self,
        parent: WidgetId,
        widget: impl Widget,
        style: taffy::Style,
    ) -> Option<WidgetId> {
        let id = self.add_child(parent, widget)?;
        self.set_style(id, style);
        Some(id)
    }

    pub fn style(&self, id: WidgetId) -> Option<&taffy::Style> {
        self.tree.get(id)?.taffy.as_deref().map(|t| &t.style)
    }

    /// The open windows, in the order they were added.
    pub fn windows(&self) -> impl Iterator<Item = WindowKey> + '_ {
        self.windows
            .iter()
            .enumerate()
            .filter(|(_, w)| w.is_some())
            .map(|(i, _)| WindowKey(i as u32))
    }

    pub fn root(&self, key: WindowKey) -> Option<WidgetId> {
        self.window(key).map(|w| w.root)
    }

    pub fn window_size(&self, key: WindowKey) -> Option<Size> {
        self.window(key).map(|w| w.size)
    }

    pub fn scale(&self, key: WindowKey) -> Option<f32> {
        self.window(key).map(|w| w.scale)
    }

    pub(crate) fn window(&self, key: WindowKey) -> Option<&WindowState> {
        self.windows.get(key.0 as usize).and_then(Option::as_ref)
    }

    pub(crate) fn window_mut(&mut self, key: WindowKey) -> Option<&mut WindowState> {
        self.windows
            .get_mut(key.0 as usize)
            .and_then(Option::as_mut)
    }

    pub fn window_of(&self, id: WidgetId) -> Option<WindowKey> {
        self.tree.get(id).map(|n| n.window)
    }

    // --- building and changing the tree from outside ---------------------------------------

    pub fn add_child(&mut self, parent: WidgetId, widget: impl Widget) -> Option<WidgetId> {
        self.tree.get(parent)?;
        Some(passes::add_child(&mut self.tree, parent, Box::new(widget)))
    }

    /// Removes a widget and its subtree. A window's root is removed with `remove_window`.
    pub fn remove(&mut self, id: WidgetId) {
        if self.tree.get(id).is_some_and(|n| n.parent.is_some()) {
            self.shared.removals.push(id);
            self.flush_removals();
        }
    }

    /// Runs `f` on the widget as its concrete type, with a context to request work. This is how
    /// the app pushes model changes into a view.
    pub fn with_widget<T: Widget, R>(
        &mut self,
        id: WidgetId,
        f: impl FnOnce(&mut T, &mut WidgetCtx) -> R,
    ) -> Option<R> {
        let result = passes::call(&mut self.tree, &mut self.shared, id, |w, mut ctx| {
            (w as &mut dyn Any)
                .downcast_mut::<T>()
                .map(|t| f(t, &mut ctx))
        })
        .flatten();
        self.flush_removals();
        // An app that sets a cursor in answer to a hover's action does so after the hover was
        // dispatched; without this the cursor would show it only at the next pointer event.
        if std::mem::take(&mut self.shared.cursor_changed) {
            let keys: Vec<WindowKey> = self.windows().collect();
            for key in keys {
                self.refresh_cursor(key);
            }
        }
        result
    }

    pub fn widget<T: Widget>(&self, id: WidgetId) -> Option<&T> {
        let w = self.tree.get(id)?.widget.as_deref()?;
        (w as &dyn Any).downcast_ref()
    }

    /// The actions widgets reported since the last call, in the order they happened.
    pub fn take_actions(&mut self) -> Vec<Action> {
        self.flush_removals();
        std::mem::take(&mut self.shared.actions)
    }

    /// The modifiers held now, as the last pointer or key event or the platform's last report
    /// (`set_modifiers`) said: what an action's handler reads, as a menu item "with Cmd: at the
    /// playhead" does.
    pub fn modifiers(&self) -> crate::Modifiers {
        self.shared.modifiers
    }

    /// The platform says the modifiers changed (winit's `ModifiersChanged`), with no other event.
    pub fn set_modifiers(&mut self, modifiers: crate::Modifiers) {
        if self.shared.modifiers != modifiers {
            self.shared.modifiers = modifiers;
            self.modifiers_changed(modifiers);
        }
    }

    /// The windows a widget asked the platform to move with the pointer since the last call
    /// (`EventCtx::move_window`): the adapter starts the platform's window drag for each.
    pub fn take_window_moves(&mut self) -> Vec<WindowKey> {
        let mut keys: Vec<WindowKey> = std::mem::take(&mut self.shared.window_moves)
            .into_iter()
            .filter_map(|w| self.window_of(w))
            .collect();
        keys.dedup();
        keys
    }

    // --- inspection, for renderers and tests ------------------------------------------------

    pub fn contains(&self, id: WidgetId) -> bool {
        self.tree.contains(id)
    }

    pub fn parent(&self, id: WidgetId) -> Option<WidgetId> {
        self.tree.get(id)?.parent
    }

    pub fn children(&self, id: WidgetId) -> &[WidgetId] {
        self.tree
            .get(id)
            .map(|n| n.children.as_slice())
            .unwrap_or(&[])
    }

    /// The widget's rectangle in window coordinates, as of the last frame.
    pub fn rect(&self, id: WidgetId) -> Option<Rect> {
        self.tree.get(id).map(|n| n.rect)
    }

    /// The visible part of `rect`, as of the last frame.
    pub fn clip(&self, id: WidgetId) -> Option<Rect> {
        self.tree.get(id).map(|n| n.clip)
    }

    /// What the widget's painting is cut by, as of the last frame: the window and the ancestors
    /// that clip their children.
    pub fn paint_clip(&self, id: WidgetId) -> Option<Rect> {
        self.tree.get(id).map(|n| n.paint_clip)
    }

    pub fn display_list(&self, id: WidgetId) -> Option<&DisplayList> {
        self.tree.get(id).map(|n| &n.display)
    }

    pub fn is_hovered(&self, id: WidgetId) -> bool {
        self.tree.get(id).is_some_and(|n| n.hovered)
    }

    pub fn debug_name(&self, id: WidgetId) -> Option<&'static str> {
        self.tree.get(id)?.widget.as_ref().map(|w| w.debug_name())
    }

    /// Every widget of the window, in paint order (back to front).
    pub fn paint_order(&self, key: WindowKey) -> Vec<WidgetId> {
        let mut out = Vec::new();
        if let Some(win) = self.window(key) {
            passes::paint_order(&self.tree, win.frame, &mut out);
        }
        out
    }

    pub fn hit_test(&self, key: WindowKey, p: Point) -> Option<WidgetId> {
        passes::hit_test(&self.tree, self.window(key)?.frame, p)
    }

    pub fn captured(&self, key: WindowKey) -> Option<WidgetId> {
        self.window(key)?.capture
    }

    pub fn cursor(&self, key: WindowKey) -> CursorIcon {
        self.window(key).map(|w| w.cursor).unwrap_or_default()
    }

    // --- frames -------------------------------------------------------------------------

    /// Whether the window has anything to lay out, paint, animate or present.
    pub fn needs_frame(&self, key: WindowKey) -> bool {
        let Some(win) = self.window(key) else {
            return false;
        };
        let flags = self
            .tree
            .get(win.frame)
            .map(|n| n.flags)
            .unwrap_or_default();
        flags.subtree_layout
            || flags.subtree_paint
            || !win.damage.is_empty()
            || self
                .shared
                .anim
                .iter()
                .any(|&id| self.window_of(id) == Some(key))
    }

    /// Lays the window out now, if it needs it, ahead of its frame: what widgets submit from
    /// `layout` (a panel's new size, for the app to lay its content out for) then reaches the app
    /// before the frame paints, so the frame shows the answer, not the content for the size before
    /// (the user, 2026-10-24: the mixer's items jumped a resize step late). The platform adapter
    /// runs it before each frame; `frame` lays out whatever is left. Whether it laid anything out.
    pub fn layout(&mut self, key: WindowKey, now: Instant) -> bool {
        let Some(win) = self.window(key) else {
            return false;
        };
        let (root, size, scale) = (win.frame, win.size, win.scale);
        if !self.tree.get(root).is_some_and(|n| n.flags.subtree_layout) {
            return false;
        }
        self.shared.now = now;
        self.shared.scale = scale;
        self.shared.in_layout = true;
        passes::layout_pass(&mut self.tree, &mut self.shared, root);
        self.shared.in_layout = false;
        self.flush_removals();
        let window_rect = Rect::from_origin_size(Point::ZERO, size);
        let window = passes::ParentClips {
            origin: Point::ZERO,
            hit: window_rect,
            paint: window_rect,
        };
        let Some(win) = self.window_mut(key) else {
            return true;
        };
        let (mut damage, mut moved) = (
            std::mem::take(&mut win.damage),
            std::mem::take(&mut win.moved),
        );
        passes::update_geometry(&mut self.tree, root, window, &mut damage, &mut moved);
        if let Some(win) = self.window_mut(key) {
            win.damage.add_all(damage.take());
            win.moved = moved;
        }
        self.collect_native(key);
        true
    }

    /// Runs one frame of the window: animation frames, layout (what `layout` left), geometry,
    /// paint.
    pub fn frame(&mut self, key: WindowKey, now: Instant) -> FrameReport {
        self.shared.now = now;
        self.run_anim_frames(key, now);
        if self.window(key).is_none() {
            return FrameReport::default();
        }
        self.layout(key, now);
        let Some(win) = self.window_mut(key) else {
            return FrameReport::default();
        };
        let (root, scale) = (win.frame, win.scale);
        let mut damage = std::mem::take(&mut win.damage);
        let mut report = FrameReport {
            moved: std::mem::take(&mut win.moved),
            ..FrameReport::default()
        };
        self.shared.scale = scale;
        passes::paint_pass(
            &mut self.tree,
            root,
            &mut damage,
            &mut report.repainted,
            self.shared.theme_of(key),
        );
        if let Some(win) = self.window_mut(key) {
            damage.add_all(win.damage.take());
        }
        report.damage = damage.take();
        report.structure_changed = self.tree.structure_changed.remove(&key);
        self.refresh_cursor(key);
        report
    }

    /// The AccessKit update for the window: every node when `full` (the first update, or when an
    /// assistive technology attaches), otherwise only what changed. `None` when nothing did.
    pub fn access_update(&mut self, key: WindowKey, full: bool) -> Option<accesskit::TreeUpdate> {
        let win = self.window(key)?;
        // The window's frame is the tree's root, a node of role Window: AccessKit leaves out a
        // generic container without the focus, and a left-out root takes the whole tree with it.
        let (root, scale) = (win.frame, f64::from(win.scale));
        // Only a focus the tree lists: one under a hidden node (or not under the root) is left
        // out of the nodes, and AccessKit panics on a focus it has no node for (a Windows UI
        // Automation client attaching ended the app).
        let focus = win
            .focus
            .filter(|&f| self.access_listed(root, f))
            .unwrap_or(root)
            .access_id();
        let focus_moved = win.access_focus != Some(focus);
        let mut nodes = Vec::new();
        passes::access_pass(&mut self.tree, root, scale, full, &mut nodes);
        if nodes.is_empty() && !full && !focus_moved {
            return None;
        }
        if let Some(win) = self.window_mut(key) {
            win.access_focus = Some(focus);
        }
        Some(accesskit::TreeUpdate {
            nodes,
            tree: full.then(|| accesskit::TreeInfo {
                root: root.access_id(),
                toolkit_name: Some("zonus-ui".into()),
                toolkit_version: Some(env!("CARGO_PKG_VERSION").into()),
            }),
            tree_id: accesskit::TreeId::ROOT,
            // The focused widget, or the window's root when none is.
            focus,
        })
    }

    /// Whether `id` is in the window's access tree: under `root`, with no hidden node above it
    /// (`passes::access_pass` lists neither a hidden node's children nor what is under them).
    fn access_listed(&self, root: WidgetId, id: WidgetId) -> bool {
        let mut at = id;
        let mut first = true;
        loop {
            let Some(node) = self.tree.get(at) else {
                return false;
            };
            if !first && (node.access_hidden || node.display_none) {
                return false;
            }
            if at == root {
                return true;
            }
            first = false;
            match node.parent {
                Some(p) => at = p,
                None => return false,
            }
        }
    }

    // --- timers ------------------------------------------------------------------------

    /// When the event loop must wake up next for a timer, if any is pending.
    pub fn next_deadline(&mut self) -> Option<Instant> {
        self.shared.timers.next_deadline()
    }

    // --- removal bookkeeping ------------------------------------------------------------

    /// Settles what the last dispatch asked for: removals, focus changes and text-input areas.
    /// Each can cause more (a widget losing the focus may remove itself), so it loops; a bounded
    /// number of rounds keeps two widgets that keep taking the focus from each other from hanging.
    pub(crate) fn flush_removals(&mut self) {
        for _ in 0..16 {
            self.remove_pending();
            if self.shared.focus_ops.is_empty()
                && self.shared.ime_ops.is_empty()
                && self.shared.pending_actions.is_empty()
                && self.shared.popup_closes.is_empty()
            {
                return;
            }
            // Actions an action caused bubble before anything closes: a menu that chose and
            // closed itself must still be there for its choice to reach its owner.
            for _ in 0..16 {
                self.bubble_actions();
                if self.shared.pending_actions.is_empty() {
                    break;
                }
            }
            self.apply_popup_closes();
            // What the actions removed (a field its owner closed) is gone before the focus moves,
            // or Tab could land on it.
            self.remove_pending();
            self.apply_focus_ops();
            self.apply_ime_ops();
        }
    }

    /// Offers each new action to its source's ancestors, nearest first; what none takes goes to
    /// the app.
    pub(crate) fn bubble_actions(&mut self) {
        for action in std::mem::take(&mut self.shared.pending_actions) {
            let mut at = self.logical_parent(action.source);
            let mut taken = false;
            while let Some(ancestor) = at {
                self.deliver_simple(ancestor, |w, ctx| taken = w.on_child_action(ctx, &action));
                if taken {
                    break;
                }
                at = self.logical_parent(ancestor);
            }
            if !taken {
                self.shared.actions.push(action);
            }
        }
    }

    fn remove_pending(&mut self) {
        while !self.shared.removals.is_empty() || !self.shared.removals_in_layout.is_empty() {
            let quiet = std::mem::take(&mut self.shared.removals_in_layout);
            let loud = std::mem::take(&mut self.shared.removals);
            let all = quiet.iter().map(|&id| (id, false));
            for (id, relayout) in all.chain(loud.iter().map(|&id| (id, true))) {
                let Some(node) = self.tree.get(id) else {
                    continue;
                };
                let (parent, window) = (node.parent, node.window);
                // Everything the subtree painted, a child's shadow included, becomes a hole.
                let mut holes = Vec::new();
                passes::paint_order(&self.tree, id, &mut holes);
                let holes: Vec<Rect> = holes
                    .iter()
                    .filter_map(|&h| self.tree.get(h).map(|n| n.painted))
                    .collect();
                if let Some(parent) = parent {
                    if let Some(p) = self.tree.get_mut(parent) {
                        p.children.retain(|&c| c != id);
                    }
                    if relayout {
                        crate::layout::invalidate(&mut self.tree, parent);
                    }
                    self.tree.mark(parent, Need::Access);
                }
                if let Some(win) = self.window_mut(window) {
                    for hole in holes {
                        win.damage.add(hole);
                    }
                }
                self.tree.structure_changed.insert(window);
                let freed = self.tree.remove_subtree(id);
                self.forget(&freed);
            }
        }
    }

    fn forget(&mut self, freed: &[WidgetId]) {
        let freed: HashSet<WidgetId> = freed.iter().copied().collect();
        self.forget_popups(&freed);
        self.forget_drag(&freed);
        self.forget_native(&freed);
        self.tree.surface_views.retain(|w| !freed.contains(w));
        // Dock panels freed with the only dock they could wait in: registered no longer.
        self.shared
            .dock
            .panels
            .retain(|_, (w, _)| !freed.contains(w));
        if self.shared.dock.home.is_some_and(|h| freed.contains(&h)) {
            self.shared.dock.home = None;
        }
        self.shared.timers.forget(|id| freed.contains(&id));
        self.shared.anim.retain(|id| !freed.contains(id));
        for win in self.windows.iter_mut().flatten() {
            win.hovered.retain(|id| !freed.contains(id));
            if win.focus.is_some_and(|f| freed.contains(&f)) {
                win.focus = None;
            }
            if win.ime.is_some_and(|(w, _)| freed.contains(&w)) {
                win.ime = None;
            }
            if win.capture.is_some_and(|c| freed.contains(&c)) {
                win.capture = None;
            }
        }
    }
}

impl Damage {
    fn add_all(&mut self, rects: Vec<Rect>) {
        for r in rects {
            self.add(r);
        }
    }
}
