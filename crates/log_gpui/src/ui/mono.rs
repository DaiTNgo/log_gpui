//! Text in the theme's monospace font: where a pointer lands in a line, and
//! how wide a column of characters is. Also the width of each Column Header
//! label, which is drawn in the UI font and sets the narrowest a column fits.
//!
//! The font differs by platform (Menlo on macOS, Consolas on Windows, DejaVu
//! Sans Mono on Linux), and a line may hold glyphs the font lacks (CJK, emoji)
//! that come from a fallback font. So nothing here assumes a width: hit-testing
//! shapes the line as it is drawn, and column fitting uses the advance measured
//! from the font.

use gpui::{App, FontWeight, Hsla, TextRun, Window, px};
use gpui_component::ActiveTheme as _;

use crate::column::PinnableColumn;
use log_core::text_metrics::{DEFAULT_RATIO, set_char_ratio, set_header_ratio};
pub use log_core::text_metrics::{HEADER_FONT_SIZE, char_width, header_label_width, header_text_width};

/// Measure the theme's monospace font and the Column Header labels. Call
/// after the theme is set.
pub fn measure(cx: &App) {
    let text_system = cx.text_system();
    let header_font = gpui::Font { weight: FontWeight::SEMIBOLD, ..gpui::font(cx.theme().font_family.clone()) };
    let header_id = text_system.resolve_font(&header_font);
    for col in PinnableColumn::ALL {
        let width: Option<f32> = col
            .label()
            .chars()
            .map(|ch| text_system.advance(header_id, px(100.0), ch).ok().map(|s| f32::from(s.width)))
            .sum();
        if let Some(ratio) = width.map(|w| w / 100.0).filter(|r| r.is_finite() && *r > 0.0) {
            if let Some(i) = col.fixed_index() {
                set_header_ratio(i, ratio);
            }
        }
    }
    let font_id = text_system.resolve_font(&gpui::font(cx.theme().mono_font_family.clone()));
    // Measured at a large size so the ratio keeps its precision.
    let ratio = text_system
        .ch_advance(font_id, px(100.0))
        .map(|w| f32::from(w) / 100.0)
        .ok()
        .filter(|r| r.is_finite() && *r > 0.0)
        .unwrap_or(DEFAULT_RATIO);
    set_char_ratio(ratio);
}

/// The byte offset in `text` of the character boundary nearest `x` pixels
/// from the start of the text, with `text` shaped in the theme's monospace
/// font at `font_size`, exactly as the rows draw it.
pub fn index_for_x(text: &str, x: f32, font_size: f32, window: &Window, cx: &App) -> usize {
    if x <= 0.0 || text.is_empty() {
        return 0;
    }
    let run = TextRun {
        len: text.len(),
        font: gpui::font(cx.theme().mono_font_family.clone()),
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let layout = window.text_system().layout_line(text, px(font_size), &[run], None);
    // Every glyph starts a boundary and the line's end closes the last one;
    // the pointer belongs to whichever boundary is nearest.
    layout
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter().map(|g| (g.index, f32::from(g.position.x))))
        .chain([(text.len(), f32::from(layout.width))])
        .min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()))
        .map_or(0, |(index, _)| index)
}
