# Connection types: MobaXterm-style tools and log access paths, compared with log_nsh Devices

## Question

Which of the connection types in `remote-session-connection-types.md` and the access paths in `log-access-paths-by-connection-type.md` does log_nsh already cover through its Devices and This Computer, which does it leave out on purpose, and which are real gaps?

Conventions:

- The two earlier notes are the evidence for what other tools and users do. Their [Inference] labels carry over: no source measures how often each path is used.
- What log_nsh does is read from `CONTEXT.md` (terms **Device**, **Connection Type**, **This Computer**, **Device Files**, **Device Shell**, **Jump Server**, **Archive**, **Telemetry Mapping**) and ADR-0009, 0010, 0027, 0028, 0032, 0033, 0035. No code was read or run. If CONTEXT.md and the code disagree, CONTEXT.md is what this note reports.
- **[Inference]** marks what I conclude, not what a source says.

## Summary

- log_nsh has five Connection Types: **SSH, ADB, Serial, Telnet, Browser** (CONTEXT.md, "Connection Type"). Each Device has exactly one. This Computer is not a Device; it only reads files.
- Against the MobaXterm-style list, the interactive-terminal core is covered (SSH, Telnet, Serial, Jump Server). Remote desktop (RDP, VNC, XDMCP, SPICE), X server, Mosh and a generic file-transfer client are **out of scope** by design: log_nsh reads logs, it is not a session manager.
- Against the log access paths, the paths with the most evidence behind them are covered: local files, SSH plus Remote Command (`tail -F`, `journalctl -f`, `kubectl logs -f` on the host), ADB logcat. Archives are handled (ADR-0028).
- Real gaps against the log-access note: **no network receiver** (syslog, OTLP), **no HTTP follow source** (journal gateway, Loki tail), **no cloud CLI or API source**, **no Windows Event Log**, **no iOS device log**, and **no `docker logs` / `kubectl logs` template** (they only work as a Remote Command typed by hand on an SSH Device).
- **Peers exist for each half, not for the whole.** `log-viewer-and-receiver-products.md` found desktop tools that read files and remote files and also listen for syslog (LogViewPlus: files, FTP/FTPS/SFTP/SCP, Event Logs, Syslog UDP/TCP listeners; Log4View: files plus UDP and TCP receivers). Neither page names ADB, serial or Telnet. No product read puts SSH, ADB, serial, Telnet and a browser console on one timeline with user-defined columns and a receiver. So "has a receiver" would not be what makes the app different; the number of device connections on one timeline is.
- One design tension: `kubectl` and cloud CLIs usually run on the user's own computer, and ADR-0032 says the app runs no command there. Those paths work only through `| tee file` or through an SSH host that has the credentials.

## 1. Connection types from the MobaXterm-style list

| Type in the first note | log_nsh today | Notes |
|---|---|---|
| SSH (terminal) | **Covered**: SSH Device, embedded client (ADR-0009); Remote File, Live Glob, Remote Command, Device Shell, Terminal | `~/.ssh/config` is imported once, not followed; `ProxyCommand` and `Match` unsupported (ADR-0010) |
| Jump host / proxy | **Partly**: Jump Server = a saved SSH Device (CONTEXT.md "Jump Server"); `ProxyJump` imported (ADR-0010) | No SOCKS or HTTP proxy, no `ProxyCommand` |
| Telnet | **Covered**: Telnet Device signs in, runs a Log Command such as `logread -f` | Password sent unencrypted (CONTEXT.md) |
| Serial / COM | **Covered**: Serial Device reads a Serial Stream (port, baud, data bits, parity, stop bits, flow control) | One reader per port |
| Rlogin, Raw TCP, SUPDUP, TAPI | **Not covered** | [Inference] Raw TCP could carry a log stream; no source in the notes says how often |
| Mosh | **Not covered** | Mosh is a terminal transport; a log reader gains little |
| SFTP / SCP | **Covered as part of SSH and ADB**: Device Files lists, uploads, downloads, renames, deletes (CONTEXT.md "Device Files", "Transfer") | Not a separate Connection Type; no FTP/FTPS |
| FTP / FTPS / WebDAV / S3 | **Not covered** | |
| RDP, VNC, XDMCP, SPICE, X2Go | **Out of scope** | Remote-desktop tools; no log path needs them except "RDP in, then open the log", which is the user's own session |
| X server / X11 forwarding | **Out of scope** | |
| SSH port forwarding / tunnels | **Not covered**; ADR-0033 names a future SSH tunnel to a remote adb server as a possible use | |
| Local shell, WSL | **Deliberately not covered**: This Computer runs no command (ADR-0032), no Device Shell for it | Output of a program is followed through a file the user writes |
| Cloud shells (Azure Cloud Shell) | **Not covered** | |
| Browser | **Covered, and not in the MobaXterm list**: Browser Device reads a Chromium console through its debugging port (CONTEXT.md "Browser Console") | |
| ADB | **Covered, and in none of the 13 tools in the first note**: through the local adb server (ADR-0033) | The first note found no ADB type in any tool read |

