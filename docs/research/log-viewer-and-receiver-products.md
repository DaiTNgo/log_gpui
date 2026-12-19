# Log receivers and static log readers: what products exist and how they work

## Question

Which existing products (a) act as log **receivers** (they listen on a port; syslog, OTLP, HTTP, GELF and so on are pushed to them) and (b) read logs **statically** from files or remote machines, and how does each work according to its own pages? Do a desktop app that reads files, SSH, ADB and serial on one timeline, and one that could add a receiver, already have peers?

Conventions:

- Sources were read on 2026-12-19. Only vendor docs, product pages, official repositories and their GitHub release data are used. No listicles or reviews. Each claim carries a tag like `[GL1]`; the tag resolves to a URL in "Sources".
- **Maintained** = date of the latest release from the official repo (GitHub REST API `releases/latest`, tag `[GH]`) or the vendor download page. "Year not shown" means the GitHub releases page showed day and month only (the API was rate-limited for those repos). "unknown" = not found.
- Cell values: a cell that says "not read" means the pages I read do not say; it is absence of evidence, not proof the product lacks it. **[Inference]** marks my conclusion, not a source's statement.
- What the app does is taken from `CONTEXT.md` and the earlier notes: `log-access-paths-by-connection-type.md`, `connection-type-coverage-vs-log-nsh.md`, `remote-session-connection-types.md`. Not repeated here: how each access path works, and the MobaXterm-style session types. No code was read or changed.

## Summary

- **Server/platform receivers are crowded.** Of the ten read (Graylog, Splunk, Elastic, Loki, Datadog, Seq, OpenObserve, SigNoz, Jaeger, Tempo), eight take logs and two (Jaeger, Tempo) are traces only [JG1, TP1]. The eight take pushed data over HTTP or OTLP. Syslog or raw TCP/UDP arrives directly (Graylog, Splunk, Elastic Logstash) or through a separate input, agent or collector (Seq, Loki via Alloy, SigNoz, Datadog Agent). Splunk's docs tell users to use a syslog server for syslog [SP1], and OpenObserve removed its built-in syslog listener in v0.16.0 (Sep 2025) [OO2].
- **Collectors without a UI are mature and uniform:** rsyslog, syslog-ng, Fluent Bit, Fluentd, Vector and the OpenTelemetry Collector all listen on syslog and/or OTLP and forward elsewhere; none is a viewer.
- **Desktop single-user receivers are a thinner, older field.** Syslog-only Windows servers (Kiwi, Visual Syslog Server, Syslog Watcher), Java-logging socket viewers (Chainsaw archived 2026-05-19 [CH1]; Lilith last commit 2021-12-14 [GH]), and a young, active OTLP group (otel-desktop-viewer, otel-tui, the Aspire dashboard).
- **Static readers are crowded but mostly file-only.** Merge by time across files is documented for lnav [LN2], LogViewPlus [LV8], Log4View [L4V2], multitail [MT1] and the SSMS Log File Viewer [SS1]. Remote reading over SSH/SFTP: lnav [LN2], LogViewPlus [LV1], LogExpert (SFTP plugin) [LX1], multitail through `ssh ... tail -f` [MT2].
- **Files/SSH plus a receiver in one desktop tool exists among the products read:** LogViewPlus lists local files, FTP/FTPS/SFTP/SCP, Windows Event Logs, databases, and Syslog/UDP/TCP listeners [LV1, LV2, LV4, LV5]; Log4View lists files plus UDP and TCP receivers [L4V2]. Neither page names ADB, serial or Telnet.
- **Files + SSH + ADB + serial on one timeline AND a receiver, single-user desktop: none found among the products read.** Android Studio Logcat covers ADB with tabs and splits per device, not one merged timeline [AL1]. [Inference] The app's combination (ADB, serial, Telnet, browser console and SSH merged in one Live Log Space) has no peer in this list; what has peers is each half separately.
- **Confidence:** high on ports and defaults where a docs page was read; low on user counts (no source here measures them).

## Table A: receivers

Columns: type; inputs and default ports; where it runs; users; UI for viewing; merge/timeline; license and parsing; maintained; source. "UI" = has its own viewer.

### A1. Server / platform

