## Context

What a view of a Log Space is made of today (CONTEXT.md, ADR-0005, 0024, 0030, and the draft ADR-0040 of `main-view-scope`):

- **Scope** (change `main-view-scope`, not in main yet): which lines the Main View shows. Per Filterable Column each Filter Value / Custom Value is Off, Show or Hide (ADR-0024), MESSAGE "contains" texts, and the Sources ticks (SOURCE Hide). Kept across restarts; Saved Scopes per Log Format (`FormatKey`), one may be default (★). Its D14 already sketches this change: "one short text (TOML, with a header line naming the app and the Log Format) … one Undo step … reporting columns it does not have".
- **Filter**: the same `ColumnFilter` shape plus the **Time Range** (From/To, any time form a log line has, kept outside `FilterState` in `TabView.time_from/to`). `main-view-scope` (ADR-0040) makes a Log Space and each File View keep their Filter and Time Range across restarts, reversing ADR-0030; this branch's CONTEXT.md carries the same wording (identical lines, so the two branches merge cleanly). In the latest `main-view-scope` the Scope decides which lines are *kept* when each line is read; applying a pasted Scope therefore goes through that change's own "change the Scope" path (re-read), not a view toggle.
- **Search**: one Search Expression per Log Space (Phrases, `&&`, `||`, parentheses) or one regex with the Regex Switch; Search History is app-wide (`history.tsv`). A Phrase's color is a hash hue unless the user chose one (`#RRGGBB`, kept in the workspace state).
- **Highlight Rules**: per Log Space, following a Highlight Template of its Log Format until changed (●); on/off is the Log Space's own. They are **already** copied and pasted as text, one rule a line, `<color> <condition>` (`hl_template::to_clipboard_text` / `from_clipboard_text`, colors as `orange`, `red-strong`, `#336699`); paste joins the list (`merge_pasted`: a condition already there takes the pasted color) or replaces it; unreadable lines are counted as skipped.
- **Columns section**: one switch per column, kept by the Log Space; TIMESTAMP and MESSAGE always show.
- **MCP** (ADR-0025): read tools plus `run_command` behind Allow control; ADR-0030 sends MCP highlight tools to the Agent Tab. This change's `apply_view_settings` is an exception to both (D9).
- Regex in the app is the Rust `regex` crate (linear-time, no backtracking); Search builds it with `size_limit(1 << 20)`, Log Format with its own `SIZE_LIMIT`. `toml` 1.2 is already a dependency of `log_nsh` (commands.toml).

The user's wish (2026-12-19): share the way of looking at a log, not a link to a line; a text pasted into chat; the receiver pastes it onto their Log Space; columns they do not have are reported as skipped. It carries no log lines, so little risk of leaking data.

## Goals / Non-Goals

**Goals:**
- One text that, pasted on a colleague's Log Space of the same kind of log, makes it look and narrow the same way.
- The text reads well in Slack / Teams / a ticket, survives being quoted and re-typed, and is small.
- The receiver always sees what will change before anything changes, and gets it back with one ⌘Z.
- The pasted text can never do anything but set view conditions.

**Non-Goals:**
- Sharing log lines, Bookmarks, Markers, Text Highlights, Focus Tabs, Focus Find / Find Filter, column widths, Row Order, the scroll position or the current line ("link to a line" is a separate idea).
- Sharing a Log Format definition, a Reader Plugin, Devices, Remote Commands or files.
- A URL scheme / deep link (`loggpui://…`): it would let a link in a browser drive the app; text pasted by hand keeps a person in the loop.
- Syncing views between two running apps.
- Creating Highlight Templates or Saved Scopes automatically.

## Decisions

### D1. What the text holds — "what decides which lines I see and how they look"
The parts, each optional, each a TOML table:

