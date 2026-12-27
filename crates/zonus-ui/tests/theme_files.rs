//! Theme files. A theme is data: a JSON file naming a base theme and overriding some of its tokens.
//! What a file gets wrong falls back to the base, token by token, and is reported; a file that is
//! not a theme at all is refused, and the app keeps the theme it has. Built-in themes cannot be
//! replaced by a user's file.

use std::path::PathBuf;

use zonus_ui::{Colour, Theme, ThemeSet, WidgetState, tokens};

const S: WidgetState = WidgetState {
    hovered: false,
    pressed: false,
    focused: false,
    disabled: false,
    selected: false,
    checked: false,
};

fn set() -> ThemeSet {
    ThemeSet::new(Theme::neutral())
}

#[test]
fn a_theme_file_overrides_its_base_token_by_token() {
    let json = r##"{
        "name": "Paper",
        "base": "neutral",
        "colours": { "panel": "#f2f3f5", "field.selection": "#2f87d880" },
        "metrics": { "button.radius": 2 },
        "text": { "text.body": { "colour": "#202226" } }
    }"##;
    let (theme, issues) = set().parse(json, "fallback").unwrap();
    assert!(issues.is_empty(), "{issues:?}");
    let base = Theme::neutral();
    assert_eq!(theme.name, "Paper");
    assert_eq!(theme.colour(tokens::PANEL, S), Colour::rgb(0xf2f3f5));
    assert_eq!(
        theme.colour(tokens::FIELD_SELECTION, S),
        Colour::rgba(0x2f87_d880)
    );
    assert_eq!(theme.metric(tokens::BUTTON_RADIUS, S), 2.0);
    let body = theme.text(tokens::TEXT_BODY, S);
    assert_eq!(body.colour, Colour::rgb(0x202226));
    assert_eq!(
        body.size,
        base.text(tokens::TEXT_BODY, S).size,
        "a text style overrides only what it names"
    );
    assert_eq!(
        theme.colour(tokens::BUTTON_TOP, S),
        base.colour(tokens::BUTTON_TOP, S),
        "what the file does not name is the base's"
    );
}

#[test]
fn what_a_file_gets_wrong_falls_back_and_is_reported() {
    let json = r##"{
        "name": "Broken",
        "colours": { "panel": "#zzzzzz", "menu.text": 12 },
        "metrics": { "button.radius": "wide" },
        "text": { "text.body": { "size": 15, "weight": "bold" } },
        "shadows": {}
    }"##;
    let (theme, issues) = set().parse(json, "fallback").unwrap();
    let base = Theme::neutral();
    assert_eq!(
        theme.colour(tokens::PANEL, S),
        base.colour(tokens::PANEL, S)
    );
    assert_eq!(
        theme.metric(tokens::BUTTON_RADIUS, S),
        base.metric(tokens::BUTTON_RADIUS, S)
    );
    let body = theme.text(tokens::TEXT_BODY, S);
    assert_eq!(body.size, 15.0, "the good field of a style is kept");
    assert_eq!(body.weight, base.text(tokens::TEXT_BODY, S).weight);
    let named: Vec<&str> = issues.iter().map(|i| i.token.as_str()).collect();
    for token in [
        "panel",
        "menu.text",
        "button.radius",
        "text.body.weight",
        "shadows",
    ] {
        assert!(named.contains(&token), "{token} not reported: {issues:?}");
    }
    assert_eq!(issues.len(), 5, "{issues:?}");
}

#[test]
fn no_base_or_an_unknown_one_is_the_default_theme() {
    let (theme, issues) = set()
        .parse(r#"{ "name": "Odd", "base": "Solarised" }"#, "x")
        .unwrap();
    assert_eq!(
        theme.colour(tokens::PANEL, S),
        Theme::neutral().colour(tokens::PANEL, S)
    );
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].token, "base");
    let (theme, _) = set()
        .parse(r#"{ "base": "neutral" }"#, "from-file")
        .unwrap();
    assert_eq!(
        theme.name, "from-file",
        "a theme without a name is named by its file"
    );
}

#[test]
fn a_file_that_is_not_a_theme_is_refused() {
    assert!(set().parse("not json", "x").is_err());
    assert!(set().parse("[1, 2]", "x").is_err());
}

#[test]
fn a_theme_written_out_reads_back_the_same() {
    let neutral = Theme::neutral();
    let (back, issues) = set().parse(&neutral.to_json(), "x").unwrap();
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(back, neutral);
}

fn dir(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn user_themes_load_from_a_folder_and_cannot_replace_a_built_in() {
    let d = dir("user-themes");
    std::fs::write(
        d.join("b-paper.json"),
        r##"{ "name": "Paper", "colours": { "panel": "#ffffff" } }"##,
    )
    .unwrap();
    // A user theme may build on another, loaded before it (by file name).
    std::fs::write(
        d.join("c-sepia.json"),
        r##"{ "name": "Sepia", "base": "Paper", "colours": { "panel": "#f4ecd8" } }"##,
    )
    .unwrap();
    std::fs::write(d.join("a-neutral.json"), r#"{ "name": "neutral" }"#).unwrap();
    std::fs::write(d.join("broken.json"), "{").unwrap();
    std::fs::write(d.join("notes.txt"), "not a theme").unwrap();
    let mut themes = set();
    let results = themes.load_dir(&d);
    let files: Vec<String> = results
        .iter()
        .map(|(p, r)| format!("{} {}", p.file_name().unwrap().to_string_lossy(), r.is_ok()))
        .collect();
    assert_eq!(
        files,
        [
            "a-neutral.json false",
            "b-paper.json true",
            "broken.json false",
            "c-sepia.json true"
        ],
        "json files only, in name order"
    );
    assert_eq!(
        themes.names().collect::<Vec<_>>(),
        ["neutral", "Paper", "Sepia"]
    );
    assert_eq!(
        themes.get("neutral").unwrap().colour(tokens::PANEL, S),
        Theme::neutral().colour(tokens::PANEL, S),
        "the built-in is still the built-in"
    );
    let sepia = themes.get("Sepia").unwrap();
    assert_eq!(sepia.colour(tokens::PANEL, S), Colour::rgb(0xf4ecd8));
}

/// A text style can ask for tabular figures in a theme file, and a theme written out keeps them.
#[test]
fn a_text_style_takes_tabular_figures_from_a_file_and_writes_them_back() {
    let json = r##"{
        "name": "Readouts",
        "base": "neutral",
        "text": { "number.text": { "tabular_figures": true } }
    }"##;
    let (theme, issues) = set().parse(json, "fallback").unwrap();
    assert!(issues.is_empty(), "{issues:?}");
    assert!(theme.text(tokens::NUMBER_TEXT, S).tabular_figures);
    assert!(
        !theme.text(tokens::TEXT_BODY, S).tabular_figures,
        "only where named"
    );
    let (again, issues) = set().parse(&theme.to_json(), "fallback").unwrap();
    assert!(issues.is_empty(), "{issues:?}");
    assert!(
        again.text(tokens::NUMBER_TEXT, S).tabular_figures,
        "written back"
    );
}