| Product | Type | Inputs / ports | Runs where | Users | UI | Merge / timeline | License; parsing | Maintained | Source |
|---|---|---|---|---|---|---|---|---|---|
| Graylog | Log management server | Inputs: Syslog UDP and TCP (RFC 3164 and 5424; TCP has optional TLS; no default port named), GELF over UDP, TCP, HTTP (`POST /gelf`, example port 12202; no default named), AMQP, Kafka [GL1, GL2] | Server | Multi-user | Yes, web | not read | Graylog Open free; Enterprise value-based [GL4]; README says SSPL v1 [GL3]. Parsing: not read for current docs (archived 2021 docs mention Extractors, unverified) | Repo pushed 2026-12-18; release date not found [GH] | [GL1] [GL2] [GL3] [GL4] |
| Splunk Enterprise / Cloud | Commercial platform | TCP and UDP ports defined in `inputs.conf` or Splunk Web, example UDP 514; `tcp-ssl` stanza for TLS; HEC (token, default 8088 per search snippet); universal forwarder [SP1, SP2] | Server (Enterprise), cloud | Multi-user | Yes, Splunk Web | not read | Ingest, workload, activity pricing; free trials; Splunk Free 500 MB/day, single instance (snippet) [SP3, SP4]. Parsing via `props.conf` sourcetypes [SP1] | unknown | [SP1] [SP2] [SP3] [SP4] |
| Elastic Stack (Logstash, Elastic Agent) | Pipeline + store + UI | Logstash inputs: `syslog` (default 0.0.0.0:514, TCP and UDP, RFC 3164), `tcp`, `udp`, `http`, `beats`, `gelf`, `relp`, `log4j` socket, `file` [EL1, EL2]. Elastic Agent custom TCP/UDP: default `localhost:8080`, UDP max 10 KiB, TCP max 20 MiB, TLS cert+key, framing newline or RFC 6587 [EL3, EL4]. OTLP receiver package: localhost 4317 and 4318, technical preview (snippet) [EL5] | Server and agent | Multi-user | Yes, Kibana | not read | Elasticsearch/Kibana: ELv2, SSPL, or AGPLv3 (snippet); Logstash Apache-2.0 [EL6]. Parsing: Logstash `grok_pattern` on syslog input [EL2] | Logstash and Agent v9.6.0, 2026-12-07 [GH] | [EL1] [EL2] [EL3] [EL4] [EL5] [EL6] |
| Grafana Loki (+ Alloy) | Log store, label index only | Push API `POST /loki/api/v1/push` (protobuf or JSON), OTLP `POST /otlp/v1/logs`, example port 3100 [LK2]. Alloy `loki.source.syslog`: TCP default or UDP, rfc5424 default, `max_message_length` 8192, idle 120 s [LK5]; `otelcol.receiver.otlp` 0.0.0.0:4317 and 4318, gRPC max 4 MiB, HTTP max 20 MiB, TLS block [LK6] | Server; agent | Multi-tenant | No own UI; Grafana | `tail` endpoint streams a query over WebSocket [LK2] | AGPL-3.0-only [LK3]. Promtail: end of life 2026-03-02, replaced by Alloy [LK4] | Loki v3.7.11 2026-11-27; Alloy v1.23.0 2026-12-14 [GH] | [LK1] [LK2] [LK3] [LK4] [LK5] [LK6] |
| Datadog | SaaS | Agent tails files or listens on UDP/TCP; HTTPS intake on 443 (1 MB per log); docker and Kubernetes stdout; raw TCP intake "not supported"; direct syslog not documented on that page, points to rsyslog, syslog-ng, NXlog, Fluentd, Logstash [DD1] | Cloud + host agent | Multi-user | Yes, web | not read | Per GB ingested ($0.10) and per million events indexed; trial, no free log tier [DD2] | Agent 7.86.3 2026-12-18 [GH] | [DD1] [DD2] |
| Seq | Structured log server | HTTP ingestion; ingest-only port 5341 inside the container, UI on 80 [SQ1]; GELF UDP/TCP 12201 via an input app or container, off by default [SQ2]; syslog UDP 514 (RFC 5424, 3164) via an input app or container [SQ3]; OTLP/HTTP `/ingest/otlp/v1/logs` and `/v1/traces` (search snippet) | Windows service; Linux/macOS via Docker [SQ1] | Multi-user (Individual license = 1 user) | Yes, web | not read | Free Individual 1 user, 50 GB; Team $1,090/yr; Standard $2,990/yr; Datacenter $10,990/yr [SQ4]. Parsing: structured events (CLEF), not read in detail | 2026.2, 2026-12-16 [SQ5] | [SQ1] [SQ2] [SQ3] [SQ4] [SQ5] |
| OpenObserve | Observability store | HTTP `_json`, `_multi`, `_bulk`; OTLP/HTTP `/api/<org>/v1/logs`, OTLP/gRPC 5081; forwarders: OTel Collector, Vector, Fluent Bit, Fluentd, Filebeat, Splunk HEC, Kinesis Firehose [OO1, OO3]. **No built-in syslog listener**: removed in v0.16.0 (Sep 2025), use syslog-ng/AxoSyslog, OTel Collector, Fluent Bit or Vector in front [OO2] | Server; single binary | Multi-user | Yes, web | not read | AGPL-3.0 (open edition); Enterprise commercial [OO4] | v1.3.0-rc2 2026-12-15 [GH] | [OO1] [OO2] [OO3] [OO4] |
| SigNoz | Observability platform | OpenTelemetry-native; guides for files, syslog (collector `syslog` receiver, TCP example 0.0.0.0:54527, rfc3164; UDP through `udplog`), FluentD, Fluent Bit, Logstash, Vector, HTTP [SZ1, SZ2]; OTLP 4317 and 4318 on the collector (snippet) | Server (Docker, K8s, Linux), cloud | Multi-user | Yes, web | not read | MIT except `ee/` directories [SZ4]; Cloud trial 30 days [SZ3] | v0.156.0 2026-12-17 [SZ5] | [SZ1] [SZ2] [SZ3] [SZ4] [SZ5] |
| Jaeger | Traces backend | OTLP gRPC 4317, OTLP HTTP 4318 (`/v1/traces`); UI 16686; all-in-one uses in-memory storage; v2 built on the OTel Collector [JG1, JG3] | Server / container | Multi-user | Yes, web | Traces only, not logs | Apache-2.0, CNCF graduated Oct 2019 [JG2] | v2.23.0 2026-11-05 [GH] | [JG1] [JG2] [JG3] |
| Grafana Tempo | Traces backend | Jaeger, Zipkin, OpenTelemetry, Kafka formats; ports not on pages read [TP1, TP2] | Server | Multi-tenant | No own UI; Grafana | Traces only | AGPL-3.0-only [TP2] | v3.1.2 2026-12-10 [GH] | [TP1] [TP2] |

### A2. Collectors without a UI

