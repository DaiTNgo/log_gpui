//! Logic: the floating color bar next to a selection, the Highlight Palette
//! and the color picker. One color choice can mean painting the selection
//! (on this line only: a Marker; everywhere: a Text Highlight), changing a
//! Marker or a Text Highlight, or changing the color of a Highlight Rule.
//! The bar's state and its Everywhere count are
//! `log_core::ui_model::query::color`; the GPUI color types and the commands
//! that reach other groups are here.

use super::AppView;
use crate::palette::HighlightColor;
use gpui::{Context, Hsla, Pixels, Point};
use gpui_component::ActiveTheme as _;
use log_core::ui_model::query::color as core_color;
use std::sync::Arc;

pub use core_color::{ColorTarget, MarkScope, default_bar_colors, short_text};

/// The color bar: its position is a window point.
pub type ColorBar = core_color::ColorBar<log_core::ui_model::Point>;

/// A window point as the model keeps it.
pub fn model_point(at: Point<Pixels>) -> log_core::ui_model::Point {
    log_core::ui_model::Point { x: f32::from(at.x), y: f32::from(at.y) }
}

/// A color from the color picker, as `0xRRGGBB`.
pub fn rgb_of_hsla(color: Hsla) -> u32 {
    let rgba: gpui::Rgba = color.into();
    let to8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    (to8(rgba.r) << 16) | (to8(rgba.g) << 8) | to8(rgba.b)
}

/// A color from the color picker, as a free `#RRGGBB`.
pub fn color_from_hsla(color: Hsla) -> HighlightColor {
    let rgba: gpui::Rgba = color.into();
    let to8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    let rgb = (to8(rgba.r) << 16) | (to8(rgba.g) << 8) | to8(rgba.b);
    HighlightColor::Custom(crate::palette::format_hex(rgb))
}

impl AppView {
    /// The colors the bar shows: the recent ones, then defaults to fill it.
    pub fn bar_colors(&self) -> Vec<HighlightColor> {
        let recent = self.active_project().map(|p| p.recent_colors.colors().to_vec()).unwrap_or_default();
        core_color::bar_colors(&recent)
    }

    /// The fill of the selected text: the color the bar is pointing at, while
    /// the bar paints the selection, else `base`.
    pub fn selection_fill(&self, base: Hsla, cx: &gpui::App) -> Hsla {
        match self.model.query.color_bar.as_ref().and_then(|b| b.preview.as_ref().filter(|_| b.paints_selection())) {
            Some(color) => {
                let tone = if cx.theme().is_dark() { crate::palette::Tone::Dark } else { crate::palette::Tone::Light };
                gpui::rgb(color.rgb(tone)).into()
            }
            _ => base,
        }
    }

    /// The Text Highlights as they would look with the color the bar points
    /// at: a recolored one, or, for "Everywhere", the selected text added.
    pub fn text_highlights_preview(&self) -> Arc<crate::text_highlight::HighlightMatcher> {
        let Some((target, color)) = self.model.query.bar_preview() else { return self.model.query.th_matcher.clone() };
        match target {
            ColorTarget::RecolorTextHighlight { key, .. } => Arc::new(self.model.query.th_matcher.with_color(key, color)),
            _ if self.model.query.color_bar.as_ref().is_some_and(|b| b.scope == MarkScope::Everywhere) => {
                match self.bar_everywhere_text() {
                    Some(text) => Arc::new(self.model.query.th_matcher.with_extra(&text, color)),
                    None => self.model.query.th_matcher.clone(),
                }
            }
            _ => self.model.query.th_matcher.clone(),
        }
    }

    /// The Highlight Rule paints as they would look with the color the bar points at.
    pub fn paints_preview(&self) -> Arc<crate::highlight::RowPaints> {
        if let Some((ColorTarget::Rule(id), color)) = self.model.query.bar_preview()
            && let Some(pos) = self.highlight_rules().iter().position(|r| r.id == *id)
        {
            return Arc::new(self.model.query.highlight_paints.with_rule_color(pos, color));
        }
        self.model.query.highlight_paints.clone()
    }

    /// The Marker of the Parsed View being recolored, `(row, byte, color)`, in the color pointed at.
    pub fn marker_preview(&self) -> Option<(usize, usize, HighlightColor)> {
        self.model.query.marker_preview()
    }

