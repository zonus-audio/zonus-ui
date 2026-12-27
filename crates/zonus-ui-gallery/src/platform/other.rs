//! Elsewhere the toolkit does not place native views yet (P7): no editor stand-in.

use zonus_ui::{Size, WidgetId};
use zonus_ui_winit::Shell;

pub struct Editor;

impl Editor {
    pub fn open(_shell: &mut Shell, _host: WidgetId, _size: Size) -> Result<Self, String> {
        Err("native child views are macOS only until P7".into())
    }

    pub fn close(self) {}

    pub fn resize(&mut self, _size: Size) {}
}