| Product | Type | Inputs / ports | Runs where | Users | UI | License; parsing | Maintained | Source |
|---|---|---|---|---|---|---|---|---|
| rsyslog | Syslog daemon | `imudp` (Port, Address, RcvBufSize, Threads, RateLimit.\*), `imtcp` (Port, StreamDriver.\* TLS settings, MaxSessions), `imfile` reads text files; defaults not on the pages as read [RS2, RS3] | Server/host (Linux; Windows Agent mentioned) | Admin | None | LGPL-3.0 plus GPL-3.0 files [RS1]; parsing: not read | v8.2612.1 2026-12-08 [GH] | [RS1] [RS2] [RS3] |
| syslog-ng | Log daemon | `network()` TCP 514 by default, RFC 3164 and 5424; `system()` reads /dev/log; Docker example exposes 514/udp and 6514/tcp (TLS port by convention, README does not say) [SN1] | Server/host | Admin | None | GPL and LGPL files in repo; parsing: not read | 4.13.1 2026-12-11 [GH] | [SN1] |
| Fluent Bit | Agent | `syslog` input: modes udp, tcp, unix; default listen 0.0.0.0, port 5140, parser rfc5424 for network modes, `Buffer_Chunk_Size` 32768 (also max UDP size) [FB1]; `opentelemetry` input: OTLP HTTP and gRPC on one port, default 0.0.0.0:4318, TLS off by default [FB2] | Edge agent or aggregator [FB3] | Admin | None | Apache-2.0 [FB4]; CNCF graduated [FB3] | v5.2.2 2026-12-15 [GH] | [FB1] [FB2] [FB3] [FB4] |
| Fluentd | Collector | `in_syslog`: port 5140, bind 0.0.0.0, UDP default or TCP, TLS since v1.5.0, rfc3164 default, rfc5424 or auto [FD1]; `in_http`: port 9880, JSON, NDJSON, MessagePack [FD2] | Server | Admin | None | Apache-2.0, CNCF [FD3] | v1.20.1 2026-10-26 [GH] | [FD1] [FD2] [FD3] |
| Vector | Pipeline | `syslog` source: tcp, udp, unix; address with port; `max_length` default 100 KiB (TCP, Unix); TLS; `connection_limit`; RFC 6587, 5424, 3164 best effort [VC1]; `opentelemetry` source: gRPC 0.0.0.0:4317, HTTP 0.0.0.0:4318 in the example, logs stable, metrics and traces experimental [VC2] | Agent or aggregator | Admin | None | MPL-2.0, Rust, maintained by Datadog [VC3] | v0.64.0 2026-12-14 [GH] | [VC1] [VC2] [VC3] |
| OpenTelemetry Collector | Vendor-neutral collector | OTLP receiver: gRPC and HTTP, README defaults `localhost:4317` and `localhost:4318`, CORS options [OT2]; contrib syslog receiver: TCP (optional TLS, `max_connections`, idle timeout) and UDP, protocol rfc3164 or rfc5424, beta for logs [OT3] | Agent or gateway [OT1] | Admin | None | License not on pages read; parsing by operators | v0.167.0 2026-12-09 [GH] | [OT1] [OT2] [OT3] |

### A3. Desktop / single-user receivers

| Product | Type | Inputs / ports | Runs where | Users | UI | Merge / timeline | License; parsing | Maintained | Source |
|---|---|---|---|---|---|---|---|---|---|
| Kiwi Syslog Server | Syslog server (SolarWinds) | Syslog over UDP and TCP; SNMP traps; forwarded Windows events; TLS not on page [KW1] | Windows; view in browser | Not stated | Yes, web | not read | Starts at $999, 14-day trial [KW1] | unknown | [KW1] |
| Visual Syslog Server | Syslog receiver and viewer | UDP and TCP, port 514 default, RFC 3164; TLS only for SMTP alerts [VS1] | Windows app (not a service) | Single | Yes, desktop | Real-time list; can also view messages from files | GPL-2.0; filters by facility, priority, host, tag, content [VS1] | v1.6.4, 15 Jan, year not shown [VS2] | [VS1] [VS2] |
| Syslog Watcher | Syslog server | UDP (RFC 5426), TCP (RFC 6587), TLS (RFC 5425); RFC 3164, 5424, CEF [SW1] | Windows 8.1, 10, 11 and Server 2012 R2 to 2025 | Single or small team | Yes, manager UI | not read | Free license: 3 originators, 5,000 messages/hour; commercial one-time purchase with 1/3/5-year maintenance; SQLite storage with retention limits [SW1] | unknown; copyright through 2026 | [SW1] |
| Apache Chainsaw | Java log viewer | Receivers: UDP (XMLLayout events; UDPAppender default port 9991), XML socket receiver (default port 4448); loads saved log files too [CH2] | Desktop (Java) | Single | Yes | not read | Apache-2.0 [CH1] | **Archived 2026-05-19, "not maintained anymore"** [CH1] | [CH1] [CH2] |
| Lilith | Java logging-event viewer | TCP: Logback socket 4445 or 4560, Lilith multiplex 10000 (compressed) and 10001, Log4j 2 JSON/YAML/XML 12000/12010/12020, java.util.logging 11020; events kept on disk, "several sources" [LI1] | Desktop (Java) | Single | Yes | Several sources in one viewer | GPL app, LGPL/Apache embeddable parts [LI1] | Last push 2021-12-14, no releases on page [GH] | [LI1] [GH] |
| otel-desktop-viewer | Local OpenTelemetry viewer | OTLP gRPC `localhost:4317`, HTTP `localhost:4318`; traces, metrics, logs; DuckDB storage; UI `localhost:8000` [OD1] | Desktop app (macOS, Windows, Linux) or CLI or Docker | Single | Yes | not read | Apache-2.0 [OD1] | v0.10.0 2026-12-16 [GH] | [OD1] |
| otel-tui | Terminal OpenTelemetry viewer | 4317, 4318; opt-in 9411 (Zipkin), 8126 (Datadog), 8125 (DogStatsD); pages for traces, metrics, logs; filter with `/`, `@key=value` [OT4] | Terminal | Single | Yes, TUI | not read | Apache-2.0 [OT4] | v0.7.6, 21 Nov, year not shown [OT5] | [OT4] [OT5] |
| .NET Aspire dashboard (standalone) | Local OTLP viewer (Microsoft) | UI 18888; OTLP gRPC 4317, HTTP 4318 (container maps 18889/18890); browser token by default; data in memory by default, removed when limits are exceeded; "development and short-term diagnostics" [AS1] | Docker image or CLI | Single | Yes, web | not read | License not read | unknown (docs page, no date) | [AS1] |
| Logdy | Single-binary log viewer | `follow` files, `stdin` (runs a command), pipe, `socket` (listens on ports you choose), `forward`; UI port 8080 on 127.0.0.1 by default; parsers and columns in TypeScript [LD1] | Terminal binary + browser UI | Single (local by default) | Yes, web | not read | Apache-2.0 [LD1] | v0.20.2 2026-12-11 [GH] | [LD1] |
| Dozzle | Docker log viewer | Reads the Docker socket; remote hosts through TLS agents; Swarm and Kubernetes; sign-in with GitHub or OIDC [DZ1] | Container + browser | Single or team (not stated) | Yes, web | not read | MIT; no database [DZ1] | v11.6.3 2026-12-14 [GH] | [DZ1] |
| Papertrail | Hosted log service (SolarWinds) | Ingestion not stated on the page read; free plan 100 GB, 30-day search, unlimited users [PT1] | Cloud | Multi-user | Yes, web | not read | Free plan, paid plans [PT1] | unknown | [PT1] |

