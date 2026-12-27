//! The winit platform adapter of the Zonus GUI toolkit.
//!
//! `run` owns the event loop. It translates winit's events into `zonus_ui::Ui` calls, draws each
//! window with `zonus-ui-wgpu` when the `Ui` says a frame is needed, keeps the cursor and the
//! AccessKit tree in step, and sleeps until the next OS event or timer otherwise. An idle app draws
//! no frames.
//!
//! The app sees two things: `App::start`, where it opens its windows, and `App::actions`, where it
//! answers what the widgets reported.
//!
//! `ZONUS_UI_TRACE=1` prints one line per frame: damage, repainted and moved widgets, bytes
//! uploaded, the CPU time of the frame, how long the drawable took to come and whether the user
//! is dragging the window's edge; and a line for every frame that got no drawable.

mod access;
mod appearance;
mod cursors;
mod dialogs;
mod files;
mod frame;
mod ime;
mod mailbox;
mod native;
mod overlay;
mod platform;
mod popups;
mod redraw;
mod reveal;
mod runner;
mod translate;

use std::path::{Path, PathBuf};
use std::time::Instant;

use zonus_ui::{Action, Appearance, NativePlace, Point, Size, Ui, Widget, WidgetId, WindowKey};

/// raw-window-handle, as winit has it: what a native child view is handed over as.
pub use winit::raw_window_handle;

pub use dialogs::{Alert, AlertLevel, FileDialog, FileFilter};
pub use runner::run;

/// What a window looks like when it opens.
#[derive(Debug, Clone)]
pub struct WindowSpec {
    pub title: String,
    /// The inner size, in logical pixels.
    pub size: Size,
    /// Where the window's frame (its title bar included) has its top left, in logical screen
    /// pixels; None leaves it to the platform. Wayland places every window itself.
    pub position: Option<Point>,
    /// Above every ordinary window (a floating panel pinned over the main window);
    /// `Shell::set_always_on_top` changes it later.
    pub always_on_top: bool,
    /// The platform's frame and title bar; without them the app's widgets are the chrome (a
    /// floating dock's headers, `zonus_ui::Dock::floating`): they move the window through
    /// `EventCtx::move_window`, and its edges still resize it.
    pub decorations: bool,
    /// Whether its edges resize it, a frameless window's included (`Shell::set_resizable`): off
    /// for a window fitted to a plug-in's editor of a fixed size.
    pub resizable: bool,
    /// The smallest inner size its edges leave it, in logical pixels (a floating dock's chrome,
    /// `zonus_ui::Ui::dock_min_size`); None leaves it to the platform. `Shell::set_min_window_size`
    /// changes it later.
    pub min_size: Option<Size>,
}

/// Where a window is (`Shell::window_frame`, `Shell::place_window`): what an app keeps to open
/// its window where it was left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowFrame {
    /// The content's top left and size, in logical screen pixels.
    pub content: zonus_ui::Rect,
    /// Maximized or full screen; `content` is then what it covers.
    pub maximized: bool,
}

impl WindowSpec {
    pub fn new(title: impl Into<String>, size: Size) -> Self {
        Self {
            title: title.into(),
            size,
            position: None,
            always_on_top: false,
            decorations: true,
            resizable: true,
            min_size: None,
        }
    }

    /// With the platform's frame and title bar (the default), or without.
    pub fn decorations(mut self, on: bool) -> Self {
        self.decorations = on;
        self
    }

    /// Opens the window with its frame's top left at `position`, in logical screen pixels.
    pub fn at(mut self, position: Point) -> Self {
        self.position = Some(position);
        self
    }

    pub fn resizable(mut self, on: bool) -> Self {
        self.resizable = on;
        self
    }

    pub fn always_on_top(mut self, on: bool) -> Self {
        self.always_on_top = on;
        self
    }

    pub fn min_size(mut self, size: Size) -> Self {
        self.min_size = Some(size);
        self
    }

