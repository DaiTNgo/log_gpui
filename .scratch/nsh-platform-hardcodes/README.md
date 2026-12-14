# Platform hard-codes in log_nsh / log_core (review 2026-12-14)

Scope: `crates/log_nsh` and `crates/log_core` (log_gpui is out of scope). Target that matters: the
Windows 11 Cloud PC (no GPU), besides macOS.

## Already fine (no ticket)

- log_core: every OS-specific bit is behind `cfg` with a Windows branch — file identity for live
  tail (`live/local.rs`), free disk space (`remote/estimate.rs`), home/user (`fs_util.rs`),
  agent pipes / Pageant (`remote/auth.rs`, `remote/server.rs`), local path kind (`local_path.rs`).
- log_nsh: config/cache folders per platform (`picker.rs` `config_dir_for`/`cache_dir_for`),
  fonts built into the binary (`fonts.rs`), MCP token file (`mcp/mod.rs`), no console window on
  Windows (`main.rs`), bench text engine per OS (`bench/frame_probe.rs`).
- Key *bindings* are cross-platform: `mod` / `cmd` means Ctrl off macOS (`log_core/src/keymap.rs`).
  Only the *labels* are Mac-only (ticket 01).
- `rsplit('/')` on remote paths, zip entries and remote shell commands (`device/ssh.rs`) is correct.
- The root `.cargo/config.toml` (CA bundle, `DEVELOPER_DIR`) is gitignored; only the `.example` is tracked.

## Tickets

- 01 Shortcut labels show ⌘⌥⇧ on Windows/Linux
- 02 "Finder" and "This Mac" in the UI on Windows/Linux
- 03 Tracked log_nsh Cargo config hard-codes `/Users/dnt` (+ CI notes)
- 04 nsh-platform features differ per OS
- 05 Local Recent glob name split on `/`
- 06 Title bar ignores the window controls on the right (Windows, Linux) — **gear and ⌘K under the caption buttons**
- 07 Title shows the launch folder's name when no `.logviewer/` is found
- 08 `com.example.lognsh` app id on Windows and Linux

## Title bar per platform (added 2026-12-14)

The window hides the system title bar and draws `title.rs`; nsh keeps the system's controls in it and
reports their widths in `title_bar()`. macOS: traffic lights left, `left` reserved — fine, also in
full screen. Windows: caption buttons right, `right` not reserved — ticket 06. Linux GTK: wherever the
decoration layout says, so both ends matter — ticket 06. The app sets no application menu, so the GPUI
menu bar nsh draws above the app on Windows/Linux does not appear (if a menu is ever added, it sits
above this custom bar: check then). Heights: 34 pt bar, controls centered by nsh — no change needed.

## Mobile (no ticket)

Not a target: `main.rs` refuses to build anywhere but macOS/Windows/Linux. If iOS/Android ever is one,
the list starts with: the bar ignores `safe_area` (it would sit under the status bar / notch), the UI
leans on hover and keyboard, `Platform::current()` maps everything not macOS/Windows to Linux paths.