## Table B: static, file and remote readers

Columns: type; how logs get in; runs where; users; merge/timeline; columns and parsing; license and price; maintained; source. None of the products in this table listens on a port, except where noted.

| Product | Type | How logs get in | Runs where | Users | Merge / timeline | Columns / parsing | License; price | Maintained | Source |
|---|---|---|---|---|---|---|---|---|---|
| lnav | Terminal log viewer | Files, globs, directories (watched), archives, stdin, `[user@]host:/path` over SSH (passwordless; copies a "tailer" to the remote home), `namespace/pod/container:/path` for Kubernetes, `docker://` URLs [LN2] | Terminal | Single | **Yes: matching files are collated by time**, microsecond resolution [LN2] | Built-in formats; custom JSON format files with PCRE2 named captures; JSON lines, logfmt, CSV/TSV [LN3]; SQLite queries [LN1] | BSD-2-Clause [GH] | v0.14.1 2026-09-05 [GH] | [LN1] [LN2] [LN3] |
| klogg | GUI file viewer (glogg fork) | Local files read from disk, 10+ GB; tail-like reload [KL1] | Desktop (Windows, Linux, macOS) | Single | Not mentioned | PCRE search with AND/OR/NOT, highlighter sets; no columns [KL1] | GPLv3+ [KL1] | v22.06 2022-06-13 (last push 2024-11-26) [GH] | [KL1] [KL2] |
| glogg | GUI file viewer | Local files; search results in a separate pane | Desktop | Single | not read | Regex search | GPL-3.0 [GH] | Last push 2021-05-26 [GH]; site did not load | [GG1] |
| BareTail / BareTailPro | Windows tail GUI | Files, including over a network; tabs per file; BareTail free (splash screen), registered US$25; BareTailPro US$35 (demo ends after 5 minutes) [BT1, BT2] | Windows | Single | Merge not mentioned on pages read | Keyword colouring | Shareware | Pages show 3.50a and 2.50a, both 2006-11-02 [BT1, BT2] | [BT1] [BT2] |
| LogExpert | Windows tail + analyzer | Files; SFTP plugin; plugin API for more data sources [LX1] | Windows (.NET 10, WinForms) | Single | Time sync across files not described [LX1] | Columnizer plugins; regex search; log4j XML and Serilog compact (experimental) [LX1] | License not named on the page | v1.50.0, 3 Oct, year not shown [LX2] | [LX1] [LX2] |
| SnakeTail | Windows tail | Text files (also .gz), Windows Event Logs [ST1] | Windows | Single | Not described | Keyword and regex highlighting [ST1] | GPL v3 [ST1] | 1.9.9, 8 Nov, year not shown [ST2] | [ST1] [ST2] |
| LogViewPlus | Windows log viewer with receivers | Local files; FTP, FTPS, SFTP, SCP; databases (SQL Server, Oracle, MySQL, PostgreSQL, SQLite, OLEDB); Windows Event Logs; **Syslog UDP/TCP/both, UDP and TCP Client/Server listeners** [LV1, LV2, LV3, LV4, LV5] | Windows (not stated on pages read) | Single user, per-user license | **Yes: files combined with one action, entries sorted by date** (search snippets); time offset per file for unsynced clocks [LV8] | Auto-generated parser, custom parsers, .NET regex parser, Regex Designer; templates [LV1, LV7, LV8] | Personal $45; Corporate $95 per user; 50-pack $2,000; 30-day money-back [LV6] | 3.2.9 post 2026-05-24; latest listed 3.2.10, no date [LV7, LV9] | [LV1]-[LV9] |
| Log4View | Windows log viewer with receivers | Files (incl. growing and rolled), UDP, TCP, database logs [L4V1, L4V2] | Windows 10/11 64-bit [L4V1] | Single | **Receivers can be consolidated in one window or shown separately** [L4V2] | XML parser (log4net, log4j) default; pattern parser; regex only for filter and search [L4V2] | Community free for non-commercial; Professional 69 EUR per person incl. 1 year updates [L4V3] | unknown | [L4V1] [L4V2] [L4V3] |
| SSMS "Log File Viewer" (assumed meaning; see Unverified) | SQL Server tool | SQL Server, SQL Server Agent and Windows logs, local or remote instance; opens logs of an offline instance (search snippets) [SS1] | Windows (SSMS) | Single | **Yes: one list across SQL Server, Agent and Windows logs** (snippet) | Filter by connection, date, text | Part of SSMS | unknown | [SS1] |
| Console.app | macOS log viewer | Collects log messages of the Mac; search and saved searches [CA1]; connected devices, Start to stream: see earlier note [CA2] | macOS | Single | not read | Fixed Apple format | Bundled | n/a | [CA1] [CA2] |
| Windows Event Viewer | Windows log viewer | Local logs, other computers, subscriptions to a collector over WinRM (events land in `ForwardedEvents`) [WE1, WE2] | Windows | Single | Forwarded events appear in the collector's log [WE1] | XML events, XPath, custom views (earlier note) | Bundled | n/a | [WE1] [WE2] |
| Android Studio Logcat | IDE log window | Live logs from a device or emulator; one tab or split per device, each with its own device, view and query; key-value query with negation and regex (`tag~:`); `age:`, `is:crash` [AL1] | Desktop (Android Studio) | Single | **No merge: tabs and splits side by side** [AL1] | Fixed columns, Modify Views toggles them [AL1] | Free | n/a | [AL1] |
| multitail | Terminal tail | Files and command output in several windows; remote through `ssh ... tail -f` [MT1, MT2] | Terminal (UNIX, Cygwin) | Single | **Two or more logfiles can be merged into one view** [MT1] | Regex colour and filter | MIT [MT2] | 7.0.0 2022-07-24 [MT1] | [MT1] [MT2] |
| stern | Kubernetes CLI | Tails many pods and containers by regex or `resource/name` through the cluster API (kubeconfig; needs get, watch, list on pods and pods/log); picks up new pods [SR1] | Terminal | Single | Interleaved as they arrive; ordering not documented [SR1] | `--template` (Go template), `-o json`, `--timestamps` [SR1] | Apache-2.0 [SR1] | v1.35.0 2026-10-22 [GH] | [SR1] |
| k9s | Kubernetes TUI | `l` opens a resource's logs, `p` previous logs; wrap, timestamps, fullscreen; tail lines, buffer, `sinceSeconds` configurable [K9] | Terminal | Single | Multi-container streaming not stated | None | Apache-2.0 [K9] | v0.60.0 2026-12-06 [GH] | [K9] |
| Lens (Desktop) | Kubernetes IDE | Pod and container logs: pod and container pickers, search or filter, timestamps, previous container, download (search snippet of the docs) [LS2] | Desktop | Single | not read | none | Open-source repo (MIT) **retired**, "no longer maintained"; Lens Desktop is Mirantis's product [LS1] | OSS repo last release 2024-01-31 [GH] | [LS1] [LS2] |
| Tabby, MobaXterm | Terminal managers (reference only) | SSH, Telnet, Serial terminals; no log parsing | Desktop | Single | No | none | see earlier note | Tabby v1.0.238 2026-10-07 [GH] | `remote-session-connection-types.md` [B1] |

