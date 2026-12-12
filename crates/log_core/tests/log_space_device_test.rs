//! A Live Log Space listens to one Device (L22).

use log_core::workspace::log_space::{LogFile, LogSpace, LogSpaceKind};

#[test]
fn a_log_space_names_its_one_device() {
    let mut space = LogSpace::new("s1".into(), "api-prod".into(), LogSpaceKind::Live);
    assert_eq!(space.device(None), None);

    let glob = space.add_live_glob("prod-2", "/var/log/api", "*.log").unwrap();
    assert_eq!(space.device(None), Some("prod-2"));
    // Leaving out its only member, the space has no Device yet.
    assert_eq!(space.device(Some(&glob)), None);

    let file = LogFile::remote("prod-2", "prod-2", "/var/log/api/app.log");
    let file_id = file.file_id.clone();
    space.files.push(file);
    assert_eq!(space.device(Some(&glob)), Some("prod-2"));
    assert_eq!(space.device(Some(&file_id)), Some("prod-2"));
}
