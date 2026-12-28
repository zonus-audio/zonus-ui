//! While a dialog is open, the app's other windows are dimmed and take no clicks, plug-in editors
//! in them included (`macos.rs` does it with a view in each window): a layered window of ours over
//! each one's content, owned by it, so it stays right above it, moves behind other apps with it and
//! is minimized and closed with it. The dialog's own window draws its dimming itself.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use winit::window::{Window, WindowId};
use zonus_ui::{Ui, WidgetId};

use super::DialogPlace;
use super::windows::{hwnd, make_scrim, move_scrim, raise_popup, remove_scrim, surface_origin};
use crate::runner::Win;

type Wins = HashMap<WindowId, Win>;

#[derive(Default)]
pub(crate) struct Modal {
    dialog: Option<WidgetId>,
    scrims: HashMap<WindowId, Scrim>,
    /// The dialog's window, last raised above the scrims.
    raised: Option<WindowId>,
}

struct Scrim {
    hwnd: isize,
    place: [i32; 4],
}

impl Drop for Scrim {
    fn drop(&mut self) {
        remove_scrim(self.hwnd);
    }
}

/// The window's content on the screen, in physical pixels.
fn content(window: &dyn Window) -> Option<[i32; 4]> {
    let (x, y) = surface_origin(window)?;
    let size = window.surface_size();
    Some([x, y, size.width as i32, size.height as i32])
}

impl Modal {
    /// Where a menu would be: a window as big as the dialog's need not be transparent here.
    pub(crate) fn place(&self, _wins: &Wins) -> DialogPlace {
        DialogPlace::AsMenus
    }

    /// Every change here comes with an event.
    pub(crate) fn look_again(&self) -> Option<Duration> {
        None
    }

    pub(crate) fn sync(&mut self, ui: &mut Ui, wins: &Wins) {
        let Some((owner, id)) = ui.active_dialog() else {
            *self = Self::default();
            return;
        };
        let Some(win) = wins.values().find(|w| w.key == owner) else {
            return;
        };
        // The keyboard to the dialog, from a plug-in's editor too.
        if self.dialog.replace(id) != Some(id)
            && wins.values().any(|w| w.window.has_focus())
            && !win.window.has_focus()
        {
            win.window.focus_window();
        }
        let tint = ui
            .theme()
            .colour(zonus_ui::tokens::DIALOG_SCRIM, Default::default());
        let mut live = HashSet::new();
        let mut added = false;
        for (&key, w) in wins {
            let shown = w.shown && !w.overlay && !w.hidden && w.key != owner;
            let Some((over, place)) = hwnd(&*w.window)
                .zip(content(&*w.window))
                .filter(|_| shown && w.window.is_minimized() != Some(true))
            else {
                continue;
            };
            live.insert(key);
            if let Some(s) = self.scrims.get_mut(&key) {
                if s.place != place {
                    s.place = place;
                    move_scrim(s.hwnd, place);
                }
            } else if let Some(hwnd) =
                make_scrim(over, place, [tint.r(), tint.g(), tint.b()], tint.alpha())
            {
                self.scrims.insert(key, Scrim { hwnd, place });
                added = true;
            }
        }
        self.scrims.retain(|key, _| live.contains(key));
        let popup = win.popups.as_ref().map(|p| &p.window);
        if let Some(p) = popup.filter(|p| added || self.raised != Some(p.id())) {
            raise_popup(&**p);
        }
        self.raised = popup.map(|p| p.id());
    }
}
