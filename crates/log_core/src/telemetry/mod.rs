//! Telemetry: a log's lines read as OpenTelemetry spans and log records.
//!
//! Four layers, one job each: the Log Format splits a line into columns;
//! the Telemetry Mapping (`mapping`) or the built-in OTLP reader (`otlp`)
//! turns lines into records, handed over as a `ReadOut` of light records per
//! batch (`model`); the `Assembler` does whatever needs more
//! than one line; the viewer reads only the Telemetry Model (`model`, and the
//! Assembler's trees and summaries). `convert` is the closed list of
//! converters a mapping picks from; `diag` gathers what went wrong.

pub mod assemble;
pub mod convert;
pub mod diag;
pub mod mapping;
pub mod model;
pub mod otlp;
pub mod pvec;

pub use assemble::{Assembler, SpanKey, TraceSummary, TraceTree};
pub use mapping::{ColumnsSpec, LineInput, MapOut, PluginRef, TelemetrySpec, map_line};
pub use model::*;
