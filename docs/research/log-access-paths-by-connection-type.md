# How logs are actually read through each connection type or access path

## Question

When people look at logs, which connection types and access paths do they usually use? For each path in the MobaXterm-style list (`docs/research/remote-session-connection-types.md`) and for the paths that list leaves out (docker, kubectl, journald, syslog, OTLP, cloud log APIs), what commands or APIs read the log, is it live tail, history or download, and what evidence says how common it is?

Conventions:

- Sources were read on 2026-12-19. Only official docs, man pages, RFCs, spec pages and first-party survey pages are used. Each claim carries a tag like `[F1]`; the tag resolves to a URL in "Sources". A page I could not read in full is listed in "Unverified".
- **Docs show what a path is designed for, not how often it is used.** Only surveys give frequency. No survey found asks "how do you read logs" by access path. Every ranking below is therefore **[Inference]**, built from adjacent survey numbers, and says so.
- **[Inference]** marks what I conclude, not what a source says. "none found" = I searched and found no primary frequency data; it is not proof that none exists.
- Not repeated here: how people debug with logs (`docs/research/log-debugging-user-behavior.md`, Barik 2016, Beller 2018), the session types of terminal managers (`remote-session-connection-types.md`), running a program through the local shell (`local-shell-command-output.md`, ADR-0032), the Device model (`devices-sources-commands-concept-model.md`), the OTel log schema (`opentelemetry-logs-schema-and-viewer-ui.md`).
- No code was read or changed.

## Summary

- **Two paths carry most log reading: a file or command output on a machine reached over SSH (or the local machine), and a hosted platform's web UI.** [Inference] The first is the oldest and has the only direct frequency number: among developers who develop remotely, 80% connect over SSH (JetBrains 2022) [F5]. The second is where the cloud-native surveys point: 87% of Grafana's respondents rely on logs [F2], and every cloud and platform vendor read here puts a web console first [C2, C3, C6, C8].
- **Containers made `docker logs` and `kubectl logs` a main path for server-side developers.** Docker is used by 71.1% of respondents and Kubernetes by 28.5% (Stack Overflow 2025) [F1]. Both commands read a node-local copy that rotates, so history lives elsewhere [K1, K2, D1].
- **Mobile is its own path with its own tools:** `adb logcat` or the Android Studio Logcat window for live, `adb bugreport` zip for a customer's report [A1, A2, A3]; Console.app or `idevicesyslog` for iOS [I1, I3]. No frequency data.
- **Windows enterprise logs are read through Event Viewer, `wevtutil`, `Get-WinEvent`, or forwarded to a collector over WinRM** [W1, W2, W4, W5]. The first three read `.evtx` files and remote machines; none follows live. No frequency data.
- **Serial and Telnet matter for embedded and network gear:** the Linux serial console, ESP-IDF monitor, Cisco `terminal monitor` [E1, E2, E3]. No frequency data; the one embedded survey page I read has no debug-method figures [F7].
- **Network transports (syslog, OTLP, journal-remote, gatewayd) are push or serve protocols, not "connections" a viewer opens.** Syslog and OTLP deliver to a receiver; only `systemd-journal-gatewayd` and Loki's tail endpoint are pull-and-follow over HTTP [R1-R4, O1, J2, C4].
- **Confidence:** high on how each path works (official docs); low on how common each is. The only usable frequency numbers are tool-adoption surveys (Docker, Kubernetes, SSH for remote dev, "logs used"), and all are from self-selected samples (JetBrains users, CNCF community, Grafana community).

## 1. Table: access path, how logs are read, evidence

Live = follow new lines. History = query past lines. Download = copy a file, then open it elsewhere.

