# Less work to draw a row

A read of how the Main View and the Focus Pane draw a row (2026-12-13), after `nsh-smooth-scroll` 02–08 and 10. What is left on the app's side is work done around the text each time a row is bound: copies of the cell text, test ids sent to the platform in the app as shipped, Syntax Color worked out again, and the overview ruler made again. Each is small for one row; a jump of the scroll bar binds ~115 rows in a frame (ticket `nsh-smooth-scroll/10`), and a long line (`full-message/01` drops the 4000-character width cap) makes the copies and the Syntax Color as long as the line.

Not here: the engine's binds on a drag of the bar (nsh's, `nsh-smooth-scroll/11`). Never here: cutting or shortening a row's text (`full-message/PRD.md`: a row shows its line exactly and in full).

Nothing was measured for these tickets: each one measures before and after, with `cargo bench --bench frame_probe` (`nsh-smooth-scroll/09`) and, where it says so, with long lines.

Tickets are in `issues/`.
