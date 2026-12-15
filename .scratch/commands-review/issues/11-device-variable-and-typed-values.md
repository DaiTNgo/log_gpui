# 11: A Device Variable silently takes a value's place: what is typed lands elsewhere

**What to build:** The user always sees which values a command will ask on a Device, and a typed word never lands in a value they did not mean.

**Blocked by:** None

**Status:** resolved

Found by reading the code at 6766d54 (`engine::spec_on`, ticket 02).

- Words typed go, in order, to the values the Device does not fill. `/tail <service> <lines>` on a Device with `service = api`: the user types `/tail web 50` (as the list shows them) and gets `lines = web`, `50` dropped, no word said.
- The `/` list, the pins, the chip tooltips and the Commands dock still show `<service> <lines>` on that Device (`terminal.rs` ~822/879/895, `commands/dock.rs:358`), so the list tells the user to type what will be ignored.
- The other way: on a Device without `log_dir`, the user is asked "log_dir" with no hint that a Device Variable would fill it; the Commands tab form lists `log_dir` as a value to type with no word on which Devices fill it.

Smallest fix: show the values of the Device it runs on (`spec_on`) wherever values are shown; a typed word more than the values left is an error ("prod-2 fills service: type /tail <lines>"); in the form, mark a value "filled on prod-1, prod-2" when Devices have it.

- [ ] Every place that shows a command's values shows them for the Device it would run on
- [ ] Too many words say which value the Device fills, and nothing runs

## Comments

2026-12-15, agent: merged in c7c5d2be. The `/` list, pins, tooltips and `/help` show the values left on that Device; the dock and the form say which Devices fill a value ("filled on prod-1, prod-2; asked elsewhere"). A word too many runs nothing and says why ("prod-2 fills <log_dir>: type /tail <service> <lines>"), in the Terminal, the Commands tab and MCP.
Left open: no headless test types too many words through the UI (unit tests only); MCP `list_commands` shows the full args.
