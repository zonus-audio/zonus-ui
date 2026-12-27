//! Test tooling for the Zonus GUI toolkit.
//!
//! A `Harness` is a `Ui` with one window (more can be added) on a **virtual clock**: time moves
//! only when the test says so (`advance`) or a little with each simulated event, so timers,
//! tooltips, double clicks and a wheel's settle are deterministic and never depend on how fast the
//! machine runs. Input is **simulated** through the same `Ui` entry points the platform adapter
//! calls, in the platform's logical pixels, and every event is followed by a frame of every
//! window, as the adapter's loop would run one.
//!
//! - `click` is always a single click: if the last press was close enough in time and place to
//!   make this one a double click, the clock first moves past the multi-click interval.
//!   `double_click` is the way to get one.
//! - `actions::<T>()` takes what the widgets reported, of one type; `take_actions` all of it.
//!
//! `access` (`access.rs`) reads the window as an assistive technology does; `snapshot.rs`
//! compares what a test produced with a committed reference.

mod access;
pub mod snapshot;

pub use access::{AccessNode, AccessTree};

use std::any::Any;
use std::time::{Duration, Instant};

use zonus_ui::{
    Action, Container, Key, KeyEvent, Modifiers, NamedKey, Point, PointerButton, PointerEvent,
    PointerKind, ScrollDelta, ScrollPhase, Shortcut, Size, Ui, Widget, WidgetId, WindowKey, taffy,
};

/// How far the clock moves with each simulated event: enough to order them, too little to count
/// as a pause.
const STEP: Duration = Duration::from_millis(1);

pub struct Harness {
    pub ui: Ui,
    /// The window the input goes to; `add_window` adds others, `set_window` aims at one.
    pub window: WindowKey,
    start: Instant,
    now: Instant,
    modifiers: Modifiers,
    last_press: Option<(Instant, Point)>,
    /// Each window's AccessKit tree as an assistive technology holds it (`live_access`).
    live: Vec<(WindowKey, accesskit_consumer::Tree)>,
    live_on: bool,
}

/// What applying an update reports, which the live trees do not need.
struct Quiet;
impl accesskit_consumer::TreeChangeHandler for Quiet {
    fn node_added(&mut self, _: &accesskit_consumer::NodeRef) {}
    fn node_updated(&mut self, _: &accesskit_consumer::NodeRef, _: &accesskit_consumer::NodeRef) {}
    fn focus_moved(
        &mut self,
        _: Option<&accesskit_consumer::NodeRef>,
        _: Option<&accesskit_consumer::NodeRef>,
    ) {
    }
    fn node_removed(&mut self, _: &accesskit_consumer::NodeRef) {}
}

/// A layout style of a fixed size, for `add_styled`.
pub fn fixed(w: f32, h: f32) -> taffy::Style {
    taffy::Style {
        size: taffy::Size {
            width: taffy::Dimension::length(w),
            height: taffy::Dimension::length(h),
        },
        flex_shrink: 0.0,
        ..Default::default()
    }
}

/// A layout style that fills what its parent leaves.
pub fn grow() -> taffy::Style {
    taffy::Style {
        flex_grow: 1.0,
        ..Default::default()
    }
}

impl Harness {
    /// A window of `size` at scale 1, its root an empty container.
    pub fn new(size: Size) -> Self {
        Self::with_root(Container::new(), size, 1.0)
    }

    pub fn with_root(root: impl Widget, size: Size, scale: f32) -> Self {
        let start = Instant::now();
        let mut ui = Ui::new(start);
        let window = ui.add_window(root, size, scale);
        let mut h = Self {
            ui,
            window,
            start,
            now: start,
            modifiers: Modifiers::default(),
            last_press: None,
            live: Vec::new(),
            live_on: false,
        };
        h.frame();
        h
    }

    /// A harness with `widget` alone in its window, `style` its layout.
    pub fn single(widget: impl Widget, size: Size, style: taffy::Style) -> (Self, WidgetId) {
        let mut h = Self::new(size);
        let id = h.add_styled(widget, style);
        (h, id)
    }

    pub fn root(&self) -> WidgetId {
        self.ui
            .root(self.window)
            .expect("the harness's window is open")
    }

    /// Adds `widget` to the root of the current window and runs a frame.
    pub fn add_styled(&mut self, widget: impl Widget, style: taffy::Style) -> WidgetId {
        let root = self.root();
        self.add_child(root, widget, style)
    }

    pub fn add_child(
        &mut self,
        parent: WidgetId,
        widget: impl Widget,
        style: taffy::Style,
    ) -> WidgetId {
        let id = self
            .ui
            .add_child_styled(parent, widget, style)
            .expect("the parent is alive");
        self.frame();
        id
    }

    /// Opens another window; input still goes to the current one until `set_window`.
    pub fn add_window(&mut self, root: impl Widget, size: Size, scale: f32) -> WindowKey {
        let key = self.ui.add_window(root, size, scale);
        self.frame();
        key
    }

