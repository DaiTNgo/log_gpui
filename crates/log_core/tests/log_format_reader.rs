//! The reader a Log Format names, in `log_formats.json` (change `reader-plugins`,
//! task 4.3; spec `reader-plugin`, "Telemetry Mapping cũ bị bỏ qua"): a library
//! written by an older version reads; its Telemetry Mapping is dropped, and the
//! format says so until it is saved from the editor; OTLP stays OTLP.

use log_core::log_format::{LogFormat, LogFormatStore, PluginRef, ReaderRef};
use std::path::PathBuf;

/// A `log_formats.json` as the version with Telemetry Mapping wrote it.
const OLD: &str = r#"{
  "formats": [
    {
      "id": "fmt-1",
      "name": "Orders",
      "template": "%{TIMESTAMP:timestamp} %{NOTSPACE:event} %{GREEDY:message}",
      "globs": ["orders*.log"],
      "telemetry": {
        "kind": "columns",
        "rules": [{ "when": { "column": "event", "op": "eq", "value": "span" }, "record": "span" }],
        "span": [{ "target": "name", "source": { "column": { "name": "message" } }, "convert": "text" }],
        "log": [],
        "enums": []
      }
    },
    {
      "id": "fmt-2",
      "name": "Exported",
      "template": "%{GREEDY:message}",
      "telemetry": { "kind": "otlp" }
    },
    {
      "id": "fmt-3",
      "name": "Logcat OTel",
      "template": "%{GREEDY:message}",
      "telemetry": { "kind": "plugin", "name": "logcat-otel", "settings": { "tag": "Trace" } }
    },
    {
      "id": "fmt-4",
      "name": "Plain",
      "template": "%{GREEDY:message}"
    }
  ]
}"#;

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("log_core_format_reader_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.join("log_formats.json")
}

fn get<'a>(store: &'a LogFormatStore, id: &str) -> &'a LogFormat {
    store.get(id).unwrap_or_else(|| panic!("{id} read: {store:?}"))
}

#[test]
fn an_old_library_reads_its_mapping_is_dropped_and_otlp_is_kept() {
    let path = scratch("old");
    std::fs::write(&path, OLD).unwrap();
    let store = LogFormatStore::load(&path);
    assert_eq!(store.formats.len(), 4, "every format reads");

    let orders = get(&store, "fmt-1");
    assert_eq!((orders.reader.as_ref(), orders.mapping_gone), (None, true), "the mapping is dropped, and said once");
    assert_eq!(orders.globs, vec!["orders*.log".to_string()]);
    assert_eq!(get(&store, "fmt-2").reader, Some(ReaderRef::Otlp));
    assert!(!get(&store, "fmt-2").mapping_gone);
    let mut settings = serde_json::Map::new();
    settings.insert("tag".into(), serde_json::Value::String("Trace".into()));
    assert_eq!(get(&store, "fmt-3").reader, Some(ReaderRef::Plugin(PluginRef { name: "logcat-otel".into(), settings })));
    assert_eq!((get(&store, "fmt-4").reader.as_ref(), get(&store, "fmt-4").mapping_gone), (None, false));

    // Saved again (another format saved, say): no `telemetry`, no mapping; the
    // notice waits for the format to be saved from the editor.
    store.save_to(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("\"telemetry\""), "{text}");
    assert!(!text.contains("columns"), "{text}");
    assert!(text.contains("\"reader\""), "{text}");
    let again = LogFormatStore::load(&path);
    assert_eq!(again, store, "reads back the same");
    assert!(get(&again, "fmt-1").mapping_gone);

    // Saved from the editor: the notice is not shown again.
    let mut again = again;
    again.formats.iter_mut().find(|f| f.id == "fmt-1").unwrap().mapping_gone = false;
    again.save_to(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("mapping_gone"), "{text}");
    let last = LogFormatStore::load(&path);
    assert_eq!((get(&last, "fmt-1").reader.as_ref(), get(&last, "fmt-1").mapping_gone), (None, false));
    assert_eq!(get(&last, "fmt-2").reader, Some(ReaderRef::Otlp));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn a_format_without_a_reader_writes_nothing_of_it() {
    let f = LogFormat { id: "a".into(), name: "A".into(), template: "%{GREEDY:message}".into(), globs: vec![], reader: None, mapping_gone: false };
    let json = serde_json::to_string(&f).unwrap();
    assert!(!json.contains("reader") && !json.contains("mapping_gone") && !json.contains("telemetry"), "{json}");
    let otlp = LogFormat { reader: Some(ReaderRef::Otlp), ..f };
    let json = serde_json::to_string(&otlp).unwrap();
    assert!(json.contains(r#""reader":{"kind":"otlp"}"#), "{json}");
    assert_eq!(serde_json::from_str::<LogFormat>(&json).unwrap(), otlp);
}

#[test]
fn a_reader_of_a_newer_version_is_left_out_not_the_library() {
    let text = r#"{"formats":[
        {"id":"x","name":"X","template":"%{GREEDY:message}","reader":{"kind":"script","path":"a.lua"}},
        {"id":"y","name":"Y","template":"%{GREEDY:message}","reader":{"kind":"otlp"}}
    ]}"#;
    let store: LogFormatStore = serde_json::from_str(text).unwrap();
    assert_eq!(get(&store, "x").reader, None);
    assert_eq!(get(&store, "y").reader, Some(ReaderRef::Otlp));
}
