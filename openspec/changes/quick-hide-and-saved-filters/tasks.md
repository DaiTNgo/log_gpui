_Trimmed on 2026-12-19 by `main-view-scope`: the Hide/Show-from-a-cell, Saved Filters and ADR-0036 tasks are gone; that work is in `main-view-scope`._

## 1. Completion from Search History

- [ ] 1.1 Check whether nsh's `input()` can draw a suffix after the value; if it cannot, draw a measured overlay (`text_metrics`). Record which one was used in design.md.
- [ ] 1.2 `history.rs`:
  - Add `suggest(which, typed, regex) -> Option<String>`: the newest entry with the same switch, starting with `typed` (Unicode lowercase), and longer than it.
  - Add unit tests: newest wins, regex mismatch, equal text.
- [ ] 1.3 `search.rs` and the Focus Find field:
  - Show the suffix while the caret is at the end, nothing is selected and the list is closed.
  - Tab and → accept it; Esc hides it until the text changes.
  - When there is no suggestion, Tab, →, ↑, ↓ and Enter keep their meanings.

## 2. Tests

- [ ] 2.1 Add a log_nsh UI test for completion: type `tim` with history `timeout`; the ghost shows; Tab completes; ↓ still goes to the next Match; a regex entry is not suggested while Regex is off.
- [ ] 2.2 Run only that test plus `--lib -- history` in log_nsh.
