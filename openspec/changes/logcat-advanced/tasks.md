## 1. Spike and records

- [ ] 1.1 On emulators Android 7, 10, 14: which `-v` words (`usec`, `nsec`, `monotonic`, `epoch`, `uid`) and options (`-e`/`--regex`, `--pid`) each takes, and what logcat prints for one it does not; note the table in design.md
- [ ] 1.2 Capture a sample of each layout (threadtime, time, brief, process, tag, thread, raw, long) with and without `year`/`zone`/`usec`/`uid` into `crates/log_core/src/adb/testdata/`; check whether the Line Index's record reader can take `-v long`'s header-to-blank-line records, or note the pre-step needed in design.md decision 5
- [ ] 1.3 Collect Android Studio's copied Logcat text (Standard and Compact, package shown and hidden) as test files; fix which forms `-studio` reads

## 2. Layouts in log_core

- [x] 2.1 `log_format.rs`: a shared logcat date token (with or without year and zone; ms/µs/ns; epoch seconds) and the uptime token; one template per layout of the logcat-layouts table, with an optional uid before the pid; unit tests on every sample of 1.2 and 1.3
- [x] 2.2 `parser/text.rs`: Auto-detect tries the logcat layouts in the order of design decision 5 and needs most of the first lines to match; tests that a file of each layout is detected and that syslog, python and standard logs are not taken for `tag` or `brief`
- [ ] 2.3 (partly: the long format reads the header line, its message lines and the blank line follow as Continuation Lines; not one joined row) `-v long` records as one row (record reader or pre-step, per 1.2); a test with a three-line message

## 3. Built-in formats in log_nsh

- [x] 3.1 `formats.rs`: the built-in formats `logcat (time)`, `(brief)`, `(process)`, `(tag)`, `(thread)`, `(long)`, `(Android Studio)` beside `logcat`, shown in "Log Format…"; a test that each opens its sample file with the spec's columns

## 4. Advanced options and the command

- [x] 4.1 `LogcatAdvanced { device_filter, pid, regex, time: Ms|Us|Ns|SinceBoot, layout, extra }` in the Logcat's source spec and Device Settings › Logcat, `serde(default)`; old saved data reads as all defaults
- [x] 4.2 `remote/command.rs`: build the command from buffers, apps and `LogcatAdvanced` as the spec says; the argument splitter and the refused-options table with their texts; unit tests for every refused option, for quoting (`;`, `&&` stay text) and that all-defaults gives today's command exactly
- [x] 4.3 `LogcatShape` from the options; the Android version table of 1.1 greys words the device lacks

## 5. Live reading

- [x] 5.1 A Logcat with a layout reads with that layout's built-in format, not Auto-detect
- [x] 5.2 Arrival Time for a dateless Logcat (the Local Live File rule, applied to its Runs); the Sources note; reconnect restarts with `-T 1` and a Break "lines may be missing" instead of resuming by time
- [x] 5.3 The Sources notes: "advanced" after the name with the options in the tooltip; "filtered on the device: lines left out there cannot be shown"

## 6. UI

- [x] 6.1 The folded "Advanced…" part in Edit…, on the Open picker's Android row and in Device Settings › Logcat: the four fields, the read-only "Runs: …" line, refused-option messages, Save off while one is there
- [ ] 6.2 (App field done; Hide tag / Show tag wait for quick-hide-and-saved-filters 2.1, helper `logcat_advanced_ui::tag_grey` is ready) Greying from `LogcatShape`: the App field (and Save off with apps set and no pid), Hide tag / Show tag in the Line Menu on the Logcat's rows, each with its tooltip; back as soon as Edit… gives what is needed

## 7. Tests

- [x] 7.1 `adb_fake_server`: a Logcat with layout `time` and a device filter checks the exact command sent and the columns; layout `brief` checks Arrival Time and the reconnect Break; a refused option never reaches the server
- [x] 7.2 `tests/logcat.rs` with `FakeRemote`: the Advanced part's "Runs:" line, the refused messages, the greyed App field and Hide tag with their tooltips, the Sources notes, and that a Logcat without Advanced options is unchanged
- [ ] 7.3 Manual on a phone: each layout live, a device filter, µs times; open files saved with `-v time`, `-v long` and an Android Studio copy
