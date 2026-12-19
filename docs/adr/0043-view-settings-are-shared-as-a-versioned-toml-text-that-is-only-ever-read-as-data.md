# 0043. View Settings Are Shared As A Versioned TOML Text That Is Only Ever Read As Data

_Proposed (change `share-view-settings`; every open question answered 2026-12-19). Builds on the draft ADR-0040 (Scope / Filter) and on ADR-0030 (Highlight Rules per Log Space, copied as text). Numbers 0038–0042 are taken by other branches._

## Context

People debugging together want to hand each other the way they are looking at a log — the noise they hid, the values they filter on, what they search for, how lines are colored — not a link to one line. Until now each of those had to be rebuilt by hand on the other side; only Highlight Rules could be copied, as bare lines. `main-view-scope` (D14) set the direction: one short text for chat, pasted onto a Log Space with one Undo step, columns that are not there reported as skipped.

## Decision

**One text, five optional parts.** Copy View Settings writes the Scope (without SOURCE conditions), the Filter with its Time Range (as typed), the Search with its Regex Switch and the Phrase colors the user chose, the Highlight Rules in their existing one-line form (switched-off ones marked, the followed Template's name as information), and the hidden columns. Never log lines, files, Devices, commands, Log Formats, Bookmarks, Markers or Text Highlights.

**TOML, version 1.** A `[view]` table with `version`, `format` and `parts`; columns by their Column Header name with `show` / `hide` / `show_contains` / `hide_contains`. New optional keys keep the version; a reader ignores and lists keys it does not know; a higher version is refused. The reader strips what chat apps add (code fences, quote markers, smart quotes, invisible spaces).

**A person sees it both ways.** Copy shows the exact text, part by part, before it reaches the clipboard (values in it can be log data). Paste — ⌘V on a view when the clipboard is such a text, or the Paste View Settings Command — always opens a preview: before → after per part, Replace or Add per part (Scope, Highlights and Columns add; Filter and Search replace), what is skipped and why, a note when the Log Format differs. Apply is one Undo step.

**Paste never creates lasting things.** No Highlight Template is created or changed (the Log Space follows a same-named Template only when the rules are identical), no Saved Scope is saved or made default; the toast offers "Save as Saved Scope…".

**The text is data.** It is parsed into a fixed schema; nothing in it is ever run, opened, sent to a Terminal, Device or plugin. Size limits are checked before anything else. Pasted regexes go through the Rust `regex` engine (linear time, no backtracking, so no catastrophic ReDoS) with the same compile size limit as Search. Control and bidi characters are shown escaped.

**Agents** read with `get_view_settings` and apply with `apply_view_settings` straight onto the Log Space, with nothing blocking them (decided by the user, 2026-12-19): no Allow control, and Highlight Rules go into the Log Space's own list — an exception to ADR-0030, which sends MCP highlight tools to the Agent Tab, and to ADR-0025's rule that only `run_command` changes what the user sees. The apply is one Undo step with a toast, `dry_run` returns the preview report, and the schema, limits and "no Templates or Saved Scopes created" rule apply as for a user's paste.

## Considered Options

- **JSON**: every tool reads it, but quoted keys and braces read poorly in chat; nothing but this app and people read the text. Rejected.
- **YAML**: breaks when chat re-wraps indentation, and implicit typing changes values. Rejected.
- **A deep link / URL scheme**: lets any web page drive the app with a click. Rejected; pasting keeps a person in the loop.
- **Apply directly on paste, no preview**: faster, but a shared Filter can hide lines silently. Rejected.
- **Auto-create a Template / Saved Scope from the text**: turns every snippet into a lasting preset and clutters Settings. Rejected.
- **Include everything in the session state**: leaks paths and line data and means nothing elsewhere. Rejected.

## Consequences

- One `log_core::view_settings` module serves Copy, Paste, its preview and the MCP tools.
- Column names are the contract: views of different Log Formats share what they name alike, and the rest is listed as skipped.
- The Scope part depends on `main-view-scope`; until it lands, it is not written and is listed as not supported.
- Adding a part later is additive (no version change); changing a meaning raises the version and old apps refuse rather than guess.