## Closest peers

Ranked by how much of the app's job each covers. All comparisons are **[Inference]** unless a tag follows.

1. **LogViewPlus** (Windows). Has what the app lacks: Syslog, UDP and TCP listeners that write what they receive to a local file and parse it like any other file [LV4, LV5]; Windows Event Logs; databases; charts and SQL (3.2.9 notes [LV7]). Lacks versus the app: no ADB, serial, Telnet or browser console on any page read; SFTP is "remote file" access, not a live merge of several devices with a clock offset each. Nearest on the "files + remote + receiver + merge by date" axis.
2. **Log4View** (Windows). Files, UDP, TCP receivers, consolidated in one window [L4V2]. Lacks versus the app: no SSH, ADB or serial named; tied to log4net/log4j shapes. Has what the app lacks: the receivers.
3. **lnav** (terminal). Nearest on the "merge several sources by time with user-defined formats" axis: files, SSH, Kubernetes, `docker://`, stdin, all collated by time [LN2, LN3]. Has what the app lacks: SQL over logs, Kubernetes and docker sources. The app has what lnav lacks (in what I read): a GUI with columns, ADB, serial, Telnet, browser console, and live merge of several devices.
4. **Logdy** (single binary + browser). Reads files and listens on a socket in one tool; columns and parsers in TypeScript; local-only UI by default [LD1]. Has what the app lacks: a socket receiver and a program-output mode (`stdin` runs a command; the app does not, ADR-0032). Lacks: SSH, ADB, serial named.
5. **otel-desktop-viewer** (desktop receiver). Closest desktop receiver and closest to the app's OpenTelemetry trace viewer: OTLP in, DuckDB storage, local UI [OD1]. Lacks: files, SSH, ADB, serial. The app reads telemetry from files only (ADR-0035) and has no live receiver.
6. **Android Studio Logcat** (ADB peer). One tab or split per device, key-value and regex query [AL1]. Lacks: merge across devices; the app merges. Has: IDE integration (crash and stacktrace queries).

