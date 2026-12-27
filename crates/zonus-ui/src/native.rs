//! Native child views: where the app's foreign views go (a plug-in's or a device's editor, a
//! `baseview` window). The toolkit cannot draw them or route their input: the OS does, above the
//! toolkit's own drawing. What it can do is say where each one belongs, and the platform adapter
//! moves the native view there.
//!
//! - **A `NativeHost` marks the place.** It is an ordinary widget: laid out, docked, scrolled and
//!   moved between windows like any other, and it paints nothing.
//! - **The `Ui` reports changes, not states** (`Ui::take_native_changes`): after a frame, each host
//!   whose window, rectangle or visible part changed, and each host removed. An idle window reports
//!   nothing.
//! - **The visible part** is the host's rectangle cut by every ancestor's: a scroll view shows part
//!   of it, a dock tab behind another shows none (its shelf has no size). The adapter clips the
//!   native view to it, or hides it when it is empty.
//! - **Toolkit-drawn popups go under a native view.** The OS composites it above the window's own
//!   surface; nothing in the toolkit can change that. Menus are designed to open beside an editor.

use std::collections::HashMap;

use crate::geom::{Point, Rect, Size};
use crate::ui::{Ui, WindowKey};
use crate::widget::{Widget, WidgetId};

/// Where a native view goes: a widget that paints nothing and is not hit, for the native view
/// above it takes the input there.
#[derive(Debug, Default)]
pub struct NativeHost;

impl NativeHost {
    pub fn new() -> Self {
        Self
    }
}

impl Widget for NativeHost {
    fn hit_test(&self, _: Point, _: Size) -> bool {
        false
    }

    // A group, not a pane: AccessKit for macOS maps a pane to AXUnknown, a role VoiceOver does
    // not know (accesskit_macos 0.27).
    fn accessibility_role(&self) -> accesskit::Role {
        accesskit::Role::Group
    }
}

/// Where a host is, in its window's logical coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NativePlace {
    pub host: WidgetId,
    pub window: WindowKey,
    /// The whole place, as laid out.
    pub rect: Rect,
    /// The part of it that can be seen; empty when none.
    pub visible: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NativeChange {
    Placed(NativePlace),
    Removed(WidgetId),
}

#[derive(Default)]
pub(crate) struct NativeState {
    /// Every host and what was last reported for it.
    last: HashMap<WidgetId, Option<NativePlace>>,
    changes: Vec<NativeChange>,
}

impl Ui {
    /// What changed about the native hosts since the last call, in order.
    pub fn take_native_changes(&mut self) -> Vec<NativeChange> {
        std::mem::take(&mut self.native.changes)
    }

    /// Every host's place as last reported.
    pub fn native_places(&self) -> Vec<NativePlace> {
        self.native.last.values().flatten().copied().collect()
    }

    /// After a frame of `key`: the hosts in it whose place changed.
    pub(crate) fn collect_native(&mut self, key: WindowKey) {
        for &id in &self.tree.natives {
            self.native.last.entry(id).or_insert(None);
        }
        let mut hosts: Vec<WidgetId> = self.native.last.keys().copied().collect();
        hosts.sort();
        for id in hosts {
            let Some(n) = self.tree.get(id) else { continue };
            if n.window != key {
                continue;
            }
            let visible = if n.clip.is_empty() {
                Rect::ZERO
            } else {
                n.clip
            };
            // The platform places the view in its own logical pixels.
            let place = NativePlace {
                host: id,
                window: key,
                rect: crate::ui_scale::scaled(n.rect, self.ui_scale),
                visible: crate::ui_scale::scaled(visible, self.ui_scale),
            };
            let last = self.native.last.get_mut(&id).expect("listed above");
            if *last != Some(place) {
                *last = Some(place);
                self.native.changes.push(NativeChange::Placed(place));
            }
        }
    }

    /// Hosts just removed.
    pub(crate) fn forget_native(&mut self, freed: &std::collections::HashSet<WidgetId>) {
        for &id in freed {
            if self.native.last.remove(&id).is_some() {
                self.native.changes.push(NativeChange::Removed(id));
            }
            self.tree.natives.remove(&id);
        }
    }
}
