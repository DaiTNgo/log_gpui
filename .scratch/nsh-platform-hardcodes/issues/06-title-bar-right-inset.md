# 06: Title bar ignores the window controls on the right (Windows, Linux)

Status: resolved (in main; not built or tested yet)

**Problem:** The window hides the system title bar (`lib.rs:341`, `TitleBarStyle::Hidden`) and draws its
own (`title.rs`). nsh keeps the system's window controls inside that bar and reports the width they take
at each end in `title_bar()` (`left`, `right`). `title.rs:40` reserves `left` (macOS traffic lights), but
the right end is a fixed `.pr(px(sp::MD))` (`title.rs:41`).

- **Windows (the Cloud PC):** the caption buttons (minimize, maximize, close, ~140 pt) sit at the top
  right. The `⌘K` Command Palette button and the Settings gear are the last children of the bar, so they
  are drawn *under* the caption buttons: hidden, and a click there hits minimize/maximize/close instead.
  Settings is only reachable another way (palette / shortcut).
- **Linux (GTK):** the window buttons go where the desktop's decoration layout says; GNOME's default
  puts close on the right, so the gear is covered there too. Some layouts put them on the left, which
  `left` already handles.
- **macOS:** fine (`right` is 0).

nsh's doc for `TitleBarStyle::Hidden`: the bar "reserves the left and right edges reported by
`title_bar`" (`nsh-core-0.9.0/src/element/desktop.rs:16-19`).

**What to build:** Reserve `right` the same way as `left`:
`.pr(move || px(title_bar().right.0.max(0.0) + sp::MD))`. Keep it reactive (it changes on full screen /
maximize). Then check the middle: with ~140 pt less on Windows, the two 240 pt breadcrumbs plus ⌘K and
the gear must still fit a narrow window — the breadcrumbs should shrink and truncate before the right-hand
buttons move (`min_w(0)` / `flex_shrink` on the crumb row if needed).

- [ ] On Windows the gear and the palette button sit left of the caption buttons and are clickable
- [ ] Minimize/maximize/close still work, and Snap Layouts shows on hovering maximize
- [ ] macOS unchanged (traffic lights, full screen with the lights hidden/shown)
- [ ] A window ~700 pt wide on Windows: crumbs truncate, nothing overlaps the caption buttons
- [ ] Also look on the Cloud PC (no GPU, WARP) while there: caption buttons' glyph color against
      `pal::CHROME` in light and dark Zed themes; their hover fill against the 1 px bottom border; double
      click on the bar maximizes; dragging works on the breadcrumbs too, not only on empty bar

## Comments

2026-12-14 — `title.rs`: the right padding is `title_bar().right + sp::MD`, reactive like `left`; the crumb containers and texts got `min_w(0)` so they shrink and truncate before the right-hand buttons move. Not compiled or tested; the Windows / Cloud PC checks above are still to do by hand.
