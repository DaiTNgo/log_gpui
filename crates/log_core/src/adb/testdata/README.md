# Logcat layout samples

The `logcat_*.txt` files here (except `logcat_uid_app_lines.txt` and the
`.bin` files, which are captures from an emulator) are **hand-written from the
documented output of `adb logcat`, NOT captured on a device or copied from
Android Studio.** Tasks 1.2 and 1.3 of the OpenSpec change `logcat-advanced` stay
open for a real capture; when one exists, replace or add to these files and
rerun the tests that read them (`log_format.rs` `logcat_layout_tests`,
`parser/text.rs` `logcat_layout_detect_tests`, log_nsh `formats.rs`).

Every file is plain (no comment, no header), 6 events, 8 lines (one event has a
three-line message), the same events in each layout:

| File | Layout and options |
|---|---|
| `logcat_threadtime.txt` | `-v threadtime` |
| `logcat_threadtime_usec.txt` | `-v threadtime -v year -v usec` |
| `logcat_threadtime_nsec_zone_uid.txt` | `-v threadtime -v year -v zone -v nsec -v uid` |
| `logcat_threadtime_epoch.txt` | `-v threadtime -v epoch` |
| `logcat_threadtime_monotonic.txt` | `-v threadtime -v monotonic` |
| `logcat_time.txt`, `_year_zone_usec`, `_uid`, `_epoch`, `_monotonic` | `-v time` with the same options |
| `logcat_brief.txt`, `_uid` | `-v brief` |
| `logcat_process.txt`, `_uid` | `-v process` |
| `logcat_tag.txt` | `-v tag` |
| `logcat_thread.txt`, `_uid` | `-v thread` |
| `logcat_raw.txt` | `-v raw` (messages only: no format reads it) |
| `logcat_long.txt`, `_year_zone_usec`, `_uid` | `-v long` (header, message lines, blank line) |
| `logcat_studio.txt` | Android Studio Logcat, Standard view, package shown |
| `logcat_studio_no_package.txt` | the same, package column hidden |

What is known and what is a guess:

- Known (the emulator captures here, and logcat's source): the `threadtime`
  line with year, zone and uid (`... +0700 10145  5019  5019 I Tag: msg`), the
  tag padded to 8 characters, the `[ date pid:tid L/Tag ]` header of `long`.
- Guessed: where `-v uid` puts the uid in `time`, `brief`, `process`, `thread`
  and `long` (written `( 1000:  626)`, a number and a colon before the pid; the
  templates also take a name instead of a number), the width of `-v monotonic`
  (`%6d.%03d`), and every detail of Android Studio's copied text (column
  widths, two spaces between columns, package `system_process` for the system).
- Android Studio's Compact view is **not collected and not read**: it has no
  pid, tid or package, and its exact text is not known. `logcat (Android Studio)`
  reads the Standard view only (task 1.3: "fix which forms `-studio` reads").
- `-B` binary logcat is not read (non-goal).

## `-v long` and the Line Index (task 1.2)

The Line Index has no record reader: a stored line is a row, and what the app
has for "one event over several lines" is the Parent Line and its Continuation
Lines (stack traces, the Browser Console). `-v long` fits that with no new
mechanism: the header line is read by the `logcat (long)` format (time, pid,
tid, level, tag), the message lines and the blank line that ends the record
have no time, so they are the header's Continuation Lines and take its values
(Rule 19). A record is therefore one block (the Inspector shows it whole; Filter
and Highlight Rules treat it as one) but its message lines are rows of their own
under the header row. A pre-step that joined the lines into one stored line
would change the stored text and the line numbers, so it was not done; the spec
text "one row whose message holds the three lines" should read "one Parent Line
with the three message lines under it" unless that is wanted.
