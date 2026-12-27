//! The baseview window handler: the toolkit's `Ui` behind a child window.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use baseview::dpi::LogicalSize;
use baseview::{
    Event, EventStatus, HandlerError, MouseEvent, TimerHandle, WindowContext, WindowEvent,
    WindowHandler, WindowSettings, WindowSize,
};
use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, WindowHandle};
use zonus_ui::{Modifiers, Point, PointerEvent, PointerKind, ScrollPhase, Size, Ui, WindowKey};

use crate::gfx::Gfx;
use crate::input;
use crate::platform;

/// A line on stderr about the editor's life, when `ZONUS_TRACE_GUI` is set.
fn trace(what: &str) {
    if std::env::var_os("ZONUS_TRACE_GUI").is_some() {
        eprintln!("zonus-ui-baseview: {what}");
    }
}

/// The poll for what moves elsewhere (a host's automation), which has no way to wake the window.
const POLL: Duration = Duration::from_millis(33);

/// What an editor shows: it builds the window's widgets, and keeps them in step.
pub trait EditorApp: 'static {
    /// Adds the window to `ui`, `size` logical pixels at `scale` physical per logical.
    fn build(&mut self, ui: &mut Ui, size: Size, scale: f32) -> WindowKey;

    /// Before each frame: the actions the widgets took, and the values shown, brought up to date.
    fn update(&mut self, ui: &mut Ui, key: WindowKey);

    /// Every poll interval, off the frame: whether something moved that needs a frame.
    fn poll(&mut self) -> bool {
        false
    }

    /// The colour behind the widgets, 0xRRGGBB; by default the window's theme's.
    fn background(&self) -> Option<u32> {
        None
    }
}

/// A host's parent view, as the platform names it. The pointer is the host's: an `NSView` on macOS,
/// an `HWND` on Windows, an X11 window id on Linux.
pub struct Parent(pub(crate) RawWindowHandle);

impl HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // SAFETY: the constructors' contracts.
        Ok(unsafe { WindowHandle::borrow_raw(self.0) })
    }
}

struct Inner<A: EditorApp> {
    ui: Ui,
    key: WindowKey,
    app: A,
    gfx: Option<Gfx>,
    last_cursor: zonus_ui::CursorIcon,
}

struct Handler<A: EditorApp> {
    ctx: WindowContext,
    inner: RefCell<Inner<A>>,
    next_frame_at: Cell<Instant>,
    _timer: Option<TimerHandle>,
}

impl<A: EditorApp> Handler<A> {
    /// The editor's own window, for a dialog to attach to.
    fn window_raw(&self) -> Option<crate::dialogs::Handles> {
        let window = self.ctx.window_handle().ok()?.as_raw();
        let display = raw_window_handle::HasDisplayHandle::display_handle(&self.ctx)
            .ok()?
            .as_raw();
        Some((window, display))
    }

    fn scale(&self) -> f64 {
        self.ctx.scale_factor()
    }

    fn at(&self, p: baseview::dpi::PhysicalPosition<f64>) -> Point {
        let s = self.scale();
        Point::new((p.x / s) as f32, (p.y / s) as f32)
    }

    /// Where a press or a release happened, when the platform says (baseview's events do not);
    /// else the last move's place.
    fn button_at(&self) -> Option<Point> {
        platform::pointer_in_view(&self.ctx).map(|(x, y)| Point::new(x as f32, y as f32))
    }

    fn pointer(&self, kind: PointerKind, p: Option<Point>, mods: Modifiers) -> EventStatus {
        let mut inner = self.inner.borrow_mut();
        let inner = &mut *inner;
        let pos = p.unwrap_or_else(|| {
            inner
                .ui
                .pointer_position(inner.key)
                .unwrap_or(Point::new(0.0, 0.0))
        });
        let handled = inner.ui.pointer_event(
            inner.key,
            PointerEvent::new(kind, pos, mods),
            Instant::now(),
        );
        platform::request_redraw(&self.ctx);
        if handled {
            EventStatus::Captured
        } else {
            EventStatus::Ignored
        }
    }

