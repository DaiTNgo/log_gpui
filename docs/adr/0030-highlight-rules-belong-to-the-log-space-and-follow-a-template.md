# 0030. Highlight Rules Belong to the Log Space and Follow a Template; the Filter Is Not Kept

_Partly superseded by ADR-0040: the Filter, with its Time Range, is kept per Log Space and File View across restarts, since it narrows only the Focus. Search is still not kept. The Highlight Rules part stands._

## Context

Highlight Rules belonged to the Project: every Log Space of it shared one list. That suited Log Spaces of one Log Format and failed the others: a Project holding logcat and nginx spaces mixed both sets of rules in one list, most of them dimmed in any one space, and two spaces of the same format could not be read with different rules. The Filter, on the other hand, was kept per Log Space across restarts, though it is the question of one investigation and is rarely wanted again days later.

On 2026-12-15 the user asked for rules that can be shared when the format is the same, kept apart when it is not, and kept apart on purpose even for the same format.

## Decision

**Highlight Rules belong to the Log Space.** Each Log Space has its own list, kept across restarts.

**Highlight Templates, per Log Format, for the whole app.** A Template is a named list of rules kept under one Log Format (or Auto-detect) and managed in Settings ▸ Log Formats. A Log Space follows a Template, the format's default (★) when it is opened, until it is changed from it: adding, removing, editing, recoloring or reordering a rule copies the list into the Log Space (marked ●). Switching a rule on or off is the Log Space's own and never changes it from its Template. A changed Log Space can go back, save into the Template (changing every Log Space that follows it, undoable) or save as a new Template, and is told when its Template changes, with a diff to take rules from one by one. Rules are copied and pasted between Log Spaces as text.

**The Filter is not kept across restarts.** A Log Space, and each of its File Views, keeps its Filter and Time Range while the app runs, also with its tabs closed, and opens with none after a restart. There are no Filter Templates.

Text Highlights stay with the Project; Value Colors stay app-wide. Agents have their own Highlight Rules in an Agent Tab, starting as the user's Log Space has them, and never change a Template.

## Considered Options

- **Layers** (rules of the format plus rules of the Log Space, shown together): mixes well for Highlights, but a shared Filter condition hiding lines in another space is a trap, and the order between layers needs its own rules.
- **Live shared sets / linked spaces** (editing in a space edits the set): one quick tweak for one investigation silently repaints every other space. Rejected in favour of copy-on-change.
- **Templates for the Filter too**: the user judged a kept Filter not worth it; dropping it removes a source of "why are lines missing after restart".

## Consequences

Existing Project lists are copied into each Log Space as its own list; a Project with rules and no Log Space gets them as a Template under Auto-detect, named after the Project. The MCP highlight tools act on the Agent Tab's list, not the Project's.
