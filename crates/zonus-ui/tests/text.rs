//! Text on the CPU: layout with the bundled Inter font, wrapping, coverage of Czech, and a label
//! that sizes itself in a taffy layout and records its glyphs.

use std::time::Instant;

use zonus_ui::taffy::{self, prelude::*};
use zonus_ui::{Colour, Container, Label, Primitive, Size, TextStyle, Theme, Ui, tokens};

fn style(size: f32) -> TextStyle {
    TextStyle {
        size,
        colour: Colour::rgb(0xffffff),
        ..TextStyle::default()
    }
}

#[test]
fn a_longer_text_is_wider_and_one_line_is_one_line_tall() {
    let mut ui = Ui::new(Instant::now());
    let short = ui.text_layout("Hello", &style(16.0), None);
    let long = ui.text_layout("Hello world", &style(16.0), None);
    println!(
        "'Hello' {} x {}, 'Hello world' {} x {}",
        short.width(),
        short.height(),
        long.width(),
        long.height()
    );
    assert!(
        short.width() > 20.0,
        "'Hello' at 16 px is wider than 20 px: {}",
        short.width()
    );
    assert!(
        long.width() > short.width() + 20.0,
        "{} vs {}",
        long.width(),
        short.width()
    );
    assert_eq!(short.line_count(), 1);
    assert!(
        (16.0..=24.0).contains(&short.height()),
        "one line at 16 px: {}",
        short.height()
    );
}

#[test]
fn a_maximum_width_wraps_into_lines() {
    let mut ui = Ui::new(Instant::now());
    let one = ui.text_layout("Hello world", &style(16.0), None);
    let hello = ui.text_layout("Hello", &style(16.0), None);
    let two = ui.text_layout("Hello world", &style(16.0), Some(hello.width() + 2.0));
    assert_eq!(two.line_count(), 2, "wrapped at {}", hello.width() + 2.0);
    assert!(
        (two.height() - 2.0 * one.height()).abs() < 0.5,
        "two lines are twice as tall: {} vs {}",
        two.height(),
        one.height()
    );
}

#[test]
fn the_bundled_font_covers_czech() {
    let mut ui = Ui::new(Instant::now());
    let t = ui.text_layout("Žluťoučký kůň úpěl ďábelské ódy", &style(16.0), None);
    assert_eq!(t.missing_glyphs(), 0, "glyphs without a font");
    assert!(t.glyph_count() >= 27, "{} glyphs", t.glyph_count());
}

