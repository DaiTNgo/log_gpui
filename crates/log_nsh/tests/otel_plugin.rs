//! The Telemetry Model read by Reader Plugins (change `reader-plugins`, task 7.7), at the
//! level of `Space`: two files each read by a plugin at once, a Live Log Space whose
//! Chunked Record comes in two builds, a plugin stuck on one file that does not hold the
//! other back, a plugin not installed, and a Log Format's plugin winning over an OTLP
//! first line.
//!
//! The plugin is log_core's test plugin (`crates/log_core/tests/plugin_fixture`), built
//! for `wasm32-unknown-unknown` once per run (`READER_FIXTURE_WASM=<core .wasm>` skips
//! the build) and installed in a config folder of the test's own.

use log_core::log_format::{FormatChoice, LogFormat};
use log_core::space_view::ParsedFile;
use log_core::telemetry::Src;
use log_core::telemetry::mapping::{PluginRef, TelemetrySpec};
use log_nsh::otel::{self, Model, Phase, Snapshot};
use log_nsh::space::{Reading, Space, SpaceFile};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use std::{env, fs};

const T1: &str = "000000000000000000000000000000a1";
const T2: &str = "000000000000000000000000000000b2";

/// Builds the test plugin, makes it a component and installs it as `fixture` in a
/// config folder of this run (once).
fn install() {
    static DONE: OnceLock<()> = OnceLock::new();
    DONE.get_or_init(|| {
        let core = match env::var("READER_FIXTURE_WASM") {
            Ok(path) => fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}")),
            Err(_) => build_fixture(),
        };
        let component = wit_component::ComponentEncoder::default().module(&core).unwrap().validate(true).encode().unwrap();
        let config = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("otel_plugin_config_{}", std::process::id()));
        let _ = fs::remove_dir_all(&config);
        let dir = config.join("plugins/fixture");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("plugin.toml"),
            "name = \"fixture\"\nkind = \"reader\"\nversion = \"0.1.0\"\napi = \"logapp:telemetry@0.1.0\"\nwasm = \"fixture.wasm\"\n[config]\nmode = { type = \"string\", default = \"\" }\n",
        )
        .unwrap();
        fs::write(dir.join("fixture.wasm"), component).unwrap();
        // SAFETY: set once, before any thread of this test binary reads the config folder.
        unsafe { env::set_var("LOG_NSH_CONFIG_DIR", &config) };
    });
}

fn build_fixture() -> Vec<u8> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../log_core/tests/plugin_fixture/Cargo.toml");
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("plugin_fixture");
    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let status = Command::new(cargo)
        .args(["build", "--release", "--target", "wasm32-unknown-unknown", "--manifest-path"])
        .arg(&manifest)
        .arg("--target-dir")
        .arg(&target)
        .status()
        .expect("run cargo");
    assert!(status.success(), "building the test plugin failed (rustup target add wasm32-unknown-unknown?)");
    fs::read(target.join("wasm32-unknown-unknown/release/reader_plugin_fixture.wasm")).expect("the built test plugin")
}

/// A Log Format whose lines the plugin `plugin` reads, with setting `mode`.
fn format(id: &str, plugin: &str, mode: &str) -> LogFormat {
    let mut settings = serde_json::Map::new();
    if !mode.is_empty() {
        settings.insert("mode".into(), serde_json::Value::String(mode.into()));
    }
    LogFormat {
        id: id.into(),
        name: id.into(),
        template: "%{GREEDY:message}".into(),
        globs: Vec::new(),
        telemetry: Some(TelemetrySpec::Plugin(PluginRef { name: plugin.into(), settings })),
    }
}

