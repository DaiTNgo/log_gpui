# 0037. Each Log Format Is Read As Telemetry By A Reader Plugin The User Installs

_Status: accepted (2026-12-18). Supersedes, in ADR-0035, the rejection of "a script per format" and of "adapters written in code, one per format", and the Telemetry Mapping itself (retired 2026-12-19). ADR-0035's four layers stay: only the second layer changes hands. Change `reader-plugins`._

## Context

The user's logs come in many formats the app will never know: logcat, syslog, their own. Some of them cannot be read one line at a time: a program that limits the length of a line cuts one span into several Chunks, each repeating the header and carrying a piece of a JSON object that only reads once put back together. Every such shape made the declarative Telemetry Mapping of ADR-0035 grow (Chunks, several lines per span, keys taken from other columns). The user wants the app to own only what it renders (the Telemetry Model and the OpenTelemetry group), and the reading of each format to be code the user writes and installs, as a Babel plugin parses and transforms code.

## Decision

**A Reader Plugin turns the lines of a file into records.** It is a WebAssembly component the user installs into the app, with a manifest. The app hands it batches of lines as one block of bytes, as on disk, with each line's length and the number of the first; it gives back the light part of spans, span starts and ends, and log records (what the Telemetry Model keeps), each with the run of lines it was read from (a Chunked Record's Chunks are always next to each other), plus what went wrong (field, reason, line) and the lines it still holds waiting for the next ones (a Chunked Record not yet whole, in a Live Log Space). It keeps its own state across batches for as long as the Telemetry Model lives. Given the same lines again, it gives the same records: that is how a span is read whole when chosen.

**A plugin is chosen through a Log Format, never by itself.** A Log Format names the Reader Plugin that reads its lines as telemetry (with that plugin's settings). Which file reads with which Log Format is already settled (the Log Space's, a Source File's, the File's Own, a glob: ADR-0022, ADR-0029), so the user picks a plugin once per format, not each time a file is opened, and there is one answer to "what reads this file". A plugin's manifest has no globs and does not look at a file's first line; it may only suggest Log Formats to use it with, offered when it is installed.

**The contract is a versioned WIT interface** (`logapp:telemetry`); a plugin built against a version the app does not offer is refused at install with that reason.

**A plugin is sandboxed.** It sees only the lines the app gives it: no file, no network, no command (ADR-0032), bounded memory and time per batch. A plugin that fails or runs out of time stops reading that file and is reported as a diagnostic; the app and the other files go on.

**What comes after is unchanged.** The Assembler, the Telemetry Model and the OpenTelemetry group read records as they do now, whatever read them; going from a span to its line in the Main View and back works because every record names its lines.

**The OTLP JSON Lines reader stays built in**, as the reader of the one format every plugin may also produce. A file whose first line is OTLP is read as OTLP only when its Log Format names no reader; a Log Format that names a Reader Plugin wins.

## Considered Options

- **Keep growing the declarative Telemetry Mapping** (ADR-0035): every new shape (Chunks, n lines per span) is a release of the app; the user cannot read a shape no one foresaw.
- **A converter the user runs outside the app, writing OTLP JSON Lines**: no runtime in the app and in line with ADR-0032, but the link from a span to its original line is lost unless every converter follows a convention (`log.file.name`, `log.file.line`), and the user keeps a second program running beside every Live log.
- **Embedded JavaScript (QuickJS), Lua or Rhai**: closer to Babel for JS users and smaller, but several times slower over millions of lines, a sandbox to build by hand, and an API with no versioning of its own.
- **A plugin recognises its files itself** (globs and a first-line pattern in its manifest): a second way of choosing beside the Log Format, so two answers could disagree on what reads a file.
- **Native plugins (dynamic libraries)**: fastest, but no sandbox at all, and one build per platform, including the user's Windows Cloud PC.

## Consequences

- The app takes on wasmtime with Cranelift, always built in: the fastest runtime, chosen for speed (2026-12-19); the larger build is accepted. Interpreters (`wasmi`, wasmtime's Pulley) and a runtime downloaded on demand were set aside: slower, or a library that must match each app version and be signed per platform. Code that never runs costs no memory, and the Telemetry Model starts only when needed.
- Calls cross into the plugin once per batch (about 4096 lines or 1 MB), never once per line, with one copy of the bytes in and light records out; attributes, events and bodies cross only when a record is chosen and read again.
- A record names its lines as a first line and a count, so a span of any number of Chunks costs a few bytes more, not a table of lines.
- Files are read in parallel, one plugin session each; the Assembler runs on a thread of its own and the OpenTelemetry group reads a snapshot it publishes, so the UI never walks every span.
- **The Telemetry Mapping is retired** (2026-12-19). It read only the shapes its authors foresaw, and two ways to extend reading would overlap. The app's users are developers, so writing a plugin is the one way to extend reading; example plugins (logcat with Chunks, JSON Lines with the usual trace id keys) live in the repository, not in the app. A mapping saved in `log_formats.json` by an older version is ignored, dropped on the next save, and a Log Format that had one says so once, pointing to "Read with".
- **Only the user installs or removes a plugin.** An agent reads telemetry as before but cannot install code into the app (ADR-0025 does not reach this far).
- Left for later changes: Transform Plugins (records in, records out, in a chain), a contract taking bytes instead of lines (OTLP protobuf, compressed files), and showing traces that have log records but no span.
