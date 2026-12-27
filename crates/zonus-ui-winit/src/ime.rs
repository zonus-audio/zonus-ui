//! The input method told where text is being typed (winit 0.31's `request_ime_update`): enabled
//! when a text widget takes the keyboard, its caret area kept current, disabled when it lets go.
//! Only the caret area is offered -- no hint, no surrounding text -- as before.

use winit::dpi::{LogicalPosition, LogicalSize};
use winit::window::{ImeCapabilities, ImeEnableRequest, ImeRequest, ImeRequestData, Window};
use zonus_ui::Rect;

/// From the text-input area `old` to `new` (window logical pixels; `None` is no text input).
pub(crate) fn request(window: &dyn Window, old: Option<Rect>, new: Option<Rect>) {
    let data = |r: Rect| {
        ImeRequestData::default().with_cursor_area(
            LogicalPosition::new(r.x, r.y).into(),
            LogicalSize::new(r.w, r.h).into(),
        )
    };
    let request = match (old, new) {
        (_, None) => ImeRequest::Disable,
        (None, Some(r)) => {
            let caps = ImeCapabilities::new().with_cursor_area();
            match ImeEnableRequest::new(caps, data(r)) {
                Some(e) => ImeRequest::Enable(e),
                None => return,
            }
        }
        (Some(_), Some(r)) => ImeRequest::Update(data(r)),
    };
    // A platform without an input method refuses: typing still works, without composition.
    let _ = window.request_ime_update(request);
}
