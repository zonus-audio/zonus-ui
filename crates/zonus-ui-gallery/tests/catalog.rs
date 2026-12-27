//! The widget catalog covers the toolkit: every public widget type of `zonus-ui` -- exported from
//! its `lib.rs` and implementing `Widget` -- has a `## Name` section in `docs/widgets/README.md`
//! (docs/architecture.md says when it is regenerated).
//! Regenerate with `scripts/catalog.sh` after adding a widget's entry to the gallery's catalog.

use std::collections::BTreeSet;
use std::path::Path;

/// Every type named in a `pub use` of the toolkit's `lib.rs`.
fn exported(lib: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut in_use = false;
    for line in lib.lines() {
        let line = line.trim();
        if line.starts_with("pub use ") {
            in_use = true;
        }
        if in_use {
            let body = line.trim_start_matches("pub use ");
            let names = body.rsplit_once('{').map_or(body, |(_, n)| n);
            let names = names.rsplit("::").next().unwrap_or(names);
            for n in names.split([',', '}', ';', ' ']) {
                let n = n.trim();
                let n = n.rsplit(" as ").next().unwrap_or(n);
                if n.chars().next().is_some_and(char::is_uppercase) {
                    out.insert(n.to_string());
                }
            }
            if line.ends_with(';') {
                in_use = false;
            }
        }
    }
    out
}

/// Every type the toolkit implements `Widget` for.
fn widgets(src: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for entry in std::fs::read_dir(src).expect("the toolkit's sources") {
        let path = entry.expect("an entry").path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("readable");
        for line in text.lines() {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix("impl") {
                let rest = rest.trim_start();
                let rest = if rest.starts_with('<') {
                    rest.split_once('>').map_or(rest, |(_, r)| r).trim_start()
                } else {
                    rest
                };
                if let Some(name) = rest.strip_prefix("Widget for ") {
                    let name: String = name
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || *c == '_')
                        .collect();
                    out.insert(name);
                }
            }
        }
    }
    out
}

#[test]
fn every_public_widget_has_a_section_in_the_catalog() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let toolkit = here.join("../zonus-ui/src");
    let lib = std::fs::read_to_string(toolkit.join("lib.rs")).expect("lib.rs");
    let public: BTreeSet<String> = exported(&lib)
        .intersection(&widgets(&toolkit))
        .cloned()
        .collect();
    assert!(
        public.len() > 20,
        "found only {} public widgets: {public:?}",
        public.len()
    );
    let readme = std::fs::read_to_string(here.join("../../docs/widgets/README.md"))
        .expect("docs/widgets/README.md: run scripts/catalog.sh");
    let sections: BTreeSet<&str> = readme
        .lines()
        .filter_map(|l| l.strip_prefix("## "))
        .map(str::trim)
        .collect();
    let missing: Vec<&String> = public
        .iter()
        .filter(|w| !sections.contains(w.as_str()))
        .collect();
    assert!(
        missing.is_empty(),
        "public widgets with no section in docs/widgets/README.md: {missing:?} \
         (add an entry in crates/zonus-ui-gallery/src/catalog/ and run scripts/catalog.sh)"
    );
}