| Access path | How logs are read (commands / APIs) | Typical user / scenario | Live / history / download | Frequency evidence | Source |
|---|---|---|---|---|---|
| Local files and local shell | `tail -f` follows the descriptor; `tail -F` follows the name and retries across rotation; `less`, `grep` | Developer on own machine; support opening a received file | Live (`tail`), history, file | none found directly; Beller: 72.2% of 176 surveyed view log files (quoted in `log-debugging-user-behavior.md`, not re-read) | [S1] |
| SSH + exec | `ssh host command` runs the command on the remote host instead of a login shell, so `tail -f`, `journalctl -f`, `docker logs -f`, `grep` all run remotely; `-t` forces a pty; `-J` jump host | Server/ops, developer on a VM, anyone with a Linux host | Live and history | **SSH is the way 80% connect, of those who "develop remotely"; 53% of developers had edited code on remote machines** (JetBrains DevEco 2022; base of the 80% not stated; JetBrains-user sample). Not a log-specific figure | [S2], [F5] |
| SFTP / SCP then open locally | `sftp`, `scp`; since OpenSSH 9.0 `scp` uses the SFTP protocol by default (`-O` for legacy), to avoid remote-shell quoting problems | Pulling rotated or archived files; support collecting a customer's file | Download only | none found | [S3] |
| `journalctl` on a systemd host (over SSH) | `journalctl -f` (follow, implies `-n`), `-n`, `-u unit`, `-S since`, `-o json` (one object per line), `-o short-iso`, `--cursor`/`--after-cursor` to resume | Linux server ops, anything under systemd | Live and history | none found | [J1] |
| journald from other sources | `journalctl -D dir`, `--file` glob, `--root`, `--image` read journal files or disk images offline; `-M` reads a local container, not a remote host; `-m` merges including remote journals | Post-mortem on a copied `/var/log/journal`; container hosts | History (offline) | none found | [J1] |
| journald over the network | `systemd-journal-gatewayd` serves HTTP(S) on port 19531: `/entries`, `follow` parameter, `Accept: text/plain`, `application/json`, `text/event-stream`, or export format; `systemd-journal-remote` receives export-format streams (HTTPS POST `/upload`, port 19532) or pulls with `--url` from gatewayd, and writes `.journal` files; `journalctl -o export` makes the stream | Fleets that centralise journals | Live (`follow`, SSE) and history (Range header) | none found | [J1], [J2], [J3] |
| Serial / UART console | Kernel `console=ttyS0,115200` sends kernel messages to a serial port; `idf.py monitor` (ESP-IDF) is a serial terminal that shows the target's UART log; screen/`minicom`/terminal managers read the same port | Embedded and IoT bring-up, headless boards | Live (no history unless the host app records) | none found; JetBrains State of Embedded 2025 page has no debug-method figures | [E1], [E2], [F7] |
| Telnet on legacy gear | Cisco IOS: `terminal monitor` shows syslog and debug output on the current VTY (Telnet or SSH) session; `logging monitor` sets the severity | Network engineers on routers and switches | Live; history via `show logging` | none found | [E3] (search snippet) |
| ADB: `adb logcat` | `adb logcat` = `adb shell logcat`; filters `tag:priority` (`*:S` silences the rest), `-v` formats (`threadtime` default), `-b` buffers (`main`, `system`, `crash`, `radio`, `events`, `all`), `-d` dump; buffers are circular in `logd` | Android developers, OEM engineers, QA | Live; history only as far as the ring buffer goes | none found. Docs: command-line logcat is for OS developers too, "app developers expected to use Android Studio instead" | [A1] |
| ADB: Android Studio Logcat window | Query by `tag`, `package`, `level`, `age`, `is:crash`, `is:stacktrace`, negation `-tag:`, regex `tag~:`; one tab or split per device | Android app developers | Live (scrolls to end by default); history within the IDE buffer | none found | [A3] |
| ADB: `adb bugreport` / device "Take bug report" | Zip with `bugreport-*.txt` holding `dumpsys`, `dumpstate` and `logcat`; pull from `/bugreports` with `adb pull`; end users cannot easily share it, so the docs point to Play Console and Firebase Crashlytics instead | Support and QA getting a snapshot from a device or a tester | Download (snapshot) | none found | [A2] |
| iOS / macOS: Console.app | Console shows the Mac and connected iPhone, iPad, Apple Watch, Apple TV in a Devices list; press Start to stream | Apple developers | Live and history | none found | [I1] |
| iOS / macOS: `log` CLI | `log stream` (live), `log show` (stored data or `--archive x.logarchive`), `log collect` (make an archive), per a third-party mirror of the man page | Apple developers, support collecting archives | Live, history, download | none found | [I4] (mirror, not Apple) |
| iOS: `idevicesyslog` | libimobiledevice tool that relays a connected device's syslog; supports devices with Wi-Fi sync | Developers without Xcode; Linux/Windows hosts | Live | none found | [I3] |
| Windows Event Viewer / `wevtutil` | `wevtutil qe Application /c:3 /rd:true /f:text` reads a log; `/lf:true` reads an `.evtx` file; `/q:` XPath; `epl` exports to `.evtx`; `/r:host /u:` runs against a remote computer | Windows admins, support | History and download; no follow option in the syntax | none found | [W1] |
| `Get-WinEvent` (PowerShell) | `-LogName`, `-Path *.evtx`, `-FilterHashtable`, `-FilterXPath`, `-MaxEvents`, `-ComputerName`/`-Credential` (one host per call; does not use PowerShell remoting, needs the "Remote Event Log Management" firewall exception) | Windows ops scripting | History and download; no follow parameter in the syntax | none found | [W2], [W3] |
| Windows Event Forwarding | Sources push to a collector over WinRM (`winrm quickconfig`, `wecutil qc`); events land in the collector's `ForwardedEvents` log; source-initiated or collector-initiated subscriptions | Windows enterprise with many hosts | Near-live and history, on the collector | none found | [W4], [W5] |
| RDP, then open logs on the remote desktop | No log API: a remote-desktop session carries pixels; the user then opens Event Viewer or a file inside it | Windows admins, vendor support sessions | Whatever the remote tool does | none found. JetBrains 2022: 45% of remote developers use "remote desktop solutions" (not log-specific) | [F5] |
| `docker logs` | `docker logs -f --tail N --since --until -t`; default driver `json-file`; `docker logs` returns nothing for the `none` driver; other drivers listed: `local`, `syslog`, `journald`, `gelf`, `fluentd`, `awslogs`, `splunk`, `etwlogs`, `gcplogs` | Developers and ops on a Docker host (local or over SSH) | Live and history (host-local, rotating) | **Docker used by 71.1% of all respondents, 73.8% of professional developers (Stack Overflow 2025)**; the question is about tool use, not logs | [D1], [D2], [F1] |
| `kubectl logs` | `-f`, `--tail` (default all lines, or 10 with a selector), `--since`, `--since-time`, `-l selector`, `--all-containers`, `-c`, `-p` previous container, `--prefix`, `--timestamps`, `--max-log-requests` (default 5). The kubelet reads the node's log file; rotation defaults 10Mi x 5 files; Kubernetes has no native log storage, so cluster-level logging needs a separate backend | Developers and SREs on a cluster | Live and short history | **Kubernetes used by 28.5% (30.1% professional) (Stack Overflow 2025); 80% of ~750 CNCF-survey respondents run it in production (up from 66%)**. Both are tool-use figures from self-selected samples | [K1], [K2], [F1], [F3], [F4] |
| Syslog over UDP / TCP / TLS | RFC 5424 defines the message (structured data; receivers accept at least 480 octets, SHOULD accept 2048) and "does not specify any transport"; implementations MUST support TLS and SHOULD support UDP. RFC 5425: TLS, port 6514, octet-counting. RFC 5426: UDP, port 514, one message per datagram, no delivery guarantee. RFC 6587: documents plain TCP framing as practised. RFC 3164: older informational BSD description | Network gear, appliances, Linux `rsyslog` forwarding to a central server | Push to a receiver; a viewer must be the receiver or read the receiver's files | none found | [R1]-[R5] |
| OTLP | Push protocol: gRPC port 4317, HTTP port 4318 (protobuf or JSON), logs path `/v1/logs`; the spec describes Export requests, no query API. SDKs and Collectors send; applications keep their logging library and add an appender or bridge | Instrumented cloud-native services | Push | **48% of Grafana survey respondents use OpenTelemetry for logs; 79% use OTel in some capacity** (1,255 responses, Grafana-recruited) | [O1], [O2], [F2] |
| Hosted platform: AWS CloudWatch Logs | Web console; `aws logs tail group --follow --since 5m --filter-pattern` polls; `aws logs start-live-tail` streams (up to 3 hours; samples above 500 events/s; console Live Tail needs WebSockets) | AWS users | Live and history | Stack Overflow 2025: AWS used by 43.3% (not log-specific) | [C1], [C2], [F1] |
| Hosted platform: Google Cloud Logging | Logs Explorer in the console; `gcloud logging read`; `gcloud alpha logging tail` (live, Preview, needs Python 3 and `grpcio`); API `entries.list`, `entries.tail` | GCP users | Live and history | Stack Overflow 2025: Google Cloud 24.6% | [C3], [F1] |
| Hosted platform: Azure Monitor Logs | Log Analytics in the portal is "the primary tool"; KQL; PowerShell `Invoke-AzOperationalInsightsQuery`; Log Analytics query API; client libraries (.NET, Go, Java, JS, Python). Live tail is not described on that page | Azure users | History (query) | Stack Overflow 2025: Azure 26.3% | [C6], [F1] |
| Hosted platform: Grafana Loki | Grafana UI; `logcli query` (`LOKI_ADDR`, `--since`, `-o raw|jsonl`, `-t` to tail); HTTP `GET /loki/api/v1/query_range`, WebSocket `GET /loki/api/v1/tail`, `POST /loki/api/v1/push`; tenant header `X-Scope-OrgID` | Teams on the Grafana stack | Live (WebSocket) and history | Grafana survey gives no Loki-specific figure; Prometheus used in production by 67% | [C4], [C5], [F2] |
| Hosted platform: Elastic / Kibana | Discover: KQL or Lucene queries on a data view; Elastic docs also describe tailing logs from Discover (search snippet) and a "Stream live" control in the older Logs Stream, disabled by default in 8.19 | Elastic users | History, with live view | none found | [C7] |
| Hosted platform: Splunk | Three ways: Splunk Web (Search app), CLI (Splunk Enterprise only), REST search jobs; real-time search via `search_mode=realtime`; the page does not name a primary method | Splunk users | History and real-time search | Stack Overflow 2025: Splunk 4.5%, Datadog 8.9%, Prometheus 11.8%, New Relic 3.8% (tool use) | [C8], [C9], [F1] |
| CI run logs | GitHub Actions: web UI (search, line links), "Download log archive", `gh run view RUN_ID --log` | Developers after a failed build | Live in UI, history, download | none found | [G1] |
| Browser / vendor consoles | Same as the hosted rows: the log is read in the vendor's web UI, query by the vendor's language | Anyone with the vendor login | Varies | see hosted rows | see above |