    /// winit's attributes for the window, hidden: it is shown after its first frame.
    pub(crate) fn attributes(self) -> winit::window::WindowAttributes {
        let mut attrs = winit::window::WindowAttributes::default()
            .with_title(self.title)
            .with_surface_size(winit::dpi::LogicalSize::new(self.size.w, self.size.h))
            .with_window_level(level(self.always_on_top))
            .with_decorations(self.decorations)
            .with_resizable(self.resizable)
            // A frameless window's corners are rounded by the platform: what is outside them is
            // the desktop (`platform::frameless_chrome`).
            .with_transparent(!self.decorations)
            .with_visible(false);
        if let Some(p) = self.position {
            attrs = attrs.with_position(winit::dpi::LogicalPosition::new(p.x, p.y));
        }
        if let Some(m) = self.min_size {
            attrs = attrs.with_min_surface_size(winit::dpi::LogicalSize::new(m.w, m.h));
        }
        attrs
    }
}

pub(crate) fn level(always_on_top: bool) -> winit::window::WindowLevel {
    if always_on_top {
        winit::window::WindowLevel::AlwaysOnTop
    } else {
        winit::window::WindowLevel::Normal
    }
}

/// Where a window's frame is, for an app that measures its frames (`App::frame`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameEvent {
    /// The drawable is in hand and the frame's work begins: waiting for vsync is over.
    Began,
    /// The frame's commands are submitted to the GPU.
    Ended,
    /// The frame is handed to the window to show.
    Presented,
}

/// The application on top of the toolkit.
#[allow(unused_variables)]
pub trait App: 'static {
    /// The event loop is running: open the windows.
    fn start(&mut self, shell: &mut Shell);

    /// Widgets reported actions; change the model, then the widgets through `shell.ui`.
    fn actions(&mut self, shell: &mut Shell, actions: Vec<Action>) {}

    /// A key no widget took (none had the focus, or the focused one passed it on): the app's
    /// shortcuts. Return whether the app used it.
    fn key(&mut self, shell: &mut Shell, window: WindowKey, event: &zonus_ui::KeyEvent) -> bool {
        false
    }

    /// A native child view was placed (`Shell::attach_native`): the app resizes it here when the
    /// place's size changed (a `baseview` window, through its own `resize`), as the adapter only
    /// moves and clips it.
    fn native_placed(&mut self, shell: &mut Shell, place: &NativePlace) {}

    /// The OS's appearance changed (or became known, after `start`): an app that follows it
    /// switches between its dark and its light theme here. `Shell::appearance` has it too.
    fn appearance_changed(&mut self, shell: &mut Shell, appearance: Appearance) {}

    /// Every time the loop is about to sleep, before it decides which windows need a frame: an app
    /// with a clock of its own (a scenario, an animation outside the toolkit) advances it here and
    /// marks what changed (`Ui::invalidate_surface`, widgets). Returns when it wants to be woken
    /// next, if at all; the adapter wakes at the earlier of that and the next timer.
    fn idle(&mut self, shell: &mut Shell) -> Option<Instant> {
        None
    }

    /// A window's frame began, ended or was presented (`FrameEvent`), as it happens: what a frame
    /// recorder measures the frame's work between.
    fn frame(&mut self, window: WindowKey, event: FrameEvent) {}

    /// The user asked to close a window. The default closes it; the app exits with its last one.
    fn close_requested(&mut self, shell: &mut Shell, window: WindowKey) {
        shell.close_window(window);
    }

    /// The user asked to quit the app: the system menu bar's Quit item, or its key equivalent
    /// (macOS, where the menu bar carries it; `platform/quit_menu.rs` points it here). The default
    /// ends the app; an app with unsaved changes asks first and then exits (`Shell::exit`), as it
    /// does when its own menu quits or its last window closes.
    fn quit_requested(&mut self, shell: &mut Shell) {
        shell.exit();
    }
}

