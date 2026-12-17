# 0035. Telemetry Is Read Through A Declarative Mapping On The Log Format, With No Script And No DuckDB

_Change `otel-viewer-tab`. Supersedes the change `otel-view` (dropped), which had a third view mode next to Parsed and adapters written in code._

## Context

The user wants an OpenTelemetry viewer as one more group of the Bottom View (traces as a waterfall, a span's details, its logs), next to the Main View rather than in an app of its own. Their logs already hold everything OpenTelemetry needs (trace id, span id, parent, start, duration, status, attributes), but not in a shape an OTel viewer reads: ids written as UUIDs or base64, times in epoch milliseconds, durations as `412ms`, attributes as `k=v` pairs, a span written as one line or as a start line and an end line. The app reads many formats, and each one writes these fields its own way.

The UX design the viewer started from was a standalone app that loads OTLP JSON Lines into DuckDB and queries it with SQL.

## Decision

**Four layers, one job each.** The Log Format splits a line into columns, as it does today. A **Telemetry Mapping** turns one line's columns into records (a span, a span's start or end, a log record). The **Assembler** does whatever needs more than one line: it joins a span's start and end, builds each trace's tree (a made-up root when a trace has none, a group for spans whose parent is not found, a mark on a span that starts before its parent) and attaches log records to their span. The viewer reads only the **Telemetry Model** the Assembler gives.

**The mapping is data, kept with its Log Format** (`telemetry` in `log_formats.json`), edited in the Log Format editor next to the template, with a Preview that counts what it reads. It is a list of rules that say which lines are which record, and for each OTel field a source (a column, a path into a JSON column, a constant, the Source File's name) and a converter. The converters are a closed list in code: id (hex, UUID, base64), time (epoch in any unit, RFC 3339, the app's own timestamps), duration with a unit, enum tables with overrides, `k=v`, JSON, text, number.

**OTLP JSON Lines is a built-in Log Format** with a built-in reader in place of a mapping; its mapping cannot be edited.

**Nothing on disk, nothing new to install.** The model is built lazily the first time the group is shown, in the background, and grows with a Live Log Space. It keeps only what the list and the waterfall draw (ids, names, times, status, where each line is); a span's attributes, events and links are read again from its line when it is chosen.

**What goes wrong is counted, not hidden.** Every line a rule takes but cannot read adds to a count grouped by field and reason, with the first line it happened on, shown in the tab and in the editor's Preview.

## Considered Options

- **Adapters written in code, one per format** (change `otel-view`): rejected. Every format of the user's would need a release of the app; the user cannot fix a mapping that reads one field wrong.
- **A script per format (Lua, Rhai, JavaScript)**: rejected. It can do anything a mapping cannot, but it is a language to learn, to sandbox and to keep fast over millions of lines, and its errors are harder to show per field. The closed list of converters covers every shape we have seen; a new shape is a new converter.
- **Infer spans from plain logs** (pair "start X" and "end X" lines by text): rejected. The user's logs carry span ids, and a guess that pairs the wrong lines would show a trace that never happened.
- **DuckDB, as in the UX design**: rejected. It is a large C++ dependency to build on every platform, including the user's Windows Cloud PC, and it would hold a second copy of the data. The app already has the lines and their offsets; an index of a span's light fields in memory measured 107 MB at peak and 0.19 s for a million spans.
- **A third view mode next to Parsed** (change `otel-view`): rejected. A tab in the Bottom View keeps the Main View in sight, so a span and its lines are one click apart in both directions.

## Consequences

- A user can view telemetry of a format the app has never seen, by writing a mapping in the editor, and sees per field what it fails to read.
- A shape no converter reads needs a new converter in the app. The list is meant to grow slowly.
- Attributes are read twice (once when counted, once when a span is chosen). That keeps memory low, but a span's details wait on reading one line again; on a remote file that is one more read.
- Metrics, an overview, and comparing traces are left for later changes; they would read the same model.
- The change `otel-view` is replaced by this one and was dropped (2026-12-17).
