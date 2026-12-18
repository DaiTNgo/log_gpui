//! ADB against a real device or emulator (openspec adb-logcat, 7.5), through
//! the adb server already running. Skipped unless `LOG_ADB_SERIAL` names the
//! device (`LOG_ADB_SERIAL=emulator-5554`): connect, an exit status, the apps
//! listed, and a line written with `log -t LOGNSH` coming back on a Logcat
//! with its tag, and the Logcat of an app that reads the app's processes by
//! itself (openspec adb-logcat, decision 15).

use log_core::adb::{AdbCommandSource, AdbFileSource, AdbPlace, AdbServer, Target, live, packages, sync, transport, install};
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
    let preset = PresetFields::Logcat { buffers: "main".into(), lines: 1, advanced: Default::default() };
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
        packages: Vec::new(),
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

// ---------------------------------------------------------------------------
// The Logcat of one app: its processes found and followed by the app itself
// ---------------------------------------------------------------------------

/// Apps an emulator image with Google APIs has, each under a uid of its own
/// (a package that runs as a system uid is found by its pids only and would
/// not show the uid rule). The first one installed that starts is used.
const CANDIDATES: [&str; 5] = [
    "com.google.android.apps.messaging",
    "com.google.android.contacts",
    "com.google.android.dialer",
    "com.google.android.deskclock",
    "com.google.android.calculator",
];

/// The running processes of `package` (its name, or `<name>:...`), from `ps`.
async fn running(s: &live::AdbSession, package: &str) -> Vec<(u32, String)> {
    let out = s.run("ps -A -o PID,UID,NAME").await.unwrap().stdout_text();
    out.lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            let pid: u32 = f.next()?.parse().ok()?;
            let _uid: u32 = f.next()?.parse().ok()?;
            let name = f.next()?;
            (name == package || name.starts_with(&format!("{package}:"))).then(|| (pid, name.to_string()))
        })
        .collect()
}

/// Starts `package` from its launcher icon.
async fn launch(s: &live::AdbSession, package: &str) {
    s.run(&format!("monkey -p {package} -c android.intent.category.LAUNCHER 1")).await.unwrap();
}

fn logcat_of(server: &AdbServer, serial: &str, packages: &[&str]) -> log_core::live::SourceHandle {
    let preset = PresetFields::Logcat { buffers: "main,system,crash".into(), lines: 1, advanced: Default::default() };
    AdbCommandSource {
        rt: tokio::runtime::Handle::current(),
        server: server.clone(),
        place: place(serial),
        device_id: "under-test".into(),
        command: preset.first_command().unwrap(),
        preset: Some(preset),
        restart_on_exit: true,
        name: "under-test:logcat".into(),
        window: 1000,
        previous: Vec::new(),
        packages: packages.iter().map(|p| p.to_string()).collect(),
    }
    .spawn()
}

/// Reads events into `events` until `done` is true of them (false after
/// `secs` seconds). A failed Logcat panics with its words.
async fn wait(
    handle: &log_core::live::SourceHandle,
    events: &mut Vec<SourceEvent>,
    secs: u64,
    done: impl Fn(&[SourceEvent]) -> bool,
) -> bool {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(secs);
    while !done(events) {
        match tokio::time::timeout_at(deadline, handle.events.recv()).await {
            Ok(Ok(SourceEvent::Status(log_core::live::SourceStatus::Error(m)))) => panic!("the Logcat failed: {m}"),
            Ok(Ok(e)) => events.push(e),
            _ => return false,
        }
    }
    true
}

/// Every process the source ever listed: pid to name.
fn listed(events: &[SourceEvent]) -> std::collections::BTreeMap<u32, String> {
    let mut all = std::collections::BTreeMap::new();
    for e in events {
        if let SourceEvent::Processes(list) = e {
            all.extend(list.iter().cloned());
        }
    }
    all
}