#[test]
fn a_label_sizes_itself_to_its_text_and_records_its_glyphs() {
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Container::new(), Size::new(400.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    ui.set_theme(Theme::neutral().with_text(tokens::TEXT_BODY, style(16.0)));
    let row = Style {
        display: Display::Flex,
        align_items: AlignItems::START,
        ..Style::DEFAULT
    };
    ui.set_style(root, row);
    let label = ui.add_child(root, Label::new("Hello")).unwrap();
    let after = ui
        .add_child_styled(
            root,
            Container::new(),
            Style {
                size: taffy::Size {
                    width: length(10.0),
                    height: length(10.0),
                },
                ..Style::DEFAULT
            },
        )
        .unwrap();
    ui.frame(win, Instant::now());

    let text = ui.text_layout("Hello", &style(16.0), None);
    let r = ui.rect(label).unwrap();
    println!("label {r:?}, text {} x {}", text.width(), text.height());
    assert!(
        (r.w - text.width()).abs() <= 1.0,
        "label width {} vs text {}",
        r.w,
        text.width()
    );
    assert!(
        (r.h - text.height()).abs() <= 1.0,
        "label height {} vs text {}",
        r.h,
        text.height()
    );
    assert_eq!(
        ui.rect(after).unwrap().x,
        r.right(),
        "the next item starts where the label ends"
    );

    let list = ui.display_list(label).unwrap();
    let glyphs: usize = list
        .items()
        .iter()
        .map(|p| match p {
            Primitive::Text { runs, .. } => runs.iter().map(|r| r.glyphs.len()).sum(),
            _ => 0,
        })
        .sum();
    assert_eq!(glyphs, 5, "H e l l o");
}

#[test]
fn changing_a_labels_text_lays_out_its_row_again() {
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Container::new(), Size::new(400.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    ui.set_theme(Theme::neutral().with_text(tokens::TEXT_BODY, style(16.0)));
    ui.set_style(
        root,
        Style {
            display: Display::Flex,
            align_items: AlignItems::START,
            ..Style::DEFAULT
        },
    );
    let label = ui.add_child(root, Label::new("Hi")).unwrap();
    let after = ui
        .add_child_styled(
            root,
            Container::new(),
            Style {
                size: taffy::Size {
                    width: length(10.0),
                    height: length(10.0),
                },
                ..Style::DEFAULT
            },
        )
        .unwrap();
    ui.frame(win, Instant::now());
    let before = ui.rect(after).unwrap().x;
    ui.with_widget::<Label, _>(label, |l, ctx| l.set_text(ctx, "Hello there"));
    let report = ui.frame(win, Instant::now());
    let now = ui.rect(after).unwrap().x;
    assert!(
        now > before + 30.0,
        "the next item moved from {before} to {now}"
    );
    assert!(report.repainted.contains(&label), "the label repainted");
}

#[test]
fn the_bundled_font_has_the_menus_marks() {
    // The marks the toolkit draws as text (menus, dock headers, combo, tree, table, checkbox) come
    // from the bundled font, or a Linux box without the right system font would draw an empty box.
    // The small triangles ▾ ▸ ▴ are not in it (the first combo drew a box); the large ones are.
    let mut ui = Ui::new(Instant::now());
    let t = ui.text_layout(
        "\u{2713} \u{203a} \u{2197} \u{00d7} \u{2304} \u{25bc} \u{25b6} \u{25b2} \u{2013}",
        &style(13.0),
        None,
    );
    assert_eq!(t.missing_glyphs(), 0);
    for run in t.runs() {
        assert_eq!(
            run.font.data.data().len(),
            zonus_ui::BUNDLED_FONT.len(),
            "a mark came from another font"
        );
    }
}

#[test]
fn a_symbol_the_bundled_font_lacks_falls_back_to_a_font_that_has_it() {
    // The app's own literals Inter has no glyph for (lane J, 2026-10-22): a send cable's refusal,
    // a frozen track, a browser's folder and a strip's menu. Without a symbols family in the
    // fallback they drew as empty boxes, as the C++ app's system fallback never did.
    let mut ui = Ui::new(Instant::now());
    let text = "\u{2715} \u{2744} \u{25b8} \u{25be}";
    let t = ui.text_layout(text, &style(13.0), None);
    let missing: Vec<char> = text
        .chars()
        .filter(|c| *c != ' ')
        .filter(|c| {
            ui.text_layout(&c.to_string(), &style(13.0), None)
                .missing_glyphs()
                > 0
        })
        .collect();
    assert_eq!(t.missing_glyphs(), 0, "drawn as boxes: {missing:?}");
    // From the bundled symbols font, not the system's: the same glyphs on every platform and in
    // every snapshot.
    for run in t.runs() {
        let len = run.font.data.data().len();
        assert!(
            len == zonus_ui::BUNDLED_FONT.len() || len == zonus_ui::BUNDLED_SYMBOLS_FONT.len(),
            "a symbol from a system font ({len} bytes)"
        );
    }
}

/// Tabular figures (lane A, 2026-10-24: the transport's read-outs jiggled as their digits changed,
/// Inter's default digits being proportional): every digit as wide as every other, through the
/// font's `tnum` feature. Off by default, as Inter draws them.
#[test]
fn tabular_figures_make_every_digit_as_wide() {
    let mut ui = Ui::new(Instant::now());
    let plain = style(16.0);
    let tabular = TextStyle {
        tabular_figures: true,
        ..plain.clone()
    };
    let w = |ui: &mut Ui, text: &str, s: &TextStyle| ui.text_layout(text, s, None).width();
    let (ones, zeros) = (w(&mut ui, "111", &plain), w(&mut ui, "000", &plain));
    assert!(
        (ones - zeros).abs() > 1.0,
        "Inter's digits differ: {ones} vs {zeros}"
    );
    let (ones, zeros) = (w(&mut ui, "111", &tabular), w(&mut ui, "000", &tabular));
    assert!(
        (ones - zeros).abs() < 0.01,
        "tabular, all the same: {ones} vs {zeros}"
    );
    let a = w(&mut ui, "003:2:209  |  00:04.609", &tabular);
    let b = w(&mut ui, "118:4:888  |  11:58.111", &tabular);
    assert!(
        (a - b).abs() < 0.01,
        "a read-out keeps its width: {a} vs {b}"
    );
}

#[test]
fn a_tabular_label_keeps_its_width_as_its_digits_change() {
    let mut ui = Ui::new(Instant::now());
    let win = ui.add_window(Container::new(), Size::new(300.0, 100.0), 1.0);
    let root = ui.root(win).unwrap();
    // One above the other, both from x = 0: side by side, pixel snapping alone could differ.
    ui.set_style(
        root,
        taffy::Style {
            flex_direction: taffy::FlexDirection::Column,
            ..Default::default()
        },
    );
    let own = || taffy::Style {
        align_self: Some(taffy::AlignItems::START),
        ..Default::default()
    };
    let a = ui
        .add_child_styled(root, Label::new("CPU 11%").tabular(), own())
        .unwrap();
    let b = ui
        .add_child_styled(root, Label::new("CPU 88%").tabular(), own())
        .unwrap();
    ui.frame(win, Instant::now());
    let (ra, rb) = (ui.rect(a).unwrap(), ui.rect(b).unwrap());
    assert!((ra.w - rb.w).abs() < 0.01, "{} vs {}", ra.w, rb.w);
}
