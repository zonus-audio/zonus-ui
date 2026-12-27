//! The Windows Explorer command line that shows a path: a folder opened, a file selected in its
//! folder. Passed raw (`CommandExt::raw_arg`): Explorer parses `/select,` itself and wants the
//! path quoted after the comma, which the standard library's quoting would not give.

pub(crate) fn explorer_arg(path: &str, folder: bool) -> String {
    if folder {
        format!("\"{path}\"")
    } else {
        format!("/select,\"{path}\"")
    }
}

#[cfg(test)]
mod tests {
    use super::explorer_arg;

    #[test]
    fn explorer_opens_a_folder_and_selects_a_file() {
        assert_eq!(
            explorer_arg(r"C:\Users\A B\themes", true),
            r#""C:\Users\A B\themes""#
        );
        assert_eq!(
            explorer_arg(r"C:\Users\A B\themes\dark.json", false),
            r#"/select,"C:\Users\A B\themes\dark.json""#
        );
    }
}