## 2. By scenario

Which path each kind of user reaches for, from how the docs position each path. **[Inference]** where marked; the pairing of scenario and path is my reading, not a survey result.

| Scenario | Paths used | Why (from the sources) |
|---|---|---|
| Developer, local | Local files, `tail -f`, terminal output of the program; IDE debug console; local `docker logs -f`; local `kubectl logs` against a kind or dev cluster **[Inference]** | Docker 71.1% of respondents [F1]; Beller 72.2% view log files (quoted in `log-debugging-user-behavior.md`) |
| Server / ops | SSH + `tail`/`journalctl -f`/`grep`; SFTP/SCP of rotated files; syslog to a central host; hosted platform for history | SSH is 80% of remote-development connections [F5]; journald tools [J1]; syslog [R1-R4] |
| Embedded / IoT | Serial console and a serial monitor; SSH to the board once it has a network stack; syslog or OTLP out of the board when networked **[Inference]** | Linux serial console [E1]; ESP-IDF monitor reads UART only, no network mode on that page [E2] |
| Network gear | SSH or Telnet CLI (`terminal monitor`, `show logging`); syslog to a server; serial console for first setup | Cisco commands [E3]; syslog RFCs [R1-R4] |
| Mobile | `adb logcat` or Android Studio Logcat for live; `adb bugreport` zip for QA and support; Console.app, `log`, `idevicesyslog` for iOS | [A1]-[A3], [I1]-[I4] |
| Windows enterprise | Event Viewer (local, or "connect to another computer"); `wevtutil` and `Get-WinEvent` for scripts; WEF to a collector over WinRM; RDP to read logs on the machine itself **[Inference]** | [W1]-[W5]; no source states how often RDP is used for this |
| Cloud-native | `kubectl logs` and `docker logs` for the last minutes; hosted platform (CloudWatch, GCP Logging, Azure Log Analytics, Loki/Grafana, Kibana, Splunk) for history; OTLP out of services | Kubernetes keeps only the latest rotated file per container and has no native log store [K2]; platform docs [C1]-[C9] |
| Support / customer-supplied | Zip or file by email or ticket: Android bugreport, Apple `.logarchive` or sysdiagnose, `.evtx`, journal files, CI log archive, copied `/var/log` | [A2] (docs say end users "cannot easily" share it, so Crashlytics/Play Console are offered); [I4]; [W1] export; [J1] offline read; [G1] |