    pub fn set_window(&mut self, window: WindowKey) {
        self.window = window;
    }

    // --- time --------------------------------------------------------------------------------

    /// The virtual clock.
    pub fn now(&self) -> Instant {
        self.now
    }

    /// How long the test has run on the virtual clock.
    pub fn elapsed(&self) -> Duration {
        self.now - self.start
    }

    /// Moves the clock by `by`, firing every timer that falls due on the way, at its deadline and
    /// in order, with a frame after each; then a frame at the end.
    pub fn advance(&mut self, by: Duration) {
        let end = self.now + by;
        while let Some(due) = self.ui.next_deadline().filter(|&d| d <= end) {
            self.now = due.max(self.now);
            self.ui.fire_timers(self.now);
            self.frame();
        }
        self.now = end;
        self.ui.fire_timers(self.now);
        self.frame();
    }

    /// One frame of every window that needs one, at the current time; then, with `live_access`,
    /// each window's incremental AccessKit update applied to its tree.
    pub fn frame(&mut self) {
        let keys: Vec<WindowKey> = self.ui.windows().collect();
        for key in keys {
            self.ui.frame(key, self.now);
        }
        self.update_live();
    }

    /// Keeps an AccessKit tree for every window, as the platform adapter does once an assistive
    /// technology asks: from now on each frame's incremental update is applied to it with
    /// `accesskit_consumer`, the crate the adapters use, so an update the platform would reject
    /// (a node with no parent in the tree, a child that does not exist) panics here as it would
    /// there. A window opened later is picked up at the next frame.
    pub fn live_access(&mut self) {
        self.live_on = true;
        self.update_live();
    }

    /// Before a full update of the current window is taken: the live trees catch up first.
    pub(crate) fn update_live_before_full(&mut self) {
        self.update_live();
    }

    /// A full update taken elsewhere, applied to the window's live tree.
    pub(crate) fn apply_live(&mut self, key: WindowKey, update: zonus_ui::accesskit::TreeUpdate) {
        if let Some((_, tree)) = self.live.iter_mut().find(|(k, _)| *k == key) {
            tree.update_and_process_changes(update, &mut Quiet);
        }
    }

    fn update_live(&mut self) {
        if !self.live_on {
            return;
        }
        let open: Vec<WindowKey> = self.ui.windows().collect();
        self.live.retain(|(k, _)| open.contains(k));
        for key in open {
            match self.live.iter_mut().find(|(k, _)| *k == key) {
                Some((_, tree)) => {
                    if let Some(update) = self.ui.access_update(key, false) {
                        tree.update_and_process_changes(update, &mut Quiet);
                    }
                }
                None => {
                    if let Some(full) = self.ui.access_update(key, true) {
                        self.live
                            .push((key, accesskit_consumer::Tree::new(full, true)));
                    }
                }
            }
        }
    }

    fn tick(&mut self) {
        self.now += STEP;
    }

    // --- the pointer ---------------------------------------------------------------------------

    /// The modifiers held for the events that follow.
    /// Holds `modifiers` from now on, the platform reporting the change as it does
    /// (`Ui::set_modifiers`: the widget under the pointer hears it), and runs a frame.
    pub fn hold(&mut self, modifiers: Modifiers) {
        self.modifiers = modifiers;
        self.ui.set_modifiers(modifiers);
        self.frame();
    }

    pub fn release_modifiers(&mut self) {
        self.hold(Modifiers::default());
    }

    /// Sends a pointer event at `p` and runs a frame. Returns whether a widget handled it.
    pub fn pointer(&mut self, kind: PointerKind, p: Point) -> bool {
        self.tick();
        let event = PointerEvent::new(kind, p, self.modifiers);
        let handled = self.ui.pointer_event(self.window, event, self.now);
        self.frame();
        handled
    }

    pub fn move_to(&mut self, p: Point) {
        self.pointer(PointerKind::Move, p);
    }

    pub fn press(&mut self, button: PointerButton, p: Point) {
        self.last_press = Some((self.now, p));
        self.pointer(PointerKind::Down(button), p);
    }

    pub fn release(&mut self, button: PointerButton, p: Point) {
        self.pointer(PointerKind::Up(button), p);
    }

    /// A single primary click at `p`: moved to, pressed and released.
    pub fn click(&mut self, p: Point) {
        self.click_with(PointerButton::Primary, p);
    }

    pub fn right_click(&mut self, p: Point) {
        self.click_with(PointerButton::Secondary, p);
    }

    fn click_with(&mut self, button: PointerButton, p: Point) {
        if let Some((at, last)) = self.last_press
            && self.now - at <= zonus_ui::MULTI_CLICK_INTERVAL
            && last.distance(p) <= zonus_ui::MULTI_CLICK_DISTANCE
        {
            self.advance(zonus_ui::MULTI_CLICK_INTERVAL + STEP);
        }
        self.move_to(p);
        self.press(button, p);
        self.release(button, p);
    }