fn scratch(tag: &str) -> PathBuf {
    let d = env::temp_dir().join(format!("log_nsh_otel_plugin_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// A Log Space of files `texts`, file `i` read with `formats[i]`.
fn space(tag: &str, texts: &[&str], formats: &[LogFormat]) -> Arc<Space> {
    let dir = scratch(tag);
    let paths: Vec<PathBuf> = texts
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let p = dir.join(format!("f{i}.log"));
            fs::write(&p, t).unwrap();
            p
        })
        .collect();
    let chosen: BTreeMap<usize, FormatChoice> = formats.iter().enumerate().map(|(i, f)| (i, FormatChoice::Format(f.id.clone()))).collect();
    Arc::new(Space::open_in_with(formats, tag.into(), &paths, &[], Some(FormatChoice::Format(formats[0].id.clone())), &chosen, 4, 2).unwrap())
}

fn ready(model: &Model) {
    let t = Instant::now();
    while model.progress().phase != Phase::Ready {
        assert!(t.elapsed() < Duration::from_secs(30), "the model is still being built: {:?}", model.progress());
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn snapshot_when(model: &Model, what: &str, ok: impl Fn(&Snapshot) -> bool) -> Arc<Snapshot> {
    let t = Instant::now();
    loop {
        let s = model.snapshot();
        if ok(&s) {
            return s;
        }
        assert!(t.elapsed() < Duration::from_secs(30), "no snapshot with {what}: {} spans, {:?}", s.span_count, s.diagnostics);
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn spans(trace: &str, from: u32, n: u32) -> String {
    (from..from + n).map(|k| format!("span {trace} {:016x} op-{k}\n", k + 1)).collect()
}

#[test]
fn two_files_each_read_by_its_plugin() {
    install();
    let a = spans(T1, 0, 3000);
    let b = format!("{}log {T2} hello there\n", spans(T2, 5000, 2000));
    let s = space("two", &[&a, &b], &[format("fmt-a", "fixture", ""), format("fmt-b", "fixture", "")]);
    assert!(otel::has_telemetry(&s));
    let model = Model::start(s, false);
    ready(&model);
    let snap = snapshot_when(&model, "every span", |s| s.span_count == 5000);
    assert_eq!(snap.trace_count, 2);
    assert!(snap.diagnostics.is_empty(), "{:?}", snap.diagnostics);
    let key = model.lookup(Src { file: 1, line: 2000 }).expect("the log line of the second file");
    assert_eq!(format!("{}", key.trace_id), T2);
    let log = model.full_log(Src { file: 1, line: 2000 }).expect("read again by the plugin");
    assert_eq!(log.body, "hello there");
}

#[test]
fn a_stuck_plugin_on_one_file_does_not_hold_the_other() {
    install();
    let t = Instant::now();
    let s = space("stuck", &[&spans(T1, 0, 10), &spans(T2, 100, 10)], &[format("fmt-loop", "fixture", "loop"), format("fmt-ok", "fixture", "")]);
    let model = Model::start(s, false);
    ready(&model);
    assert!(t.elapsed() < Duration::from_secs(10), "stopped by its time limit: {:?}", t.elapsed());
    let snap = snapshot_when(&model, "the other file's spans and the stuck one's diagnostic", |s| s.span_count == 10 && !s.diagnostics.is_empty());
    assert_eq!(snap.trace_count, 1);
    let d = &snap.diagnostics[0];
    assert_eq!(d.field, "plugin");
    assert!(d.reason.to_string().contains("time"), "{d:?}");
}

#[test]
fn a_plugin_not_installed_is_a_diagnostic_of_its_file() {
    install();
    let s = space("missing", &[&spans(T1, 0, 2), &spans(T2, 10, 3)], &[format("fmt-none", "nowhere", ""), format("fmt-ok2", "fixture", "")]);
    let model = Model::start(s, false);
    ready(&model);
    let snap = snapshot_when(&model, "the spans and the diagnostic", |s| s.span_count == 3 && !s.diagnostics.is_empty());
    let d = &snap.diagnostics[0];
    assert_eq!(d.field, "plugin");
    assert!(d.reason.to_string().contains("nowhere is not installed"), "{d:?}");
}

#[test]
fn a_log_formats_plugin_wins_over_an_otlp_first_line() {
    install();
    let otlp_first = format!("{{\"resourceSpans\":[]}}\n{}", spans(T1, 0, 2));
    let s = space("wins", &[&otlp_first], &[format("fmt-wins", "fixture", "")]);
    let model = Model::start(s, false);
    ready(&model);
    let snap = snapshot_when(&model, "the plugin's spans", |s| s.span_count == 2);
    assert_eq!(format!("{}", snap.all().next().unwrap().trace_id), T1);
}

#[test]
fn live_gets_a_chunked_record_across_two_builds() {
    install();
    use log_core::index::BytesSource;
    use log_core::index::file::IndexedFile;
    let sid = "00000000000000c3";
    let text = format!("{}chunk {sid} [1/2] pay\n", spans(T1, 0, 1));
    let bytes = Arc::new(BytesSource::new(text.into_bytes()));
    let parsed = ParsedFile::from_indexed(IndexedFile::index_now(bytes.clone(), Default::default()).unwrap());
    let reading = Reading::of(Some(format("fmt-live", "fixture", "")), None);
    let space = Arc::new(Space::of_read("live".into(), vec![SpaceFile::read("live.log".into(), "live.log".into(), parsed.clone())], reading, 4, 2));
    let model = Model::start(space.clone(), true);
    let snap = snapshot_when(&model, "the first span", |s| s.span_count == 1);
    assert!(snap.lookup(Src { file: 0, line: 1 }).is_none(), "the Chunk waits for the rest");

    let had = vec![parsed.len()];
    bytes.append(format!("chunk {sid} [2/2] ment\n").as_bytes());
    parsed.indexed.as_ref().unwrap().extend().unwrap();
    let grown = Arc::new(space.appended(&had).expect("the lines appended"));
    assert!(model.follow(grown), "the same lineage");
    let snap = snapshot_when(&model, "the Chunked Record", |s| s.span_count == 2);
    let key = snap.lookup(Src { file: 0, line: 2 }).expect("its second Chunk goes to it too");
    assert_eq!(key, snap.lookup(Src { file: 0, line: 1 }).unwrap());
    assert_eq!(snap.lines_of(Src { file: 0, line: 2 }).map(|l| (l.first, l.count)), Some((1, 2)));
    assert!(snap.diagnostics.is_empty(), "{:?}", snap.diagnostics);
}