    /// The Marker of the Raw View being recolored, `(file, line, byte, color)`, in the color pointed at.
    pub fn raw_marker_preview(&self) -> Option<(Arc<str>, usize, usize, HighlightColor)> {
        self.model.query.raw_marker_preview()
    }

    /// Show (or with `None`, stop showing) a bar color on the selection.
    pub fn preview_bar_color(&mut self, color: Option<HighlightColor>, cx: &mut Context<Self>) {
        if self.model.query.preview_bar_color(color) {
            cx.notify();
        }
    }

    /// Open the bar next to the text selected in the Parsed View.
    pub fn open_mark_bar(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.model.query.open_color_bar(model_point(at), ColorTarget::MarkSelection);
        cx.notify();
    }

    /// Color Selection: open the bar for the text selected in the view shown,
    /// the only way to open it for a selection in an editor. Nothing selected,
    /// nothing opens.
    pub fn open_bar_for_selection(&mut self, window: &gpui::Window, cx: &mut Context<Self>) {
        use crate::workspace::working_set::ViewMode;
        let (target, at) = match self.model.view.view_mode {
            ViewMode::Raw if !self.raw_gpui.editors.is_empty() => {
                (self.raw_editor_mark_target(window, cx), Self::raw_editor_bar_pos(window))
            }
            ViewMode::Raw => (self.raw_list_mark_target(), window.mouse_position()),
            ViewMode::Parsed => (
                self.model.view.text_selection.filter(|s| !s.is_empty()).map(|_| ColorTarget::MarkSelection),
                window.mouse_position(),
            ),
        };
        if let Some(target) = target {
            self.model.query.open_color_bar(model_point(at), target);
            cx.notify();
        }
    }

    /// Open the bar to change the color of the Marker under a byte of a row.
    pub fn open_recolor_bar(&mut self, row: usize, byte: usize, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.model.query.open_color_bar(model_point(at), ColorTarget::RecolorMarker { row, byte });
        cx.notify();
    }

    /// Open the bar to change the color of the Text Highlight with `key`.
    pub fn open_text_highlight_bar(&mut self, key: String, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.model.query.open_color_bar(model_point(at), ColorTarget::RecolorTextHighlight { key, raw: false });
        cx.notify();
    }

    /// Open the palette to choose the color of a Highlight Rule.
    pub fn open_rule_palette(&mut self, rule_id: u64, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.model.query.open_rule_palette(model_point(at), rule_id);
        cx.notify();
    }

    /// Open the palette to choose the color of the New rule form.
    pub fn open_rule_form_palette(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.model.query.open_rule_form_palette(model_point(at));
        cx.notify();
    }

    /// The text "Everywhere" would highlight: the selection, when it lies in
    /// one line and is not only whitespace.
    pub fn bar_everywhere_text(&self) -> Option<String> {
        let bar = self.model.query.color_bar.as_ref()?;
        let text = match &bar.target {
            ColorTarget::MarkSelection => {
                let pieces = self.selection_pieces();
                let [piece] = pieces.as_slice() else { return None };
                let entry = self.rows().get(piece.entry_ix)?;
                entry.raw_line.get(piece.range.clone())?.to_string()
            }
            ColorTarget::RawMark { pieces, .. } => {
                let [(_, range, line)] = pieces.as_slice() else { return None };
                line.get(range.clone())?.to_string()
            }
            _ => return None,
        };
        crate::text_highlight::can_highlight(&text).then_some(text)
    }

    pub fn set_bar_scope(&mut self, scope: MarkScope, cx: &mut Context<Self>) {
        if self.model.query.set_bar_scope(scope) {
            cx.notify();
        }
    }

