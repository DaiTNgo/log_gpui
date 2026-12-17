## Why

A Logcat reads with fixed options (`-v threadtime -v year -v zone`, buffers, apps), which gives every feature but leaves nothing to tune. People who know adb want to filter on the device, see finer times or read another line layout; people who do not should never see those choices. Today the only way past the fixed options is a Remote Command typed by hand, which loses every Logcat feature, and a saved logcat file in any layout but threadtime opens without columns.

## What Changes

- **Advanced… on a Logcat**, folded away in Edit…, the Open picker row and Device Settings › Logcat:
  - filter on the device: `Tag:Level` specs, `--pid`, `-e`/`--regex`;
  - time precision: ms, µs (`usec`), ns (`nsec`), and `monotonic`;
  - line layout: threadtime (default), time, brief, process, tag, thread, raw, long;
  - extra arguments, free text checked against a list of options that break a followed read.
- The app builds the logcat command from these choices, so it knows what each line lacks. A feature that needs what is missing is **greyed with its reason**, never hidden: Go to Time, the app filter (AppSet), Hide tag, resume by time.
- **Arrival Time for a Logcat with no time on its lines** (`brief`, `tag`, `process`, `thread`, `raw`): the line keeps its text; the time the app read it orders it on the timeline, as for a Local Live File.
- **Lines left out on the device** are said in Sources, apart from the app's own Filter: "filtered on the device: lines left out there cannot be shown".
- **Built-in Log Formats for every logcat layout** (time, brief, process, tag, thread, long, epoch, monotonic, with year/zone/usec/nsec/uid modifiers, and the text Android Studio copies), read by Auto-detect, so a saved logcat file opens with columns whatever layout wrote it. Advanced uses the same formats for a live read.
- Options that cannot serve a followed read are refused with a reason: `-f`/`-r`/`-n`, `-c`, `-g`/`-G`, `-S`, `-L`, `-d`, `-t`, `-v color`, `-B`.

## Capabilities

### New Capabilities
- `logcat-advanced`: the Advanced options of a Logcat, how the command is built from them, which features they grey and why, Arrival Time and the device-filter note, the refused options.
- `logcat-layouts`: built-in Log Formats and Auto-detect for every logcat line layout and Android Studio's copied text, for files and for live reads.

### Modified Capabilities
<!-- The Logcat requirements this builds on are new in the change adb-logcat (capability `logcat`, not archived yet); this change adds beside them instead of a delta. -->

## Impact

- Depends on `adb-logcat` (Logcat source, AppSet of decision 15, Edit…, Device Settings › Logcat); it is archived after it.
- `crates/log_core/src/remote/command.rs` (the logcat command from the options), `crates/log_core/src/parser/text.rs` and `log_format.rs` (layouts), `crates/log_nsh/src/formats.rs` (built-in formats), the Arrival Time rule in the live source, `crates/log_nsh/src/live/logcat_edit.rs` and the Open picker row (Advanced…), the greying of Go to Time, Time Range, the App field and the Line Menu's Hide tag.
- No new dependency. Saved data: the Logcat's source spec and Device Settings › Logcat gain an `advanced` block, read as empty by older data.
