## Why

Typing the same Search again (`timeout && payment`) means opening the history list from its icon every time. Search History already holds the entries; the fields only need to offer them while the user types.

_Trimmed on 2026-12-19 by `main-view-scope` (ADR-0040)._ This change first also proposed "Hide/Show a value from its cell" writing the Filter and "Saved Filters" per Log Format. Those parts are superseded: hiding noise from a cell is now the **Scope** (`Hide …`, lines outside it are not kept), focusing from a cell is `Focus on …` writing the Filter, and Saved Scopes replace Saved Filters — all in `main-view-scope`. Saved Filters for the Focus, if wanted, are another change. The change keeps its folder name so earlier references still resolve.

## What Changes

- **Completion in Search and Focus Find.** While the user types, the newest Search History entry that starts with the typed text (same Regex Switch) is shown greyed after the caret, and Tab or → at the end accepts it. The history list itself still opens only from its icon, and ↑/↓/Enter keep their meanings.

## Capabilities

### New Capabilities
_None._

### Modified Capabilities
- `search-history`: a new requirement covers inline completion from history while typing.

## Impact

- `search.rs` and `history.rs` in log_nsh: ghost completion; the Focus Find field likewise.
- No change to Search matching, to history recording, or to log_core.