| Part | Holds | Why in / out |
|---|---|---|
| `[scope]` | per column: values Show/Hide, Custom Values Show/Hide; MESSAGE texts Show/Hide | The overview the sender curated; the main thing a colleague wants. **SOURCE conditions are left out**: sources are names of the sender's files/devices (as Saved Scopes leave them out, main-view-scope D6). |
| `[filter]` | the same per column, plus `time_from` / `time_to` | The situation being looked at. The Time Range is in because a shared view is usually about one incident ("10:05–10:10"); it is written **as typed** and re-read on paste, so `-15m` stays relative (and the sheet says so). |
| `[search]` | `text`, `regex`, `colors` (only Phrases whose color the user chose) | The Search is half of what the Focus lists; the chosen colors are what makes "the red one" mean the same thing in a call. Generated hues need nothing: they are a hash of the Phrase, the same on every machine. |
| `[highlights]` | `rules` in order (the existing one-line form), `off` rules marked, `template` name as information | How the view looks. On/off is included because the sender may have switched off a noisy rule and the view should look the same. |
| `[columns]` | `hidden` = columns switched off | Cheap, and part of "looks the same"; widths are not (font, screen and Density differ). |

Not included: the Find Filter and Focus Find (per Focus Tab, transient), Text Highlights (Project-level and made from selected log text, so the most likely to carry data), Bookmarks/Markers (they point at lines of the sender's files), Value Colors (app-wide, deterministic anyway).

*Alternatives:* only Filter + Search (rejected: Highlights and Scope are what people spend time building); everything in the session state (rejected: leaks paths and line data, and most of it means nothing on another machine).

### D2. Format: TOML, version 1, a recognisable first line
```toml
# log_gpui view settings · paste with ⌘V on a Log Space
[view]
version = 1
format = "Android logcat"
parts = ["scope", "filter", "search", "highlights", "columns"]

[scope]
TAG.hide = ["chatty", "Choreographer"]
MESSAGE.hide_contains = ["heartbeat ok"]

[filter]
LEVEL.show = ["E", "F"]
TAG.show_contains = ["Payment"]
time_from = "10:05:00"
time_to = "10:10:00"

[search]
text = "timeout && payment"
regex = false
colors = { timeout = "#E5484D" }

[highlights]
template = "Crash triage"
rules = [
  "red-strong LEVEL = E",
  "orange timeout && payment",
  "off blue GC_",
]

[columns]
hidden = ["PID", "TID"]
```
- **Why TOML over JSON**: no quotes on keys, one condition per line, comments allowed, reads like settings in a chat; diffs well in a ticket; the crate is already used. JSON's only gain (every tool reads it) does not matter for a text read by this app and by eyes. YAML rejected: indentation breaks when chat apps re-wrap, and its implicit typing (`no`, `1.0`) turns values into the wrong thing.
- **Keys**: a column is written by its Column Header name (as the Log Format names it). Per column the keys are `show`, `hide` (Filter Values, exact, case-insensitive as Filter Values are) and `show_contains`, `hide_contains` (Custom Values). Value States map one-to-one (ADR-0024); Off values are not written.
- **Highlight rules reuse the existing line form** (`<color> <condition>`), so a rules list copied from the Highlights section and the `rules` array say the same thing and share one parser. A rule switched off starts with the word `off`.
- **Version**: `view.version` is one integer. New optional keys do not change it; a reader ignores keys it does not know and lists them in the sheet ("Not understood: `[bookmarks]`"). A change of meaning raises it; a text with a higher version than the app knows is refused with "Made by a newer version of the app" (nothing applied), because guessing at a changed meaning could narrow the view wrongly and silently.
- **Size**: a typical text is 10–30 lines, 300–1,200 bytes — one Slack code block, well under Slack's ~4,000-character comfortable message size (its hard limit is 40,000). The copy sheet shows the size and warns above 4,000 characters ("long for chat; untick a part").
- **Survives chat**: the reader first strips code fences (```` ``` ````, `~~~`), a leading `> ` quote on every line, a leading/trailing blank, non-breaking spaces and zero-width characters, and turns typographic quotes (“ ” ‘ ’) into ASCII — the usual damage from Slack, Teams, Outlook and macOS smart quotes. Copy writes plain text without fences; the user adds them in chat if they like.

### D3. Copy — whole, or one part
- **Where (decided 2026-12-19): the right-click menu on an empty place of any Side Panel of a log tab** (Scope, Filter, Highlights, Columns — whichever panel is shown), plus the Command Palette. Every Side Panel's empty-place menu has the same three items, so the user never has to remember which panel holds them:
  - **Copy <this panel> as View Settings** — only that panel's part (Scope, Filter with its Time Range, Highlights, or Columns), no sheet.
  - **Copy View Settings…** — the sheet with every part.
  - **Paste View Settings…** — the Paste sheet (D4).
  The Highlights panel keeps its own items (Copy all, Paste, Paste and replace all, bare rule lines) above a separator, then these three. Why the Side Panels: they are where the Scope, Filter, Highlights and columns are built and seen, so copying a view happens next to it, and an empty-place menu is already how the Highlights panel copies rules. No entries in the tab menu or the sidebar's Log Space menu (confirmed by the user, 2026-12-19): they would clutter those menus, and what is copied is what the right sidebar shows, so its own context menu is the place.
- **Copy View Settings… sheet**: one checkbox per part that is not empty (all ticked), the exact text below, its size, and **Copy**. Why a sheet and not a straight copy: Filter Values, Custom Values and Search texts **are** taken from log lines (a request id, a user name, an IP), so "no log data" is only mostly true; the user should see what leaves before it is on the clipboard. The ticks are remembered for the next copy.
- **One part, no sheet**: the panel's "Copy <panel> as View Settings" item above, and Commands "View: Copy Scope as View Settings", "… Filter …", "… Search …", "… Highlights …", "… Columns …" (the Search has no panel, so its one-part copy is the Command, or the sheet). These copy the text with only that part (`parts = ["scope"]`), toast "Copied the Scope as View Settings". The existing Highlights "Copy all" (bare lines) stays as it is.
- The view copied is the one shown: a Log Space's tab, or a File View with its own Filter.

### D4. Paste — recognise, preview, choose, one Undo
- **Recognise**: ⌘V while the keyboard is in the Main View or the Bottom View rows (never in a text field, where ⌘V pastes text) reads the clipboard; if, after D2's clean-up, it parses as TOML with a `[view]` table holding `version`, the Paste sheet opens; otherwise ⌘V does what it did before. Also "Paste View Settings…" in every Side Panel's empty-place menu and the Command Palette, which says "The clipboard holds no view settings" when it does not. The app never reads the clipboard on its own (on focus or on a timer): a clipboard can hold passwords.
- **The Paste sheet** lists, per part present, one row: a checkbox (ticked), a Replace / Add choice, and what will change in words, before → after ("Filter · LEVEL: show E, F (now: nothing)", "Search: `timeout && payment` (now: `panic`)", "Highlights: +3 rules, 1 recolored"). Below: what will be skipped and why (D5), lines not understood, and a Log Format note. **Apply** applies the ticked parts; **Cancel** changes nothing.
- **Replace or Add, per part, with defaults that fit what each part is for:**
  - Scope: **Add** — the receiver's Scope is their curated noise list; the sender's hides join it. Replace is one click away.
  - Filter (and Time Range): **Replace** — it is one situation; ANDing two situations usually lists nothing and looks like a bug.
  - Search: **Replace** only (there is one expression).
  - Highlights: **Add** — `merge_pasted`, as the Highlights section's Paste already does; Replace = "Paste and replace all".
  - Columns: **Add** — the listed columns are hidden, nothing is shown that the receiver hid.
  - Add on a column: values are joined; when the same value has another state in the pasted text, the pasted state wins and the sheet lists it ("TAG `Payment`: Show → Hide").
- **One Undo step** for everything applied, with a toast "Applied view settings · 2 skipped" and **Undo**; ⌘Z restores Scope, Filter, Time Range, Search, Highlights (and their Template link) and columns together.
- Applying a Search writes a Search History entry, as Enter does (it is a valid expression that was used).
- The Bottom View opens if a Filter or Search was applied and it was hidden (as a first Filter condition does).

### D5. Different Log Format, missing columns, missing values
- **Log Format differs** (`view.format` is not the Log Space's format name): a note on top of the sheet, "Made for *Android logcat*; this Log Space reads with *nginx access*". Nothing is refused for that alone: columns are matched by name, so two formats sharing `LEVEL` still work. The format name is information, never used to pick or change a format.
- **Column not there**: its conditions (in any part) are skipped and listed "Skipped: column `PID` — not in this log". A Highlight Rule whose condition fails to read against the receiver's columns is skipped the same way (as `from_clipboard_text` does today). Hidden columns that do not exist are ignored silently (nothing to hide).
- **Column there but not filterable** (above 1,000 distinct values, ADR-0005): Custom Values apply (they need no list); exact values are skipped with "too many values".
- **Value not seen in this log**: kept and applied (a live log may show it later; Saved Scopes keep such values too) and listed as "not seen yet" in the sheet, so the receiver understands why nothing changed.
- **Time Range that cannot be read** in this log's time forms: skipped with the reason; a relative bound (`-15m`) is noted "relative to the newest line here".
- **Regex that does not compile** (or is over the size limit, D8): the Search part is skipped with the regex error.
- **Phrase colors** for Phrases not in the pasted expression are ignored; a pasted color replaces the receiver's chosen color for that Phrase only when the Search part is applied (it is part of how that Search reads), and the sheet lists it.

### D6. Highlight Template with the same name
- Paste never creates, renames or changes a Highlight Template (ADR-0030: Templates change only from a Log Space by the user, and a template appearing because someone pasted in chat would clutter Settings ▸ Log Formats).
- The applied list follows the existing rules: if after applying it equals (on/off aside) the Log Space's current Template, it still follows it; otherwise it is the Log Space's own (●).
- If `highlights.template` names a Template of the receiver's format **and** the resulting list equals it, the Log Space **follows that Template** (the existing "same list follows again" rule, extended to a Template named in the text). The sheet says "Matches your Template *Crash triage* — will follow it".
- Same name, different rules: own list (●), and the sheet says "Differs from your Template *Crash triage*"; the receiver can then use the Highlights section's existing "Save into template" / "Save as new template" (its name field is pre-filled with the pasted name, "Crash triage 2" if taken).

### D7. Saved Scope
Paste does not save a Saved Scope by itself: naming and keeping it per format is the receiver's decision, and an automatic one would turn every shared snippet into a lasting preset. When the Scope part was applied, the toast has **Save as Saved Scope…**, which opens the Scope section's existing save field with the format name pre-filled. Same for the default (★): never set by paste.

### D8. Safety — the text is data
- **Strict schema**: the text is parsed by `toml` into fixed structs (`serde`, unknown keys collected for the report, never acted on). There is no key that names a file, path, Device, host, command, URL, plugin, Log Format definition or setting; adding one later is out of this change's version. Nothing in the text is ever passed to a shell, the Terminal, a Remote Command, `open`, or a file dialog.
- **The user's paste always goes through the sheet.** The other path is MCP `apply_view_settings` (D9), which the user decided (2026-12-19) needs no extra permission; it is still parsed, limited and reported exactly like a paste, and is one Undo step.
- **Limits** (checked before anything else; over a limit the paste is refused with the limit named, nothing partial): text ≤ 64 KiB; ≤ 64 columns per part; ≤ 500 values per column; ≤ 200 Highlight Rules; any string ≤ 1,000 characters; Search text ≤ 4,000 characters; nesting as the schema allows only. These sit far above any hand-built view (Filter lists ≤ 1,000 values per column by design) and far below what could slow the app.
- **ReDoS**: the app's regex engine is Rust `regex`, which matches in time linear in the input and has no backtracking, so the classic catastrophic patterns (`(a+)+$`) cannot hang a scan. What remains is a regex that compiles into a huge automaton: pasted regexes (Search with the Regex Switch, and any regex a Highlight condition may hold) are built with the same `size_limit(1 << 20)` and a `dfa_size_limit` as Search, and a refusal skips that part with the error. A Search Expression without Regex is Phrases and operators, matched by the existing scanner; its cost is bounded by the length limit. Scanning a big file with the pasted Search is the same work as typing it, off the UI thread and progressive (ADR-0014).
- **Spoofing**: control characters, bidi overrides (U+202A–202E, U+2066–2069) and zero-width characters inside values are shown escaped in the sheet (`\u{202E}`), so a value cannot look like another; NUL is refused.
- **Copy side**: the sheet's preview (D3) is the privacy control; nothing beyond the listed parts is ever written.

### D9. Agents (MCP)
- `get_view_settings` (read level): `space` (default: the shown Log Space), `parts` (default all) → the text as Copy would write it, plus the same data as JSON. Lets an agent explain "what am I looking at" or hand a view to the user.
- `apply_view_settings` — **decided 2026-12-19: the agent may apply onto the Log Space with nothing blocking it.** Usable whenever the MCP Server is on, without Allow control; every part (Scope, Filter, Time Range, Search, Highlights, columns) goes straight onto the named Log Space, Highlights included (into the Log Space's own list, not the Agent Tab — a deliberate exception to ADR-0030's "MCP highlight tools act on the Agent Tab"). Takes `space`, `text`, `parts`, per-part `mode` (replace/add, D4 defaults) and an optional `dry_run` that returns the sheet's report and changes nothing. It applies as one Undo step with a toast "An agent applied view settings · Undo" so the user can see and take it back. What still holds is the same as for a user's paste, not an agent restriction: the schema and size limits (D8), and that a paste never creates or changes a Highlight Template or a Saved Scope (D6, D7) — the Log Space follows a same-named Template only when the rules are identical, as for the user.
- *Alternative:* a `run_command` with the text as argument (rejected: the report would be lost, and Commands take no long arguments).

### D10. Where the code goes
- `log_core::view_settings` (pure, unit-tested): `ViewSettings { version, format, scope, filter, time, search, highlights, columns, unknown }`, `to_text`, `from_text` (clean-up D2, limits D8, parse), and `plan(current, pasted, choices, columns) -> Plan { changes, skipped, notes }` that the sheet, the apply and MCP `dry_run` share. Uses `filter::ColumnFilter`; Highlight lines stay strings here and are read by `log_nsh::hl_template::from_clipboard_text` against the columns (it needs the palette and the rule parser).
- `log_nsh`: menus and Commands, the Copy sheet, the Paste sheet, the ⌘V hook on the Main View, the apply as one Undo step, MCP tools.
- Scope part compiled only once `main-view-scope` is in; before that, `[scope]` is not written and a pasted one is listed "not supported in this version".

## Risks / Trade-offs

- [Values in the text are log data (ids, names, IPs)] → the Copy sheet shows the exact text and ticks per part; documentation says "conditions, not lines" rather than "no data".
- [A shared Filter silently hides lines the receiver needed] → the sheet shows before → after; Filter defaults to Replace with the old one restored by ⌘Z; the Filter chip shows it's on.
- [Chat apps mangle the text] → tolerant clean-up (D2); a parse error names the line ("line 7: expected a string").
- [Column names differ between formats (`level` vs `LEVEL`, `tag` vs `TAG`)] → matched case-insensitively; other renames are skipped and listed. Aliases between formats are not attempted (Open Question 3).
- [Same name, different meaning (`TAG` in logcat vs a custom format)] → the Log Format note warns; the user decides in the sheet.
- [Version churn] → additive keys never bump the version; only a change of meaning does.
- [⌘V on the Main View surprises a user who meant to paste text] → it only reacts when the clipboard is View Settings Text and the keyboard is not in a text field, and it opens a sheet, never applies directly.

## Migration Plan

New feature; nothing stored changes. The existing Highlights "Copy all / Paste" keep their bare-line text. Rollback: remove the menus and Commands; no data to migrate.

## Open Questions

All answered by the user on 2026-12-19; kept here as the record.

1. ~~Time Range~~ — **decided 2026-12-19**: ticked by default in the Copy sheet when set.
2. ~~Hidden columns~~ — **decided 2026-12-19**: part of the default.
3. ~~Column aliases~~ — **decided 2026-12-19**: case-insensitive name match only, no alias table.
4. ~~Paste defaults~~ — **decided 2026-12-19**: keep Scope Add, Filter Replace, Search Replace, Highlights Add, Columns Add.
5. ~~Text Highlights~~ — **decided 2026-12-19**: left out (not even opt-in).
6. ~~Filter across restarts~~ — **decided 2026-12-19**: kept across restarts, as ADR-0040 says; CONTEXT.md updated here to match.
7. ~~Agent apply target~~ — **decided 2026-12-19**: the agent applies onto the Log Space with nothing blocking it (no Allow control, Highlights into the Log Space's list); D9.
