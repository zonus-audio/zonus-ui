//! Themes: tokens looked up by widget state with fallback, switching at run time (one repaint,
//! no layout unless metrics changed), the toolkit's widgets drawing only tokens, and no colour
//! written into any widget's source.

use std::path::{Path, PathBuf};
use std::time::Instant;

use zonus_ui::taffy;
use zonus_ui::{
    Colour, Container, Label, NumberEntry, Paint, Primitive, Size, TextField, Theme, Ui,
    WidgetState,
};

#[test]
fn a_token_follows_the_widgets_state_and_falls_back_to_its_plain_value() {
    let t = Theme::new("test")
        .with_colour("x", Colour::rgb(0xff0000))
        .with_colour("x:hovered", Colour::rgb(0x00ff00))
        .with_colour("x:pressed", Colour::rgb(0x0000ff));
    let normal = WidgetState::default();
    let hovered = WidgetState {
        hovered: true,
        ..normal
    };
    let focused = WidgetState {
        focused: true,
        ..normal
    };
    let pressed_and_hovered = WidgetState {
        pressed: true,
        hovered: true,
        ..normal
    };
    assert_eq!(t.colour("x", normal), Colour::rgb(0xff0000));
    assert_eq!(t.colour("x", hovered), Colour::rgb(0x00ff00));
    assert_eq!(
        t.colour("x", focused),
        Colour::rgb(0xff0000),
        "no focused value: the plain one"
    );
    assert_eq!(
        t.colour("x", pressed_and_hovered),
        Colour::rgb(0x0000ff),
        "pressed outranks hovered"
    );
    assert_eq!(
        t.colour("missing", normal),
        Theme::MISSING,
        "a missing token shows, rather than hides"
    );
}

#[test]
fn metrics_and_text_styles_are_tokens_too() {
    let base = Theme::neutral();
    let t = base.clone().with_metric("field.radius", 7.0);
    assert_eq!(t.metric("field.radius", WidgetState::default()), 7.0);
    let body = t.text("text.body", WidgetState::default());
    assert!(
        body.size > 8.0,
        "the neutral theme has a body text: {body:?}"
    );
}

fn scene() -> (Ui, zonus_ui::WindowKey, Vec<zonus_ui::WidgetId>) {
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(
        Container::with_background("panel"),
        Size::new(400.0, 200.0),
        1.0,
    );
    let root = ui.root(win).unwrap();
    ui.set_style(
        root,
        taffy::Style {
            flex_direction: taffy::FlexDirection::Column,
            ..Default::default()
        },
    );
    let fixed = |w: f32, h: f32| taffy::Style {
        size: taffy::Size {
            width: taffy::Dimension::length(w),
            height: taffy::Dimension::length(h),
        },
        ..Default::default()
    };
    let ids = vec![
        root,
        ui.add_child(root, Label::new("Label")).unwrap(),
        ui.add_child_styled(root, TextField::new("Field"), fixed(200.0, 24.0))
            .unwrap(),
        ui.add_child_styled(root, NumberEntry::new(5.0, 0.0, 10.0), fixed(80.0, 24.0))
            .unwrap(),
    ];
    ui.frame(win, Instant::now());
    (ui, win, ids)
}

/// Every colour a widget's display list uses.
fn colours(ui: &Ui, id: zonus_ui::WidgetId) -> Vec<Colour> {
    let mut out = Vec::new();
    for p in ui.display_list(id).unwrap().items() {
        match p {
            Primitive::Rect { fill, border, .. } => {
                match fill {
                    Paint::Solid(c) => out.push(*c),
                    Paint::Linear { start, end, .. } => out.extend([*start, *end]),
                }
                out.extend(border.map(|b| b.colour));
            }
            Primitive::Shadow { colour, .. } | Primitive::Line { colour, .. } => out.push(*colour),
            Primitive::Text { runs, .. } => out.extend(runs.iter().map(|r| r.colour)),
            Primitive::Image { tint, .. } => out.extend(*tint),
            Primitive::PushClip { .. } | Primitive::PopClip | Primitive::Surface { .. } => {}
        }
    }
    out
}

#[test]
fn the_neutral_theme_has_every_token_the_toolkits_widgets_use() {
    let (ui, _, ids) = scene();
    for id in ids {
        let used = colours(&ui, id);
        assert!(
            !used.contains(&Theme::MISSING),
            "{:?} drew a missing token: {used:?}",
            ui.debug_name(id)
        );
    }
}

#[test]
fn switching_the_theme_repaints_once_and_lays_out_only_when_metrics_change() {
    let (mut ui, win, ids) = scene();
    let field = ids[2];
    let red = Colour::rgb(0xaa0000);
    ui.set_theme(Theme::neutral().with_colour("field.background", red));
    let report = ui.frame(win, Instant::now());
    assert_eq!(
        report.repainted.len(),
        ids.len(),
        "every widget repainted once: {:?}",
        report.repainted
    );
    assert!(report.moved.is_empty(), "no layout: same metrics");
    assert!(
        colours(&ui, field).contains(&red),
        "the field draws the new token"
    );
    assert!(!ui.needs_frame(win), "and that was all");

    // A bigger body text is a metric change: the label is measured again and grows.
    let label = ids[1];
    let before = ui.rect(label).unwrap();
    let neutral = Theme::neutral();
    let body = neutral.text("text.body", WidgetState::default());
    ui.set_theme(neutral.clone().with_text(
        "text.body",
        zonus_ui::TextStyle {
            size: body.size * 2.0,
            ..body
        },
    ));
    ui.frame(win, Instant::now());
    let after = ui.rect(label).unwrap();
    assert!(
        after.h > before.h * 1.5,
        "the label grew with its text: {before:?} -> {after:?}"
    );
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("readable").flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_widget_writes_a_colour_of_its_own() {
    // Colours live in themes. The places allowed to spell one out: the colour type itself, the
    // toolkit's neutral theme, the theme file reader (which turns a file's text into colours), and
    // an app's theme module (the gallery's).
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir");
    let mut files = Vec::new();
    for krate in ["zonus-ui", "zonus-ui-gallery", "zonus-ui-winit"] {
        rust_files(&crates.join(krate).join("src"), &mut files);
    }
    let allowed = |f: &Path| {
        f.ends_with("display.rs") || f.ends_with("theme.rs") || f.ends_with("theme_file.rs")
    };
    let offenders: Vec<String> = files
        .iter()
        .filter(|f| !allowed(f))
        .filter_map(|f| {
            let text = std::fs::read_to_string(f).ok()?;
            let hits: Vec<String> = text
                .lines()
                .enumerate()
                .filter(|(_, l)| {
                    (l.contains("Colour::rgb(") || l.contains("Colour::rgba("))
                        && !l.trim_start().starts_with("//")
                })
                .map(|(i, l)| format!("{}:{}: {}", f.display(), i + 1, l.trim()))
                .collect();
            (!hits.is_empty()).then(|| hits.join("\n"))
        })
        .collect();
    assert!(
        offenders.is_empty(),
        "colours outside a theme:\n{}",
        offenders.join("\n")
    );
}
