//! A failure reaches the app's own log (what `app_logs` reads and Save
//! Diagnostics shows) with the operation and the file it was on, in the
//! wording `<operation> failed: <what> (<path>): <error>`.

use log_nsh::mcp::logbuf;
use log_nsh::space::Space;

fn scratch(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("log_nsh-error-log-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_file_that_cannot_be_read_is_logged_with_operation_name_and_error() {
    logbuf::install();
    let before = logbuf::last_seq();
    let dir = scratch("unreadable");
    // A folder where a file should be: not "not found", so the error kind shows.
    let path = dir.join("unreadable-app.log");
    std::fs::create_dir(&path).unwrap();
    let r = Space::open_named("t".into(), &[path.clone()], &[], None, 8, 4);
    assert!(r.is_err());
    let lines = logbuf::query(log::Level::Warn, Some("log_nsh"), Some(before), logbuf::MAX_LIMIT);
    let line = lines.iter().find(|e| e.message.contains("unreadable-app.log")).unwrap_or_else(|| panic!("no line for the file: {lines:?}"));
    assert!(line.message.starts_with("read file failed: unreadable-app.log ("), "{}", line.message);
    assert!(line.message.contains(&path.display().to_string()), "{}", line.message);
    // The error kind follows the path.
    assert!(line.message.contains("): "), "{}", line.message);
}

#[test]
fn a_missing_file_is_logged_as_not_found_with_its_path() {
    logbuf::install();
    let before = logbuf::last_seq();
    let dir = scratch("missing");
    let path = dir.join("gone-app.log");
    let _ = Space::open_named("t".into(), &[path.clone()], &[], None, 8, 4);
    let lines = logbuf::query(log::Level::Warn, Some("log_nsh"), Some(before), logbuf::MAX_LIMIT);
    assert!(lines.iter().any(|e| e.message.starts_with("read file failed: not found (") && e.message.contains("gone-app.log")), "{lines:?}");
}
