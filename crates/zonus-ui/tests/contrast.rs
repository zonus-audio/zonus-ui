//! Contrast is tested, not hoped for. A theme is checked for the token pairs that carry text and
//! state (ink on its fill, selection, the focus ring, disabled) against WCAG 2 contrast ratios:
//! 4.5:1 for text, 3:1 for a control's parts and for disabled text. The toolkit names the pairs of
//! its own widgets; an app adds its own. A user theme that fails is loaded, with a warning that
//! lists the pairs.

use zonus_ui::{
    Colour, ContrastPair, Theme, ThemeSet, WidgetState, check_contrast, contrast_ratio, tokens,
    toolkit_contrast_pairs,
};

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

#[test]
fn the_ratio_is_wcags() {
    let (white, black) = (Colour::rgb(0xffffff), Colour::rgb(0x000000));
    let r = contrast_ratio(white, black);
    assert!(close(r, 21.0), "{r}");
    assert!(close(contrast_ratio(black, white), 21.0), "either order");
    assert!(close(contrast_ratio(white, white), 1.0));
    // The lightest grey that still passes 4.5:1 on white.
    let r = contrast_ratio(Colour::rgb(0x767676), white);
    assert!(close(r, 4.54), "{r}");
}

#[test]
fn a_translucent_ink_is_seen_over_what_is_under_it() {
    let theme = Theme::new("t")
        .with_colour("back", Colour::rgb(0xffffff))
        .with_colour("ink", Colour::rgba(0x0000_0000))
        .with_colour("veil", Colour::rgba(0x0000_0040));
    let pairs = [
        ContrastPair::ui("ink", &["back"]),
        // A quarter black over white is the grey #bfbfbf.
        ContrastPair::ui("veil", &["back"]),
    ];
    let failures = check_contrast(&theme, &pairs);
    assert_eq!(failures.len(), 2, "{failures:?}");
    assert!(close(failures[0].ratio, 1.0), "{:?}", failures[0]);
    let r = contrast_ratio(Colour::rgb(0xbfbfbf), Colour::rgb(0xffffff));
    assert!(close(failures[1].ratio, r), "{:?} vs {r}", failures[1]);
}

#[test]
fn the_neutral_theme_passes_the_toolkits_pairs() {
    let failures = check_contrast(&Theme::neutral(), &toolkit_contrast_pairs());
    let lines: Vec<String> = failures.iter().map(|f| f.to_string()).collect();
    assert!(lines.is_empty(), "\n{}", lines.join("\n"));
}

#[test]
fn the_pairs_cover_text_selection_focus_and_disabled() {
    let pairs = toolkit_contrast_pairs();
    let has = |ink: &str, state: WidgetState| {
        pairs
            .iter()
            .any(|p| p.ink.token() == ink && p.state == state)
    };
    let disabled = WidgetState {
        disabled: true,
        ..WidgetState::default()
    };
    let selected = WidgetState {
        selected: true,
        ..WidgetState::default()
    };
    assert!(has(tokens::TEXT_BODY, WidgetState::default()));
    assert!(has(tokens::ROW_TEXT, selected));
    assert!(has(tokens::FOCUS_RING, WidgetState::default()));
    assert!(has(tokens::BUTTON_TEXT, disabled));
    assert!(
        pairs
            .iter()
            .any(|p| p.layers.iter().any(|l| l == tokens::FIELD_SELECTION)),
        "text on the selection"
    );
}

#[test]
fn a_user_theme_that_fails_is_loaded_with_a_warning_listing_the_pairs() {
    let mut set = ThemeSet::new(Theme::neutral());
    set.add_contrast_pairs([ContrastPair::text("lane.text", &["lane"])]);
    let json = r##"{
        "name": "Murky",
        "colours": { "lane": "#303030" },
        "text": { "text.body": { "colour": "#3a3d42" }, "lane.text": { "colour": "#404040" } }
    }"##;
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("contrast");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("murky.json");
    std::fs::write(&file, json).unwrap();
    let loaded = set.load_file(&file).expect("not refused");
    assert_eq!(loaded.name, "Murky");
    let issues = loaded.issues;
    assert!(set.get("Murky").is_some(), "loaded");
    assert!(
        set.check(set.get("neutral").unwrap()).is_empty(),
        "a pair whose tokens a theme lacks is not checked"
    );
    let named: Vec<&str> = issues.iter().map(|i| i.token.as_str()).collect();
    assert!(
        named.contains(&"text.body on panel"),
        "the toolkit's pair: {issues:?}"
    );
    assert!(
        named.contains(&"lane.text on lane"),
        "the app's pair: {issues:?}"
    );
    assert!(
        issues.iter().all(|i| i.problem.contains(":1")),
        "each says the ratio and the minimum: {issues:?}"
    );
}

#[test]
fn the_neutral_theme_and_every_variant_of_it_pass_the_toolkits_pairs() {
    // Lane I found the neutral `floating` variant's lighter panel failing `check.border` (2.85:1).
    let set = ThemeSet::new(Theme::neutral());
    let theme = Theme::neutral();
    let mut failures: Vec<String> = set
        .check(&theme)
        .iter()
        .map(|f| format!("neutral: {f}"))
        .collect();
    for v in theme.variant_names() {
        failures.extend(
            set.check(&theme.variant(v))
                .iter()
                .map(|f| format!("neutral/{v}: {f}")),
        );
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
