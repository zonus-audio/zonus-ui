//! Showing a file or a folder in the platform's file manager (`Shell::reveal`): a folder opens,
//! a file's folder opens with the file selected. The platform modules do the showing.

use std::path::{Path, PathBuf};

/// What to show.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Target {
    /// Absolute, as the file managers want it; not resolved through links, so the user sees the
    /// path the app named.
    pub path: PathBuf,
    pub folder: bool,
}

/// `path` made absolute, or why it cannot be shown.
pub(crate) fn target(path: &Path) -> Result<Target, String> {
    let err = |e: std::io::Error| format!("{}: {e}", path.display());
    let meta = std::fs::metadata(path).map_err(err)?;
    Ok(Target {
        path: std::path::absolute(path).map_err(err)?,
        folder: meta.is_dir(),
    })
}

#[cfg(test)]
mod tests {
    use super::{Target, target};

    #[test]
    fn a_file_or_folder_is_shown_by_its_absolute_path_and_a_missing_one_is_an_error() {
        let dir = std::env::temp_dir().join(format!("zonus-reveal-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a theme.json");
        std::fs::write(&file, "{}").unwrap();
        assert_eq!(
            target(&file),
            Ok(Target {
                path: file.clone(),
                folder: false
            })
        );
        assert_eq!(
            target(&dir),
            Ok(Target {
                path: dir.clone(),
                folder: true
            })
        );
        let relative = std::path::Path::new("Cargo.toml");
        let t = target(relative).expect("the crate's manifest, relative to the test's directory");
        assert!(t.path.is_absolute(), "{:?}", t.path);
        assert!(!t.folder);
        let missing = dir.join("missing");
        let err = target(&missing).expect_err("nothing there");
        assert!(err.contains("missing"), "names the path: {err}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