    fn draw_frame(&self, resize_transaction: bool) -> Result<(), HandlerError> {
        let mut inner = self.inner.borrow_mut();
        let inner = &mut *inner;
        let size = self.ctx.size();
        if inner.gfx.is_none() {
            match Gfx::new(&self.ctx, (size.physical.width, size.physical.height)) {
                Ok(gfx) => inner.gfx = Some(gfx),
                Err(e) => {
                    eprintln!("zonus-ui-baseview: no drawing surface for the editor: {e:?}");
                    return Err(e);
                }
            }
            trace("first draw: surface made");
        }
        let now = Instant::now();
        inner.ui.fire_timers(now);
        let _calling = crate::dialogs::Calling::enter(self.window_raw());
        inner.app.update(&mut inner.ui, inner.key);
        inner.ui.layout(inner.key, now);
        let background = inner
            .app
            .background()
            .unwrap_or_else(|| inner.ui.window_theme(inner.key).window_background());
        inner.gfx.as_mut().expect("made above").draw(
            &mut inner.ui,
            inner.key,
            now,
            background,
            resize_transaction,
        );

        let cursor = inner.ui.cursor(inner.key);
        if cursor != inner.last_cursor {
            inner.last_cursor = cursor;
            self.ctx.set_mouse_cursor(input::cursor(cursor)).ok();
        }
        if inner.ui.needs_frame(inner.key) {
            platform::request_redraw(&self.ctx);
        } else if let Some(due) = inner.ui.next_deadline() {
            self.ctx
                .request_redraw_after(due.saturating_duration_since(now));
        }
        Ok(())
    }
}

impl<A: EditorApp> WindowHandler for Handler<A> {
    fn draw(&self) -> Result<(), HandlerError> {
        if platform::in_live_resize(&self.ctx) {
            // Only the resize callback presents during a drag. A display-link frame here could
            // occupy a drawable the resize step needs. Keep a redraw pending so the editor can
            // resume as soon as the drag ends, even if AppKit sends no final resize event.
            trace("draw: deferred until the next live resize step or the end of the drag");
            platform::request_redraw(&self.ctx);
            return Ok(());
        }
        if let Some(spacing) = platform::EDITOR_FRAME_SPACING {
            let now = Instant::now();
            let deadline = self.next_frame_at.get();
            if now < deadline {
                self.ctx.request_redraw_after(deadline - now);
                return Ok(());
            }
            self.next_frame_at.set(now + spacing);
        }
        self.draw_frame(false)
    }

    fn resized(&self, new_size: WindowSize) -> Result<(), HandlerError> {
        let surfaced = {
            let mut inner = self.inner.borrow_mut();
            let inner = &mut *inner;
            let logical = Size::new(
                new_size.logical.width as f32,
                new_size.logical.height as f32,
            );
            inner
                .ui
                .resize_window(inner.key, logical, new_size.scale_factor as f32);
            if let Some(gfx) = inner.gfx.as_mut() {
                gfx.resize((new_size.physical.width, new_size.physical.height));
            }
            inner.gfx.is_some()
        };
        let live = platform::in_live_resize(&self.ctx);
        trace(&format!(
            "resized: {}x{} logical ({}x{} physical, scale {}), drew now: {surfaced}, live: {live}",
            new_size.logical.width,
            new_size.logical.height,
            new_size.physical.width,
            new_size.physical.height,
            new_size.scale_factor,
        ));
        if surfaced {
            // The frame for the new size now, inside the step that resized us (lane G, zonus-ui
            // v0.46.0, which fixed the same for the host's own window): a host dragging an edge
            // resizes the editor from inside its live-resize step, and a frame left to the display
            // link then arrives after the step -- the content trailing the window by the tracking
            // loop's delay. With no surface yet there is nothing to draw into: the first `draw`
            // makes it and the frame follows from the request below.
            self.draw_frame(live)?;
        } else {
            platform::request_redraw(&self.ctx);
        }
        Ok(())
    }

