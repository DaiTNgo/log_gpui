//! Logic: the Raw View's list of read-only File Sections (openspec change
//! `line-offset-index`, task 8.1). The rows, the selection and the pointer
//! logic are the view-model's (`log_core::ui_model::view::raw_list` and
//! `raw_view`); what is here turns a window position into a row and a byte
//! (it needs the pixels and the font) and scrolls the list.

use super::AppView;
use super::raw::RawSection;
use crate::app::color::{ColorBar, ColorTarget};
use gpui::{Bounds, Context, Pixels, Point, ScrollStrategy, Window};
use log_core::ui_model::view::raw_list::ListPointerUp;
pub use log_core::ui_model::view::raw_list::{RawPos, RawRow, RawRows, RawSelection};

/// Width of the gutter of line numbers for lines up to `lines`.
pub fn gutter_width(lines: usize, font_size: f32) -> f32 {
    let digits = lines.max(1).to_string().len().max(3);
    digits as f32 * crate::ui::mono::char_width(font_size) + 16.0
}

/// Room left of a line's text: the gutter, then a little space.
pub const TEXT_PAD: f32 = 8.0;

impl AppView {
    /// The sections and the rows of the Raw View's list.
    pub fn raw_rows(&self) -> (Vec<RawSection>, RawRows) {
        self.model.raw_rows_with(|file_id| self.hold_info(file_id).is_some())
    }

    /// Whether the Raw View is the list: no section is edited here.
    pub fn raw_is_list(&self) -> bool {
        self.model.raw_is_list()
    }

    /// Where a pointer at window position `at` is in the list's text.
    pub fn raw_pos_at(&self, at: Point<Pixels>, window: &Window, cx: &gpui::App) -> Option<RawPos> {
        let (sections, rows) = self.raw_rows();
        if rows.is_empty() {
            return None;
        }
        let bounds: Bounds<Pixels> = self.raw_gpui.list_bounds.get();
        let scroll = self.raw_gpui.scroll.0.borrow().base_handle.offset();
        let row_h = self.text_scale().row_height();
        let y = f32::from(at.y - bounds.origin.y - scroll.y);
        // Above the first line or on a header: the nearest line below.
        let (section, line) = rows.nearest_line(rows.row_index_at(y, row_h)?)?;
        let text = sections.get(section)?.lines.get(line).unwrap_or_default();
        let font_size = self.text_scale().font_size();
        let max = sections.iter().map(|s| s.lines.len()).max().unwrap_or(0);
        let x = f32::from(at.x - bounds.origin.x - scroll.x) - gutter_width(max, font_size) - TEXT_PAD;
        let byte = crate::ui::mono::index_for_x(&text, x, font_size, window, cx);
        Some(RawPos { section, line, byte })
    }

    pub fn start_raw_selection(&mut self, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        self.model.query.color_bar = None;
        let pos = self.raw_pos_at(at, window, cx);
        self.model.view.raw.list_pointer_down(pos);
        cx.notify();
    }

    pub fn drag_raw_selection(&mut self, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        if !self.model.view.raw.list_selecting {
            return;
        }
        let Some(pos) = self.raw_pos_at(at, window, cx) else { return };
        let sections = self.raw_sections();
        self.model.view.raw.list_pointer_drag(pos, |section| sections.get(section).map_or(0, |s| s.lines.len()));
        cx.notify();
    }

    /// The button was released: a drag leaves the selection (the Selection
    /// Menu paints it); a click makes the line the current one, and on a
    /// Marker or a Text Highlight opens the bar to change it.
    pub fn finish_raw_selection(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let anchor = match self.model.view.raw.list_pointer_up() {
            ListPointerUp::Nothing => return,
            ListPointerUp::Dragged => {
                cx.notify();
                return;
            }
            ListPointerUp::Click(anchor) => anchor,
        };
        let sections = self.raw_sections();
        let Some(section) = sections.get(anchor.section) else { return };
        let file_id = section.file_id.clone();
        let (line, byte) = (anchor.line + 1, anchor.byte);
        self.model.view.raw.selected = Some((file_id.clone(), anchor.line));
        let current = crate::focus::LineRef::new(file_id.as_str(), line);
        if self.current_line().as_ref() != Some(&current) {
            self.set_current_line(current, super::focus::Origin::View, cx);
        }
        let on_marker = self.model.marker_on_byte(&file_id, line, byte);
        let line_text = section.lines.get(line - 1).map(|t| t.to_string()).unwrap_or_default();
        if on_marker {
            let target = ColorTarget::RawRecolor { file_id, line, line_text, byte };
            self.model.query.color_bar = Some(ColorBar::new(super::color::model_point(at), target));
        } else if let Some(key) = crate::text_highlight::HighlightMatcher::new(self.text_highlights()).key_at(&line_text, byte) {
            self.model.query.color_bar = Some(ColorBar::new(super::color::model_point(at), ColorTarget::RecolorTextHighlight { key: key.to_string(), raw: true }));
        }
        cx.notify();
    }

    /// The bar's target for the text selected in the list.
    pub(crate) fn raw_list_mark_target(&self) -> Option<ColorTarget> {
        let (file_id, pieces) = self.model.raw_list_mark_pieces()?;
        Some(ColorTarget::RawMark { file_id, pieces })
    }

    /// The text selected in the list, lines joined by `\n`.
    pub fn raw_selected_text(&self) -> Option<String> {
        self.model.raw_selected_text()
    }

    /// Bring line `line` (0-based) of section `section` into the middle of
    /// the list.
    pub(crate) fn reveal_raw_list_line(&mut self, section: usize, line: usize) {
        let (_, rows) = self.raw_rows();
        if let Some(index) = rows.index_of_line(section, line) {
            self.raw_gpui.scroll.scroll_to_item(index, ScrollStrategy::Center);
        }
    }

    /// Flash line `line` (0-based) of the file, as a jump does: a fill
    /// that fades out over `ROW_FLASH`.
    pub(crate) fn flash_raw_list_line(&mut self, file_id: &str, line: usize, cx: &mut Context<Self>) {
        let started = std::time::Instant::now();
        self.model.view.raw.start_list_flash(file_id, line, started);
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(std::time::Duration::from_millis(16)).await;
            let going = this
                .update(cx, |this, cx| {
                    // An older flash stops once a newer one started.
                    if this.model.view.raw.list_flash.as_ref().is_none_or(|(_, _, at)| *at != started) {
                        return false;
                    }
                    let running = this.model.view.raw.list_flash_running(started, std::time::Instant::now());
                    cx.notify();
                    running
                })
                .unwrap_or(false);
            if !going {
                break;
            }
        })
        .detach();
    }

    /// Follow: the list at its last row.
    pub(crate) fn raw_list_to_end(&mut self) {
        let (_, rows) = self.raw_rows();
        if !rows.is_empty() {
            self.raw_gpui.scroll.scroll_to_item(rows.len() - 1, ScrollStrategy::Bottom);
        }
    }
}
