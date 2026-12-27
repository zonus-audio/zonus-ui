//! Input as the toolkit sees it, independent of the windowing library.
//!
//! The app runs on winit and the device editors run in a `baseview` window, so the core cannot use
//! either library's event types. Each platform adapter translates into these.

use crate::geom::Point;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointerButton {
    Primary,
    Secondary,
    Middle,
    Back,
    Forward,
    Other(u16),
}

/// The buttons held down, as a bit set.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PointerButtons(u32);

impl PointerButtons {
    fn bit(b: PointerButton) -> u32 {
        match b {
            PointerButton::Primary => 1,
            PointerButton::Secondary => 1 << 1,
            PointerButton::Middle => 1 << 2,
            PointerButton::Back => 1 << 3,
            PointerButton::Forward => 1 << 4,
            PointerButton::Other(n) => 1 << (5 + u32::from(n.min(26))),
        }
    }

    pub fn contains(self, b: PointerButton) -> bool {
        self.0 & Self::bit(b) != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub(crate) fn insert(&mut self, b: PointerButton) {
        self.0 |= Self::bit(b);
    }

    pub(crate) fn remove(&mut self, b: PointerButton) {
        self.0 &= !Self::bit(b);
    }
}

/// Modifier keys. `command` is the platform's shortcut modifier: ⌘ on macOS, Ctrl elsewhere.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

impl Modifiers {
    pub fn command(self) -> bool {
        if crate::platform::COMMAND_IS_META {
            self.meta
        } else {
            self.ctrl
        }
    }
}

/// How far a wheel or trackpad scrolled.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScrollDelta {
    /// A mouse wheel, in notches.
    Lines(f32, f32),
    /// A trackpad or a high-resolution wheel, in logical pixels.
    Pixels(f32, f32),
}

/// Where a trackpad gesture is; `Momentum` is the OS continuing it after the fingers lifted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScrollPhase {
    #[default]
    None,
    Started,
    Moved,
    Ended,
    Momentum,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PointerKind {
    Down(PointerButton),
    Up(PointerButton),
    Move,
    Wheel {
        delta: ScrollDelta,
        phase: ScrollPhase,
    },
}

/// One pointer event. `pos` is in window coordinates; `EventCtx::local` converts it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointerEvent {
    pub kind: PointerKind,
    pub pos: Point,
    pub modifiers: Modifiers,
    /// The buttons held after this event.
    pub buttons: PointerButtons,
    /// 1 for a single click, 2 for a double click, and so on; set by the toolkit on `Down` and
    /// carried on the matching `Up`. Zero on moves and wheels.
    pub click_count: u8,
}

impl PointerEvent {
    /// An event as a platform adapter builds it; the toolkit fills in `buttons` and `click_count`.
    pub fn new(kind: PointerKind, pos: Point, modifiers: Modifiers) -> Self {
        Self {
            kind,
            pos,
            modifiers,
            buttons: PointerButtons::default(),
            click_count: 0,
        }
    }
}

/// The routing phase an event is delivered in: from the root down to the target's parent, the
/// target, then back up. A handler that calls `EventCtx::set_handled` stops the route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Capture,
    Target,
    Bubble,
}

/// The cursor shapes widgets may ask for; the platform adapters map them to native cursors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum CursorIcon {
    #[default]
    Default,
    Pointer,
    Text,
    Crosshair,
    Move,
    Grab,
    Grabbing,
    NotAllowed,
    /// A drop would copy.
    Copy,
    /// A drop would link.
    Alias,
    EwResize,
    NsResize,
    NeswResize,
    NwseResize,
    ColResize,
    RowResize,
    ZoomIn,
    ZoomOut,
    /// The point tool adding a point (lane A's ⇧ in a lane of points, C++ `EditToolCursors`): a
    /// white diamond with a black outline and a plus. Drawn by the toolkit (`CursorIcon::image`).
    AddPoint,
    /// The point tool removing a point: the diamond with a minus.
    RemovePoint,
}
