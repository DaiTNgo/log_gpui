# 13: Check that log_nsh keeps its files in the session's folder

**What to build:** Confirm whether the folder log_nsh's Open picker uses for its own files (Recent Opens and the like) is the same folder the session and Log Spaces use, on macOS, Windows and Linux, with and without the config-folder overrides tests use. If they differ, make both use one function, without moving existing users' files (or migrate them).

**Blocked by:** None (can start immediately)

**Status:** resolved

- [ ] Findings written under Comments: the folder each one gives on each platform
- [ ] If they differ: one function, and a plan for files already on disk

## Comments

**2026-12-12 findings (read-only check):** They are different folders, by design of each app, not a split inside log_nsh.

- log_nsh keeps all its files in one folder, `log_nsh`: on macOS `~/Library/Application Support/log_nsh`, on Windows `%APPDATA%\log_nsh`, on Linux `$XDG_CONFIG_HOME/log_nsh` or `~/.config/log_nsh`. Override: `LOG_NSH_CONFIG_DIR`. Its Log Spaces are in its own `spaces.json`. It never calls log_core's `app_data_dir`.
- log_core's `app_data_dir` (`log_gpui`, `~/.config/log_gpui` on macOS) is used only by log_gpui: `session.json`, `spaces/`, and its own servers, known hosts, keymap and Log Formats.
- Since log_gpui is retired, nothing that is still used is split. Left over:
  - Two "home" functions disagree (log_core `home_dir` → `None` when HOME is unset; picker's `home` → `/`). log_nsh uses log_core's only for Downloads.
  - log_nsh tests isolate with `LOG_NSH_CONFIG_DIR` only. If log_nsh ever calls a log_core path helper, its tests would write to the real `~/.config/log_gpui`.
- Possible small fix: one `config_dir_for(app)` in log_core that both use, keeping today's defaults (no files move), and one `home_dir`.

**2026-12-12 resolution:** No folder moves. log_nsh's folder stays its own (`picker::config_dir`, documented as apart from log_gpui's). `picker::home` now uses log_core's `home_dir` (falls back to `/`), and one `picker::downloads_dir` (`$LOG_NSH_DOWNLOAD_DIR`, else `~/Downloads`) serves Live, Devices and the command-set export. Before, a missing home gave a relative `Downloads`, and the export ignored the override.
