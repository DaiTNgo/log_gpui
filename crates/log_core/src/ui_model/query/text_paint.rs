//! What the views need to paint Text Highlights and Value Colors, worked
//! out once per frame. Which Field Columns get a Value Color is told from a
//! sample of the rows already read, taken a little more each frame until it
//! is full, so a frame never reads a file. Moved from
//! `log_gpui::app::text_paint`.

use super::State;
use crate::model::FieldKey;
use crate::palette::Tone;
use crate::space_view::ParsedFile;
use crate::text_highlight::{HighlightMatcher, TextHighlight};
use crate::value_color::{FieldSampler, ValueColors, hues_to_avoid};
use crate::view_data::ViewData;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Rows looked at, at most, to tell the kind of each Field Column.
const SAMPLE_ROWS: usize = 4096;

/// The sample of the open view's Field Columns, and what it was taken for.
#[derive(Debug, Clone, Default)]
pub struct ValueSample {
    /// The view (tab, rows epoch and Field Columns) the sample is of.
    key: String,
    /// Rows looked at so far, from the first.
    rows: usize,
    sampler: FieldSampler,
}

/// What `refresh_text_paint` reads.
pub struct TextPaintInputs<'a> {
    pub highlights: &'a [TextHighlight],
    pub show_value_colors: bool,
    /// The Field Columns of the view.
    pub fields: Vec<FieldKey>,
    /// Names the view the sample is of: tab, rows epoch and fields.
    pub sample_key: String,
    pub view: &'a ViewData,
    pub parsed: &'a HashMap<String, ParsedFile>,
    pub tone: Tone,
}

impl<P> State<P> {
    /// Work out the paint state of Text Highlights and Value Colors for this
    /// frame. Called before the views draw.
    pub fn refresh_text_paint(&mut self, inputs: TextPaintInputs<'_>) {
        self.th_matcher = Arc::new(HighlightMatcher::new(inputs.highlights));
        self.value_colors = if inputs.show_value_colors {
            let fields = self.sample_value_fields(&inputs);
            let avoid = hues_to_avoid(self.th_matcher.colors(), inputs.tone);
            Some(Arc::new(ValueColors { fields, avoid, tone: inputs.tone }))
        } else {
            None
        };
    }

    /// The Field Columns that get a Value Color, sampling a few more rows of
    /// the view when the sample is not full yet.
    fn sample_value_fields(&mut self, inputs: &TextPaintInputs<'_>) -> HashSet<FieldKey> {
        let fields = &inputs.fields;
        if self.value_sample.key != inputs.sample_key {
            self.value_sample = ValueSample { key: inputs.sample_key.clone(), ..Default::default() };
        }
        let sample = &mut self.value_sample;
        if !fields.is_empty() && !sample.sampler.is_full(fields) && sample.rows < SAMPLE_ROWS {
            let rows = inputs.view.bind(inputs.parsed);
            let end = rows.len().min(SAMPLE_ROWS);
            while sample.rows < end {
                // A row not read yet stops the sample until a later frame.
                let Some(entry) = rows.cached(sample.rows) else { break };
                sample.sampler.add(&entry, fields);
                sample.rows += 1;
            }
        }
        sample.sampler.colored()
    }
}