fn lines(events: &[SourceEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match e {
            SourceEvent::Append { lines, .. } => Some(lines.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

/// The pid of a stored line (`date time zone pid tid L tag: message`).
fn pid_of(line: &str) -> Option<u32> {
    let f: Vec<&str> = line.split_whitespace().collect();
    (f.len() >= 6 && f[5].len() == 1).then(|| f[3].parse().ok()).flatten()
}

/// Every line of `events` is a line of a process listed, or a line of the
/// system that names the package or a listed pid; and its pid is where the
/// pid of a `-v threadtime` line is (the uid column was cut off).
fn assert_only_the_apps_lines(events: &[SourceEvent], package: &str) {
    let pids = listed(events);
    for line in lines(events) {
        if line.starts_with("---------") {
            continue;
        }
        let Some(pid) = pid_of(&line) else { panic!("not a threadtime line (uid column left?): {line}") };
        let names_one = line.contains(package) || pids.keys().any(|p| line.contains(&p.to_string()));
        assert!(pids.contains_key(&pid) || names_one, "a line of another process came: {line}\nlisted: {pids:?}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_logcat_of_an_app_follows_its_processes_across_a_restart() {
    let Some(serial) = serial() else {
        eprintln!("LOG_ADB_SERIAL is not set: skipped");
        return;
    };
    let server = AdbServer::from_env();
    let s = live::reach(&server, &place(&serial), &mut |_| {}).await.unwrap_or_else(|e| panic!("reach {serial}: {e:?}"));

    // An app with a uid of its own that is installed and starts.
    let mut chosen = None;
    for package in CANDIDATES {
        let uid = packages::uid(&s.server, &s.serial, package, s.v2).await.unwrap();
        if !uid.is_some_and(|u| u >= 10_000) {
            continue;
        }
        s.run(&format!("am force-stop {package}")).await.unwrap();
        launch(&s, package).await;
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        let first = running(&s, package).await;
        if !first.is_empty() {
            chosen = Some((package, first));
            break;
        }
    }
    let Some((package, first)) = chosen else {
        eprintln!("none of {CANDIDATES:?} is installed and starts on {serial}: skipped");
        return;
    };

    // The processes found at start come as a list, named.
    let handle = logcat_of(&server, &serial, &[package]);
    let mut events = Vec::new();
    let found = wait(&handle, &mut events, 30, |e| first.iter().all(|(pid, _)| listed(e).contains_key(pid))).await;
    assert!(found, "the running processes {first:?} were never listed: {:?}", listed(&events));
    for (pid, name) in &first {
        assert_eq!(listed(&events).get(pid), Some(name));
    }

    // The app stops and starts again: a new pid is listed and its lines come.
    s.run(&format!("am force-stop {package}")).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    launch(&s, package).await;
    let old: Vec<u32> = first.iter().map(|(p, _)| *p).collect();
    let new_pid = |e: &[SourceEvent]| listed(e).into_iter().find(|(p, n)| !old.contains(p) && n == package).map(|(p, _)| p);
    assert!(wait(&handle, &mut events, 30, |e| new_pid(e).is_some()).await, "no new process of {package}: {:?}", listed(&events));
    let new = new_pid(&events).unwrap();
    let came = wait(&handle, &mut events, 30, |e| lines(e).iter().any(|l| pid_of(l) == Some(new))).await;
    assert!(came, "no line of the new process {new} came");

    // Nothing but the app's lines came, and the uid column is gone.
    assert_only_the_apps_lines(&events, package);
}

/// A second process of an app, started while its Logcat is read. Needs an app
/// at hand: `LOG_ADB_TEST_APP` is its package and `LOG_ADB_TEST_APP_START` a
/// shell command that starts a process of it named `<package>:<something>`
/// (`am startservice -n com.example.test/.OtherProcessService`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_second_process_of_a_test_app_is_found_when_it_starts() {
    let Some(serial) = serial() else {
        eprintln!("LOG_ADB_SERIAL is not set: skipped");
        return;
    };
    let (Ok(package), Ok(start)) = (std::env::var("LOG_ADB_TEST_APP"), std::env::var("LOG_ADB_TEST_APP_START")) else {
        eprintln!("LOG_ADB_TEST_APP and LOG_ADB_TEST_APP_START are not set: no second process at hand, skipped");
        return;
    };
    let server = AdbServer::from_env();
    let s = live::reach(&server, &place(&serial), &mut |_| {}).await.unwrap_or_else(|e| panic!("reach {serial}: {e:?}"));
    if packages::uid(&s.server, &s.serial, &package, s.v2).await.unwrap().is_none() {
        eprintln!("{package} is not installed on {serial}: skipped");
        return;
    }
    s.run(&format!("am force-stop {package}")).await.unwrap();
    launch(&s, &package).await;
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;

    let handle = logcat_of(&server, &serial, &[package.as_str()]);
    let mut events = Vec::new();
    let others = |e: &[SourceEvent]| -> Vec<u32> {
        listed(e).into_iter().filter(|(_, n)| n.starts_with(&format!("{package}:"))).map(|(p, _)| p).collect()
    };
    assert!(wait(&handle, &mut events, 30, |e| listed(e).values().any(|n| *n == package)).await, "the app's main process was never listed");
    let before = others(&events);

    s.run(&start).await.unwrap();
    let appeared = wait(&handle, &mut events, 30, |e| others(e).iter().any(|p| !before.contains(p))).await;
    assert!(appeared, "no second process of {package} listed after `{start}`: {:?}", listed(&events));
    let second = others(&events).into_iter().find(|p| !before.contains(p)).unwrap();
    let came = wait(&handle, &mut events, 30, |e| lines(e).iter().any(|l| pid_of(l) == Some(second))).await;
    assert!(came, "no line of the second process {second} came");
    assert_only_the_apps_lines(&events, &package);
}

/// openspec adb-files, 5.4: list `/sdcard/`, push a file and pull it back
/// byte for byte (more than one 64 KiB chunk), an unreadable folder says so.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_real_device_lists_pushes_and_pulls() {
    let Some(serial) = serial() else {
        eprintln!("LOG_ADB_SERIAL is not set: skipped");
        return;
    };
    let server = AdbServer::from_env();
    let features = transport::features(&server, &serial).await.unwrap();

    let list = sync::list(&server, &serial, &features, "/sdcard/").await.unwrap();
    assert!(list.iter().any(|e| e.name == "Download" && e.is_dir()), "Download/ in /sdcard/: {list:?}");

    // /data/ is not readable by the shell user: told apart from an empty folder.
    assert_eq!(sync::list(&server, &serial, &features, "/data/").await, Err(sync::ListError::NotReadable));

    let dir = std::env::temp_dir().join(format!("log_adb_files_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let local = dir.join("blob.bin");
    let bytes: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(&local, &bytes).unwrap();
    let remote = format!("/sdcard/Download/lognsh-{}.bin", std::process::id());

    let seen = std::sync::Mutex::new(Vec::new());
    let stop = std::sync::atomic::AtomicBool::new(false);
    sync::push(&server, &serial, &local, &remote, &|done, total| seen.lock().unwrap().push((done, total)), &stop).await.unwrap();
    let seen = seen.into_inner().unwrap();
    assert_eq!(seen.last(), Some(&(300_000, 300_000)), "progress reaches the size: {seen:?}");

    let listed = sync::list(&server, &serial, &features, "/sdcard/Download/").await.unwrap();
    let entry = listed.iter().find(|e| remote.ends_with(&e.name) && e.name.starts_with("lognsh-")).expect("the pushed file is listed");
    assert_eq!(entry.size, 300_000);

    let mut back = Vec::new();
    sync::pull(&server, &serial, &remote, &mut back, &|_, _| {}).await.unwrap();
    assert_eq!(back, bytes, "pulled back byte for byte");

    let s = live::reach(&server, &place(&serial), &mut |_| {}).await.unwrap();
    let _ = s.run(&format!("rm -f '{remote}'")).await;
    let _ = std::fs::remove_dir_all(&dir);
}

/// A file followed with `tail -F`: its last lines first, then what is
/// appended, and a truncation starts a new Generation (the real toybox `tail`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_real_device_follows_a_file() {
    let Some(serial) = serial() else {
        eprintln!("LOG_ADB_SERIAL is not set: skipped");
        return;
    };
    let server = AdbServer::from_env();
    let s = live::reach(&server, &place(&serial), &mut |_| {}).await.unwrap();
    let path = format!("/sdcard/Download/lognsh-follow-{}.log", std::process::id());
    s.run(&format!("printf 'one\\ntwo\\nthree\\n' > '{path}'")).await.unwrap();

    let handle = AdbFileSource {
        rt: tokio::runtime::Handle::current(),
        server: server.clone(),
        place: place(&serial),
        device_id: "under-test".into(),
        path: path.clone(),
        name: format!("under-test:{path}"),
        window: 2,
    }
    .spawn();
    let mut events = Vec::new();
    // The window: the last two lines.
    assert!(wait(&handle, &mut events, 15, |e| lines(e).len() >= 2).await, "the last lines came: {events:?}");
    assert_eq!(lines(&events), vec!["two", "three"]);
    // What is appended.
    s.run(&format!("echo four >> '{path}'")).await.unwrap();
    assert!(wait(&handle, &mut events, 15, |e| lines(e).len() >= 3).await, "the appended line came: {:?}", lines(&events));
    assert_eq!(lines(&events), vec!["two", "three", "four"]);
    // Truncated and written again: it goes on from the new start.
    s.run(&format!("echo fresh > '{path}'")).await.unwrap();
    assert!(wait(&handle, &mut events, 15, |e| lines(e).iter().any(|l| l == "fresh")).await, "the new start came: {:?}", lines(&events));
    let _ = s.run(&format!("rm -f '{path}'")).await;
}

/// Install over the adb server: a file that is no APK is refused with the
/// device's reason; `LOG_ADB_APK` (a real APK, installed over, data kept)
/// ends "Installed".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_real_device_installs_or_refuses() {
    let Some(serial) = serial() else {
        eprintln!("LOG_ADB_SERIAL is not set: skipped");
        return;
    };
    let server = AdbServer::from_env();
    let features = transport::features(&server, &serial).await.unwrap();
    let stop = std::sync::atomic::AtomicBool::new(false);

    let junk = std::env::temp_dir().join(format!("log_adb_junk_{}.apk", std::process::id()));
    std::fs::write(&junk, vec![7u8; 100_000]).unwrap();
    let err = install::install(&server, &serial, &features, &junk, &|_, _| {}, &stop).await.unwrap_err();
    assert!(err.contains("INSTALL_"), "the device's reason: {err}");
    let _ = std::fs::remove_file(&junk);

    if let Some(apk) = std::env::var_os("LOG_ADB_APK") {
        let done = std::sync::Mutex::new(0u64);
        let ok = install::install(&server, &serial, &features, std::path::Path::new(&apk), &|d, _| *done.lock().unwrap() = d, &stop).await;
        assert_eq!(ok, Ok("Installed".to_string()));
        assert!(*done.lock().unwrap() > 0);
    }
}