/// Frames a window queues to the display at most, unless the app says otherwise
/// (`Shell::set_frame_latency`). One: what follows the pointer (a drag, a rubber band, the
/// arrangement's mouse line, the screen overlay's cable) is drawn in the next vsync, not one later.
/// Lane A's user saw the mouse line trail the pointer with two, and saw it keep up with one. The
/// step 15 bench, three valid runs each (2026-10-23): the UI's CPU per frame unchanged (worst
/// while playing 1.45–1.55 ms with one, 1.33–1.59 with two), missed frames 1–2 a run with one
/// against 0–1 with two, inside the spike's 0–2 for `cand-own`.
pub const DEFAULT_FRAME_LATENCY: u32 = 1;

/// `frames`, at least one: a swapchain needs a frame to draw into.
fn frame_latency(frames: u32) -> u32 {
    frames.max(1)
}

/// Wakes the loop from any thread, so that `App::idle` runs soon after (lane I's control surface:
/// the MIDI thread queues a fader's move and wakes the loop, which answers at once, as C++'s
/// `AsyncUpdater` did, with no timer polling). Wakes that come together run `idle` once.
#[derive(Clone)]
pub struct LoopWaker(winit::event_loop::EventLoopProxy);

impl LoopWaker {
    pub fn wake(&self) {
        self.0.wake_up();
    }
}

impl std::fmt::Debug for LoopWaker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LoopWaker")
    }
}

/// The app's handle on the toolkit during a callback.
pub struct Shell<'a> {
    pub ui: &'a mut Ui,
    pub now: Instant,
    pub(crate) rt: &'a mut runner::Runtime,
    pub(crate) el: &'a dyn winit::event_loop::ActiveEventLoop,
}

