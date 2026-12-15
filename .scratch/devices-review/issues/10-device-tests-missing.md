# 10: Tests missing for parts of Devices that have code

**Status:** resolved (merged into main, 8acb925e)

**Blocked by:** 02 (some of these belong in the Live scenario)

## What has code but no test

- **Host key prompt**: `ConnEvent::HostKey` (`device/ssh.rs` ~55), Trust / Don't trust (`devices/tab.rs` ~170). No test mentions host key or fingerprint. Test: FakeRemote asks a new key; Don't trust ends connecting with a clear note; Trust connects.
- **Follow the Shell's folder**: `devices::sync_cwd`, `Remote::shell_cwd`. No test. Test: the Shell `cd`s, Files follows when the toggle is on and not when off.
- **Starting Time**: `follow_since` / `follow_from`, picker field (`picker_ui.rs` ~93). Only reached in `live.rs`, past line 162 if at all. Test: `1h` and a clock time read from the right line.
- **Rotated Files** offered in the picker and read as older Generations.
- **Save output** of a Remote Command (`live::save_output`): no test.

Each as its own small test binary, so one failure does not hide the rest (unlike `live.rs`).

## Comments

2026-12-15: Five test binaries: `device_host_key`, `device_shell_folder`, `live_starting_time`, `live_rotated_files` (Copy whole with rotated files), `live_save_output`. FakeRemote gained a host key (hosts named with `newkey`) and real Starting Time reading. Not covered: Rotated Files read live as older Generations (log_core's `EarlierStart` / `EarlierFile` have no public constructor; see ticket 13). Nothing compiled or run.

2026-12-15: merged into main through `devices-review-integrate` (8acb925e); its tests pass on the merged code.
