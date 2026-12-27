//! Text: fonts, layout with parley, and the glyph runs a renderer rasterises.
//!
//! The toolkit bundles Inter (variable, all weights; SIL Open Font License 1.1, `fonts/`) and uses
//! it by default, so text looks the same on every platform and in every snapshot. Symbols Inter
//! lacks (✕ ❄ ▸ ▾) come from the bundled Noto Sans Symbols 2 (the same licence), named after Inter
//! in every family list: fontique falls back only by script, and symbols are the common script.
//! System fonts stay available after both: `SYMBOL_FAMILIES` for symbols neither has, fontique's
//! fallback by script for the rest (CJK in a track name, for instance).
//!
//! Layout happens in logical pixels. Glyph positions are kept as floats; the renderer snaps them
//! to the physical pixel grid when it rasterises.

use std::sync::Arc;

use parley::fontique::{Blob, Collection, CollectionOptions, SourceCache};
use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamily, FontWeight, LayoutContext, LineHeight,
    PositionedLayoutItem, StyleProperty,
};

use crate::display::Colour;

/// The bundled UI font: Inter, variable.
pub const BUNDLED_FONT: &[u8] = include_bytes!("../fonts/InterVariable.ttf");

/// The bundled symbols font: Noto Sans Symbols 2, for the dingbats, arrows and geometric shapes
/// Inter lacks.
pub const BUNDLED_SYMBOLS_FONT: &[u8] = include_bytes!("../fonts/NotoSansSymbols2-Regular.ttf");

/// System families for symbols neither bundled font has, after them in every family list: a
/// character goes to the first family that has it, and a family a platform lacks is skipped.
/// macOS: Apple Symbols, then Zapf Dingbats; Windows: Segoe UI Symbol; Linux: DejaVu Sans, which a
/// desktop install has. Such a symbol looks a little different per platform.
pub const SYMBOL_FAMILIES: &str =
    "\"Apple Symbols\", \"Zapf Dingbats\", \"Segoe UI Symbol\", \"DejaVu Sans\"";

/// How a run of text looks.
#[derive(Debug, Clone, PartialEq)]
pub struct TextStyle {
    /// In logical pixels.
    pub size: f32,
    /// 100 (thin) to 900 (black); 400 is regular, 700 bold.
    pub weight: f32,
    pub colour: Colour,
    /// As a multiple of the font size.
    pub line_height: f32,
    /// Every digit as wide as every other (the font's `tnum` feature), so a read-out does not
    /// jiggle as its digits change; off, Inter's digits are proportional.
    pub tabular_figures: bool,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            size: 13.0,
            weight: 400.0,
            colour: Colour::BLACK,
            line_height: 1.25,
            tabular_figures: false,
        }
    }
}

/// The font feature setting, CSS style, of tabular figures.
const TABULAR: &str = "\"tnum\" 1";

/// Fonts and the scratch space for layout. One per `Ui`.
pub struct TextSystem {
    fonts: FontContext,
    scratch: LayoutContext<Colour>,
    /// The default family list, CSS style: the bundled fonts, the system's symbol families, then
    /// the platform's sans-serif.
    families: String,
}

impl Default for TextSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl TextSystem {
    pub fn new() -> Self {
        let collection = Collection::new(CollectionOptions {
            shared: false,
            system_fonts: true,
        });
        let mut fonts = FontContext {
            collection,
            source_cache: SourceCache::default(),
        };
        let names = register(&mut fonts, BUNDLED_FONT.to_vec());
        let bundled = names.first().cloned().unwrap_or_else(|| "Inter".into());
        let names = register(&mut fonts, BUNDLED_SYMBOLS_FONT.to_vec());
        let symbols = names
            .first()
            .cloned()
            .unwrap_or_else(|| "Noto Sans Symbols 2".into());
        Self {
            fonts,
            scratch: LayoutContext::new(),
            families: format!("\"{bundled}\", \"{symbols}\", {SYMBOL_FAMILIES}, sans-serif"),
        }
    }

    /// Adds a font file (TTF, OTF or a collection) and returns the families it holds.
    pub fn register_font(&mut self, bytes: Vec<u8>) -> Vec<String> {
        register(&mut self.fonts, bytes)
    }

    /// Makes `family` the default, ahead of the bundled font.
    pub fn set_default_family(&mut self, family: &str) {
        self.families = format!("\"{family}\", {}", self.families);
    }

    /// Lays out `text`, wrapped at `max_width` logical pixels if given.
    pub fn layout(&mut self, text: &str, style: &TextStyle, max_width: Option<f32>) -> TextLayout {
        let mut builder = self
            .scratch
            .ranged_builder(&mut self.fonts, text, 1.0, true);
        builder.push_default(StyleProperty::FontFamily(FontFamily::Source(
            self.families.as_str().into(),
        )));
        builder.push_default(StyleProperty::FontSize(style.size));
        builder.push_default(StyleProperty::FontWeight(FontWeight::new(style.weight)));
        builder.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(
            style.line_height,
        )));
        builder.push_default(StyleProperty::Brush(style.colour));
        if style.tabular_figures {
            builder.push_default(StyleProperty::FontFeatures(TABULAR.into()));
        }
        let mut layout: parley::Layout<Colour> = builder.build(text);
        layout.break_all_lines(max_width);
        layout.align(Alignment::Start, AlignmentOptions::default());
        TextLayout::from_parley(layout)
    }
}

