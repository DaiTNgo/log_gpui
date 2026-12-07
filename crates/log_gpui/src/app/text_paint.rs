//! Logic: what the views need to paint Text Highlights and Value Colors,
//! worked out once per frame (`log_core::ui_model::query::text_paint`). Which
//! Field Columns get a Value Color is told from a sample of the rows already
//! read, taken a little more each frame until it is full, so a frame never
//! reads a file.

use super::AppView;
use gpui::Context;
use log_core::ui_model::query::text_paint::TextPaintInputs;

pub use log_core::ui_model::query::text_paint::ValueSample;

impl AppView {
    /// Work out the paint state of Text Highlights and Value Colors for this
    /// frame. Called while rendering, before the views draw.
    pub fn refresh_text_paint(&mut self, cx: &mut Context<Self>) {
        let tone = self.tone(cx);
        let highlights = self.text_highlights().to_vec();
        let show_value_colors = self.model.workspace.workspace_state.show_value_colors;
        // Only read while Value Colors are on.
        let (fields, sample_key) = if show_value_colors {
            let fields = self.model.settings.column_layout.fields.clone();
            let key = format!("{:?}|{}|{:?}", self.active_target(), self.model.workspace.rows_epoch, fields);
            (fields, key)
        } else {
            (Vec::new(), String::new())
        };
        let m = &mut self.model;
        m.query.refresh_text_paint(TextPaintInputs {
            highlights: &highlights,
            show_value_colors,
            fields,
            sample_key,
            view: &m.workspace.view,
            parsed: &m.workspace.parsed_files,
            tone,
        });
    }
}
