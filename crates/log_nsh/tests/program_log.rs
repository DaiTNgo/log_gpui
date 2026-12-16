//! "Follow output of a program…" (change `this-computer`), the rules apart from
//! the window: the default path, the sample command of each platform, the
//! "Waiting for …" words and the Devices dock's filter on the This Computer
//! row. Plain functions: no engine.

use log_nsh::picker::Platform;
use log_nsh::program_log::*;
use std::path::{Path, PathBuf};

#[test]
fn default_path_is_under_the_project_or_home() {
    assert_eq!(default_path(None), "~/logs/program.log");
    let root = Path::new("/work/app");
    assert_eq!(default_path(Some(root)), root.join("logs").join("program.log").display().to_string());
}

#[test]
fn the_project_is_where_logviewer_is() {
    let base = std::env::temp_dir().join(format!("log_nsh_program_log_root_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("proj/.logviewer")).unwrap();
    std::fs::create_dir_all(base.join("proj/logs/deep")).unwrap();
    std::fs::create_dir_all(base.join("loose")).unwrap();
    let file = base.join("proj/logs/deep/a.log");
    assert_eq!(project_root(Some(&file), None), Some(base.join("proj")));
    // No file: the folder the app was started in.
    assert_eq!(project_root(None, Some(&base.join("proj/logs"))), Some(base.join("proj")));
    // A file in no Project, but the app started in one.
    assert_eq!(project_root(Some(&base.join("loose/b.log")), Some(&base.join("proj"))), Some(base.join("proj")));
    assert_eq!(project_root(Some(&base.join("loose/b.log")), Some(&base.join("loose"))), None);
    // A relative folder names no Project.
    assert_eq!(project_root(None, Some(Path::new("proj"))), None);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn unix_command_tees_stdout_and_stderr_and_appends() {
    for p in [Platform::MacOs, Platform::Linux] {
        assert_eq!(sample_command(p, "~/app/logs/flutter.log"), "<your command> 2>&1 | tee -a ~/app/logs/flutter.log");
        assert_eq!(sample_command(p, "  /tmp/x.log "), "<your command> 2>&1 | tee -a /tmp/x.log");
        assert_eq!(sample_command(p, ""), "<your command> 2>&1 | tee -a <file>");
    }
}

#[test]
fn unix_command_quotes_what_needs_it() {
    let m = Platform::MacOs;
    assert_eq!(sample_command(m, "/Users/me/My App/logs/a b.log"), "<your command> 2>&1 | tee -a '/Users/me/My App/logs/a b.log'");
    // The home folder stays outside the quotes.
    assert_eq!(sample_command(m, "~/My App/a.log"), "<your command> 2>&1 | tee -a ~/'My App/a.log'");
    assert_eq!(sample_command(m, "/tmp/it's.log"), "<your command> 2>&1 | tee -a '/tmp/it'\\''s.log'");
    assert_eq!(sample_command(m, "/tmp/a$b.log"), "<your command> 2>&1 | tee -a '/tmp/a$b.log'");
}

/// The Windows command is UNVERIFIED on Windows (see `sample_command`): this only
/// checks its shape: stdout and stderr, UTF-8 by `Add-Content`, never `>` or
/// `Tee-Object` (UTF-16 in Windows PowerShell 5.1), each line still printed.
#[test]
fn windows_command_writes_utf8_and_still_prints() {
    let c = sample_command(Platform::Windows, "C:\\Users\\me\\logs\\program.log");
    assert!(c.starts_with("<your command> 2>&1 | "), "{c}");
    assert!(c.contains("-Encoding UTF8") && !c.contains("Tee-Object") && !c.contains(" > "), "{c}");
    assert!(c.contains("{ $_; Add-Content -Path C:\\Users\\me\\logs\\program.log "), "{c}");
    assert!(!c.contains("tee -a"));
    assert!(sample_command(Platform::Windows, "~/logs/program.log").contains("-Path ~/logs/program.log "));
    assert!(sample_command(Platform::Windows, "C:\\My Logs\\it's.log").contains("-Path 'C:\\My Logs\\it''s.log' "));
    assert!(sample_command(Platform::Windows, "").contains("-Path <file> "));
}

#[test]
fn the_hint_is_one_sentence_about_pipes() {
    assert!(BUFFER_HINT.contains("pipe") && BUFFER_HINT.contains("-u"));
    assert_eq!(BUFFER_HINT.matches(". ").count(), 0, "one sentence");
}

#[test]
fn waiting_words() {
    assert_eq!(waiting_text("~/app/logs/flutter.log"), "Waiting for ~/app/logs/flutter.log");
}

#[test]
fn the_filter_finds_the_row_by_its_name() {
    assert!(matches_filter("This Mac", ""));
    assert!(matches_filter("This Mac", "  "));
    assert!(matches_filter("This Mac", "mac"));
    assert!(matches_filter("This Mac", "THIS mac"));
    assert!(!matches_filter("This Mac", "prod"));
    assert!(!matches_filter("This PC", "mac"));
    assert!(matches_filter("This PC", "pc"));
}

#[test]
fn followed_path_needs_a_full_path() {
    assert_eq!(followed_path(""), None);
    assert_eq!(followed_path("   "), None);
    assert_eq!(followed_path("logs/program.log"), None);
    let home = followed_path("~/logs/program.log").expect("~ is the home folder");
    assert!(home.is_absolute() && home.ends_with("logs/program.log"), "{home:?}");
    #[cfg(unix)]
    assert_eq!(followed_path(" /tmp/x.log "), Some(PathBuf::from("/tmp/x.log")));
}
