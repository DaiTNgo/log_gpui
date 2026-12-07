//! The floating color bar next to a selection, the Highlight Palette and
//! the count of "Everywhere". One color choice can mean painting the
//! selection (on this line only: a Marker; everywhere: a Text Highlight),
//! changing a Marker or a Text Highlight, or changing the color of a
//! Highlight Rule. Moved from `log_gpui::app::color`.
//!
//! The bar's position is the shell's: a pixel point in the GPUI app, so
//! `ColorBar` is generic over it (`P`).

use super::State;
use crate::index::scan::{Matcher as ScanMatcher, scan_in_steps};
use crate::palette::HighlightColor;
use crate::view_data::ViewTexts;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// What a chosen color is applied to.
#[derive(Debug, Clone, PartialEq)]
pub enum ColorTarget {
    /// Paint the text selected in the Parsed View.
    MarkSelection,
    /// Change the Marker under a byte of a row of the Parsed View.
    RecolorMarker { row: usize, byte: usize },
    /// Paint text selected in the Raw View: `(line, bytes of the line, line text)`.
    RawMark { file_id: String, pieces: Vec<(usize, Range<usize>, String)> },
    /// Change the Marker under a byte of a line in the Raw View.
    RawRecolor { file_id: String, line: usize, line_text: String, byte: usize },
    /// Change the Text Highlight with this key; `raw` when the Raw View
    /// opened the bar.
    RecolorTextHighlight { key: String, raw: bool },
    /// Change the color of a Highlight Rule.
    Rule(u64),
    /// Choose the color of the New rule form.
    RuleForm,
}

/// Where a color chosen for a selection goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MarkScope {
    /// A Marker on the selected text of this line.
    #[default]
    Line,
    /// A Text Highlight on every place of the selected text.
    Everywhere,
}

/// The floating bar of recent colors, with the Highlight Palette and the
/// color picker one click away.
#[derive(Debug, Clone, PartialEq)]
pub struct ColorBar<P> {
    /// Window position of the bar's top-left corner.
    pub pos: P,
    pub target: ColorTarget,
    /// The 30-cell palette is open under the bar.
    pub palette_open: bool,
    /// Where a color for a selection goes. "This line only" each time the
    /// bar opens.
    pub scope: MarkScope,
    /// How many lines of the view hold the selected text, once counted.
    pub count: Option<usize>,
    /// The color under the pointer: the selection shows in it until the pointer leaves.
    pub preview: Option<HighlightColor>,
}

impl<P> ColorBar<P> {
    pub fn new(pos: P, target: ColorTarget) -> Self {
        Self { pos, target, palette_open: false, scope: MarkScope::Line, count: None, preview: None }
    }

    /// Whether the bar paints a selection (and so offers a scope).
    pub fn paints_selection(&self) -> bool {
        matches!(self.target, ColorTarget::MarkSelection | ColorTarget::RawMark { .. })
    }
}

/// The bar's text cut in the middle when it is long.
pub fn short_text(text: &str, max_chars: usize) -> String {
    let n = text.chars().count();
    if n <= max_chars {
        return text.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let head: String = text.chars().take(keep.div_ceil(2)).collect();
    let tail: String = text.chars().skip(n - keep / 2).collect();
    format!("{head}…{tail}")
}

/// Colors a bar offers before the user has used any: the medium shade of the
/// first hues.
pub fn default_bar_colors() -> Vec<HighlightColor> {
    use crate::palette::{Hue, Shade};
    [Hue::Amber, Hue::Orange, Hue::Red, Hue::Green, Hue::Blue, Hue::Purple]
        .into_iter()
        .map(|h| HighlightColor::palette(h, Shade::Medium))
        .collect()
}

/// The colors the bar shows: the recent ones of the Project, then defaults
/// to fill it.
pub fn bar_colors(recent: &[HighlightColor]) -> Vec<HighlightColor> {
    let mut colors: Vec<HighlightColor> = recent.to_vec();
    for c in default_bar_colors() {
        if colors.len() >= 6 {
            break;
        }
        if !colors.contains(&c) {
            colors.push(c);
        }
    }
    colors
}

/// Count the lines of the view holding `text`, on every core. `None` when
/// the count was cancelled or the lines could not all be read.
pub fn count_lines_holding(texts: &ViewTexts, text: &str, cancel: &AtomicBool) -> Option<usize> {
    let rows = texts.len();
    let needle = crate::unicode_text::Needle::new(text);
    let matcher: Arc<ScanMatcher> = Arc::new(move |first: usize, lines: &[&str]| {
        lines.iter().enumerate().filter(|(_, l)| needle.is_in(l)).map(|(i, _)| (first + i) as u32).collect()
    });
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get());
    let found = scan_in_steps(texts, 0..rows, 0, &*matcher, workers, cancel, |_| {});
    if cancel.load(Ordering::Acquire) || !found.done || found.error.is_some() {
        return None;
    }
    Some(found.lines.len())
}