[Inference] No product read combines all of: SSH, ADB, serial, Telnet and browser console on one timeline, a column model chosen by the user, and a receiver. The nearest are LogViewPlus (receiver, files, SFTP) and lnav (merge, SSH, formats), each missing the device connections.

## What a receiver would mean for a desktop viewer

Design reference from how the desktop and light receivers behave per their docs. [Inference] items are mine.

- **Ports and defaults.** Syslog: 514 UDP and TCP by default in Visual Syslog Server [VS1] and Logstash [EL2]; 5140 in Fluent Bit and Fluentd (an unprivileged choice) [FB1, FD1]. OTLP: 4317 (gRPC), 4318 (HTTP) in otel-desktop-viewer, otel-tui, the Aspire dashboard, Elastic and Alloy [OD1, OT4, AS1, EL5, LK6]. Java socket viewers use app-specific ports (Lilith 4445, 4560, 10000-10011, 12000+; Chainsaw 4448, 9991) [LI1, CH2]. Splunk and Elastic warn that ports below 1024 may need root [SP1, EL2].
- **Bind address.** Loopback by default: otel-desktop-viewer (`localhost`) [OD1], Elastic Agent custom TCP/UDP (`localhost`) [EL3], OTel Collector README (`localhost`) [OT2], Logdy UI (127.0.0.1) [LD1]. All interfaces by default: Fluent Bit and Fluentd (0.0.0.0) [FB1, FD1], Alloy OTLP [LK6], Logstash syslog [EL2]. LogViewPlus UDP listens on all local addresses (search snippet of its release notes), with no bind setting on its UDP page [LV5].
- **TLS and auth.** Syslog Watcher offers TLS (RFC 5425) next to UDP and TCP [SW1]; Visual Syslog Server does not use TLS for reception [VS1]; Fluent Bit's syslog input page has no TLS [FB1] while its OTLP input has it, off by default [FB2]. Aspire requires a browser token by default and an API key for its telemetry API [AS1]. LogViewPlus TCP is "listen-only" with no authentication or handshake [LV4].
- **Message size and rate.** Elastic Agent: UDP 10 KiB, TCP 20 MiB [EL3, EL4]. Alloy: syslog 8192 bytes, OTLP gRPC 4 MiB, HTTP 20 MiB [LK5, LK6]. Vector: 100 KiB on TCP syslog, `connection_limit` [VC1]. Fluent Bit: 32,768 byte chunk, also UDP max [FB1]. Syslog Watcher free license: 5,000 messages per hour [SW1]. rsyslog `imudp` has RateLimit.\* and RcvBufSize parameters (defaults not read) [RS2]. Splunk's UDP receive buffer defaults to 1,572,864 bytes, and it warns that UDP packets without a clear timestamp are merged into one event [SP1].
- **Retention and storage.** Aspire keeps data in memory and drops the oldest once limits are hit [AS1]; otel-desktop-viewer stores in DuckDB [OD1]; Lilith stores events on disk, not memory [LI1]; Visual Syslog Server rotates files by size or date [VS1]; Syslog Watcher uses SQLite with retention limits [SW1]; LogViewPlus writes everything received to a local file named from a reference name that selects the parser [LV4, LV5].
- **Reliability.** Splunk: "use TCP to send network data whenever possible", and for syslog use a syslog server or its syslog connector [SP1]. Datadog calls its raw TCP intake "not supported" [DD1]. Seq and OpenObserve both ship syslog as a separate input app or sidecar, not in the server [SQ3, OO2].
- **[Inference] Fit with the app.** LogViewPlus's pattern (listener writes a file, the file is parsed like any other) would reuse the app's existing path of file, Log Format, Log Space. Defaulting to loopback plus an explicit opt-in to bind all interfaces matches the desktop-OTLP viewers. A syslog or OTLP receiver is also a security surface the app has none of today; the earlier note already raises this (`connection-type-coverage-vs-log-nsh.md`, section 3, point 2).

## Unverified

- **Graylog:** no default ports on the pages read; OTLP input not read; release date not found; "Extractors" comes from a search result of the archived 2021 docs.
- **Splunk:** HEC default port 8088 and Splunk Free 500 MB/day come from search snippets of help.splunk.com, not from pages I opened; no release date. docs.splunk.com URLs now redirect to help.splunk.com.
- **Elastic:** Elasticsearch/Kibana license text and the OTLP receiver input package (technical preview, 0.2.0) are from search snippets; the TLS settings of the UDP integration are not documented on that page [EL4].
- **Datadog:** license of the Agent and direct syslog intake not on the page read; only the quoted statements are used.
- **Seq:** OTLP paths are from a search snippet of datalust.co docs; the download page does not say whether it is open source [SQ5].
- **SigNoz:** OTLP ports 4317/4318 come from a search snippet; the OTLP page itself was not read.
- **Jaeger and Tempo:** receiver ports for Tempo not on pages read; Jaeger OTLP ports from the getting-started page and a search summary.
- **rsyslog, syslog-ng:** parameter defaults (imtcp port, MaxSessions, imudp RateLimit) were not on the pages as fetched; the licenses are read from repo file listings, not from a license statement.
- **OTel Collector:** license not stated on the pages read.
- **Kiwi, Syslog Watcher, Log4View:** release dates unknown. Kiwi edition differences and TLS not on the page. Log4View: syslog and Windows Event Log not named; the Windows version is given, the app's last release is not.
- **Visual Syslog Server, otel-tui, LogExpert, SnakeTail:** GitHub releases page showed day and month without the year.
- **LogViewPlus:** merge-by-date and "tail over SFTP" come from vendor page summaries in search results; platform (Windows) is not stated on the pages I opened; latest 3.2.10 has no date.
- **Chainsaw:** receivers come from API javadoc (2.1.0), not a user guide; its website URL returned 404.
- **glogg:** official site timed out; only GitHub data used. **klogg:** latest GitHub release is from 2022; the repo saw commits in 2024-11.
- **BareTail:** vendor pages still show 2006 versions; the product may have newer builds not shown there.
- **Lens:** pod-log features are from a search summary of docs.lenshq.io; OpenLens (third-party fork) not covered.
- **"Log File Viewer":** the request does not say which product; I read it as the SSMS tool. Other products with that name were not checked.
- **Console.app and Event Viewer:** only the Apple welcome page, the WEC pages and the earlier note were read; no Microsoft Event Viewer page was opened.
- **k9s and stern:** multi-container merge ordering is not documented on the pages read.
- **Papertrail:** ingestion methods are not stated on the page read; no end-of-life notice seen there.
- **Not covered:** NXlog, Sumo Logic, Better Stack, Parseable, Quickwit, other desktop log4j viewers (Log4View was found, others not searched).
- **Counts:** no source read gives user numbers; ranking of "closest" is [Inference].

