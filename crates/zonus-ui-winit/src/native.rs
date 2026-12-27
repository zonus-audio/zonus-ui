//! Native child views in the adapter: attaching the app's native view to a `NativeHost`, and
//! following what the `Ui` reports about the host after each frame (`Ui::take_native_changes`).

use winit::raw_window_handle::RawWindowHandle;
use winit::window::Window;
use zonus_ui::{NativeChange, NativePlace, Ui, WidgetId, WindowKey};

use crate::platform;
use crate::runner::Runtime;

impl Runtime {
    pub(crate) fn winit_window(&self, key: WindowKey) -> Option<&dyn Window> {
        self.window_arc(key).map(|w| &**w)
    }

    pub(crate) fn attach_native(
        &mut self,
        ui: &mut Ui,
        host: WidgetId,
        view: RawWindowHandle,
    ) -> Result<(), String> {
        let key = ui.window_of(host).ok_or("the host is not in a window")?;
        let window = self.winit_window(key).ok_or("no such window")?;
        let attached = platform::attach(window, view)?;
        if let Some(p) = ui.native_places().into_iter().find(|p| p.host == host) {
            platform::place(&attached, p.rect, p.visible);
        }
        if let Some((_, old)) = self.natives.insert(host, (key, attached)) {
            platform::detach(old);
        }
        Ok(())
    }

    pub(crate) fn create_native_container(
        &mut self,
        ui: &mut Ui,
        host: WidgetId,
    ) -> Result<RawWindowHandle, String> {
        let key = ui.window_of(host).ok_or("the host is not in a window")?;
        let window = self.winit_window(key).ok_or("no such window")?;
        let (attached, view) = platform::create_container(window)?;
        if let Some(p) = ui.native_places().into_iter().find(|p| p.host == host) {
            platform::place(&attached, p.rect, p.visible);
        }
        if let Some((_, old)) = self.natives.insert(host, (key, attached)) {
            platform::detach(old);
        }
        Ok(view)
    }

    pub(crate) fn detach_native(&mut self, host: WidgetId) {
        if let Some((_, a)) = self.natives.remove(&host) {
            platform::detach(a);
        }
    }

    /// Follows the hosts after a frame: moves, clips, hides, carries into another window. Returns
    /// the places of attached views, for `App::native_placed`.
    pub(crate) fn follow_natives(&mut self, ui: &mut Ui) -> Vec<NativePlace> {
        let mut placed = Vec::new();
        for change in ui.take_native_changes() {
            match change {
                NativeChange::Placed(p) => {
                    let Some(window) = self.window_arc(p.window).cloned() else {
                        continue;
                    };
                    let Some((key, a)) = self.natives.get_mut(&p.host) else {
                        continue;
                    };
                    if *key != p.window {
                        platform::move_to(a, &*window);
                        *key = p.window;
                    }
                    platform::place(a, p.rect, p.visible);
                    if self.trace {
                        eprintln!(
                            "zonus-ui native {:?}: place {:?}, visible {:?}, AppKit frame {:?}",
                            p.host,
                            p.rect,
                            p.visible,
                            platform::frame(a)
                        );
                    }
                    placed.push(p);
                }
                NativeChange::Removed(host) => self.detach_native(host),
            }
        }
        placed
    }
}
