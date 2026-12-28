//! While a dialog is open, the app's windows are dimmed and take no clicks, plug-in editors in
//! them included (`macos.rs` does it with a view in each window). X11 blends top-level windows
//! only, so one more of ours, which no window manager stacks, lies over them all under the
//! dialog's own window: transparent but for the tint over each window's content, and to the pointer
//! as well. One and not one per window, or where two windows overlap it would be twice as dark.
//!
//! Such a window is above the other apps' too. Once another app is active it goes, and the dialog
//! is drawn in its window until the app is back.

use std::collections::HashMap;
use std::time::Duration;

use winit::window::WindowId;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::{
    ChangeWindowAttributesAux, ClipOrdering, ColormapAlloc, ConfigureWindowAux, ConnectionExt as _,
    CreateGCAux, CreateWindowAux, EventMask, MapState, Rectangle, StackMode, VisualClass,
    WindowClass,
};
use zonus_ui::{Ui, WidgetId};

use super::DialogPlace;
use super::x11::{Conn, atom, composited, conn, surface_origin, window_xid};
use crate::runner::Win;

type Wins = HashMap<WindowId, Win>;

#[derive(Default)]
pub(crate) struct Modal {
    dialog: Option<WidgetId>,
    scrim: Option<Scrim>,
}

/// The window over the app's.
struct Scrim {
    id: u32,
    /// The windows' contents on the screen, and the tint over them.
    over: Vec<Rectangle>,
    tint: u32,
    /// The dialog's window, above it.
    dialog: u32,
}

impl Drop for Scrim {
    fn drop(&mut self) {
        if let Some(x) = conn() {
            let _ = x.c.destroy_window(self.id);
            let _ = x.c.flush();
        }
    }
}

impl Modal {
    /// A dialog is on a window of its own while the app is the active one.
    pub(crate) fn place(&self, wins: &Wins) -> DialogPlace {
        match conn() {
            Some(x) if wins.values().any(|w| window_xid(&*w.window).is_some()) => {
                if app_active(x, wins) {
                    DialogPlace::Own
                } else {
                    DialogPlace::Inside
                }
            }
            _ => DialogPlace::Inside,
        }
    }

    /// No event of ours says that the window manager moved a window or made another app active.
    pub(crate) fn look_again(&self) -> Option<Duration> {
        self.dialog.map(|_| Duration::from_millis(200))
    }

    pub(crate) fn sync(&mut self, ui: &mut Ui, wins: &Wins) {
        let (Some(x), Some((owner, id))) = (conn(), ui.active_dialog()) else {
            *self = Self::default();
            return;
        };
        let Some(win) = wins.values().find(|w| w.key == owner) else {
            return;
        };
        let new = self.dialog.replace(id) != Some(id);
        // The keyboard to the dialog, from a plug-in's editor too; a click beside it brings it back.
        if (new || clicked(x)) && app_active(x, wins) {
            win.window.focus_window();
        }
        let dialog = (win.popups.as_ref()).and_then(|p| window_xid(&*p.window));
        let Some(dialog) = dialog.filter(|_| composited(x)) else {
            self.scrim = None;
            ui.set_native_scrim(id, false);
            return;
        };
        let c = ui
            .theme()
            .colour(zonus_ui::tokens::DIALOG_SCRIM, Default::default());
        let tint = premultiplied(c.r(), c.g(), c.b(), c.alpha());
        let mut over: Vec<Rectangle> = (wins.values())
            .filter(|w| !w.overlay && !w.hidden)
            .filter_map(|w| on_screen(x, w))
            .collect();
        over.sort_by_key(sides);
        let stale = !(self.scrim.as_ref()).is_some_and(|s| {
            s.over.iter().map(sides).eq(over.iter().map(sides))
                && s.tint == tint
                && s.dialog == dialog
        });
        if stale {
            let old = self.scrim.take();
            self.scrim = Scrim::show(x, over, tint, dialog);
            // The old one until the new one is up: no undimmed frame between them.
            drop(old);
        }
        ui.set_native_scrim(id, self.scrim.is_some());
    }
}

/// `r`, `g`, `b` at alpha `a`, as a pixel of a window with an alpha channel.
fn premultiplied(r: u8, g: u8, b: u8, a: u8) -> u32 {
    let by = |v: u8| (u32::from(v) * u32::from(a) + 127) / 255;
    u32::from(a) << 24 | by(r) << 16 | by(g) << 8 | by(b)
}

/// Whether the window manager has one of the app's windows as the active one; without one that
/// says, it has.
fn app_active(x: &Conn, wins: &Wins) -> bool {
    let active = || {
        let property = atom(x, "_NET_ACTIVE_WINDOW")?;
        let kind = x11rb::protocol::xproto::AtomEnum::WINDOW;
        let asked = x.c.get_property(false, x.root, property, kind, 0, 1).ok()?;
        asked.reply().ok()?.value32()?.next().filter(|&w| w != 0)
    };
    active().is_none_or(|a| wins.values().any(|w| window_xid(&*w.window) == Some(a)))
}

