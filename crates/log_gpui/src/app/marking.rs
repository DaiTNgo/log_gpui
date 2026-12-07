//! Logic: Markers painted on text, in the Parsed View. A Marker belongs to a
//! line of a file, so it shows in the Raw View and in every Log Space or File
//! View holding that file.

use super::AppView;
use crate::marker::TextMarker;
use log_core::ui_model::ports::RawPort;
use crate::palette::HighlightColor;
use crate::workspace::log_space::LogFile;
use gpui::Context;

pub use log_core::ui_model::view::marking::LinePiece;

impl AppView {
    /// The file a row of the open view belongs to.
    pub(crate) fn file_id_of_entry(&self, entry_ix: usize) -> Option<String> {
        self.model.file_id_of_entry(entry_ix)
    }

    /// Run `f` on the stored file `file_id` of the active project.
    pub(crate) fn with_file_mut<R>(&mut self, file_id: &str, f: impl FnOnce(&mut LogFile) -> R) -> Option<R> {
        self.model.with_file_mut(file_id, f)
    }

    /// Put the stored Markers on the rows of the open view again.
    pub fn reapply_markers(&mut self) {
        RawPort::reapply_markers(&mut self.model);
    }

    /// The pieces of the text selection, one per line that has selected text.
    pub fn selection_pieces(&self) -> Vec<LinePiece> {
        self.model.selection_pieces()
    }

    /// Paint the selected text with `color`: one Marker on each line. The
    /// color becomes the newest of the Recent row.
    pub fn mark_selection(&mut self, color: HighlightColor, cx: &mut Context<Self>) {
        if self.model.mark_selection_apply(color) {
            self.schedule_session_save(cx);
        }
        cx.notify();
    }

    /// The Marker under a byte of a row, if any.
    pub fn marker_under(&self, vis_pos: usize, byte: usize) -> Option<TextMarker> {
        self.model.marker_under(vis_pos, byte)
    }

    /// The key of the Text Highlight painting a byte of a row, if any.
    pub fn text_highlight_under(&self, vis_pos: usize, byte: usize) -> Option<String> {
        self.model.text_highlight_under(vis_pos, byte)
    }

    /// Remove the whole Marker under a byte of a row.
    pub fn remove_marker_under(&mut self, vis_pos: usize, byte: usize, cx: &mut Context<Self>) {
        let Some(removed) = self.model.remove_marker_under_apply(vis_pos, byte) else { return };
        if removed {
            self.schedule_session_save(cx);
        }
        cx.notify();
    }

    /// Give the Marker under a byte of a row another color.
    pub fn recolor_marker_under(
        &mut self,
        vis_pos: usize,
        byte: usize,
        color: HighlightColor,
        cx: &mut Context<Self>,
    ) {
        let Some(changed) = self.model.recolor_marker_under_apply(vis_pos, byte, color) else { return };
        if changed {
            self.schedule_session_save(cx);
        }
        cx.notify();
    }

    /// Remember a color as the newest of the Recent row.
    pub fn note_recent_color(&mut self, color: HighlightColor) {
        RawPort::note_recent_color(&mut self.model, color);
    }
}