[Inference] log_nsh is narrower than MobaXterm on remote desktop and file protocols, and wider on log-specific sources (ADB logcat, Browser Console, Telemetry).

## 2. Log access paths from the second note

| Access path | log_nsh today | Gap? |
|---|---|---|
| Local files; rotated files (`app.log.1`) | **Covered**: This Computer, Open picker, Rotation Chain, Live Glob | |
| Zip, tar, gz, zst, xz, bz2 from support | **Covered**: Archive unpacks beside itself (ADR-0028) | `.evtx`, `.logarchive`, journal files are not archives and not parsed |
| SSH + `tail -F`, `less`, `grep` | **Covered**: Remote File (live window plus Remote Cache), Remote Command | |
| SSH + `journalctl -f` | **Works as a Remote Command typed by hand** | No template; `journalctl -o json` would need a Log Format |
| SSH then SFTP download and open | **Covered**: Remote Copy, Transfer | |
| `docker logs -f`, `kubectl logs -f` on an SSH host | **Works as a Remote Command typed by hand** | ADR-0027 already names `kubectl logs -f` as a typical Remote Command, so this is intended, but there is no template |
| `docker` / `kubectl` / cloud CLI on this computer | **Only through a file**: `<command> 2>&1 \| tee -a file`, followed as a Local Live File (ADR-0032) | The tension described in the summary |
| Serial / UART console | **Covered** | |
| Telnet on legacy gear | **Covered** | |
| ADB logcat, buffers, one app by uid | **Covered**, with reconnect from the last line (CONTEXT.md "Logcat") | |
| Android `bugreport` | Not named in CONTEXT.md | [Inference] a downloaded file opens as a local file; no `adb bugreport` action |
| iOS (`idevicesyslog`, Console, `log stream`) | **Not covered** | Gap |
| Windows Event Log (local or remote, `wevtutil`) | **Not covered**; no `.evtx` reader | Gap |
| RDP then open logs | Out of scope | |
| Syslog receiver (UDP 514, TCP/TLS 6514) | **Not covered** | Gap; turns the app from a client into a server |
| OTLP receiver (4317/4318) | **Not covered**; OTLP JSON Lines is a built-in Log Format and a reader (ADR-0035) | Files only, no live receiver |
| HTTP follow (journal gateway SSE, Loki WebSocket tail) | **Not covered** | Gap |
| Cloud logging (CloudWatch, GCP, Azure Monitor) | **Not covered** | Gap; the second note found these read mostly in the vendor's own web UI |
| Hosted platforms (Elastic, Splunk, Grafana) | **Not covered** | Same |
| Browser DevTools console | **Covered** | |

## 3. Where the gaps matter

All **[Inference]**. The second note found no source that measures frequency, so this is about fit, not demand.

