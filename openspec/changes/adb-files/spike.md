# adb-files spike (task 1.1)
Device: emulator `logspike36`, Android 16 (sdk 36), adbd features: `shell_v2 cmd stat_v2 ls_v2 fixed_push_mkdir abb abb_exec sendrecv_v2(+brotli/lz4/zstd) ...`. Older Android (7/10/14) not available: untested.
Raw bytes: `crates/log_core/src/adb/testdata/` (names in `index.txt`; `sync_*.req.bin` is what the client sent). Replies start at the OKAY of `sync:`.

## (a) sync: LIST / LIS2 / STAT / SEND / RECV
Framing: request = 4-char id + u32 LE length + payload. All replies below follow `OKAY` of `sync:`.
- v1 `DENT` = id, mode u32, size u32, mtime u32, namelen u32, name. `DONE` of LIST = id + 16 zero bytes. v2 `DNT2` = id + 72 bytes (error u32, dev u64, ino u64, mode u32, nlink u32, uid u32, gid u32, size u64, atime i64, mtime i64, ctime i64, namelen u32) + name; LIS2 `DONE` = id + 72 zero bytes. `STA2` = id + 68 bytes (same fields without namelen); `STAT` = id + mode, size, mtime (u32 each).
- **EMPTY vs UNREADABLE (key):** LIST/LIS2 of an empty readable folder, an unreadable folder (`/data/`) and a missing folder all return just `DONE`. No error, no FAIL. STAT tells missing (STAT: all zero; STA2: error=2) from existing; STAT of `/data` is a normal dir (mode 040771, uid 1000) so it does NOT say unreadable.
- `.` and `..`: present in LIST/LIS2 of normal folders (`/`, `/data/local/tmp/`, `/storage/`, `/sdcard/Android/data/`), ABSENT in the FUSE-backed `/sdcard/…` (also `/storage/emulated/0/`). So the app must skip `.`/`..` entries when present and cannot use "has `.`" as a readable test: an empty `/sdcard/x/` is just `DONE`.
- Tell "empty" from "unreadable" when LIST returns zero entries: one extra `shell,v2,raw:[ -r '<path>' ]` (exit 0 readable, 1 not; verified `/data/` gives exit 1, `/sdcard/spike_empty/` exit 0), or `ls -A -- '<path>'` (stderr `ls: /data/: Permission denied`, exit 1; empty = no output, exit 0). Mode bits are not enough (shell has extra groups). Only do this when the list is empty.
- LIST v1 sizes are u32: a 5 GiB file lists as 1073741824 (wraps mod 4 GiB); LIS2 gives 5368709120. LIS2 needs feature `ls_v2` (present).
- LIST v1 omits symlinks entirely; LIS2 lists them. In `/` the `sdcard -> /storage/self/primary` entry has mode 0120xxx (symlink) in LIS2 (`sync_lis2_root.bin`).
- **STAT = lstat, STA2 = stat (follows):** `STAT /sdcard` -> mode 0120644 size 21 (a symlink); `STAT /sdcard/` (trailing slash) -> folder 042770; `STA2 /sdcard` -> folder 042770. So STA2 (feature `stat_v2`) or a trailing `/` resolves `/sdcard`. Folder mode on /sdcard is setgid (042770).
- Symlinks made by the shell user in `/data/local/tmp/` give STA2 error=13 (EACCES) and DNT2 error=13 with zeroed fields in LIS2 (even dangling ones), STAT all zero. Client must accept a `DNT2` with error != 0 (show the name, no size) and not stop. System-owned symlinks (`/sdcard`, `/bin`) stat fine.
- SEND: client sends `SEND` + `<path>,<mode>` (both `0644` and `0100644` accepted), `DATA`+len chunks (<= 64 KiB), `DONE`+mtime (the u32 is the file time, honoured), then optional `QUIT`. Reply is `OKAY`+u32 0 after DONE (so the client sees it only at the end), or `FAIL`+len+text. **FAIL for an unwritable folder arrives right after the SEND header, before any DATA** (`couldn't create file: Permission denied`): the writer must watch the socket for FAIL while sending. Onto a folder: `couldn't create file: Is a directory`. Missing parent folder is NOT an error: adbd creates it (`fixed_push_mkdir`).
- RECV: `RECV`+path then `DATA`+len chunks (65536, 65536, rest) then `DONE`+4 zero bytes. Errors come as `FAIL`+len+text: missing `open failed: No such file or directory`, no access `open failed: Permission denied`, folder `read failed: Is a directory` (after the open).
- mkdir/rm/rmdir via `shell,v2,raw:` (`shell_v2_*.bin`): stderr packet (id 2) + exit packet. `rmdir` of a non-empty dir `rmdir: /sdcard/spike_dir: Directory not empty` exit 1; `mkdir -p` in `/data/` `mkdir: '/data/zz': Permission denied`; a name with `'` single-quoted as `'\''` works (`/sdcard/it's` created and removed).


