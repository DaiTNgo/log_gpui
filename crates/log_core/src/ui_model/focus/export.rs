//! Taking the lines the Focus Pane lists out as text.

use crate::focus::FocusRow;
use crate::rows::Rows;
use crate::ui_model::view::RawSection;

/// The lines the open Focus Tab lists (`pane_rows`), as text to take out:
/// each one's stored text in view order, the Continuation Lines of a listed
/// line with it, one per line. With `named` (a Log Space of several files
/// whose Focus Pane shows the Source Column) each line starts with its
/// file's name. `sections` are those of the Raw View, read for Raw rows.
/// Also how many lines the text holds.
pub fn focus_pane_export<R: Rows + ?Sized>(
    rows: &R,
    pane_rows: &[FocusRow],
    sections: &[RawSection],
    named: bool,
) -> (String, usize) {
    let mut text = String::new();
    let mut count = 0;
    let mut push = |source: Option<&str>, line: &str| {
        if let Some(name) = source.filter(|_| named) {
            text.push_str(name);
            text.push_str(": ");
        }
        text.push_str(line);
        text.push('\n');
        count += 1;
    };
    let mut taken_until = 0usize;
    for row in pane_rows {
        match *row {
            FocusRow::Entry(ix) if ix >= taken_until => {
                let Some(entry) = rows.get(ix) else { continue };
                push(rows.source(ix), &entry.raw_line);
                // Its Continuation Lines follow it.
                let mut next = ix + 1;
                while let Some(more) = rows.get(next) {
                    if more.has_time || more.parent.is_none() || rows.file_id(next) != rows.file_id(ix) {
                        break;
                    }
                    push(rows.source(next), &more.raw_line);
                    next += 1;
                }
                taken_until = next;
            }
            FocusRow::Entry(_) => {}
            FocusRow::Raw { section, line } => {
                if let Some(s) = sections.get(section) {
                    if let Some(text) = s.lines.get(line) {
                        push(Some(s.display_name.as_str()), &text);
                    }
                }
            }
        }
    }
    (text, count)
}
