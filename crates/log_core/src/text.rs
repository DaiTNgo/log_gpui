//! The text of a log line, cheap to clone.

/// A line's text (or a stretch of it): stored inline up to 23 bytes, else
/// shared, so a clone never copies the text.
pub type Text = smol_str::SmolStr;
