//! File dialogs and alerts: the platform's own, through `rfd`. The app describes one with
//! `FileDialog` or `Alert` (no `rfd` type crosses into the app) and opens it with a `Shell` method,
//! which blocks until the user answers. The dialog is modal to the window it is given.

pub use zonus_ui::{FileDialog, FileFilter};

/// `dialog` as `rfd`'s, modal to `parent`.
pub(crate) fn to_rfd(
    dialog: &FileDialog,
    parent: Option<&dyn winit::window::Window>,
) -> rfd::FileDialog {
    let mut d = rfd::FileDialog::new();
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
    if let Some(w) = parent {
        d = d.set_parent(w);
    }
    d
}

/// How serious an alert is: the platform's icon for it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AlertLevel {
    #[default]
    Info,
    Warning,
    Error,
}

/// A message with one to three buttons ("Open failed" and OK; "Save changes?" with Save, Don't
/// Save and Cancel). The first button is the default; the last of two or three is the one Escape
/// answers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Alert {
    pub level: AlertLevel,
    pub title: String,
    pub text: String,
    /// One to three; none shows OK alone, and more than three keeps the first three.
    pub buttons: Vec<String>,
}

impl Alert {
    pub fn new(level: AlertLevel, title: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            level,
            title: title.into(),
            text: text.into(),
            buttons: Vec::new(),
        }
    }

    pub fn button(mut self, label: impl Into<String>) -> Self {
        self.buttons.push(label.into());
        self
    }

    fn labels(&self) -> Vec<String> {
        let mut b: Vec<String> = self.buttons.iter().take(3).cloned().collect();
        if b.is_empty() {
            b.push("OK".into());
        }
        b
    }

    pub(crate) fn to_rfd(&self, parent: Option<&dyn winit::window::Window>) -> rfd::MessageDialog {
        let level = match self.level {
            AlertLevel::Info => rfd::MessageLevel::Info,
            AlertLevel::Warning => rfd::MessageLevel::Warning,
            AlertLevel::Error => rfd::MessageLevel::Error,
        };
        let b = self.labels();
        let buttons = match b.as_slice() {
            [a] => rfd::MessageButtons::OkCustom(a.clone()),
            [a, c] => rfd::MessageButtons::OkCancelCustom(a.clone(), c.clone()),
            [a, n, c, ..] => {
                rfd::MessageButtons::YesNoCancelCustom(a.clone(), n.clone(), c.clone())
            }
            [] => rfd::MessageButtons::Ok,
        };
        let mut d = rfd::MessageDialog::new()
            .set_level(level)
            .set_title(&self.title)
            .set_description(&self.text)
            .set_buttons(buttons);
        if let Some(w) = parent {
            d = d.set_parent(w);
        }
        d
    }

    /// The index of the button the platform's answer names; None when the alert was dismissed.
    pub(crate) fn answer(&self, result: &rfd::MessageDialogResult) -> Option<usize> {
        let b = self.labels();
        match result {
            rfd::MessageDialogResult::Custom(s) => b.iter().position(|l| l == s),
            rfd::MessageDialogResult::Ok | rfd::MessageDialogResult::Yes => Some(0),
            rfd::MessageDialogResult::No => (b.len() == 3).then_some(1),
            rfd::MessageDialogResult::Cancel => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_lose_their_dots_and_an_empty_filter_is_dropped() {
        let d = FileDialog::new()
            .filter("Audio", &["wav", ".flac", "*.aiff", " "])
            .filter("Nothing", &["", "*."]);
        assert_eq!(
            d.filters,
            [FileFilter {
                name: "Audio".into(),
                extensions: vec!["wav".into(), "flac".into(), "aiff".into()],
            }]
        );
    }

    #[test]
    fn an_alert_answers_with_the_index_of_its_button() {
        let a = Alert::new(AlertLevel::Warning, "Save changes?", "x")
            .button("Save")
            .button("Don't Save")
            .button("Cancel");
        let custom = |s: &str| rfd::MessageDialogResult::Custom(s.into());
        assert_eq!(a.answer(&custom("Don't Save")), Some(1));
        assert_eq!(a.answer(&custom("Cancel")), Some(2));
        assert_eq!(a.answer(&rfd::MessageDialogResult::Yes), Some(0));
        assert_eq!(a.answer(&rfd::MessageDialogResult::No), Some(1));
        assert_eq!(a.answer(&rfd::MessageDialogResult::Cancel), None);
        let ok = Alert::new(AlertLevel::Error, "Open failed", "x");
        assert_eq!(ok.labels(), ["OK"]);
        assert_eq!(ok.answer(&rfd::MessageDialogResult::Ok), Some(0));
        assert_eq!(ok.answer(&rfd::MessageDialogResult::No), None);
    }
}
