# 01: Find field built from the Search field's parts

Status: resolved

**What to build:** The Focus Find field (`focus_pane::find_field`, `find_bar`) is drawn with the same parts as the view bar's Search field (`view_bar::search_field`), so the two look alike. Pull the shared look out of `view_bar.rs` into one component both use (the field box, leading icon slot, in-field buttons, tooltip, Phrase backdrop), parameterised by the signals each field binds to. Sizes may stay smaller in the Bottom View only if that is a named token, not a one-off.

## Differences found (code, 2026-12-15)

| | Search (`view_bar.rs`) | Focus Find (`focus_pane.rs`) |
|---|---|---|
| Box | `size::FIELD_H` (30), `radius::LG`, `FIELD_INSET`, bg `BG` | `size::ROW_H` (26), `radius::MD`, `pl(sp::MD)`, no bg |
| Border | `ERROR_EDGE` bad, `ACCENT_RING` while Regex on, `LINE` | `ERROR` bad, `LINE` (no Regex ring) |
| Leading icon | `lead_slot`, `size::ICON`, `MUTED` / `ERROR` when bad | bare `icon`, `ICON_SM`, `FAINT`, no error state |
| Text | `font::LG` | `font::MONO` |
| Phrase colors in the field | backdrop via `search::field_segments` (each Phrase on its hue, wrong part wavy-underlined) | none |
| Error explanation | tooltip shows `Bad::message` | none (only the red border) |
| ↑ ↓ | `field_btn().hover_bg()` inside the field | `box_btn` outside the field |
| Count | inside the field, before the arrows | outside, after the arrows (on purpose: it changes width) |
| Regex button | `field_btn` (`BTN_SM`), semibold `.*`, label "Regex" | `size::BTN` wide, `font::SM`, own label |

Keep on purpose: the count after the arrows (`find_bar`'s doc comment explains why), and the Find Filter funnel, which Search has no equivalent of.

## Acceptance

- [x] One field component draws both Search and Focus Find; `focus_pane.rs` no longer builds its own field box, icon slot, in-field buttons or Regex button
- [x] Focus Find shows each Phrase on its color and the wrong part underlined, as Search does
- [x] A bad Focus Find explains itself as Search does (tooltip), with the same error colors
- [x] Regex on gives Focus Find the same ring as Search
- [x] Test ids `fp-find`, `fp-find-regex`, `fp-find-prev`, `fp-find-next`, `fp-count` still exist

## Answer

Focus Find's field is drawn by `view_bar::query_field`, the same component as Search's (commit b5ecf2ad). The count stays after the arrows, and the Find Filter funnel stays. Tests and the running app checked by the owner 2026-12-15.
