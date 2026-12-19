//! A Source File Shown Alone reads with its own Log Format (ADR-0029): its
//! Source File's Log Format, else its File's Own, never the Log Space's, while
//! the whole Log Space reads every file with its own. At the level of
//! `Space` (no window): a file of another format is read again and its
//! columns are its format's; one of the Log Space's format is shown from the
//! Log Space's read; what was read is kept; a Log Space of one file reads
//! that file with its Source File's Log Format, then its File's Own.

use log_core::log_format::{FormatChoice, LogFormat};
use log_nsh::space::Space;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

const API: &str = "\
2026-12-08 10:00:01.000 INFO 42 checkout.Api order placed
2026-12-08 10:00:05.000 ERROR 42 checkout.Api order failed
";

const WORKER: &str = "\
2026-12-08 10:00:03.000 [pool-1] WARN retry 1 of 3
2026-12-08 10:00:04.000 [pool-2] INFO job done
";

fn lib() -> Vec<LogFormat> {
    let f = |id: &str, name: &str, template: &str, globs: &[&str]| LogFormat { id: id.into(), name: name.into(), template: template.into(), globs: globs.iter().map(|g| g.to_string()).collect(), reader: None, mapping_gone: false };
    vec![
        f("fmt-api", "api", "%{TIMESTAMP:timestamp} %{LEVEL:level} %{INT:pid} %{NOTSPACE:module} %{GREEDY:message}", &["api*.log"]),
        f("fmt-worker", "worker", "%{TIMESTAMP:timestamp} [%{DATA:thread}] %{LEVEL:level} %{WORD:verb} %{GREEDY:message}", &["worker*.log"]),
    ]
}

fn by_id(lib: &[LogFormat], id: &str) -> LogFormat {
    lib.iter().find(|f| f.id == id).unwrap().clone()
}