## Sources

Release data: **[GH]** GitHub REST API, queried 2026-12-19: `https://api.github.com/repos/<owner>/<repo>/releases/latest` and `https://api.github.com/repos/<owner>/<repo>` (pushed_at, archived, license) for grafana/loki, grafana/alloy, grafana/tempo, SigNoz/signoz, openobserve/openobserve, jaegertracing/jaeger, rsyslog/rsyslog, syslog-ng/syslog-ng, fluent/fluent-bit, fluent/fluentd, vectordotdev/vector, open-telemetry/opentelemetry-collector, elastic/logstash, elastic/elastic-agent, DataDog/datadog-agent, Graylog2/graylog2-server, apache/logging-chainsaw, huxi/lilith, nickbnf/glogg, variar/klogg, CtrlSpice/otel-desktop-viewer, tstack/lnav, stern/stern, derailed/k9s, lensapp/lens, logdyhq/logdy-core, amir20/dozzle, Eugeny/tabby.

**Graylog**
- [GL1] GELF: https://go2docs.graylog.org/current/getting_in_log_data/gelf.html
- [GL2] Syslog inputs: https://go2docs.graylog.org/current/getting_in_log_data/syslog_inputs.html
- [GL3] https://github.com/Graylog2/graylog2-server
- [GL4] https://graylog.org/products/

**Splunk**
- [SP1] Get data from TCP and UDP ports: https://help.splunk.com/en/splunk-enterprise/get-started/get-data-in/10.4/get-data-from-network-sources
- [SP2] HEC with cURL (search result): https://help.splunk.com/en/splunk-enterprise/get-data-in/collect-http-event-data/use-curl-to-manage-http-event-collector-tokens-events-and-services
- [SP3] Pricing: https://www.splunk.com/en_us/products/pricing/platform-pricing.html
- [SP4] About Splunk Free (search result): https://help.splunk.com/en/data-management/splunk-enterprise-admin-manual/9.4/configure-splunk-licenses/about-splunk-free

**Elastic**
- [EL1] Logstash input plugins: https://www.elastic.co/docs/reference/logstash/plugins/input-plugins
- [EL2] Syslog input: https://www.elastic.co/docs/reference/logstash/plugins/plugins-inputs-syslog
- [EL3] Custom TCP Logs: https://www.elastic.co/docs/reference/integrations/tcp
- [EL4] Custom UDP Logs: https://www.elastic.co/docs/reference/integrations/udp
- [EL5] OTLP receiver package (search result): https://www.elastic.co/docs/reference/integrations/otlp_input_otel
- [EL6] Licensing FAQ (search result): https://www.elastic.co/pricing/faq/licensing

**Grafana**
- [LK1] https://grafana.com/docs/loki/latest/send-data/
- [LK2] https://grafana.com/docs/loki/latest/reference/loki-http-api/
- [LK3] https://github.com/grafana/loki
- [LK4] Promtail: https://grafana.com/docs/loki/latest/send-data/promtail/
- [LK5] https://grafana.com/docs/alloy/latest/reference/components/loki/loki.source.syslog/
- [LK6] https://grafana.com/docs/alloy/latest/reference/components/otelcol/otelcol.receiver.otlp/
- [TP1] https://grafana.com/docs/tempo/latest/
- [TP2] https://github.com/grafana/tempo

**Datadog, Seq, OpenObserve, SigNoz, Jaeger**
- [DD1] https://docs.datadoghq.com/logs/log_collection/
- [DD2] https://www.datadoghq.com/pricing/?product=log-management
- [SQ1] https://datalust.co/docs/getting-started
- [SQ2] https://datalust.co/docs/using-gelf
- [SQ3] https://datalust.co/docs/syslog
- [SQ4] https://datalust.co/pricing
- [SQ5] https://datalust.co/download
- [OO1] https://openobserve.ai/docs/ingestion/
- [OO2] https://openobserve.ai/docs/ingestion/logs/syslog/
- [OO3] https://openobserve.ai/docs/ingestion/logs/otlp/
- [OO4] https://github.com/openobserve/openobserve
- [SZ1] https://signoz.io/docs/logs-management/send-logs-to-signoz/
- [SZ2] https://signoz.io/docs/userguide/collecting_syslogs/
- [SZ3] https://github.com/SigNoz/signoz
- [SZ4] https://raw.githubusercontent.com/SigNoz/signoz/main/LICENSE
- [SZ5] https://github.com/SigNoz/signoz/releases
- [JG1] https://www.jaegertracing.io/docs/2.23/getting-started/
- [JG2] https://github.com/jaegertracing/jaeger
- [JG3] https://www.jaegertracing.io/docs/latest/

