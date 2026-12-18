//! Compare, the parts that read a Log Space (off the UI thread): the Runs a
//! Start Keyword makes in it, and the lines of one Run that pass its Filter,
//! as a [`Side`] for `log_core::compare`.

use crate::saved::StartKeyword;
use crate::search::{Bad, Compiled};
use crate::space::Space;
use log_core::compare::{self as core, Line, RunInfo, Side};
use log_core::filter::FilterState;
use log_core::model::LogLevel;
use log_core::row_set::RowSet;
use std::sync::atomic::AtomicBool;

/// The Start Keyword, compiled like Search: `Ok(None)` while it is empty.
pub fn compile(k: &StartKeyword) -> Result<Option<Compiled>, Bad> {
    Compiled::compile(&k.text, k.regex)
}

/// A Run as the picker lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct RunRow {
    pub info: RunInfo,
    /// The time of its start line as written in it ("" when it has none).
    pub start_text: String,
}

/// The Run lines read this way: own time in seconds.
fn seconds(space: &Space, row: usize) -> Option<f64> {
    space.row_time(row).and_then(|(t, _)| t).map(|us| us as f64 / 1e6)
}

/// The Runs `keyword` makes in `space`, in order: each with its start time,
/// its length and whether it holds an ERROR. `None` when `cancel` was set.
pub fn list_runs(space: &Space, keyword: &Compiled, cancel: &AtomicBool) -> Option<Vec<RunRow>> {
    let n = space.len();
    let found = space.scan_rows(0..n, cancel, &|_, _| {}, &|line| keyword.is_match(line))?;
    let runs = core::runs_from_starts(&found.to_vec(), n);
    let infos = core::describe_runs(&runs, |row| (seconds(space, row), space.row_level(row).unwrap_or(LogLevel::Unknown)));
    Some(
        infos
            .into_iter()
            .map(|info| {
                let start_text = space.parsed(info.rows.start, 1).first().map(|r| r.time().to_string()).unwrap_or_default();
                RunRow { info, start_text }
            })
            .collect(),
    )
}

/// The rows that pass `filter` with the Time Range `from`..`to` (typed, as
/// the Filter panel holds them): `Some(None)` when every row does, `None`
/// when `cancel` was set. The same work as the Filter's own (`filter_hl`).
pub fn passing(space: &Space, filter: &FilterState, from: &str, to: &str, cancel: &AtomicBool) -> Option<Option<RowSet>> {
    let mut f = filter.clone();
    let paused = f.paused;
    f.set_time_range(from, to);
    f.paused = paused;
    if !f.is_applied() {
        return Some(None);
    }
    space.with_rows(|rows, idx| {
        let newest = idx.time_span().map(|(_, last)| last);
        let range = (crate::filter_hl::resolve(&f.time_range.from, newest), crate::filter_hl::resolve(&f.time_range.to, newest));
        f.set_time_range(&range.0, &range.1);
        f.evaluate_cancellable(idx, rows, cancel).map(Some)
    })
}

/// One side's lines: those of `run` in `space` that pass (`pass`: None, all
/// of them), cut at [`core::MAX_LINES`]. With the Log Space row of each
/// line, in step with the lines.
pub fn side_of(space: &Space, run: &RunInfo, pass: Option<&RowSet>) -> (Side, Vec<usize>) {
    let rows: Vec<usize> = match pass {
        None => run.rows.clone().collect(),
        Some(set) => {
            let mut rows = Vec::new();
            let mut at = set.partition_point(run.rows.start);
            while let Some(row) = set.get(at).filter(|r| *r < run.rows.end) {
                rows.push(row);
                at += 1;
            }
            rows
        }
    };
    let base = seconds(space, run.rows.start);
    let merged = space.is_merged();
    let mut side = Side::default();
    let mut kept = Vec::with_capacity(rows.len().min(core::MAX_LINES));
    let mut i = 0;
    'lines: while i < rows.len() {
        // The rows that follow on one another are read in one go.
        let mut j = i + 1;
        while j < rows.len() && rows[j] == rows[j - 1] + 1 {
            j += 1;
        }
        for (k, parsed) in space.parsed(rows[i], j - i).iter().enumerate() {
            let row = rows[i + k];
            let message = match parsed.message() {
                "" => parsed.raw.to_string(),
                m => m.to_string(),
            };
            let line = Line {
                source: if merged { parsed.source.to_string() } else { String::new() },
                level: space.row_level(row).unwrap_or(LogLevel::Unknown),
                message,
                dt: seconds(space, row).zip(base).map(|(t, b)| t - b),
            };
            if !side.push(line) {
                break 'lines;
            }
            kept.push(row);
        }
        i = j;
    }
    (side, kept)
}
