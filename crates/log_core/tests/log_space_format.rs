//! Which Log Format reads a Log Space (ADR-0022): a Log Space of one file
//! reads it with the file's own; one of several reads every file with its
//! own, taken from its first file when it has none yet, and kept while it
//! has one file again.

use log_core::log_format::{FormatChoice, LogFormat, space_format};

fn lib() -> Vec<LogFormat> {
    let f = |id: &str| LogFormat { id: id.into(), name: id.into(), template: "%{TIMESTAMP:timestamp} %{GREEDY:message}".into(), globs: vec![format!("{id}*.log")], reader: None, mapping_gone: false };
    vec![f("api"), f("worker")]
}

fn name(f: Option<&LogFormat>) -> Option<&str> {
    f.map(|f| f.name.as_str())
}

#[test]
fn one_file_reads_with_its_own_format() {
    let lib = lib();
    let (applied, kept) = space_format(&lib, None, &[Some(&lib[1])]);
    assert_eq!((name(applied), kept), (Some("worker"), None));
    // A Log Space that had several files keeps its format, but its one file reads with its own.
    let api = FormatChoice::Format("api".into());
    let (applied, kept) = space_format(&lib, Some(&api), &[Some(&lib[1])]);
    assert_eq!((name(applied), kept), (Some("worker"), Some(api)));
    // A file with no format of its own: Auto-detect.
    assert_eq!(space_format(&lib, None, &[None]).0, None);
}

#[test]
fn several_files_read_with_the_log_spaces_format() {
    let lib = lib();
    // Made from two files (or kept by an older version without one): the first file's.
    let (applied, kept) = space_format(&lib, None, &[Some(&lib[0]), Some(&lib[1])]);
    assert_eq!((name(applied), kept), (Some("api"), Some(FormatChoice::Format("api".into()))));
    let (applied, kept) = space_format(&lib, None, &[None, Some(&lib[1])]);
    assert_eq!((name(applied), kept), (None, Some(FormatChoice::AutoDetect)));
    // Its own, whatever the files' are; Auto-detect when chosen or when the format is gone.
    let worker = FormatChoice::Format("worker".into());
    assert_eq!(name(space_format(&lib, Some(&worker), &[Some(&lib[0]), Some(&lib[0])]).0), Some("worker"));
    assert_eq!(space_format(&lib, Some(&FormatChoice::AutoDetect), &[Some(&lib[0]), Some(&lib[1])]).0, None);
    assert_eq!(space_format(&lib, Some(&FormatChoice::Format("gone".into())), &[Some(&lib[0]), Some(&lib[1])]).0, None);
}

#[test]
fn a_choice_names_its_format() {
    let lib = lib();
    assert_eq!(FormatChoice::of(Some(&lib[0])), FormatChoice::Format("api".into()));
    assert_eq!(FormatChoice::of(None), FormatChoice::AutoDetect);
    assert_eq!(name(FormatChoice::Format("worker".into()).format(&lib)), Some("worker"));
}