fn register(fonts: &mut FontContext, bytes: Vec<u8>) -> Vec<String> {
    let families = fonts
        .collection
        .register_fonts(Blob::new(Arc::new(bytes)), None);
    families
        .iter()
        .filter_map(|(id, _)| fonts.collection.family_name(*id).map(str::to_owned))
        .collect()
}

impl TextSystem {
    /// Gives an editor this system's fonts and `style`.
    pub(crate) fn style_editor(&self, editor: &mut parley::PlainEditor<Colour>, style: &TextStyle) {
        let styles = editor.edit_styles();
        styles.insert(StyleProperty::FontFamily(FontFamily::Source(
            self.families.clone().into(),
        )));
        styles.insert(StyleProperty::FontSize(style.size));
        styles.insert(StyleProperty::FontWeight(FontWeight::new(style.weight)));
        styles.insert(StyleProperty::LineHeight(LineHeight::FontSizeRelative(
            style.line_height,
        )));
        styles.insert(StyleProperty::Brush(style.colour));
        if style.tabular_figures {
            styles.insert(StyleProperty::FontFeatures(TABULAR.into()));
        }
    }

    /// The editor's driver: its edits with this system's fonts and scratch space.
    pub(crate) fn driver<'a>(
        &'a mut self,
        editor: &'a mut parley::PlainEditor<Colour>,
    ) -> parley::PlainEditorDriver<'a, Colour> {
        editor.driver(&mut self.fonts, &mut self.scratch)
    }

    pub(crate) fn refresh(&mut self, editor: &mut parley::PlainEditor<Colour>) {
        editor.refresh_layout(&mut self.fonts, &mut self.scratch);
    }
}

/// Laid-out text: its size, and the glyphs to draw.
#[derive(Clone)]
pub struct TextLayout {
    layout: parley::Layout<Colour>,
    /// The glyph runs, relative to the layout's top left, once asked for (`shared_runs`).
    runs: std::sync::OnceLock<Arc<[GlyphRun]>>,
}

impl std::fmt::Debug for TextLayout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "TextLayout({} x {}, {} lines)",
            self.width(),
            self.height(),
            self.line_count()
        )
    }
}

/// One glyph, its origin on the baseline relative to the text's top left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    pub id: u32,
    pub x: f32,
    pub y: f32,
}

/// Glyphs of one font, size and colour, as the renderer rasterises them.
#[derive(Clone)]
pub struct GlyphRun {
    /// The font file and its index in a collection.
    pub font: parley::FontData,
    /// In logical pixels.
    pub size: f32,
    /// The variation coordinates (weight, for Inter), normalised, as 2.14 fixed point bits.
    pub coords: Vec<i16>,
    pub colour: Colour,
    pub glyphs: Vec<Glyph>,
}

impl std::fmt::Debug for GlyphRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "GlyphRun({} glyphs at {} px)",
            self.glyphs.len(),
            self.size
        )
    }
}

impl PartialEq for GlyphRun {
    fn eq(&self, o: &Self) -> bool {
        self.font.data.id() == o.font.data.id()
            && self.font.index == o.font.index
            && self.size == o.size
            && self.coords == o.coords
            && self.colour == o.colour
            && self.glyphs == o.glyphs
    }
}

impl TextLayout {
    pub(crate) fn from_parley(layout: parley::Layout<Colour>) -> Self {
        Self {
            layout,
            runs: std::sync::OnceLock::new(),
        }
    }

    pub fn width(&self) -> f32 {
        self.layout.width()
    }

    pub fn height(&self) -> f32 {
        self.layout.height()
    }

    pub fn line_count(&self) -> usize {
        self.layout.len()
    }

    pub fn glyph_count(&self) -> usize {
        self.shared_runs().iter().map(|r| r.glyphs.len()).sum()
    }

    /// Glyphs no font could provide (drawn as the font's empty box).
    pub fn missing_glyphs(&self) -> usize {
        self.shared_runs()
            .iter()
            .flat_map(|r| &r.glyphs)
            .filter(|g| g.id == 0)
            .count()
    }

    /// The glyph runs, positioned relative to the text's top left.
    pub fn runs(&self) -> Vec<GlyphRun> {
        self.shared_runs().to_vec()
    }

    /// The glyph runs, built once and shared by every paint of this layout: painting text costs
    /// a reference count, not the runs' allocation.
    pub fn shared_runs(&self) -> Arc<[GlyphRun]> {
        self.runs.get_or_init(|| self.build_runs().into()).clone()
    }

    fn build_runs(&self) -> Vec<GlyphRun> {
        let mut out = Vec::new();
        for line in self.layout.lines() {
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(run) = item else {
                    continue;
                };
                let r = run.run();
                out.push(GlyphRun {
                    font: r.font().clone(),
                    size: r.font_size(),
                    coords: r.normalized_coords().iter().map(|c| c.to_bits()).collect(),
                    colour: run.style().brush,
                    glyphs: run
                        .positioned_glyphs()
                        .map(|g| Glyph {
                            id: g.id,
                            x: g.x,
                            y: g.y,
                        })
                        .collect(),
                });
            }
        }
        out
    }
}
