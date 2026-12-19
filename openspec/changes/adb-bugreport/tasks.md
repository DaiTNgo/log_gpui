## 1. Spike

- [ ] 1.1 Android 16 emulator and one phone: record a `bugreportz -p` run (BEGIN, PROGRESS, OK lines, time taken, zip size) and a cancel; `bugreportz -v`; save under `crates/log_core/src/adb/testdata/`

## 2. log_core

- [ ] 2.1 `adb/bugreport.rs`: run `bugreportz -p` over shell v2, parse its lines into progress, done with path, failed with reason; cancel closes the shell; fake-server tests for a run, a FAIL, a cancel and a device without bugreportz

## 3. log_nsh

- [ ] 3.1 `devices/adb_tab.rs`: Take bug report, progress, Cancel, greyed while one runs
- [ ] 3.2 `devices/dock.rs`: the row menu item for a connected ADB Device; Command Palette entry
- [ ] 3.3 Pull the zip as a Transfer into the Download folder, then open it as an Archive in a new Static Log Space with the text entry ticked
- [ ] 3.4 Tests in `tests/devices_adb.rs` with `FakeRemote`: the steps and words, cancel, old device, lost device

## 4. Docs and manual checks

- [ ] 4.1 `CONTEXT.md` **Device** (ADB tab offers Take bug report)
- [ ] 4.2 Manual: a phone over USB, and (if `adb-server` is in) a phone through an SSH Device