**Collectors**
- [RS1] https://github.com/rsyslog/rsyslog
- [RS2] https://docs.rsyslog.com/doc/configuration/modules/imudp.html
- [RS3] https://docs.rsyslog.com/doc/configuration/modules/imtcp.html
- [SN1] https://github.com/syslog-ng/syslog-ng
- [FB1] https://docs.fluentbit.io/manual/data-pipeline/inputs/syslog
- [FB2] https://docs.fluentbit.io/manual/data-pipeline/inputs/opentelemetry
- [FB3] https://docs.fluentbit.io/manual/about/what-is-fluent-bit
- [FB4] https://github.com/fluent/fluent-bit
- [FD1] https://docs.fluentd.org/input/syslog
- [FD2] https://docs.fluentd.org/input/http
- [FD3] https://docs.fluentd.org/
- [VC1] https://vector.dev/docs/reference/configuration/sources/syslog/
- [VC2] https://vector.dev/docs/reference/configuration/sources/opentelemetry/
- [VC3] https://github.com/vectordotdev/vector
- [OT1] https://opentelemetry.io/docs/collector/
- [OT2] https://github.com/open-telemetry/opentelemetry-collector/blob/main/receiver/otlpreceiver/README.md
- [OT3] https://github.com/open-telemetry/opentelemetry-collector-contrib/tree/main/receiver/syslogreceiver

**Desktop receivers**
- [KW1] https://www.solarwinds.com/kiwi-syslog-server
- [VS1] https://github.com/MaxBelkov/visualsyslog
- [VS2] https://github.com/MaxBelkov/visualsyslog/releases
- [SW1] https://ezfive.com/syslog-watcher/
- [CH1] https://github.com/apache/logging-chainsaw
- [CH2] https://logging.apache.org/chainsaw/2.x/apidocs/org/apache/log4j/net/UDPReceiver.html (search result)
- [LI1] https://github.com/huxi/lilith
- [OD1] https://github.com/CtrlSpice/otel-desktop-viewer
- [OT4] https://github.com/ymtdzzz/otel-tui
- [OT5] https://github.com/ymtdzzz/otel-tui/releases
- [AS1] https://aspire.dev/dashboard/standalone/
- [LD1] https://github.com/logdyhq/logdy-core
- [DZ1] https://dozzle.dev/
- [PT1] https://www.papertrail.com/

**Static readers**
- [LN1] https://lnav.org/
- [LN2] https://docs.lnav.org/en/latest/usage.html
- [LN3] https://docs.lnav.org/en/latest/formats.html
- [KL1] https://github.com/variar/klogg
- [KL2] https://klogg.filimonov.dev/
- [GG1] https://github.com/nickbnf/glogg
- [BT1] https://www.baremetalsoft.com/baretail/
- [BT2] https://www.baremetalsoft.com/baretailpro/
- [LX1] https://github.com/LogExperts/LogExpert
- [LX2] https://github.com/LogExperts/LogExpert/releases
- [ST1] https://github.com/snakefoot/snaketail-net
- [ST2] https://github.com/snakefoot/snaketail-net/releases
- [LV1] https://www.logviewplus.com/
- [LV2] https://www.logviewplus.com/docs/data_sources.html
- [LV3] https://www.logviewplus.com/docs/syslog.html
- [LV4] https://www.logviewplus.com/docs/tcp.html
- [LV5] https://www.logviewplus.com/docs/udp.html
- [LV6] https://www.logviewplus.com/purchase.html
- [LV7] https://www.logviewplus.com/support/2557/LogViewPlus-329
- [LV8] Merge and parsers (search results): https://www.logviewplus.com/support/520/Sorting-of-merged-log-files, https://www.logviewplus.com/docs/log_parsers.html
- [LV9] https://www.logviewplus.com/releasenotes.html
- [L4V1] https://www.log4view.com/
- [L4V2] https://www.log4view.com/features/
- [L4V3] https://www.log4view.com/prices/
- [SS1] https://learn.microsoft.com/en-us/sql/relational-databases/logs/log-file-viewer (search result)
- [CA1] https://support.apple.com/guide/console/welcome/mac
- [CA2] https://support.apple.com/guide/console/log-messages-cnsl1012/mac (via `log-access-paths-by-connection-type.md` [I1])
- [WE1] Windows Event Collector: https://learn.microsoft.com/en-us/windows/win32/wec/windows-event-collector
- [WE2] Setting up a source initiated subscription: https://learn.microsoft.com/en-us/windows/win32/wec/setting-up-a-source-initiated-subscription (search result)
- [AL1] https://developer.android.com/studio/debug/logcat
- [MT1] https://www.vanheusden.com/multitail/
- [MT2] https://github.com/folkertvanheusden/multitail
- [SR1] https://github.com/stern/stern
- [K9] https://github.com/derailed/k9s
- [LS1] https://github.com/lensapp/lens
- [LS2] https://docs.lenshq.io/k8slens/cluster/view-logs/ (search result)
- [B1] Tabby README, via `remote-session-connection-types.md`: https://github.com/Eugeny/tabby/blob/master/README.md