## (b) Install (`install_*.bin`; APKs built with aapt2+apksigner, tiny `com.spike.tiny`, no code, `hasCode=false`)
- `exec:cmd package install -r -S <size>` and `abb_exec:package\0install\0-r\0-S\0<size>` (args NUL-separated, a trailing NUL is accepted) behave the same; both features present. After the service `OKAY` the client writes exactly `<size>` raw bytes (no framing, no half-close needed); the device answers as soon as it has `<size>` bytes, then closes. Reply is plain text, stdout and stderr mixed (no packets), one line ending `\n`.
- Success: `Success\n`. No progress text is ever printed: progress = bytes written to the socket.
- Failure format: `Failure [<REASON>: <text>]\n`. Met (exact, `<..>` = random temp name):
  - `Failure [INSTALL_FAILED_VERSION_DOWNGRADE: Downgrade detected: Update version code 1 is older than current 2]` (provoked: install versionCode 1 with `-r` over versionCode 2)
  - `Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE: Existing package com.spike.tiny signatures do not match newer version; ignoring!]` (other signing key)
  - `Failure [INSTALL_PARSE_FAILED_NOT_APK: Failed to parse /data/app/vmdl<n>.tmp/base.apk: Failed to load asset path ...]` (garbage bytes; NOT `INSTALL_FAILED_INVALID_APK` on Android 16; the same for a declared `-S` smaller than the bytes sent)
  - `Failure [INSTALL_FAILED_INVALID_APK: Scanning Failed.: Package /data/app/vmdl<n>.tmp/base.apk code is missing]` (valid apk without dex)
  - `Failure [INSTALL_PARSE_FAILED_NO_CERTIFICATES: Failed to collect certificates from ...: Attempt to get length of null array]` (unsigned)
  - `Failure [INSTALL_FAILED_OLDER_SDK: Requires newer sdk version #99 (current version is #36)]`
  - `Failure [INSTALL_FAILED_DEPRECATED_SDK_VERSION: App package must target at least SDK version 24, but found 22]`
  - `Failure [INSTALL_FAILED_TEST_ONLY: Failed to install test-only apk. Did you forget to add -t?]`
  - NOT provokable here: `INSTALL_FAILED_USER_RESTRICTED` (Xiaomi/Oppo setting), insufficient storage. Hint table keeps the design's text for it unverified.
- The reason is the word after `Failure [` up to the first `:`; `INSTALL_PARSE_FAILED_*` exists too: key the hint table on the whole word.
- **Truncated / stream cut:** `-S` larger than the bytes sent (with or without `shutdown(WR)`): the device waits; with the write side shut it closes with NO answer (EOF, 0 bytes). The client must treat "EOF without `Success`/`Failure`" as "the device closed the connection" error. Without `-S`: immediate text `Error: must either specify a package size or an APK file\n` (no `Failure [`): an answer that is neither `Success` nor `Failure [..]` must be shown as is.
- Install without `-r` over an installed app also gave `Success` on Android 16; keep `-r` for older devices.
- Fallback (SEND then `shell,v2,raw:pm install -r '<path>'`): stdout `Success\n`, exit 0. A missing file prints a Java stack trace on stderr (`Error: Unable to open file: ...`), exit 255: show the first line only.

