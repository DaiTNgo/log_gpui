# 03: Route: one chip per SSH Device; the route line ends in "This Mac →"

**Status:** needs-triage

## What happens

- `settings.rs` `route` makes one segment for "None (direct)" plus one per other SSH Device. With the screenshot's four it already fills the width; with twenty it wraps or overflows, and the user cannot search. A segmented control is for 2–5 fixed choices, not a list that grows.
- The line under it is built from `d.name`: `This Mac → {jump} → {name}`. In the dialog Name starts empty, so it shows "This Mac →" with nothing after the arrow (screenshot 2). It also shows the Device's label, not where it goes.

## What to build

- A dropdown (the menu style the Jump Server menu in the design's Risks refers to) with "None (direct)" first and the SSH Devices by name, each with its `user@host` faint; a filter when there are more than ~8.
- The route line from addresses: `This Mac → deploy@bastion → pi@10.0.0.5:22`; while Host is empty, the last hop is "(host)" in faint text, never nothing.
- A Device cannot be its own Jump Server, nor make a loop (already refused by `validate_chain`; say it in the menu by greying, not only at Save).
