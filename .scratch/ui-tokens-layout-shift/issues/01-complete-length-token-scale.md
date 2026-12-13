# 01: Complete the length token scale in `kit`

**What to build:** `kit` has `sp`, `radius`, `size` and `font`, but the scale does not hold the values the UI uses most, so the parts cannot move to tokens yet. Add the missing steps and make `kit`'s own builders read them.

**Blocked by:** none

**Status:** claimed

Measured on 46c9d5d (literal `px(n)` outside `kit.rs`, comments left out):

| Kind | Values in use (count) | Tokens today | Missing |
|---|---|---|---|
| Text size | 12 (124), 11.5 (103), 11 (83), 12.5 (40), 13 (20), 14 (7), 10.5 (6), 7, 10, 13.5, 15, 20 | 10.5, 11.5, 12.5, 13 | 12 (the `mono` size, the most used), 11 (the `cap` size), 14 (titles) |
| Radius | 5 (64), 4 (62), 6 (25), 8 (15), 3 (10), 7 (8), 2, 1, 10, 11, 13 | 3, 5, 7 | 8 (dialogs), a pill (`full`); 4 and 6 are 87 uses off the scale |
| Font weight | 600 (44), 500 (18), 700 (4) | none | all |
| Control height | 26 (38), 28 (33), 22 (29), 24 (17), 20 (16), 30 (15), 34 (3) | 22, 24, 30, 44 | 26 (a list row and the Column Header), 28 (status bar, dock head and foot), 34 (title bar), 20 |
| Gap / padding | 8, 6, 4, 10, 12, 2 on the scale; 5 (19+7), 7 (13+6), 14 (4+19), 3, 13, 16, 20, 22 off it | 2, 4, 6, 8, 10, 12 | 14 or 16 as the next step; 5 and 7 need a decision |
| Alpha | 0.55, 0.4, 0.35, 0.12, `opacity(0.55)`, `/20 /25 /30 /35 /45 /50 /65` in class strings | `ROW_ALPHA` only | a disabled alpha, a scrim/overlay alpha |

Decisions to take (my recommendation first):

- Radius 4 → 5 and 6 → 5 (one button radius), 8 becomes `radius::XL` for dialogs and menus. Alternative: keep 4 as its own step for rows and chips.
- Gaps 5 → 4 or 6 and 7 → 6 or 8, case by case in each part's ticket, not a new step. Alternative: add them as steps (then the scale stops being a scale).
- Text 7, 10, 13.5, 15, 20: fold to the nearest step unless a ticket shows why not.

- [ ] `font` has the mono size (12), the caption size (11) and a title size; `mono`, `ui` and `cap` read them (today `kit.rs:218`, `:222`, `:227` are literals)
- [ ] `font::weight` (or the like) names 500, 600, 700 by role
- [ ] `radius` has the dialog radius and a pill; `checkbox` and `switch` in `kit` read tokens (`kit.rs:286`, `:298-303`)
- [ ] `size` has the list row height, the small bar height (status bar, dock head and foot), the title bar height and the Column Header height; `vsep` reads tokens (`kit.rs:232`)
- [ ] Alpha tokens for disabled content and for the scrollbar thumb states; `bars::thumb_class` / `track_class` and `grid.rs:587` build their class strings from tokens
- [ ] The radius and gap decisions above are written at the top of the token block in `kit.rs`