    fn on_event(&self, event: Event) -> EventStatus {
        match event {
            Event::Mouse(m) => match m {
                MouseEvent::CursorMoved {
                    position,
                    modifiers,
                } => self.pointer(
                    PointerKind::Move,
                    Some(self.at(position)),
                    input::modifiers(modifiers),
                ),
                MouseEvent::ButtonPressed { button, modifiers } => self.pointer(
                    PointerKind::Down(input::button(button)),
                    self.button_at(),
                    input::modifiers(modifiers),
                ),
                MouseEvent::ButtonReleased { button, modifiers } => self.pointer(
                    PointerKind::Up(input::button(button)),
                    self.button_at(),
                    input::modifiers(modifiers),
                ),
                MouseEvent::WheelScrolled { delta, modifiers } => self.pointer(
                    PointerKind::Wheel {
                        delta: input::scroll(delta, self.scale()),
                        phase: ScrollPhase::None,
                    },
                    None,
                    input::modifiers(modifiers),
                ),
                MouseEvent::CursorLeft => {
                    let mut inner = self.inner.borrow_mut();
                    let inner = &mut *inner;
                    inner.ui.pointer_left(inner.key, Instant::now());
                    platform::request_redraw(&self.ctx);
                    EventStatus::Ignored
                }
                _ => EventStatus::Ignored,
            },
            Event::Keyboard(k) => {
                let mut inner = self.inner.borrow_mut();
                let inner = &mut *inner;
                let handled = inner
                    .ui
                    .key_event(inner.key, input::key(&k), Instant::now());
                platform::request_redraw(&self.ctx);
                if handled {
                    EventStatus::Captured
                } else {
                    EventStatus::Ignored
                }
            }
            Event::Window(
                WindowEvent::Focused | WindowEvent::Unfocused | WindowEvent::WillClose,
            )
            | _ => EventStatus::Ignored,
        }
    }

    fn on_timer(&self, _: &TimerHandle) {
        let _calling = crate::dialogs::Calling::enter(self.window_raw());
        let moved = self.inner.borrow_mut().app.poll();
        if moved {
            platform::request_redraw(&self.ctx);
        }
    }
}

/// An editor open in its host's parent view. Dropping it closes the window.
pub struct Editor {
    window: baseview::Window,
}

impl Editor {
    /// Opens a window of `size` logical pixels in `parent`, running the app `make` makes there.
    pub fn open<A: EditorApp>(
        parent: &Parent,
        size: Size,
        make: impl FnOnce() -> A + Send + 'static,
    ) -> Result<Editor, String> {
        let settings = WindowSettings::new()
            .with_title("Zonus device")
            .with_size(LogicalSize::new(
                f64::from(size.w.max(1.0)),
                f64::from(size.h.max(1.0)),
            ))
            .with_parent(parent);
        trace(&format!("open: {}x{} logical", size.w, size.h));
        let window = baseview::Window::create(settings, move |ctx: WindowContext| {
            let now = Instant::now();
            let mut ui = Ui::new(now);
            let mut app = make();
            let s = ctx.size();
            let logical = Size::new(s.logical.width as f32, s.logical.height as f32);
            let key = app.build(&mut ui, logical, s.scale_factor as f32);
            let timer = ctx.create_timer(POLL).ok();
            Ok(Handler {
                ctx,
                inner: RefCell::new(Inner {
                    ui,
                    key,
                    app,
                    gfx: None,
                    last_cursor: zonus_ui::CursorIcon::Default,
                }),
                next_frame_at: Cell::new(now),
                _timer: timer,
            })
        })
        .map_err(|e| format!("baseview: {e:?}"))?;
        window.show().map_err(|e| format!("baseview: {e:?}"))?;
        trace("open: window created and shown");
        Ok(Editor { window })
    }

    /// The host changed the editor's size.
    pub fn resize(&self, size: Size) {
        self.window
            .resize(LogicalSize::new(
                f64::from(size.w.max(1.0)),
                f64::from(size.h.max(1.0)),
            ))
            .ok();
    }

    pub fn show(&self) {
        self.window.show().ok();
    }

    pub fn hide(&self) {
        self.window.hide().ok();
    }
}