## 3. Implications for a log viewer's input model

All **[Inference]**, tied to the evidence above.

1. **SSH plus a remote command covers more paths than its session-type name suggests.** `journalctl -f`, `docker logs -f`, `kubectl logs -f` (when `kubectl` is on the SSH host), `tail -F` and `grep` all stream stdout over `ssh host command` [S2, J1, D1, K1, S1]. A viewer that has "Remote Command on an SSH Device" already reaches most server and container paths without a new Connection Type. What it needs is ready-made command templates; `journalctl -o json` gives one JSON object per line [J1], which a structured viewer can parse. How `docker logs` and `kubectl logs` order stdout and stderr is not stated on the pages I read.
2. **The MobaXterm-style list has no log-specific rows.** None of the types in `remote-session-connection-types.md` is a docker, kubectl, journald, syslog, OTLP or cloud-API source. Those are where cloud-native logs live [K2, D2, C1-C9]. **Missing for log use:** (a) a syslog receiver (UDP 514, TCP/TLS 6514) [R3, R2]; (b) an OTLP receiver (4317/4318) [O1]; (c) HTTP pull-and-follow sources: `systemd-journal-gatewayd` (SSE) [J2] and Loki tail (WebSocket) [C4]; (d) cloud CLIs or APIs such as `aws logs tail` / `start-live-tail`, `gcloud logging read` and `tail` [C1-C3]. (a) and (b) change the viewer from a client into a server, which is a different feature from "connect to a Device".
3. **`kubectl` and the cloud CLIs run on This Computer.** ADR-0032 says the app runs no command here and follows program output through a file (see `local-shell-command-output.md`). So the `kubectl logs -f` and `aws logs tail` paths are reachable today only by the user teeing output to a file the app follows, or over SSH to a jump host that has the credentials. Whether that is enough depends on how many users hold cloud credentials on their own machine; no source answers that.
4. **History and live are different paths for the same system.** `kubectl logs` and `docker logs` keep a small rotating window [K2, D1]; Loki, CloudWatch, GCP and Azure keep the history and offer a separate live mode [C1-C5]. A Source that is only "follow" misses the history path; one that is only "query" misses the live path.
5. **Download then open is a real path, not a fallback.** Support gets zips, `.evtx`, `.logarchive`, journal files and CI archives [A2, W1, I4, J1, G1]. Opening files and archives is as much a first-class input as a connection.
6. **Rank by evidence, with the caveat.** For frequency the sources only support: SSH for remote work (80% of remote developers [F5]) and Docker/Kubernetes adoption [F1, F3] are common; for everything else there is no number. **[Inference]** An ordering that follows the evidence and the docs is: local files and SSH-run commands first; container commands second; hosted platforms (browser) third, mostly read in their own web UI where a desktop viewer competes with a vendor console; then Android, Windows Event Log, serial, iOS, syslog/OTLP receivers. Do not read this as measured: only the first two groups have any survey support.
7. **Telnet and serial rank low by evidence, not by importance.** They show up only in embedded and network-gear scenarios [E1-E3]. No source measures them. The reason to keep them is that nothing else reaches those devices, not that many users have them.