    /// Count, in the background, the lines of the view holding the text the
    /// bar would highlight everywhere. A count for another selection is
    /// cancelled; the result shows only once it is done. Called while
    /// rendering.
    pub fn sync_bar_count(&mut self, cx: &mut Context<Self>) {
        let everywhere = self.bar_everywhere_text();
        let Some((target, text, cancel)) = self.model.query.bar_count_request(everywhere) else { return };
        let texts = Arc::new(self.model.workspace.view.texts(&self.model.workspace.parsed_files));
        if texts.len() == 0 {
            // Lines held in memory (a scratch file): counted here.
            let n = self
                .raw_sections()
                .iter()
                .filter(|s| matches!(s.lines, crate::raw_view::RawLines::Held(_)))
                .map(|s| crate::text_highlight::count_lines(&text, s.lines.all().iter().map(|l| l.as_ref())))
                .sum();
            if let Some(bar) = &mut self.model.query.color_bar {
                bar.count = Some(n);
            }
            return;
        }
        let worker_cancel = cancel.clone();
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { core_color::count_lines_holding(&texts, &text, &worker_cancel) })
                .await;
            let Some(n) = found else { return };
            let _ = this.update(cx, |this, cx| {
                if this.model.query.bar_counted(&target, n) {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn close_color_bar(&mut self, cx: &mut Context<Self>) {
        if self.model.query.close_color_bar() {
            cx.notify();
        }
    }

    pub fn toggle_palette_open(&mut self, cx: &mut Context<Self>) {
        if self.model.query.toggle_palette_open() {
            cx.notify();
        }
    }

    /// Apply a chosen color to what the bar is open for, then close it. With
    /// `everywhere` (Alt held) a selection gets a Text Highlight whatever the
    /// bar's scope.
    pub fn apply_bar_color(&mut self, color: HighlightColor, everywhere: bool, cx: &mut Context<Self>) {
        let everywhere_text = self.bar_everywhere_text();
        let Some(bar) = self.model.query.color_bar.take() else { return };
        if bar.paints_selection()
            && (everywhere || bar.scope == MarkScope::Everywhere)
            && let Some(text) = everywhere_text
        {
            self.add_text_highlight(&text, color, cx);
            self.model.view.text_selection = None;
            self.model.view.raw.list_selection = None;
            cx.notify();
            return;
        }
        match bar.target {
            ColorTarget::MarkSelection => self.mark_selection(color, cx),
            ColorTarget::RecolorMarker { row, byte } => self.recolor_marker_under(row, byte, color, cx),
            ColorTarget::RawMark { file_id, pieces } => self.mark_raw_pieces(&file_id, &pieces, color, cx),
            ColorTarget::RawRecolor { file_id, line, line_text, byte } => {
                self.recolor_raw_marker(&file_id, line, &line_text, byte, color, cx)
            }
            ColorTarget::RecolorTextHighlight { key, .. } => self.recolor_text_highlight(&key, color, cx),
            ColorTarget::Rule(id) => self.set_highlight_rule_color(id, color, cx),
            ColorTarget::RuleForm => self.rule_form_set_color(color, cx),
        }
        cx.notify();
    }

    /// The Text Highlights of the active project.
    pub fn text_highlights(&self) -> &[crate::text_highlight::TextHighlight] {
        self.active_project().map_or(&[], |p| p.text_highlights.as_slice())
    }

    /// Highlight every place of `text` in `color`.
    pub fn add_text_highlight(&mut self, text: &str, color: HighlightColor, cx: &mut Context<Self>) {
        let Some(project) = self.active_project_mut() else { return };
        if crate::text_highlight::add_text_highlight(&mut project.text_highlights, text, color.clone()) {
            self.note_recent_color(color);
            self.after_text_highlights_changed(cx);
        }
    }

    pub fn recolor_text_highlight(&mut self, key: &str, color: HighlightColor, cx: &mut Context<Self>) {
        let Some(project) = self.active_project_mut() else { return };
        if crate::text_highlight::recolor_text_highlight(&mut project.text_highlights, key, color.clone()) {
            self.note_recent_color(color);
            self.after_text_highlights_changed(cx);
        }
    }

    /// Remove the Text Highlight with `key`: every place it painted.
    pub fn remove_text_highlight(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(project) = self.active_project_mut() else { return };
        if crate::text_highlight::remove_text_highlight(&mut project.text_highlights, key) {
            self.after_text_highlights_changed(cx);
        }
    }

    fn after_text_highlights_changed(&mut self, cx: &mut Context<Self>) {
        // The scratch editors hold their paint; the other views paint as they draw.
        self.update_raw_highlights(cx);
        self.schedule_session_save(cx);
        cx.notify();
    }
}