fn choice(id: &str) -> FormatChoice {
    FormatChoice::Format(id.into())
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("log_nsh_shown_alone_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// `checkout/{api,worker}.log`, and the files' paths.
fn files(tag: &str) -> Vec<PathBuf> {
    let d = scratch(tag);
    let (api, worker) = (d.join("api.log"), d.join("worker.log"));
    std::fs::write(&api, API).unwrap();
    std::fs::write(&worker, WORKER).unwrap();
    vec![api, worker]
}

fn open(lib: &[LogFormat], paths: &[PathBuf], kept: Option<FormatChoice>, file_formats: &BTreeMap<usize, FormatChoice>) -> Space {
    Space::open_in_with(lib, "Checkout".into(), paths, &[], kept, file_formats, 8, 4).unwrap()
}

fn fields(f: &LogFormat) -> Vec<String> {
    log_nsh::formats::fields_of(Some(f))
}

fn id_of(f: Option<&LogFormat>) -> Option<&str> {
    f.map(|f| f.id.as_str())
}

#[test]
fn a_file_of_another_format_is_read_again_and_shows_that_formats_columns() {
    let lib = lib();
    let paths = files("columns");
    // "Checkout" reads with "api"; worker.log's File's Own Log Format (its glob) is "worker".
    let s = open(&lib, &paths, Some(choice("fmt-api")), &BTreeMap::new());
    assert_eq!(s.reading.fields, fields(&by_id(&lib, "fmt-api")));
    assert_eq!(id_of(s.alone_reading(1)), Some("fmt-worker"));
    assert!(s.alone_needs_read(1), "it has to be read again");

    let alone = s.alone(1).unwrap();
    let worker = by_id(&lib, "fmt-worker");
    assert_eq!(id_of(alone.reading.format.as_ref()), Some("fmt-worker"));
    assert_eq!(alone.reading.fields, fields(&worker));
    assert_ne!(alone.reading.fields, s.reading.fields, "the columns are the file's, not the Log Space's");
    assert_eq!(alone.len(), 2);
    assert!(alone.reading.fields.iter().any(|f| f == "thread"), "{:?}", alone.reading.fields);
    // The whole Log Space is not touched by it.
    assert_eq!(s.reading.fields, fields(&by_id(&lib, "fmt-api")));
    assert_eq!(s.len(), 4);

    // A Source File's Log Format wins over the File's Own one, Auto-detect included.
    let mut chosen = BTreeMap::new();
    chosen.insert(1, choice("fmt-api"));
    chosen.insert(0, FormatChoice::AutoDetect);
    let s = open(&lib, &paths, Some(choice("fmt-api")), &chosen);
    assert_eq!(id_of(s.alone_reading(1)), Some("fmt-api"));
    assert_eq!(s.alone_reading(0), None, "Auto-detect is None");
    let auto = s.alone(0).unwrap();
    assert_eq!(auto.reading.format, None);
    assert_eq!(auto.reading.fields, log_nsh::formats::fields_of(None));
}

#[test]
fn a_file_of_the_log_spaces_format_is_shown_from_the_log_spaces_read() {
    let lib = lib();
    let paths = files("same");
    // api.log's Source File's Log Format is "api", the Log Space's.
    let mut chosen = BTreeMap::new();
    chosen.insert(0, choice("fmt-api"));
    let s = open(&lib, &paths, Some(choice("fmt-api")), &chosen);
    assert_eq!(id_of(s.alone_reading(0)), Some("fmt-api"));
    assert!(!s.alone_needs_read(0), "nothing to read again");
    let alone = s.alone(0).unwrap();
    assert_eq!(alone.reading.fields, s.reading.fields);
    assert_eq!(alone.len(), 2);
    // Both Auto-detect counts as the same too.
    let mut chosen = BTreeMap::new();
    chosen.insert(0, FormatChoice::AutoDetect);
    chosen.insert(1, FormatChoice::AutoDetect);
    let s = open(&lib, &paths, Some(FormatChoice::AutoDetect), &chosen);
    assert!(!s.alone_needs_read(0) && !s.alone_needs_read(1));
}

#[test]
fn a_file_read_again_is_kept_and_not_read_a_third_time() {
    let lib = lib();
    let paths = files("kept");
    let s = open(&lib, &paths, Some(choice("fmt-api")), &BTreeMap::new());
    assert!(s.alone_needs_read(1));
    let first = s.alone(1).unwrap();
    assert!(!s.alone_needs_read(1), "made: shown again at once");
    // Coming back to it gives the very same view, not another read.
    let again = s.alone(1).unwrap();
    assert!(Arc::ptr_eq(&first, &again));
    // A file shown from the Log Space's read is kept the same way.
    let other = s.alone(0).unwrap();
    assert!(Arc::ptr_eq(&other, &s.alone(0).unwrap()));
    // A file that is not there stays missing, whatever it reads with.
    let missing = vec![paths[0].clone(), paths[1].with_file_name("worker-gone.log")];
    let s = open(&lib, &missing, Some(choice("fmt-api")), &BTreeMap::new());
    let gone = s.alone(1).unwrap();
    assert!(gone.files[0].missing);
    assert!(gone.is_empty());
}

#[test]
fn a_log_space_of_one_file_reads_it_with_its_source_files_format_then_its_own() {
    let lib = lib();
    let paths = files("one");
    let worker = vec![paths[1].clone()];
    // Nothing chosen: the File's Own Log Format (the glob), whatever the Log Space kept.
    let s = open(&lib, &worker, Some(choice("fmt-api")), &BTreeMap::new());
    assert_eq!(id_of(s.reading.format.as_ref()), Some("fmt-worker"));
    assert_eq!(s.reading.fields, fields(&by_id(&lib, "fmt-worker")));
    // A Source File's Log Format first.
    let mut chosen = BTreeMap::new();
    chosen.insert(0, choice("fmt-api"));
    let s = open(&lib, &worker, None, &chosen);
    assert_eq!(id_of(s.reading.format.as_ref()), Some("fmt-api"));
    assert_eq!(s.reading.fields, fields(&by_id(&lib, "fmt-api")));
    assert_eq!(id_of(s.alone_reading(0)), Some("fmt-api"));
    // Auto-detect chosen for it is that, not the glob's.
    let mut chosen = BTreeMap::new();
    chosen.insert(0, FormatChoice::AutoDetect);
    let s = open(&lib, &worker, None, &chosen);
    assert_eq!(s.reading.format, None);
    // The Source File's Log Format of a file that is not the only one is not the Log Space's.
    let mut chosen = BTreeMap::new();
    chosen.insert(1, choice("fmt-api"));
    let s = open(&lib, &paths, Some(choice("fmt-worker")), &chosen);
    assert_eq!(id_of(s.reading.format.as_ref()), Some("fmt-worker"));
    // A Source File's Log Format of a format that was deleted falls back to the File's Own.
    let mut chosen = BTreeMap::new();
    chosen.insert(0, choice("fmt-gone"));
    let s = open(&lib, &worker, None, &chosen);
    assert_eq!(id_of(s.reading.format.as_ref()), Some("fmt-worker"));
}

#[test]
fn a_file_of_another_format_comes_in_as_it_is_read() {
    let lib = lib();
    let paths = files("steps");
    // worker.log is more than one batch of Indexing (4 MiB), all lines of "worker".
    let line = "2026-12-08 10:00:03.000 [pool-1] WARN retry 1 of 3 and the rest of a long enough message to fill the file\n";
    let lines = 5 * (1 << 20) / line.len() + 1;
    std::fs::write(&paths[1], line.repeat(lines)).unwrap();
    let s = open(&lib, &paths, Some(choice("fmt-api")), &BTreeMap::new());
    assert!(s.alone_needs_read(1));
    let mut seen: Vec<usize> = Vec::new();
    let whole = s.alone_stepwise(1, &mut |part| seen.push(part.len())).unwrap();
    // Some of the rows were there before the last were: it grew, never shrank.
    assert!(!seen.is_empty(), "no step before the whole");
    assert!(seen.iter().all(|&n| n < whole.len()), "{seen:?} of {}", whole.len());
    assert!(seen.windows(2).all(|w| w[0] <= w[1]), "{seen:?}");
    assert_eq!(whole.len(), lines);
    assert_eq!(whole.reading.fields, fields(&by_id(&lib, "fmt-worker")));
    // Made once: the same again, with no step and nothing to read.
    assert!(!s.alone_needs_read(1));
    let mut again = 0;
    let twice = s.alone_stepwise(1, &mut |_| again += 1).unwrap();
    assert!(Arc::ptr_eq(&whole, &twice) && again == 0);
    assert!(Arc::ptr_eq(&whole, &s.alone(1).unwrap()));
}
