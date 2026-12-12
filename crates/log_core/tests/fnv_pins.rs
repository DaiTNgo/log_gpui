//! FNV-1a outputs name cache folders on disk (Remote Cache, Index Cache,
//! archive cache) and pick Phrase hues: they must never change.

use log_core::remote::cache::{CacheTarget, dir_for as remote_dir_for, fnv64};
use log_core::search_color::hue_for_key;
use log_core::workspace::log_space::line_hash;
use std::path::Path;

const PINS: [(&[u8], u64); 5] = [
    (b"", 0xcbf29ce484222325),
    (b"a", 0xaf63dc4c8601ec8c),
    (b"/var/log/app.log", 0x5e1ffe1aabd36f6a),
    (b"journalctl -f", 0x3bec3017dc3f184c),
    ("été".as_bytes(), 0x009a8f0e88b51857),
];

#[test]
fn remote_cache_hash_is_pinned() {
    for (bytes, want) in PINS {
        assert_eq!(fnv64(bytes), want, "{bytes:?}");
    }
}

#[test]
fn marker_line_hash_is_pinned() {
    for (bytes, want) in PINS {
        assert_eq!(line_hash(std::str::from_utf8(bytes).unwrap()), want, "{bytes:?}");
    }
}

#[test]
fn phrase_hue_is_pinned() {
    let hues: Vec<f32> = PINS.iter().map(|(b, _)| hue_for_key(std::str::from_utf8(b).unwrap())).collect();
    assert_eq!(hues, vec![43.7, 199.6, 127.4, 100.4, 115.9]);
}

#[test]
fn cache_folders_are_pinned() {
    let root = Path::new("/root");
    let file = CacheTarget::File { path: "/var/log/app.log".into() };
    let cmd = CacheTarget::Command { command: "journalctl -f".into() };
    assert_eq!(remote_dir_for(root, "s", &file), root.join("s").join("5e1ffe1aabd36f6a"));
    assert_eq!(remote_dir_for(root, "s", &cmd), root.join("s").join("cmd-3bec3017dc3f184c"));
    #[cfg(unix)]
    assert_eq!(log_core::index::cache::dir_for(root, "/var/log/app.log"), root.join("5e1ffe1aabd36f6a"));
}
