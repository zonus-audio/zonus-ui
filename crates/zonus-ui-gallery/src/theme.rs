//! The gallery's themes: Dark (the toolkit's neutral theme plus the tokens of the gallery's own
//! demonstration widgets), Light and High Contrast, as theme files (`themes/*.json`) embedded in
//! the binary. The only place in the gallery where colours are spelled out.

use zonus_ui::{Colour, ContrastPair, Theme, ThemeSet, tokens};

pub const GROOVE: &str = "groove";
pub const HEADING: &str = "heading";
pub const NAME: &str = "name";
pub const LANE: &str = "lane";
pub const LANE_ALT: &str = "lane.alt";
pub const CLIP: &str = "clip";
pub const CLIP_DROP: &str = "clip.drop";
pub const BIN: &str = "bin";
pub const BIN_EDGE: &str = "bin.edge";
/// `light.0` to `light.7`: the blinking lights.
pub const LIGHTS: [&str; 8] = [
    "light.0", "light.1", "light.2", "light.3", "light.4", "light.5", "light.6", "light.7",
];

const DARK: &str = include_str!("../themes/dark.json");
const LIGHT: &str = include_str!("../themes/light.json");
const HIGH_CONTRAST: &str = include_str!("../themes/high-contrast.json");

/// The gallery's built-in themes, Dark the default, and the contrast pairs of its own widgets.
/// A built-in file that does not read is a bug, which the tests catch; the gallery then still
/// starts, on what did read.
pub fn themes() -> ThemeSet {
    let neutral = ThemeSet::new(Theme::neutral());
    let dark = built_in(&neutral, DARK).unwrap_or_else(Theme::neutral);
    let mut set = ThemeSet::new(dark);
    for json in [LIGHT, HIGH_CONTRAST] {
        if let Some(theme) = built_in(&set, json) {
            set.add_built_in(theme);
        }
    }
    set.add_contrast_pairs([
        ContrastPair::text(HEADING, &[tokens::PANEL]),
        ContrastPair::text(NAME, &[tokens::PANEL]),
        ContrastPair::text(tokens::TEXT_BODY, &[tokens::PANEL, LANE]),
        ContrastPair::ui(CLIP_DROP, &[CLIP]),
        ContrastPair::ui(BIN_EDGE, &[tokens::PANEL]),
    ]);
    set
}

fn built_in(set: &ThemeSet, json: &str) -> Option<Theme> {
    match set.parse(json, "built-in") {
        Ok((theme, issues)) => {
            for i in issues {
                eprintln!("zonus-ui-gallery: built-in theme {:?}: {i}", theme.name);
            }
            Some(theme)
        }
        Err(e) => {
            eprintln!("zonus-ui-gallery: a built-in theme: {e}");
            None
        }
    }
}

/// The C++ app's clip and track palette (`ColourCallout.h`), offered by the colour picker.
pub fn palette() -> Vec<Colour> {
    [
        0x5b8def, 0x43c59e, 0xe6b800, 0xe06c4f, 0xb56cd6, 0x6cc6e0, 0xd6708f, 0x8a939b,
    ]
    .iter()
    .map(|&c| Colour::rgb(c))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_themes_read_cleanly_and_pass_every_contrast_pair() {
        let set = themes();
        assert_eq!(
            set.names().collect::<Vec<_>>(),
            ["Dark", "Light", "High Contrast"]
        );
        let neutral = ThemeSet::new(Theme::neutral());
        assert!(neutral.parse(DARK, "x").unwrap().1.is_empty());
        let mut failures = Vec::new();
        for json in [LIGHT, HIGH_CONTRAST] {
            let (theme, issues) = set.parse(json, "x").unwrap();
            assert!(issues.is_empty(), "{}: {issues:?}", theme.name);
        }
        for name in set.names() {
            let theme = set.get(name).unwrap();
            failures.extend(set.check(theme).iter().map(|f| format!("{name}: {f}")));
            // And each variant: a floating window is a lighter ground for the same inks.
            for v in theme.variant_names() {
                let t = theme.variant(v);
                failures.extend(set.check(&t).iter().map(|f| format!("{name}/{v}: {f}")));
            }
        }
        assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    }
}