impl<P> State<P> {
    /// Open the bar for `target` at `pos`.
    pub fn open_color_bar(&mut self, pos: P, target: ColorTarget) {
        self.color_bar = Some(ColorBar::new(pos, target));
    }

    /// Open the palette to choose the color of a Highlight Rule.
    pub fn open_rule_palette(&mut self, pos: P, rule_id: u64) {
        self.color_bar = Some(ColorBar { palette_open: true, ..ColorBar::new(pos, ColorTarget::Rule(rule_id)) });
    }

    /// Open the palette to choose the color of the New rule form.
    pub fn open_rule_form_palette(&mut self, pos: P) {
        self.color_bar = Some(ColorBar { palette_open: true, ..ColorBar::new(pos, ColorTarget::RuleForm) });
    }

    /// Show (or with `None`, stop showing) a bar color on the selection;
    /// whether anything changed.
    pub fn preview_bar_color(&mut self, color: Option<HighlightColor>) -> bool {
        match self.color_bar.as_mut().filter(|b| b.preview != color) {
            Some(bar) => {
                bar.preview = color;
                true
            }
            None => false,
        }
    }

    pub fn set_bar_scope(&mut self, scope: MarkScope) -> bool {
        match &mut self.color_bar {
            Some(bar) => {
                bar.scope = scope;
                true
            }
            None => false,
        }
    }

    pub fn toggle_palette_open(&mut self) -> bool {
        match &mut self.color_bar {
            Some(bar) => {
                bar.palette_open = !bar.palette_open;
                true
            }
            None => false,
        }
    }

    pub fn close_color_bar(&mut self) -> bool {
        self.color_bar.take().is_some()
    }

    /// The color the bar is pointing at, with what it would change.
    pub fn bar_preview(&self) -> Option<(&ColorTarget, &HighlightColor)> {
        let bar = self.color_bar.as_ref()?;
        Some((&bar.target, bar.preview.as_ref()?))
    }

    /// The Marker of the Parsed View being recolored, `(row, byte, color)`,
    /// in the color pointed at.
    pub fn marker_preview(&self) -> Option<(usize, usize, HighlightColor)> {
        match self.bar_preview()? {
            (ColorTarget::RecolorMarker { row, byte }, color) => Some((*row, *byte, color.clone())),
            _ => None,
        }
    }

    /// The Marker of the Raw View being recolored, `(file, line, byte,
    /// color)`, in the color pointed at.
    pub fn raw_marker_preview(&self) -> Option<(Arc<str>, usize, usize, HighlightColor)> {
        match self.bar_preview()? {
            (ColorTarget::RawRecolor { file_id, line, byte, .. }, color) => {
                Some((Arc::from(file_id.as_str()), *line, *byte, color.clone()))
            }
            _ => None,
        }
    }

    /// Whether a count for another selection is under way: it is cancelled,
    /// and (with `wanted`: what the bar would highlight everywhere, and for
    /// which target) a new count is asked for. `None` when the count already
    /// running is the one wanted, or nothing is wanted. Report the result
    /// with `bar_counted`.
    pub fn bar_count_request(&mut self, everywhere_text: Option<String>) -> Option<(ColorTarget, String, Arc<AtomicBool>)> {
        let wanted = self
            .color_bar
            .as_ref()
            .filter(|b| b.paints_selection() && b.count.is_none())
            .and_then(|b| Some((b.target.clone(), everywhere_text?)));
        let same = match (&self.bar_count, &wanted) {
            (Some((target, _)), Some((want, _))) => target == want,
            _ => false,
        };
        if same {
            return None;
        }
        if let Some((_, cancel)) = self.bar_count.take() {
            cancel.store(true, Ordering::Release);
        }
        let (target, text) = wanted?;
        let cancel = Arc::new(AtomicBool::new(false));
        self.bar_count = Some((target.clone(), cancel.clone()));
        Some((target, text, cancel))
    }

    /// The count for `target` is `n` lines; whether the bar took it in.
    pub fn bar_counted(&mut self, target: &ColorTarget, n: usize) -> bool {
        match self.color_bar.as_mut().filter(|b| &b.target == target) {
            Some(bar) => {
                bar.count = Some(n);
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_text_keeps_both_ends() {
        assert_eq!(short_text("abcdefghij", 20), "abcdefghij");
        let cut = short_text("abcdefghijklmnopqrstuvwxyz", 11);
        assert_eq!(cut.chars().count(), 11);
        assert!(cut.starts_with("abcde") && cut.ends_with("vwxyz") && cut.contains('…'));
    }

    #[test]
    fn bar_colors_fill_up_to_six_without_repeats() {
        let colors = bar_colors(&[]);
        assert_eq!(colors.len(), 6);
        let first = default_bar_colors()[0].clone();
        let colors = bar_colors(&[first.clone()]);
        assert_eq!(colors.len(), 6);
        assert_eq!(colors.iter().filter(|c| **c == first).count(), 1);
    }
}