## (c) `shell,v2,pty,TERM=xterm-256color:` (no command) (`shell_v2_pty_session.{bin,req.bin}`)
- Service OKAY, then packets as for raw v2: stdout id 1 (the PTY merges stderr, no id 2), exit id 3, stdin id 0, close-stdin id 4, window size id 5. First output is the prompt (`emu64a:/ $ `, no banner); `$TERM` is `xterm-256color`, `tty` is `/dev/pts/N`, user `shell`. Echo and newlines are `\r\r\n` (PTY output; the Shell view must treat `\r\r\n` as one line end).
- **Window size packet:** id 5, payload `<rows>x<cols>,<xpixels>x<ypixels>` ASCII, ROWS FIRST (`24x80,0x0` -> `stty size` prints `24 80`). A trailing NUL is accepted. Without the `,<x>x<y>` part, with garbage, or never sent, the size stays `0 0` (so the client must send one packet right after the OKAY, then again on each resize: a second `40x120,0x0` made `stty size` print `40 120` and the prompt was redrawn). Packet sent immediately after OKAY (no wait) is honoured.
- Exit: typing `exit\n` as stdin -> echo, then exit packet id 3 with a 1-byte code (`exit 7` -> `07`), then the socket closes. Close-stdin (id 4) and `0x04` (Ctrl-D) do NOT end an interactive shell here (prompt only); only `exit` or closing the socket. With a background job `exit` prints `You have running jobs` and stays.

## (d) toybox `tail` (0.8.12-android, Android 16 only; Android 7/10/14 images not available: untested) (`tail_*.bin`)
- `tail -n 5 -F <file>` works through `shell,v2,raw:`: last 5 lines at once (a last line without `\n` is printed as is), then every append within ~0.5-1 s. No `==> file <==` header for one file.
- Events come on STDERR (id 2), each followed by an empty line (`...\n\n`), and arrive after the stdout of the same moment:
  - file missing at start: `tail: <path>: No such file or directory`, then it keeps waiting (does not exit); when the file appears: all its lines on stdout (the `-n 5` limit is not applied to a new file) and `tail: following new file: <path>`.
  - truncated in place (`: > f`, `echo x > f`): the new content from byte 0 on stdout + `tail: file truncated: <path>`.
  - replaced (`rm` + new file) or deleted and recreated: new file from byte 0 + `tail: following new file: <path>`; deleted: `tail: file inaccessible: <path>` (then waits).
  - unreadable: `tail: <path>: Permission denied` once, and with `-F` it stays alive (without `-F` it exits 1). A folder with `-F`: no output, no error, stays alive.
  So the follower counts stdout bytes as the offset and starts a new Generation (Truncated Break) on `file truncated` / `following new file` on stderr (stdout then restarts at byte 0; `following new file` also appears when the file did not exist at start).
- `tail -c +N -F`: N is 1-based; `N = size+1` prints nothing and then only appended bytes; `N = size-4` prints the last 5 bytes. **N beyond the end does NOT wait for the file to reach N: it follows from the current end and prints appended data at once** (so the resume must compare `wc -c < '<path>'` with the saved offset first; no tail error is printed). `wc -c < file` prints `138\n`; for a missing file stderr `/system/bin/sh: can't open <path>: No such file or directory`, exit 1.
- `tail -f` (by descriptor) after `rm` + recreate prints nothing more (stuck on the deleted inode): confirms "needs Restart" for old devices without `-F`.

## Contradicts or adds to design.md
1. "LIST answers an unreadable folder with nothing, so the app STATs it first": STAT does not help (STAT of `/data` is a normal folder); an empty folder gives the same reply. Use an extra `[ -r '<path>' ]` (or `ls -A`) only when LIST returned no entries after skipping `.`/`..`.
2. SEND `<path>,0644` is fine; FAIL for an unwritable folder arrives before any data; a missing parent folder is created (no error).
3. Symlinks: LIST (v1) drops them, so `/sdcard` would not appear when listing `/` with LIST; LIS2 shows it with mode 0120xxx. STAT (v1) does not follow, STA2 does; use STA2 (or STAT of `<path>/`). DNT2 may carry error=13 per entry.
4. Install refusals on Android 16 include `INSTALL_PARSE_FAILED_*` reasons (garbage -> `INSTALL_PARSE_FAILED_NOT_APK`, unsigned -> `INSTALL_PARSE_FAILED_NO_CERTIFICATES`); hint table needs `INSTALL_FAILED_VERSION_DOWNGRADE` and `INSTALL_FAILED_UPDATE_INCOMPATIBLE` texts as designed (both provoked, exact wording above); `INSTALL_FAILED_USER_RESTRICTED` could not be provoked.
5. PTY window size is rows first (`<rows>x<cols>,0x0`) and must be sent after OKAY or the shell stays 0x0; close-stdin does not end an interactive PTY shell.
6. One sync connection can carry several requests back to back (STAT, LIS2, STAT worked). The first LIST right after boot returned nothing once (0 of 30 on retry).