## Unverified

- **No primary source measures how logs are read by access path.** Every "how common" statement in section 3 is inference from adjacent surveys.
- JetBrains DevEco 2022 figures (80% SSH, 45% remote desktop, 53% edited remotely) come from the survey landing page; the base of the 80%, the question's multi-select wording and the sample size were not stated on the page [F5]. The 2023 page lists the questions without percentages [F6]. 2024 and 2025 remote-development figures not found.
- Stack Overflow 2025: the page I read has no operating-system, embedded or observability-tool section (Grafana, ELK and Sentry are not in the list); I could not reach the OS figures because the page text was truncated [F1].
- CNCF 2024: the full report PDF could not be text-extracted; the figures (80% Kubernetes in production, 750 respondents) come from CNCF's report and announcement pages [F3, F4]. No observability or log figure was found there.
- Grafana 2025: respondents were recruited through Grafana's own channels and events; the page does not discuss bias [F2]. No breakdown of how respondents query logs (UI vs CLI) and no Loki figure.
- Eclipse IoT & Embedded Developer Survey 2024: only a press-release snippet was seen (Linux 46%, FreeRTOS 29% as OS); I did not read the report, so debug and log-method data may exist there.
- Apple: `developer.apple.com/documentation/os/logging/viewing_log_messages` returned only a title, so `log stream/show/collect` rests on a third-party mirror of the man page [I4]. Not confirmed on an Apple page.
- Cisco: the `terminal monitor` and `logging monitor` descriptions come from search-result snippets of Cisco command references (`cf_m1.html` and others); I did not open the pages, and the IOS XE syslog configuration page returned 404.
- Elastic: live-tail in Kibana comes from search-result snippets (`explore-logs`, the 8.19 `tail-logs` page); the Discover page I opened does not mention live tail [C7].
- Splunk: `search_mode=realtime` comes from a search-result snippet of the REST docs [C9]; the CLI is "Splunk Enterprise only" per [C8].
- Docker: that `docker logs` works with `local`, `json-file`, `journald` and uses a local cache for remote drivers ("dual logging") comes from a search snippet of `dual-logging`; I opened only the logging-configuration page, which does not say which drivers `docker logs` reads [D2].
- Kubernetes logging page: text was cut off before the cluster-level logging subsections and any journald/kubelet text; those parts are not used [K2].
- Windows: Event Viewer "Connect to another computer" is documented on Microsoft pages for other products (Host Integration Server, SQL Server), seen in search results only; I cite the Win32 remote-access page for the firewall requirement [W3].
- Not covered: `multitail`, `lnav`, `stern` and similar tools (no first-party docs read in this pass; lnav and klogg are covered in `log-debugging-user-behavior.md`); Telnet usage data; IPMI/BMC serial-over-LAN; Windows Event Log live tail (`Get-WinEvent` syntax has no follow parameter, but other APIs such as `EvtSubscribe` may support it; not read).
- Whether any survey asks about syslog, journald, serial or ADB use: not found.

