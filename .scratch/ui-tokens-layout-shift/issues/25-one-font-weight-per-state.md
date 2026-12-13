# 25: One font weight whether chosen or not

**What to build:** The rule set for tabs on 2026-12-13 (one weight, active or not) holds in the tab bar and the Bottom View, but five other places still make the chosen item bolder, which changes its width.

**Blocked by:** none

**Status:** resolved

- `left_dock.rs:329`: a Log Space's name is 600 while its tab shows, 400 otherwise; the faint text after it shifts 3 to 6 pt on a tab switch
- `devices/dock.rs:246`: a Device's name, 500 / 400
- `devices/settings.rs:78`: the segments of Connect with / Sign in / Route, 500 / 400; later segments shift 1 to 2 pt
- `settings.rs:209`: the Settings page list, 500 / 400
- `palette_ui.rs` (the row's name, near `:484`): matched letters are 600; the rest of the name shifts as the user types

Not a breach: `grid.rs` LEVEL at 600 / 400 goes by the row's data, and `right_dock.rs` the column summary is the last item of its row.

- [ ] Each of the five uses one weight; "chosen" is said by color and ground
- [ ] The `kit` builders of 04 (list row, segment) take no weight by state

## Comments

2026-12-13, agent: All five places use one weight (ee19fa3, be2c6c0, 72e00cc, 1f9c222).