impl Shell<'_> {
    /// Opens a window showing `root`. Fails only if the GPU or the window cannot be created.
    pub fn open_window(
        &mut self,
        spec: WindowSpec,
        root: impl Widget,
    ) -> Result<WindowKey, String> {
        self.rt.open_window(self.el, self.ui, spec, root)
    }

    pub fn close_window(&mut self, window: WindowKey) {
        self.rt.close_window(self.el, self.ui, window);
    }

    pub fn exit(&mut self) {
        self.el.exit();
    }

    /// Shows the native view `view` (a plug-in's or a device's editor) at `host`, a
    /// `zonus_ui::NativeHost`, and keeps it there: moved, clipped to what can be seen, hidden, and
    /// carried into another window with its host. macOS only until P7.
    pub fn attach_native(
        &mut self,
        host: WidgetId,
        view: raw_window_handle::RawWindowHandle,
    ) -> Result<(), String> {
        self.rt.attach_native(self.ui, host, view)
    }

    /// An empty native view of the toolkit's own at `host`, a `zonus_ui::NativeHost`, for a
    /// plug-in's editor to open into (a CLAP, VST3 or AU editor is given a parent view): placed,
    /// clipped, hidden and carried into another window as an attached view is, and sized to the
    /// host at every place (`App::native_placed` reports it, for the editor's own size). The
    /// toolkit owns it until `detach_native`; close the editor before that, it lives inside.
    /// macOS only until P7.
    pub fn create_native_container(
        &mut self,
        host: WidgetId,
    ) -> Result<raw_window_handle::RawWindowHandle, String> {
        self.rt.create_native_container(self.ui, host)
    }

    /// Gives the native view back; the app closes it. A container (`create_native_container`)
    /// goes with it.
    pub fn detach_native(&mut self, host: WidgetId) {
        self.rt.detach_native(host);
    }

    /// The winit window of `key`, for parenting a native view to it (`baseview`'s `with_parent`).
    pub fn winit_window(&self, key: WindowKey) -> Option<&dyn winit::window::Window> {
        self.rt.winit_window(key)
    }

    /// The OS's appearance, once known: at `start` on macOS and Windows, a moment later on Linux
    /// (where it comes from the settings portal), never where nothing reports one.
    pub fn appearance(&self) -> Option<Appearance> {
        self.rt.appearance
    }

    /// Registers the painter of a GPU surface (`zonus_ui::SurfaceView`), replacing the one it had.
    /// It draws in every window that shows the surface; `Ui::invalidate_surface` asks for frames.
    pub fn set_surface(
        &mut self,
        surface: zonus_ui::SurfaceId,
        painter: Box<dyn zonus_ui_wgpu::SurfacePainter>,
    ) {
        self.rt.surfaces.insert(surface, painter);
    }

    /// Takes a surface's painter back.
    pub fn remove_surface(
        &mut self,
        surface: zonus_ui::SurfaceId,
    ) -> Option<Box<dyn zonus_ui_wgpu::SurfacePainter>> {
        self.rt.surfaces.remove(&surface)
    }

    /// The format the windows draw in, which a surface's pipelines target.
    pub fn surface_format(&self) -> wgpu::TextureFormat {
        self.rt.format
    }

    /// The GPU the toolkit draws with, to share with a native view's own renderer.
    pub fn gpu(&self) -> Option<&zonus_ui_wgpu::Gpu> {
        self.rt.gpu()
    }

    /// Asks for a file to open, in a dialog modal to `window`; `None` if the user cancelled.
    /// Blocks until the user answers, as every dialog here does.
    pub fn pick_file(&mut self, window: WindowKey, dialog: &FileDialog) -> Option<PathBuf> {
        self.dialog(window, dialog).pick_file()
    }

    /// Asks for one or more files to open; empty if the user cancelled.
    pub fn pick_files(&mut self, window: WindowKey, dialog: &FileDialog) -> Vec<PathBuf> {
        self.dialog(window, dialog).pick_files().unwrap_or_default()
    }

    /// Asks for a folder.
    pub fn pick_folder(&mut self, window: WindowKey, dialog: &FileDialog) -> Option<PathBuf> {
        self.dialog(window, dialog).pick_folder()
    }

    /// Asks for a file or a folder in one chooser, the filters applying to the files: lane A's
    /// Open takes a `.zproj` folder bundle or a `.zonus` file. Only macOS offers both at once
    /// (`NSOpenPanel` choosing files and directories); Windows' Common Item Dialog and the XDG
    /// portal take files or folders, never both, so elsewhere this asks for a file.
    pub fn pick_file_or_folder(
        &mut self,
        window: WindowKey,
        dialog: &FileDialog,
    ) -> Option<PathBuf> {
        crate::platform::pick_file_or_folder(self.dialog(window, dialog))
    }

    /// Asks where to save, proposing `dialog.file_name`. The platform asks before replacing a
    /// file that exists.
    pub fn save_file(&mut self, window: WindowKey, dialog: &FileDialog) -> Option<PathBuf> {
        self.dialog(window, dialog).save_file()
    }

    /// Shows `alert` modal to `window` and returns the index of the button the user pressed, or
    /// None when it was dismissed.
    pub fn alert(&mut self, window: WindowKey, alert: &Alert) -> Option<usize> {
        let result = alert.to_rfd(self.rt.winit_window(window)).show();
        alert.answer(&result)
    }

    /// Keeps `window` above the app's other windows while the app is active, or lets it go
    /// behind them again.
    pub fn set_always_on_top(&mut self, window: WindowKey, on: bool) {
        self.rt.set_pinned(window, on);
    }

    /// The monitors: each one's screen and work area (less the menu bar and the Dock, or the
    /// taskbar; on Windows and Linux the whole screen until P7) in logical screen pixels, the
    /// space of `WindowSpec::at`, read now. `zonus_ui::monitor_at` and `monitor_for` choose one,
    /// `Rect::kept_inside` keeps a window's place on it.
    pub fn monitors(&self) -> Vec<zonus_ui::Monitor> {
        crate::platform::monitors(self.el)
    }

    /// The work area of the monitor holding `p` (or nearest it), to keep a new window on.
    pub fn work_area_at(&self, p: Point) -> Option<zonus_ui::Rect> {
        zonus_ui::monitor_at(&self.monitors(), p).map(|m| m.work_area)
    }

    /// The monitor `window` covers most.
    pub fn monitor_of(&self, window: WindowKey) -> Option<zonus_ui::Monitor> {
        let w = self.rt.winit_window(window)?;
        let scale = w.scale_factor();
        let at = w.outer_position().ok()?.to_logical::<f32>(scale);
        let size = w.outer_size().to_logical::<f32>(scale);
        let r = zonus_ui::Rect::new(at.x, at.y, size.width, size.height);
        zonus_ui::monitor_for(&self.monitors(), r).copied()
    }

    /// Where `window` is: its content in logical screen pixels (the frame's title bar left out,
    /// as `WindowSpec::size` measures it), and whether it is maximized or full screen. None while
    /// the platform cannot say where a window is (Wayland).
    pub fn window_frame(&self, window: WindowKey) -> Option<WindowFrame> {
        let w = self.rt.winit_window(window)?;
        let scale = w.scale_factor();
        let outer = w.outer_position().ok()?;
        let inset = w.surface_position();
        let at = winit::dpi::PhysicalPosition::new(outer.x + inset.x, outer.y + inset.y)
            .to_logical::<f32>(scale);
        let size = w.surface_size().to_logical::<f32>(scale);
        Some(WindowFrame {
            content: zonus_ui::Rect::new(at.x, at.y, size.width, size.height),
            maximized: w.is_maximized() || w.fullscreen().is_some(),
        })
    }

    /// `window` put where `frame` says: its content at that rectangle -- the size as
    /// `set_window_size` sets it, so the widgets follow -- and maximized when it was. A place the
    /// platform will not take (Wayland) is left to it.
    pub fn place_window(&mut self, window: WindowKey, frame: &WindowFrame) {
        let size = Size::new(frame.content.w, frame.content.h);
        self.set_window_size(window, size);
        let Some(w) = self.rt.winit_window(window) else {
            return;
        };
        let inset = w.surface_position().to_logical::<f32>(w.scale_factor());
        let at =
            winit::dpi::LogicalPosition::new(frame.content.x - inset.x, frame.content.y - inset.y);
        w.set_outer_position(at.into());
        if frame.maximized {
            w.set_maximized(true);
        }
    }

    /// Sets `window`'s inner size, in logical pixels as `WindowSpec::size`: the widgets see it as
    /// a resize by the user (a device window fitted to its plug-in's editor).
    pub fn set_window_size(&mut self, window: WindowKey, size: Size) {
        self.rt.set_window_size(self.ui, window, size);
    }

    /// Whether `window`'s edges resize it, a frameless window's included.
    pub fn set_resizable(&mut self, window: WindowKey, on: bool) {
        self.rt.set_resizable(window, on);
    }

    /// The smallest inner size `window`'s edges leave it, in logical pixels as
    /// `WindowSpec::min_size`; None takes the limit away. On macOS a window smaller than it grows
    /// to it.
    pub fn set_min_window_size(&mut self, window: WindowKey, size: Option<Size>) {
        if let Some(w) = self.rt.winit_window(window) {
            w.set_min_surface_size(size.map(|s| winit::dpi::LogicalSize::new(s.w, s.h).into()));
        }
    }

    /// Brings `window` to the front and gives it the keyboard, out of the Dock or taskbar if it
    /// was minimised: an already open window asked for again (C++ `toFront(true)`, lane G's
    /// device window when Edit is chosen for a device whose window is open).
    pub fn raise_window(&mut self, window: WindowKey) {
        if let Some(w) = self.rt.winit_window(window)
            && !crate::platform::raise(w)
        {
            if w.is_minimized() == Some(true) {
                w.set_minimized(false);
            }
            w.focus_window();
        }
    }

    /// The title of `window` (its title bar, the window menu, the task switcher).
    pub fn set_title(&mut self, window: WindowKey, title: &str) {
        if let Some(w) = self.rt.winit_window(window) {
            w.set_title(title);
        }
    }

    /// A waker for the app's own threads: `wake` makes the loop run `App::idle` soon after.
    pub fn waker(&self) -> LoopWaker {
        self.rt.waker()
    }

    /// Shows `path` in the platform's file manager: a folder opened, a file's folder opened with
    /// the file selected (Finder; Explorer; on Linux the freedesktop `FileManager1` service, else
    /// `xdg-open` on the folder). An error when the path does not exist or nothing could show it.
    pub fn reveal(&self, path: &Path) -> Result<(), String> {
        crate::platform::show_in_file_manager(&crate::reveal::target(path)?)
    }

    /// How many frames each window may queue to the display (`DEFAULT_FRAME_LATENCY` until set):
    /// one draws what follows the pointer a vsync sooner; two absorbs a frame whose work runs past
    /// a vsync, at a frame more of lag. Every window, open and later.
    pub fn set_frame_latency(&mut self, frames: u32) {
        self.rt.set_frame_latency(frame_latency(frames));
    }

    /// The app's icon, `icon` a square drawing to its edges, which the toolkit fits to each
    /// platform's convention: in the Dock and the app switcher on macOS (on Apple's grid, while the
    /// app runs; a bundle's own icon shows before it starts), on every window's title bar and the
    /// taskbar on Windows, and every window's on X11 and Wayland. Windows opened later get it too.
    pub fn set_app_icon(&mut self, icon: &zonus_ui::Vector) {
        let icons = crate::platform::app_icon(icon);
        for w in self.rt.windows() {
            crate::platform::set_window_icons(&**w, &icons);
        }
        self.rt.icons = Some(icons);
    }

    fn dialog(&self, window: WindowKey, dialog: &FileDialog) -> rfd::FileDialog {
        dialogs::to_rfd(dialog, self.rt.winit_window(window))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_waker_goes_to_any_thread() {
        fn sendable<T: Clone + Send + Sync + 'static>() {}
        sendable::<super::LoopWaker>();
    }

    #[test]
    fn one_frame_in_flight_by_default_and_never_none() {
        assert_eq!(
            super::DEFAULT_FRAME_LATENCY,
            1,
            "the pointer's line kept up (lane A, 2026-10-23)"
        );
        assert_eq!(
            super::frame_latency(0),
            1,
            "a swapchain needs a frame to draw into"
        );
        assert_eq!(super::frame_latency(2), 2);
    }

    use winit::dpi::{LogicalPosition, Position};
    use winit::window::WindowLevel;
    use zonus_ui::{Point, Size};

    use super::WindowSpec;

    #[test]
    fn a_window_opens_where_the_spec_says_above_the_others_when_asked() {
        let spec = WindowSpec::new("FX", Size::new(400.0, 300.0))
            .at(Point::new(120.0, 80.5))
            .always_on_top(true);
        let attrs = spec.attributes();
        assert_eq!(
            attrs.position,
            Some(Position::Logical(LogicalPosition::new(120.0, 80.5))),
            "the position in logical screen pixels"
        );
        assert_eq!(attrs.window_level, WindowLevel::AlwaysOnTop);
        assert!(!attrs.visible, "shown after its first frame");
    }

    #[test]
    fn by_default_the_platform_places_the_window_at_the_normal_level() {
        let attrs = WindowSpec::new("Main", Size::new(800.0, 600.0)).attributes();
        assert_eq!(attrs.position, None);
        assert_eq!(attrs.window_level, WindowLevel::Normal);
        assert_eq!(attrs.title, "Main");
        assert!(attrs.decorations, "framed");
    }

    #[test]
    fn a_window_whose_editor_has_a_fixed_size_does_not_resize() {
        // Lane G: a device window fits a CLAP or VST3 editor that cannot change its size.
        let fixed = WindowSpec::new("EQ", Size::new(580.0, 330.0))
            .decorations(false)
            .resizable(false)
            .attributes();
        assert!(!fixed.resizable);
        assert!(
            WindowSpec::new("EQ", Size::new(1.0, 1.0))
                .attributes()
                .resizable
        );
    }

    #[test]
    fn a_frameless_window_still_resizes() {
        let attrs = WindowSpec::new("FX", Size::new(400.0, 300.0))
            .decorations(false)
            .attributes();
        assert!(!attrs.decorations);
        assert!(attrs.resizable, "its edges resize it");
    }
}