## Sources

Read on 2026-12-19.

**Frequency (surveys and first-party reports)**
- [F1] Stack Overflow Developer Survey 2025, Technology: https://survey.stackoverflow.co/2025/technology/ (Cloud development: Docker 71.1%, Kubernetes 28.5%, AWS 43.3%, Azure 26.3%, Google Cloud 24.6%, Prometheus 11.8%, Datadog 8.9%, Splunk 4.5%, New Relic 3.8%; 24,473 respondents on this question, 20,070 professional developers)
- [F2] Grafana Labs, 2025 Observability Survey takeaways (vendor first-party): https://grafana.com/blog/2025/03/25/observability-survey-takeaways (1,255 responses; logs 87%; OTel for logs 48%)
- [F3] CNCF, Cloud Native 2024 Annual Survey: https://www.cncf.io/reports/cncf-annual-survey-2024/ (750 respondents)
- [F4] CNCF announcement, 2025-04-01: https://cncf.io/announcements/2025/04/01/cncf-research-reveals-how-cloud-native-technology-is-reshaping-global-business-and-innovation/ (Kubernetes in production 80%, from 66%)
- [F5] JetBrains Developer Ecosystem 2022, Remote Dev: https://jetbrains.com/lp/devecosystem-2022/remote-dev
- [F6] JetBrains Developer Ecosystem 2023, Remote Dev (questions only): https://jetbrains.com/lp/devecosystem-2023/remote-dev
- [F7] JetBrains, State of Embedded 2025: https://lp.jetbrains.com/the-state-of-embedded-2025
- Barik 2016 and Beller 2018: see `docs/research/log-debugging-user-behavior.md` for the links; quoted from that note, not re-read.

**Local files, SSH, SFTP**
- [S1] `tail(1)`: https://www.man7.org/linux/man-pages/man1/tail.1.html
- [S2] `ssh(1)`, OpenBSD: https://man.openbsd.org/ssh
- [S3] OpenSSH 9.0 release notes: https://www.openssh.org/txt/release-9.0

**systemd**
- [J1] `journalctl(1)`: https://www.freedesktop.org/software/systemd/man/latest/journalctl.html
- [J2] `systemd-journal-gatewayd.service(8)`: https://www.freedesktop.org/software/systemd/man/latest/systemd-journal-gatewayd.service.html
- [J3] `systemd-journal-remote.service(8)`: https://www.freedesktop.org/software/systemd/man/latest/systemd-journal-remote.service.html

