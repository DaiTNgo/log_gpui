# 04: Focus list: the Main View's scroll bar, and redrawn on Density / Syntax Color / Value Colors

Status: resolved

**What to build:** The Focus Tab's line list scrolls and refreshes like the Main View's.

## Found (code, 2026-12-15)

- **Vertical scroll bar:** the Main View's list sets `.scrollbar(false)` and draws `grid::bar(w.list, Vertical, "vbar", …)` (the app's bar, `kit::bars`), over the overview ruler. `focus_pane::line_list` sets neither, so it gets the list's default bar (nsh-core `ScrollbarSetting::Shown`: the platform's indicator unless the app set a theme). The horizontal bar is already shared (`fp-hbar`).
- **Look changes:** the Main View wraps `grid::grid` in a `dynamic` on `look` (row height, Syntax Color, Value Colors; `lib.rs`), so a Settings change redraws its rows. `focus_tab` reads row height and Syntax Color `with_untracked`, and `bottom::view::body` builds it `untracked`, so the Focus Tab most likely keeps the old Density / Syntax Color until it is built again (not checked in the app).
- The overview ruler (`grid::ruler`) is the Main View's only; whether the Focus Tab should have one is a product question, not part of this ticket.

## Acceptance

- [x] The Focus list's vertical bar is `grid::bar` with the app's look, not the platform indicator
- [x] Changing Density, Syntax Color or Value Colors in Settings redraws the open Focus Tab's rows at once
- [x] Checked in the running app (Focus Tab in the tab row, at a side, and in a Focus Window)

## Answer

The Focus list's vertical bar is `grid::bar` (`fp-vbar`) and the list is built again on Density, Syntax Color and Value Colors via `grid::look_key` (commit 73961949). Tests and the running app checked by the owner 2026-12-15.
