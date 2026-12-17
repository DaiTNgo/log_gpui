## Why

Logcat is mostly noise: system tags such as `chatty`, `ActivityManager` or `BufferQueueProducer` bury the lines being looked for. Today a tag can be hidden only by opening the Filter section, adding the `tag` column, finding the value and stepping its checkbox to Hide. That is four steps for the most common action while reading Logcat. Every Logcat session also starts by hiding the same tags again, because a Filter is not kept across restarts and ADR-0005 removed every Filter preset. The user's own description of the ADB feature (the "OpenLog" spec, items 2.2 and 2.4) puts these two first among its complaints about other Logcat viewers.

## What Changes

- **Hide or show a value from its cell.** A right click on a cell of a Filterable Column, in the Main View or the Bottom View, opens the Line Menu with two more items: `Hide “chatty”` and `Show “chatty”`. Each item sets that Filter Value's Value State in the Filter, and Undo (⌘Z) takes it back. The Filter section stays the one place that holds and shows the conditions: the menu is only a shortcut into it, and the column is added to the section if it was not there. This reverses part of ADR-0005, which removed the quick menu on level and module values. It also reverses the rule that the Line Menu never filters.
- **Saved Filters.** The user can save the current Filter under a name, such as "Quiet system", and apply it again later from the Filter section's header. A Saved Filter belongs to a Log Format, like a Highlight Template: it is listed in every Log Space whose Log Format is that one, and it lasts across restarts. It holds the conditions of each column, but no Time Range. Applying a Saved Filter replaces the current conditions, and Undo takes that back. It is never applied by itself: a Log Space still opens with no Filter. This reverses ADR-0005's "no presets".
- **Completion in Search and Focus Find.** While the user types, the newest Search History entry that starts with the typed text is shown greyed after the caret, and Tab accepts it. The history list itself still opens only from its icon, and ↑/↓/Enter keep their meanings.
- A new ADR, 0036, records the two reversals of ADR-0005.

## Capabilities

### New Capabilities
- `saved-filter`: saving, listing, applying, overwriting and deleting named Filters per Log Format, and where they are stored.

### Modified Capabilities
- `log-filter`: the requirement "Không còn các điểm vào cũ" no longer forbids filter items in the Line Menu. A new requirement covers Hide and Show from a cell.
- `selection-menu`: the Line Menu gains `Hide “v”` and `Show “v”` when the click is on a cell of a Filterable Column. The Selection Menu stays without filter items.
- `search-history`: a new requirement covers inline completion from history while typing.

## Impact

- `crates/log_nsh/src/marks.rs`: `lines_menu` takes the cell under the pointer.
- `grid.rs` and `focus_pane.rs`: cells report their column on a right click.
- `right_dock.rs`: the Filter section header gets the Saved Filters menu, and the section scrolls to the changed column.
- `filter_hl.rs`: Hide, Show and applying a Saved Filter reuse the existing `Undo::Filter` step (`undo_point` and `w.did`).
- A new `saved_filter_store.rs`, stored as `saved_filters.json` next to `highlight_templates.json`, keyed like the Highlight Template store.
- `search.rs` and `history.rs`: ghost completion.
- `log_core::filter::FilterState` gains a way to take and replace its column conditions without the Time Range.
- Docs: `CONTEXT.md` (Line Menu, Filter, the new term Saved Filter) and `docs/adr/0036-…`.
- No change to log_core's filtering itself, to Search or to file formats.