    /// Two primary clicks at `p`, close enough to be a double click.
    pub fn double_click(&mut self, p: Point) {
        self.click(p);
        self.press(PointerButton::Primary, p);
        self.release(PointerButton::Primary, p);
    }

    /// A primary drag from `from` to `to` in `steps` moves, then a release there.
    pub fn drag(&mut self, from: Point, to: Point, steps: u32) {
        self.move_to(from);
        self.press(PointerButton::Primary, from);
        let steps = steps.max(1);
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            self.move_to(Point::new(
                from.x + (to.x - from.x) * t,
                from.y + (to.y - from.y) * t,
            ));
        }
        self.release(PointerButton::Primary, to);
    }

    // --- files from the OS ----------------------------------------------------------------------

    /// Files dragged in from the OS and moved over `p`, as the adapter reports them: what a drop
    /// there would do. The drag stays until `drop_files_here` or `files_leave`.
    pub fn drag_files_over(
        &mut self,
        files: &[std::path::PathBuf],
        p: Point,
    ) -> zonus_ui::DropEffect {
        self.tick();
        if !self.ui.is_dragging() {
            self.ui.external_drag_enter(self.window, files.to_vec());
        }
        let effect = self.ui.external_drag_moved(self.window, p, self.modifiers);
        self.frame();
        effect
    }

    /// The files dragged in dropped where they are.
    pub fn drop_files_here(&mut self) -> zonus_ui::DropEffect {
        self.tick();
        let effect = self.ui.external_drop();
        self.frame();
        effect
    }

    /// The files dragged in left the window.
    pub fn files_leave(&mut self) {
        self.tick();
        self.ui.external_drag_left();
        self.frame();
    }

    /// Files from the OS dropped at `p`: entered, moved there and dropped.
    pub fn drop_files(&mut self, files: &[std::path::PathBuf], p: Point) -> zonus_ui::DropEffect {
        self.drag_files_over(files, p);
        self.drop_files_here()
    }

    /// Mouse-wheel notches at `p` (positive `y` scrolls up, as winit reports it).
    pub fn wheel(&mut self, p: Point, x: f32, y: f32) {
        self.pointer(
            PointerKind::Wheel {
                delta: ScrollDelta::Lines(x, y),
                phase: ScrollPhase::None,
            },
            p,
        );
    }

    /// A trackpad's scroll at `p`, in logical pixels.
    pub fn scroll_pixels(&mut self, p: Point, x: f32, y: f32) {
        self.pointer(
            PointerKind::Wheel {
                delta: ScrollDelta::Pixels(x, y),
                phase: ScrollPhase::None,
            },
            p,
        );
    }

    // --- the keyboard --------------------------------------------------------------------------

    pub fn focus(&mut self, id: WidgetId) {
        self.ui.focus(id);
        self.frame();
    }

    /// Sends a key event and runs a frame. Returns whether a widget took it.
    pub fn key_event(&mut self, event: KeyEvent) -> bool {
        self.tick();
        let taken = self.ui.key_event(self.window, event, self.now);
        self.frame();
        taken
    }

    /// Presses a named key with the held modifiers.
    pub fn key(&mut self, key: NamedKey) -> bool {
        self.key_event(KeyEvent::press(Key::Named(key), self.modifiers))
    }

    /// Presses a shortcut's keys: "Cmd+A", "Shift+Tab", "Alt+Down" (⌘ on macOS, Ctrl elsewhere).
    pub fn shortcut(&mut self, text: &str) -> bool {
        let s: Shortcut = text
            .parse()
            .unwrap_or_else(|e| panic!("{text:?} is not a shortcut: {e}"));
        self.key_event(s.press())
    }

    /// Types `text` a character at a time, as key presses that type it.
    pub fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            let key = if c == ' ' {
                Key::Named(NamedKey::Space)
            } else {
                Key::Character(c.to_string())
            };
            self.key_event(KeyEvent::press(key, self.modifiers));
        }
    }

    // --- what the widgets reported ---------------------------------------------------------------

    /// Everything the widgets reported since the last call.
    pub fn take_actions(&mut self) -> Vec<Action> {
        self.ui.take_actions()
    }

    /// What the widgets reported of type `T`; the rest is dropped.
    pub fn actions<T: Any>(&mut self) -> Vec<T> {
        self.take_actions()
            .into_iter()
            .filter_map(|a| a.take::<T>().ok())
            .collect()
    }

    /// Like `actions`, with the widget that reported each.
    pub fn actions_from<T: Any>(&mut self) -> Vec<(WidgetId, T)> {
        self.take_actions()
            .into_iter()
            .filter_map(|a| {
                let source = a.source;
                a.take::<T>().ok().map(|t| (source, t))
            })
            .collect()
    }
}
