//! A file dialog from a device editor: the platform's own (`rfd`), attached to the editor's window,
//! and **not blocking**. A host's main thread runs the editor, and a modal loop entered from a
//! plugin's event handler holds the host's own work while it is open (a blocking `rfd` call did
//! that in FM Six's bank import). Here the dialog is opened and the editor picks up the answer
//! later, from `EditorApp::update` or `EditorApp::poll`, which run every 33 ms anyway.
//!
//! The dialog belongs to the editor window whose app is running when it is opened (the handler
//! marks it around every call into the app), so an app needs no window handle of its own.

use std::cell::Cell;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, WindowHandle,
};
use zonus_ui::FileDialog;

thread_local! {
    /// The window of the editor whose app is being called on this thread.
    static CURRENT: Cell<Option<Handles>> = const { Cell::new(None) };
}

/// Marks `window` as the editor being called until dropped; nests.
pub(crate) struct Calling(Option<Handles>);

impl Calling {
    pub(crate) fn enter(window: Option<Handles>) -> Self {
        Self(CURRENT.with(|c| c.replace(window)))
    }
}

impl Drop for Calling {
    fn drop(&mut self) {
        CURRENT.with(|c| c.set(self.0));
    }
}

/// An editor window as a dialog's parent: its window and the window system's connection.
pub(crate) type Handles = (RawWindowHandle, RawDisplayHandle);

struct Window(Handles);

impl HasWindowHandle for Window {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // SAFETY: read from the editor's live window during a call into its app; the dialog is
        // attached before that call returns.
        Ok(unsafe { WindowHandle::borrow_raw(self.0.0) })
    }
}

impl HasDisplayHandle for Window {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        // SAFETY: as above.
        Ok(unsafe { DisplayHandle::borrow_raw(self.0.1) })
    }
}

type Answer = Pin<Box<dyn Future<Output = Option<PathBuf>>>>;

/// A dialog that is open, or was: ask it for its answer with [`PendingFile::poll`].
pub struct PendingFile {
    answer: Option<Answer>,
}

impl PendingFile {
    /// A pending answer from any future: what the dialogs make, and what a test makes.
    pub fn from_future(f: impl Future<Output = Option<PathBuf>> + 'static) -> Self {
        Self {
            answer: Some(Box::pin(f)),
        }
    }

    /// `Pending` while the dialog is open; then once `Ready(Some(path))`, or `Ready(None)` when it
    /// was cancelled; `Pending` for ever after the answer was taken.
    pub fn poll(&mut self) -> Poll<Option<PathBuf>> {
        let Some(f) = self.answer.as_mut() else {
            return Poll::Pending;
        };
        // The editor polls on its own timer: nothing needs waking.
        let mut cx = Context::from_waker(Waker::noop());
        match f.as_mut().poll(&mut cx) {
            Poll::Ready(path) => {
                self.answer = None;
                Poll::Ready(path)
            }
            Poll::Pending => Poll::Pending,
        }
    }

    /// Whether the answer is still to come.
    pub fn is_open(&self) -> bool {
        self.answer.is_some()
    }
}

fn to_rfd(dialog: &FileDialog) -> rfd::AsyncFileDialog {
    let mut d = rfd::AsyncFileDialog::new();
    if let Some(t) = &dialog.title {
        d = d.set_title(t);
    }
    if let Some(dir) = &dialog.directory {
        d = d.set_directory(dir);
    }
    if let Some(n) = &dialog.file_name {
        d = d.set_file_name(n);
    }
    for f in &dialog.filters {
        d = d.add_filter(&f.name, &f.extensions);
    }
    if let Some(w) = CURRENT.with(Cell::get) {
        d = d.set_parent(&Window(w));
    }
    d
}

/// Opens the platform's open dialog for one file, attached to the editor being called.
pub fn pick_file(dialog: &FileDialog) -> PendingFile {
    let f = to_rfd(dialog).pick_file();
    PendingFile::from_future(async move { f.await.map(|h| h.path().to_path_buf()) })
}

/// Opens the platform's save dialog, attached to the editor being called.
pub fn save_file(dialog: &FileDialog) -> PendingFile {
    let f = to_rfd(dialog).save_file();
    PendingFile::from_future(async move { f.await.map(|h| h.path().to_path_buf()) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_given_once_and_a_cancel_is_none() {
        let mut chosen = PendingFile::from_future(async { Some(PathBuf::from("/tmp/bank.syx")) });
        assert!(chosen.is_open());
        assert_eq!(
            chosen.poll(),
            Poll::Ready(Some(PathBuf::from("/tmp/bank.syx")))
        );
        assert!(!chosen.is_open());
        assert_eq!(chosen.poll(), Poll::Pending, "taken");
        let mut cancelled = PendingFile::from_future(async { None });
        assert_eq!(cancelled.poll(), Poll::Ready(None));
    }

    #[test]
    fn an_open_dialog_is_pending_until_it_answers() {
        // A future that answers on its third poll, as a dialog does after the user chooses.
        let mut polls = 0;
        let mut pending = PendingFile::from_future(std::future::poll_fn(move |_| {
            polls += 1;
            if polls < 3 {
                Poll::Pending
            } else {
                Poll::Ready(Some(PathBuf::from("ir.wav")))
            }
        }));
        assert_eq!(pending.poll(), Poll::Pending);
        assert_eq!(pending.poll(), Poll::Pending);
        assert_eq!(pending.poll(), Poll::Ready(Some(PathBuf::from("ir.wav"))));
    }

    #[test]
    fn the_editor_being_called_is_marked_and_unmarked() {
        let raw = (
            RawWindowHandle::Web(raw_window_handle::WebWindowHandle::new(7)),
            RawDisplayHandle::Web(raw_window_handle::WebDisplayHandle::new()),
        );
        assert_eq!(CURRENT.with(Cell::get), None);
        {
            let _outer = Calling::enter(Some(raw));
            assert_eq!(CURRENT.with(Cell::get), Some(raw));
            {
                let _inner = Calling::enter(None);
                assert_eq!(CURRENT.with(Cell::get), None, "nested");
            }
            assert_eq!(CURRENT.with(Cell::get), Some(raw), "restored");
        }
        assert_eq!(CURRENT.with(Cell::get), None);
    }
}
