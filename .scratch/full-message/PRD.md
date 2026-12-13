# Every line shown in full

A row shows its line exactly as stored, all of it: what the file holds is what the user reads, and a Search Match anywhere in the line can be seen in the row (user, 2026-12-13: "nội dung có gì thì show full cái nấy, đây là nội dung cần phải đảm bảo chính xác"). No row text is cut or shortened with "…", to save time or memory or for any other reason.

Today the Main View and the Focus Pane are only as wide as 4000 characters of MESSAGE (`MAX_CHARS` in `crates/log_nsh/src/grid.rs`, used by `grid::content_width`). The rest of a longer line is in the row's text but hidden by the cell's `overflow_hidden`, and the sideways scroll stops before it. Search scans the whole line, so a row whose only Match lies past the 4000th character is found, marked on the ruler and jumped to, but the Match is never seen there: only the Inspector shows it.

Tickets are in `issues/`.
