//! Device Variables kept with each Device (`devices.json`, next to an SSH
//! Device's Server in `servers.json`): saved, read again, copied by
//! Duplicate, and a `devices.json` written before them still read. Its own
//! test binary (one test: `LOG_NSH_CONFIG_DIR` is the process's).

use log_nsh::device::{Device, Kind, Store};

fn vars(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter().map(|(n, x)| (n.to_string(), x.to_string())).collect()
}

fn find(name: &str) -> Device {
    Store::load().devices().into_iter().find(|d| d.name == name).unwrap_or_else(|| panic!("no Device {name}"))
}

#[test]
fn device_variables_are_kept_copied_and_optional() {
    let root = std::env::temp_dir().join(format!("log_nsh_device_variables_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before anything reads it, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };

    let mut store = Store::load();
    let mut ssh = Device::new("prod-2", Kind::Ssh);
    ssh.host = "10.20.4.12".into();
    ssh.user = "deploy".into();
    ssh.default_logs = "/var/log/api/".into();
    ssh.variables = vars(&[("log_dir", "/srv/api/logs"), ("unit", "api.service")]);
    store.put("prod-2", &ssh).unwrap();
    let mut adb = Device::new("pixel-7", Kind::Adb);
    adb.adb_serial = "R58N123ABC".into();
    adb.variables = vars(&[("log_dir", "/sdcard/logs")]);
    store.put("pixel-7", &adb).unwrap();

    // Read again from the files, in the order written.
    assert_eq!(find("prod-2").variables, ssh.variables);
    assert_eq!(find("prod-2").default_logs, "/var/log/api/");
    assert_eq!(find("pixel-7").variables, adb.variables);

    // Duplicate copies them.
    let mut store = Store::load();
    let c1 = store.duplicate("prod-2").unwrap();
    let c2 = store.duplicate("pixel-7").unwrap();
    assert_eq!(find(&c1).variables, ssh.variables);
    assert_eq!(find(&c1).default_logs, "/var/log/api/");
    assert_eq!(find(&c2).variables, adb.variables);

    // Emptied: saved with none.
    let mut store = Store::load();
    let mut p = find("prod-2");
    p.variables.clear();
    store.put("prod-2", &p).unwrap();
    assert!(find("prod-2").variables.is_empty());

    // A devices.json from before Device Variables still reads.
    std::fs::write(root.join("cfg/devices.json"), r#"[{"name":"old-telnet","kind":"Telnet","host":"10.0.0.9","port":23}]"#).unwrap();
    let old = find("old-telnet");
    assert!(old.variables.is_empty());
    assert_eq!(old.host, "10.0.0.9");
}