1. **Cheapest wins are templates, not new Connection Types.** `journalctl -f`, `docker logs -f`, `kubectl logs -f` already run as Remote Commands. Offering them as ready-made Log Commands on an SSH Device (the way a Telnet Device has a Log Command) needs no new protocol code. `journalctl -o json` (one JSON object per line, per the second note) would need only a Log Format.
2. **A receiver is a different feature, but a small one if it writes a file.** It makes the app listen on a port: new security surface, new lifecycle, and a question against "files or servers" as the two inputs (ADR-0018, parsed-view-only). The products read show a pattern that avoids most of this: LogViewPlus's syslog UDP/TCP listener writes what it receives to a local file and parses it like any other file [product note, LV4, LV5]. In log_nsh terms that is a Local Live File fed by a listener, which keeps ADR-0032 (the app runs no command) and reuses Log Format and Log Space. [Inference] This is the cheapest shape of a receiver; whether to build it is still a decision of its own, not an addition to the Device list.
3. **ADR-0032 is the hard edge.** It was decided for good reasons (per-OS shell code, stdin, agent risk). It means `kubectl` and cloud CLIs on this computer are never started by the app. The note does not argue against it. The options that keep it: a documented `tee` recipe next to the existing "Follow output of a program…" box, or reaching a host that holds the credentials over SSH.
4. **Windows Event Log and iOS are platform gaps, not protocol gaps.** Neither is a connection type in a MobaXterm-style tool. The earlier note ranks both low on evidence (none for either).
5. **RDP, VNC, X11, Mosh, FTP stay out.** None of the access paths in the second note needs them for reading a log.

## 4. Closest peers, from the product survey

From `log-viewer-and-receiver-products.md` (its sources and unverified list apply). Comparisons are **[Inference]**.

| Peer | What it has that log_nsh lacks | What log_nsh has that it lacks (on pages read) |
|---|---|---|
| LogViewPlus (Windows) | Syslog UDP/TCP listeners writing to a file; Event Logs; databases | ADB, serial, Telnet, browser console; live merge of several devices with a clock offset each |
| Log4View (Windows) | UDP and TCP receivers | SSH, ADB, serial; not tied to log4net/log4j shapes |
| lnav (terminal) | SQL over logs; Kubernetes and `docker://` sources | GUI with columns; ADB, serial, Telnet, browser console |
| Logdy (binary + browser) | Socket receiver; program-output mode (`stdin`) | SSH, ADB, serial; ADR-0032 rules the program-output mode out here |
| otel-desktop-viewer | OTLP receiver, DuckDB storage | Files, SSH, ADB, serial; log_nsh reads telemetry from files only (ADR-0035) |
| Android Studio Logcat | IDE integration | Merging across devices |

Two corrections this survey makes to the sections above:

- Section 3 point 2 now treats a receiver as a known pattern, not a novelty: among the products read, receivers and file reading already live in one desktop tool (LogViewPlus, Log4View). What none of them shows is the set of device connections.
- Windows Event Log is not only a gap in the access-path table: LogViewPlus lists it as an input, so it is a normal expectation for a Windows log viewer.

## 5. Not checked

- No code was read; the table follows CONTEXT.md and the ADRs. A claim there may be out of date if the code changed since (several changes were archived on 2026-12-17/18).
- `Rlogin`, `Raw TCP`, `Mosh` rows depend on the first note, whose own cells for them rest on the sources listed there.
- Product facts (LogViewPlus, Log4View, Logdy, lnav and the rest) come from the product note; its unverified list applies, including that LogViewPlus's SFTP tail and merge-by-date were seen only in search snippets.
- Whether any user of log_nsh needs a receiver, Event Log or iOS is not answered by any source in the notes.

## Sources

- `docs/research/remote-session-connection-types.md` (connection types per tool, with its own sources)
- `docs/research/log-access-paths-by-connection-type.md` (access paths and their evidence)
- `docs/research/log-viewer-and-receiver-products.md` (receivers and readers on the market, with its own sources and unverified list)
- `CONTEXT.md`: Device, Connection Type, This Computer, Device Files, Device Shell, Transfer, Jump Server, Logcat, Browser Console, Serial Stream, Log Command, Archive, Telemetry Mapping
- `docs/adr/0009`, `0010`, `0027`, `0028`, `0032`, `0033`, `0035`
