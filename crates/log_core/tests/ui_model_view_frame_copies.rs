//! What a frame must not copy or walk in the Raw View.
//!
//! Migrated from `log_gpui/tests/frame_copies_test.rs`. The caret check
//! compared the editor's rope lookup with the walk over every line; the rope
//! is the view layer (`log_gpui::rope`), so what stays in the model is the
//! walk, checked against known answers (`log_gpui` keeps the rope-equals-walk
//! comparison as a unit test of the rope). That the sections share the file's
//! Breaks and that the row of the current line is found by scanning once need
//! `AppModel` (`raw_sections`, `entry_of_line_ref`): join step J.

use log_core::raw_view::{line_and_byte, line_starts};

#[test]
fn the_caret_line_walk_gives_the_line_and_byte_of_every_cursor() {
    let lines = ["alpha", "", "bé\u{1F600}ta", "gamma", ""];
    let text = lines.join("\n");
    let starts = line_starts(&lines);
    let mut seen = 0;
    for cursor in (0..=text.len()).filter(|c| text.is_char_boundary(*c)) {
        let (line, byte) = line_and_byte(&lines, cursor).unwrap_or_else(|| panic!("cursor {cursor}"));
        // Lines are 1-based; the byte is within the line, found from its start.
        assert_eq!(starts[line - 1] + byte, cursor, "cursor {cursor}");
        assert!(byte <= lines[line - 1].len(), "cursor {cursor}");
        seen += 1;
    }
    assert!(seen > 10);
    assert_eq!(line_and_byte(&lines, 0), Some((1, 0)));
    assert_eq!(line_and_byte(&lines, 5), Some((1, 5)), "the end of a line is on that line");
    assert_eq!(line_and_byte(&lines, 6), Some((2, 0)), "an empty line");
    // Past the end of the lines: nothing.
    assert_eq!(line_and_byte(&lines, text.len() + 5), None);
}
