//! ADB against a real device or emulator (openspec adb-logcat, 7.5), through
//! the adb server already running. Skipped unless `LOG_ADB_SERIAL` names the
//! device (`LOG_ADB_SERIAL=emulator-5554`): connect, an exit status, the apps
//! listed, and a line written with `log -t LOGNSH` coming back on a Logcat
//! with its tag.

use log_core::adb::{AdbCommandSource, AdbPlace, AdbServer, Target, live, packages};
use log_core::live::{LineSource, SourceEvent};
use log_core::remote::PresetFields;

fn serial() -> Option<String> {
    std::env::var("LOG_ADB_SERIAL").ok().filter(|s| !s.trim().is_empty())
}

fn place(serial: &str) -> AdbPlace {
    AdbPlace { name: "under-test".into(), target: Target { serial: serial.into(), host: String::new(), port: 5555 }, program: None }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_real_device_connects_runs_and_reads_its_logcat() {
    let Some(serial) = serial() else {
        eprintln!("LOG_ADB_SERIAL is not set: skipped");
        return;
    };
    let server = AdbServer::from_env();
    let mut steps = Vec::new();
    let s = live::reach(&server, &place(&serial), &mut |step| steps.push(step)).await.unwrap_or_else(|e| panic!("reach {serial}: {e:?} after {steps:?}"));

    // An exit status (shell protocol v2), stdout apart.
    let out = s.run("echo hi; exit 3").await.unwrap();
    assert_eq!(out.stdout_text().trim(), "hi");
    if s.v2 {
        assert_eq!(out.status, Some(3), "the exit status comes back");
    }

    // The apps: some are listed, and a system one has a uid.
    let apps = packages::installed(&s.server, &s.serial, s.v2).await.unwrap();
    assert!(!apps.is_empty(), "apps listed");
    let uid = packages::uid(&s.server, &s.serial, "com.android.shell", s.v2).await.unwrap();
    assert!(uid.is_some_and(|u| u >= 2000), "com.android.shell has a uid: {uid:?}");

    // A Logcat (main buffer) from now: a line written with its tag comes back.
    let preset = PresetFields::Logcat { buffers: "main".into(), uid: None, lines: 1 };
    let handle = AdbCommandSource {
        rt: tokio::runtime::Handle::current(),
        server: server.clone(),
        place: place(&serial),
        device_id: "under-test".into(),
        command: preset.first_command().unwrap(),
        preset: Some(preset),
        restart_on_exit: true,
        name: "under-test:logcat".into(),
        window: 1000,
        previous: Vec::new(),
        package: None,
    }
    .spawn();
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    let word = format!("hello-{}", std::process::id());
    s.run(&format!("log -t LOGNSH {word}")).await.unwrap();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(15);
    let mut seen = None;
    while seen.is_none() {
        let Ok(Ok(e)) = tokio::time::timeout_at(deadline, handle.events.recv()).await else { break };
        if let SourceEvent::Append { lines, .. } = e {
            seen = lines.into_iter().find(|l| l.contains(&word));
        }
    }
    let line = seen.unwrap_or_else(|| panic!("{word} never came back"));
    assert!(line.contains(" LOGNSH") && line.contains(": "), "with its tag: {line}");
    // `-v year -v zone`: the line starts with a date that has a year, and a zone.
    assert!(line.chars().take(4).all(|c| c.is_ascii_digit()) && (line.contains(" +") || line.contains(" -")), "a year and a zone: {line}");
}
