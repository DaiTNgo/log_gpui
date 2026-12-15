# Devices review (2026-12-14)

Status: needs-triage

What works and what does not in `log_nsh`'s Devices: the Devices dock, the Device tab (Shell, Files, Transfers, Settings) and the Live Log Spaces that read from a Device. Compared with CONTEXT.md (Device, Connect, Device Files, Device Shell, Transfer, Live Log Space, Remote File, Live Glob…).

## How it was checked

- Read `src/device/`, `src/devices/`, `src/live/`, `src/terminal.rs`, `src/picker_ui.rs` and the open OpenSpec changes.
- HEAD (`b86cc40`) does not compile (ticket 01), so the tests ran on `ca77a73` (main just before the agent-group-mcp wave 1 merges), in a throwaway worktree:
  `devices device_downloads device_read_whole device_row_menu live live_bookmarks live_row_redraws live_sign_in terminal terminal_live_batch open_a_copy_again missing_files` → **11 pass, `live` fails** (ticket 02).
- FakeRemote only: no sshd, no GUI run.

## Works (code + passing test)

- Devices dock: flat list by name, filter (name, address, kind, tag), click = Settings, double click = Connect, closing the tab disconnects, row menu (Duplicate, Copy address, Delete asks on the row), Quick Connect, Import from `~/.ssh/config`, Jump Server, tags, the Agents box.
- SSH sign-in: key, password, ssh-agent; server questions asked in the Shell; a missing secret asked again (3 tries).
- Device Shell: login shell, Clear, New Shell; Lost → Retry now.
- Device Files: browse, glob guidance, ⋯ menu, New folder, Delete (asks), Upload (button, drop), Download whole or nothing, Transfers panel, Open a copy (into the Log Space already holding it).
- Live: tick + Follow, sign-in dialog for a Live file, Bookmarks on live lines, row redraws, Terminal (`/`, `!`, shortcuts), Terminal not rebuilt per batch.
- Recent: the picker's Recent keeps the Device of each entry and reopens it (`live/picker.rs` `reopen`).

## Tickets

| # | What | Status |
|---|---|---|
| 01 | HEAD does not compile: `left_dock.rs` reads `e.made_by` on `SpaceRow` | resolved (33cd589) |
| 02 | `tests/live.rs` stops at line 162: the picker's "Open into" menu covers its backdrop; the rest of the Live scenario never runs | resolved (merged 8acb925e) |
| 03 | A Live tab that is open but not shown keeps reading and building, unlike CONTEXT.md | resolved (merged 87653594) |
| 04 | ADB, Serial and Telnet Devices are saved but cannot connect | OpenSpec adb-device |
| 05 | No Edit… on a Remote File or a Live Glob | resolved (merged 8acb925e) |
| 06 | A Live Glob cannot be stopped or resumed from the UI | resolved (merged 8acb925e) |
| 07 | Device Files has no Rename | resolved (merged 8acb925e) |
| 08 | A Remote Copy has no Reload | resolved (merged 8acb925e) |
| 09 | Device Variables do not exist | wontfix (duplicate of commands-review 02) |
| 10 | Tests missing: host key prompt, Follow the Shell's folder, Starting Time, Rotated Files, Save output | resolved (merged 8acb925e) |
| 11 | Smoke checks on a real sshd still open from the remote OpenSpec changes | ready-for-human |
| 12 | A Generation Break names the current file, not the one above | needs-triage |
| 13 | Rotated Files on Follow: offered? and a log_core hook to test them | needs-triage |
| 14 | A stopped Live Glob reopened reads every file matching then | needs-triage |
| 15 | log_nsh has no Remote Cache: Live lines stay in memory, a Dormant Live tab cannot catch up from disk | needs-triage |

## Already planned elsewhere (no ticket here)

- Several Devices in one Live Log Space: `openspec/changes/multi-device-live-space` (0/14).
- Watch and the "new lines" dot on a tab: `openspec/changes/live-tab-watch` (0/13). Ticket 03 is the decision it depends on.
- Device tab layout shift: `.scratch/ui-tokens-layout-shift/issues/23` (ready-for-human; rows 2, 3, 4, 8, 9, 12 already asserted in `tests/devices.rs`).
