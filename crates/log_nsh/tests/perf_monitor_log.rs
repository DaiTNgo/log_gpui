//! With the Performance Monitor on, nsh logs one `nsh::fps` line a second;
//! the app's in-memory log (what the MCP `app_logs` tool reads) keeps them,
//! whatever `RUST_LOG` says. The record is logged here the way the
//! platforms do it (`nsh_engine::perf::LOG_TARGET`, info).

use log_nsh::mcp::{logbuf, tools};

#[test]
fn nsh_fps_lines_reach_app_logs() {
    logbuf::install();
    let before = logbuf::last_seq();
    log::info!(target: nsh_engine::perf::LOG_TARGET, "fps 59.8 main 4.1ms gaps 0 over 0 commits 2 items 310 cpu 12% mem 180MB");
    let a: tools::AppLogs = serde_json::from_value(serde_json::json!({ "module": "nsh::fps", "after": before })).unwrap();
    let got = tools::app_logs(a).unwrap();
    let lines = got["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 1, "{got}");
    assert_eq!(lines[0]["module"], "nsh::fps");
    assert_eq!(lines[0]["level"], "info");
    assert!(lines[0]["message"].as_str().unwrap().starts_with("fps "), "{got}");
}
