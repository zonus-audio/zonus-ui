//! A `file://` URI for a path, as the freedesktop file manager interface takes it: every byte
//! outside the unreserved set and `/` percent-encoded (paths are bytes on Unix, not UTF-8).

use std::os::unix::ffi::OsStrExt;
use std::path::Path;

pub(crate) fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            uri.push(char::from(b));
        } else {
            uri.push_str(&format!("%{b:02X}"));
        }
    }
    uri
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    use super::file_uri;

    #[test]
    fn a_path_becomes_a_percent_encoded_file_uri() {
        assert_eq!(
            file_uri(Path::new("/home/a b/Témy #1/x.json")),
            "file:///home/a%20b/T%C3%A9my%20%231/x.json"
        );
        assert_eq!(file_uri(Path::new("/a-b_c.d~e")), "file:///a-b_c.d~e");
        let latin1 = Path::new(OsStr::from_bytes(b"/caf\xe9"));
        assert_eq!(
            file_uri(latin1),
            "file:///caf%E9",
            "not UTF-8: the bytes as they are"
        );
    }
}