fn sides(r: &Rectangle) -> (i16, i16, u16, u16) {
    (r.x, r.y, r.width, r.height)
}

/// Whether a scrim was clicked since the last look.
fn clicked(x: &Conn) -> bool {
    let mut clicked = false;
    while let Ok(Some(event)) = x.c.poll_for_event() {
        clicked |= matches!(event, Event::ButtonPress(_));
    }
    clicked
}

/// Where the window's content is on the screen, while it is on it.
fn on_screen(x: &Conn, win: &Win) -> Option<Rectangle> {
    let id = window_xid(&*win.window)?;
    let shown = x.c.get_window_attributes(id).ok()?.reply().ok()?;
    if shown.map_state != MapState::VIEWABLE || win.window.is_minimized() == Some(true) {
        return None;
    }
    let (left, top) = surface_origin(&*win.window)?;
    let size = x.c.get_geometry(id).ok()?.reply().ok()?;
    Some(Rectangle {
        x: left as i16,
        y: top as i16,
        width: size.width,
        height: size.height,
    })
}

impl Scrim {
    fn show(x: &Conn, over: Vec<Rectangle>, tint: u32, dialog: u32) -> Option<Self> {
        let edge = |v: i16, len: u16| i32::from(v) + i32::from(len);
        let left = i32::from(over.iter().map(|r| r.x).min()?);
        let top = i32::from(over.iter().map(|r| r.y).min()?);
        let right = over.iter().map(|r| edge(r.x, r.width)).max()?;
        let bottom = over.iter().map(|r| edge(r.y, r.height)).max()?;
        let (w, h) = ((right - left) as u16, (bottom - top) as u16);
        let c = &x.c;
        let visual = c.setup().roots[x.screen]
            .allowed_depths
            .iter()
            .filter(|d| d.depth == 32)
            .flat_map(|d| &d.visuals)
            .find(|v| v.class == VisualClass::TRUE_COLOR)?
            .visual_id;
        let colormap = c.generate_id().ok()?;
        c.create_colormap(ColormapAlloc::NONE, colormap, x.root, visual)
            .ok()?;
        let id = c.generate_id().ok()?;
        let attributes = CreateWindowAux::new()
            .colormap(colormap)
            .border_pixel(0)
            .background_pixel(0)
            .override_redirect(1)
            // The clicks stop here (`clicked`).
            .event_mask(EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE);
        let (at, class) = ((left as i16, top as i16), WindowClass::INPUT_OUTPUT);
        c.create_window(
            32,
            id,
            x.root,
            at.0,
            at.1,
            w,
            h,
            0,
            class,
            visual,
            &attributes,
        )
        .ok()?
        .check()
        .ok()?;
        let scrim = Self {
            id,
            over,
            tint,
            dialog,
        };
        let _ = c.free_colormap(colormap);
        scrim.paint(x, (left, top), (w, h)).ok()?;
        // The dialog's window back above it, whether it is on the screen yet or not.
        let raise = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
        c.map_window(id).ok()?;
        c.configure_window(dialog, &raise).ok()?.check().ok()?;
        Some(scrim)
    }

    /// The tint over each window as the scrim's background, which the server repaints itself, and
    /// the pointer only there.
    fn paint(
        &self,
        x: &Conn,
        (left, top): (i32, i32),
        (w, h): (u16, u16),
    ) -> Result<(), Box<dyn std::error::Error>> {
        let c = &x.c;
        let parts: Vec<Rectangle> = (self.over.iter())
            .map(|r| Rectangle {
                x: (i32::from(r.x) - left) as i16,
                y: (i32::from(r.y) - top) as i16,
                ..*r
            })
            .collect();
        let (picture, gc) = (c.generate_id()?, c.generate_id()?);
        c.create_pixmap(32, picture, self.id, w, h)?;
        c.create_gc(gc, picture, &CreateGCAux::new().foreground(0))?;
        let all = Rectangle {
            x: 0,
            y: 0,
            width: w,
            height: h,
        };
        c.poly_fill_rectangle(picture, gc, &[all])?;
        c.change_gc(
            gc,
            &x11rb::protocol::xproto::ChangeGCAux::new().foreground(self.tint),
        )?;
        c.poly_fill_rectangle(picture, gc, &parts)?;
        let background = ChangeWindowAttributesAux::new().background_pixmap(picture);
        c.change_window_attributes(self.id, &background)?;
        c.free_gc(gc)?;
        c.free_pixmap(picture)?;
        let order = ClipOrdering::UNSORTED;
        c.shape_rectangles(SO::SET, SK::INPUT, order, self.id, 0, 0, &parts)?
            .check()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::premultiplied;

    #[test]
    fn the_tint_is_premultiplied() {
        assert_eq!(premultiplied(0, 0, 0, 0x80), 0x8000_0000);
        assert_eq!(premultiplied(255, 128, 0, 255), 0xffff_8000);
        assert_eq!(premultiplied(255, 0, 255, 0x40), 0x4040_0040);
    }
}