**Containers**
- [D1] `docker container logs`: https://docs.docker.com/reference/cli/docker/container/logs/
- [D2] Docker, configure logging drivers: https://docs.docker.com/engine/logging/configure/
- [K1] `kubectl logs` reference: https://kubernetes.io/docs/reference/kubectl/generated/kubectl_logs/
- [K2] Kubernetes, Logging Architecture: https://kubernetes.io/docs/concepts/cluster-administration/logging/

**Syslog and OpenTelemetry**
- [R1] RFC 5424: https://www.rfc-editor.org/rfc/rfc5424
- [R2] RFC 5425: https://www.rfc-editor.org/rfc/rfc5425
- [R3] RFC 5426: https://www.rfc-editor.org/rfc/rfc5426
- [R4] RFC 6587: https://www.rfc-editor.org/rfc/rfc6587
- [R5] RFC 3164: https://www.rfc-editor.org/rfc/rfc3164
- [O1] OTLP specification: https://opentelemetry.io/docs/specs/otlp/
- [O2] OpenTelemetry, Logs concept: https://opentelemetry.io/docs/concepts/signals/logs/

**Embedded and network gear**
- [E1] Linux kernel, Serial Console: https://docs.kernel.org/admin-guide/serial-console.html
- [E2] ESP-IDF Monitor: https://docs.espressif.com/projects/esp-idf/en/latest/esp32/api-guides/tools/idf-monitor.html
- [E3] Cisco IOS Configuration Fundamentals Command Reference (`terminal monitor`; search snippet): https://www.cisco.com/c/en/us/td/docs/ios/fundamentals/command/reference/cf_book/cf_s5.html

**Mobile**
- [A1] Android, logcat command line: https://developer.android.com/tools/logcat
- [A2] Android, capture and read bug reports: https://developer.android.com/studio/debug/bug-report
- [A3] Android Studio, Logcat window: https://developer.android.com/studio/debug/logcat
- [I1] Apple, Console log messages: https://support.apple.com/guide/console/log-messages-cnsl1012/mac
- [I3] libimobiledevice README: https://github.com/libimobiledevice/libimobiledevice
- [I4] `log(1)` third-party mirror (SS64, not Apple): https://ss64.com/mac/log.html

**Windows**
- [W1] `wevtutil`: https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/wevtutil
- [W2] `Get-WinEvent`: https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.diagnostics/get-winevent
- [W3] Windows Event Log, Accessing Remote Computers: https://learn.microsoft.com/en-us/windows/win32/wes/accessing-remote-computers
- [W4] Windows Event Collector: https://learn.microsoft.com/en-us/windows/win32/wec/windows-event-collector
- [W5] Configure Computers to Forward and Collect Events: https://learn.microsoft.com/en-us/previous-versions/windows/it-pro/windows-server-2008-R2-and-2008/cc748890(v=ws.11)

**Hosted platforms and CI**
- [C1] AWS CLI `logs tail`: https://docs.aws.amazon.com/cli/latest/reference/logs/tail.html
- [C2] CloudWatch Logs Live Tail: https://docs.aws.amazon.com/AmazonCloudWatch/latest/logs/CloudWatchLogs_LiveTail.html
- [C3] Google Cloud Logging, gcloud tools: https://docs.cloud.google.com/logging/docs/reference/tools/gcloud-logging
- [C4] Grafana Loki HTTP API: https://grafana.com/docs/loki/latest/reference/loki-http-api/
- [C5] LogCLI getting started: https://grafana.com/docs/loki/latest/query/logcli/getting-started/
- [C6] Azure Monitor log queries: https://learn.microsoft.com/en-us/azure/azure-monitor/logs/log-query-overview
- [C7] Elastic Discover (live tail from search snippets of https://www.elastic.co/docs/solutions/observability/logs/explore-logs): https://www.elastic.co/docs/explore-analyze/discover/discover-get-started
- [C8] Splunk, search with Splunk Web, CLI or REST API: https://help.splunk.com/en/splunk-cloud-platform/search/search-manual/10.6/search-overview/search-with-splunk-web-cli-or-rest-api
- [C9] Splunk REST, creating searches (search snippet): https://help.splunk.com/en/splunk-enterprise/leverage-rest-apis/rest-api-tutorials/10.0/rest-api-tutorials/creating-searches-using-the-rest-api
- [G1] GitHub Docs, workflow run logs: https://docs.github.com/en/actions/how-tos/monitor-workflows/use-workflow-run-logs
