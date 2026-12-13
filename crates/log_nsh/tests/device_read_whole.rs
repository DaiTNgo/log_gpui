//! A file read from a Device is saved whole or not at all (`Remote::download`,
//! which Download, Open in full and Open a copy all save with), over a
//! `FakeRemote` whose connection drops halfway: no network, no window.

use log_nsh::device::{Device, FakeRemote, Kind, Remote};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const ON_DEVICE: &str = "2026-12-08 10:00:01.000 INFO api one\n2026-12-08 10:00:05.000 ERROR api two\n";

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("log_nsh_read_whole_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir).map(|rd| rd.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    v.sort();
    v
}

fn fake() -> (Arc<FakeRemote>, Device) {
    let fake = FakeRemote::new();
    fake.put("/var/log/app.log", ON_DEVICE);
    (fake, Device::new("prod-2", Kind::Ssh))
}

#[test]
fn a_read_that_fails_halfway_leaves_no_file_and_no_part_file() {
    let (fake, d) = fake();
    let dir = folder("fails");
    let local = dir.join("copies/app.log");
    fake.cut_reads(true);
    let r = fake.download(&d, "/var/log/app.log", &local, &|_, _| {});
    assert_eq!(r, Err("Connection lost".to_string()));
    assert!(!local.exists(), "nothing at the target");
    assert_eq!(names(&dir.join("copies")), Vec::<String>::new(), "no .part file either");
    // A file that is not on the Device: the same.
    fake.cut_reads(false);
    assert!(fake.download(&d, "/var/log/none.log", &dir.join("copies/none.log"), &|_, _| {}).is_err());
    assert_eq!(names(&dir.join("copies")), Vec::<String>::new());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_read_that_fails_halfway_leaves_the_file_that_was_there() {
    let (fake, d) = fake();
    let dir = folder("keeps");
    std::fs::create_dir_all(&dir).unwrap();
    let local = dir.join("app.log");
    std::fs::write(&local, "the copy read before, whole\n").unwrap();
    fake.cut_reads(true);
    assert!(fake.download(&d, "/var/log/app.log", &local, &|_, _| {}).is_err());
    assert_eq!(std::fs::read_to_string(&local).unwrap(), "the copy read before, whole\n");
    assert_eq!(names(&dir), ["app.log"], "no .part file");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn while_a_read_runs_the_target_never_holds_a_part_of_the_file() {
    let (fake, d) = fake();
    let dir = folder("runs");
    std::fs::create_dir_all(&dir).unwrap();
    let (fresh, over) = (dir.join("fresh.log"), dir.join("over.log"));
    std::fs::write(&over, "old and whole\n").unwrap();
    // What is on disk when half of the file has come.
    let seen: Arc<Mutex<Vec<(Vec<String>, Option<String>, Option<String>)>>> = Arc::default();
    let (s2, d2, f2, o2) = (seen.clone(), dir.clone(), fresh.clone(), over.clone());
    fake.at_half_read(Some(Arc::new(move || {
        s2.lock().unwrap().push((names(&d2), std::fs::read_to_string(&f2).ok(), std::fs::read_to_string(&o2).ok()));
    })));
    fake.download(&d, "/var/log/app.log", &fresh, &|_, _| {}).unwrap();
    fake.download(&d, "/var/log/app.log", &over, &|_, _| {}).unwrap();
    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 2);
    // A new target: not there yet, its bytes in a `.part` file next to it.
    assert_eq!(seen[0].1, None, "no part of the file at the target");
    let parts: Vec<&String> = seen[0].0.iter().filter(|n| log_core::fs_util::is_temp_name(n)).collect();
    assert!(matches!(parts.as_slice(), [p] if p.starts_with("fresh.log.")), "{:?}", seen[0].0);
    assert_eq!(std::fs::metadata(dir.join(parts[0])).ok().map(|m| m.len()), None, "the .part file is gone once renamed");
    // A target that was there: still the old file, whole.
    assert_eq!(seen[1].2.as_deref(), Some("old and whole\n"));
    // Done: both whole, no `.part` file left.
    assert_eq!(std::fs::read_to_string(&fresh).unwrap(), ON_DEVICE);
    assert_eq!(std::fs::read_to_string(&over).unwrap(), ON_DEVICE);
    assert_eq!(names(&dir), ["fresh.log", "over.log"]);
    let _ = std::fs::remove_dir_all(&dir);
}
