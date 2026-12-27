//! What a file dialog shows, as data: the toolkit draws no file dialog of its own, but an app
//! describes one here and each platform adapter opens the platform's (`zonus-ui-winit`'s `Shell`
//! for an app window, `zonus-ui-baseview::pick_file` in a device editor).

use std::path::PathBuf;

/// One entry of a dialog's file type list: a name and its extensions, without dots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileFilter {
    pub name: String,
    pub extensions: Vec<String>,
}

/// What a file dialog shows: its title, the folder it starts in, the name a save dialog proposes,
/// and the file types it offers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileDialog {
    pub title: Option<String>,
    pub directory: Option<PathBuf>,
    pub file_name: Option<String>,
    pub filters: Vec<FileFilter>,
}

impl FileDialog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn directory(mut self, directory: impl Into<PathBuf>) -> Self {
        self.directory = Some(directory.into());
        self
    }

    pub fn file_name(mut self, name: impl Into<String>) -> Self {
        self.file_name = Some(name.into());
        self
    }

    /// Offers the file types `extensions`, written `wav`, `.wav` or `*.wav`. A filter left with no
    /// extension would hide every file, so it is not added.
    pub fn filter(mut self, name: impl Into<String>, extensions: &[&str]) -> Self {
        let extensions: Vec<String> = extensions
            .iter()
            .map(|e| e.trim().trim_start_matches('*').trim_start_matches('.'))
            .filter(|e| !e.is_empty())
            .map(str::to_owned)
            .collect();
        if !extensions.is_empty() {
            self.filters.push(FileFilter {
                name: name.into(),
                extensions,
            });
        }
        self
    }
}
