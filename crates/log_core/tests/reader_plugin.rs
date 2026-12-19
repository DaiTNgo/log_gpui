//! The Reader Plugin host (`log_core::plugin`, change `reader-plugins` task 3.7).
//!
//! Builds the test plugin `tests/plugin_fixture` for `wasm32-unknown-unknown` (once per
//! run; `READER_FIXTURE_WASM=<core .wasm>` skips the build) and makes it a component.
//! Needs `rustup target add wasm32-unknown-unknown`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use std::{env, fs};

use log_core::plugin::{
    Batch, LoadError, LoadedPlugin, ManifestError, PluginOut, PluginStore, Session, StatusCode,
    reread,
};

struct Fixture {
    core: Vec<u8>,
    component: Vec<u8>,
}

fn fixture() -> &'static Fixture {
    static FIXTURE: OnceLock<Fixture> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        let core = match env::var("READER_FIXTURE_WASM") {
            Ok(path) => fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}")),
            Err(_) => build_fixture(),
        };
        let component = wit_component::ComponentEncoder::default()
            .module(&core)
            .expect("the fixture's component type")
            .validate(true)
            .encode()
            .expect("the fixture as a component");
        Fixture { core, component }
    })
}

fn build_fixture() -> Vec<u8> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/plugin_fixture/Cargo.toml");
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("plugin_fixture");
    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let status = Command::new(cargo)
        .args([
            "build",
            "--release",
            "--target",
            "wasm32-unknown-unknown",
            "--manifest-path",
        ])
        .arg(&manifest)
        .arg("--target-dir")
        .arg(&target)
        .status()
        .expect("run cargo");
    assert!(
        status.success(),
        "building the test plugin failed (rustup target add wasm32-unknown-unknown?)"
    );
    fs::read(target.join("wasm32-unknown-unknown/release/reader_plugin_fixture.wasm"))
        .expect("the built test plugin")
}

const MANIFEST: &str = r#"
name    = "fixture"
kind    = "reader"
version = "0.1.0"
api     = "logapp:telemetry@0.1.0"
wasm    = "fixture.wasm"
[config]
mode = { type = "string", default = "" }
"#;

/// A plugin folder with `manifest` and `wasm`.
fn plugin_dir(manifest: &str, wasm: &[u8]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("plugin.toml"), manifest).unwrap();
    fs::write(dir.path().join("fixture.wasm"), wasm).unwrap();
    dir
}

fn load() -> (tempfile::TempDir, LoadedPlugin) {
    let dir = plugin_dir(MANIFEST, &fixture().component);
    let plugin = LoadedPlugin::load(dir.path(), None).expect("the fixture loads");
    (dir, plugin)
}

/// `text`'s lines as a batch starting at line `first_line`.
fn batch(first_line: u64, text: &str) -> Batch {
    let lens = text.split_inclusive('\n').map(|l| l.len() as u32).collect();
    Batch {
        first_line,
        bytes: text.as_bytes().to_vec(),
        lens,
    }
}

fn diags(out: &PluginOut) -> Vec<(String, String, u64)> {
    out.diags
        .iter()
        .map(|d| {
            (
                out.string(d.field).to_string(),
                out.string(d.reason).to_string(),
                d.line,
            )
        })
        .collect()
}

/// Diagnostics as `diags` gives them.
fn said(list: &[(&str, &str, u64)]) -> Vec<(String, String, u64)> {
    list.iter()
        .map(|&(f, r, l)| (f.to_string(), r.to_string(), l))
        .collect()
}

const TRACE: &str = "0af7651916cd43dd8448eb211c80319c";

#[test]
fn reads_spans_and_logs() {
    let (_dir, plugin) = load();
    assert_eq!(plugin.label(), "fixture 0.1.0");
    let mut session = Session::new(&plugin, "app.log", "{}").unwrap();
    let text =
        format!("noise\nspan {TRACE} b7ad6b7169203331 GET /orders\nlog {TRACE} payment done\n");
    let out = session.feed(&batch(4096, &text), true);
    assert!(out.diags.is_empty(), "{:?}", diags(&out));
    assert!(!out.stopped);
    assert_eq!(out.spans.len(), 1);
    let s = &out.spans[0];
    assert_eq!((s.lines.first, s.lines.count), (4097, 1));
    assert_eq!(out.string(s.name), "GET /orders");
    assert_eq!(out.string(s.service), "fixture");
    assert_eq!(
        s.trace_id,
        [
            0x0a, 0xf7, 0x65, 0x19, 0x16, 0xcd, 0x43, 0xdd, 0x84, 0x48, 0xeb, 0x21, 0x1c, 0x80,
            0x31, 0x9c
        ]
    );
    assert_eq!(s.span_id, [0xb7, 0xad, 0x6b, 0x71, 0x69, 0x20, 0x33, 0x31]);
    assert_eq!(s.status, StatusCode::Ok);
    assert_eq!(out.logs.len(), 1);
    assert_eq!(out.logs[0].lines.first, 4098);
}

#[test]
fn chunks_held_across_batches() {
    let (_dir, plugin) = load();
    let mut session = Session::new(&plugin, "app.log", "{}").unwrap();
    let first = session.feed(&batch(0, "chunk b7ad6b7169203331 [1/2] GET\n"), false);
    assert!(first.spans.is_empty());
    assert_eq!(first.held_from, Some(0));
    // The span starts in the batch before: allowed, the plugin said it held line 0.
    let second = session.feed(&batch(1, "chunk b7ad6b7169203331 [2/2] /orders\n"), false);
    assert!(second.diags.is_empty(), "{:?}", diags(&second));
    assert_eq!(second.spans.len(), 1);
    assert_eq!(
        (second.spans[0].lines.first, second.spans[0].lines.count),
        (0, 2)
    );
    assert_eq!(second.string(second.spans[0].name), "GET/orders");
    assert_eq!(second.held_from, None);
}

#[test]
fn file_ends_mid_record() {
    let (_dir, plugin) = load();
    let mut session = Session::new(&plugin, "app.log", "{}").unwrap();
    let out = session.feed(&batch(7, "chunk b7ad6b7169203331 [1/3] GET\n"), true);
    assert!(out.spans.is_empty());
    assert_eq!(
        diags(&out),
        said(&[("chunk", "file ended before last chunk", 7)])
    );
}

#[test]
fn old_api_is_refused() {
    let dir = plugin_dir(&MANIFEST.replace("@0.1.0", "@0.0.1"), &fixture().component);
    let e = LoadedPlugin::load(dir.path(), None).unwrap_err();
    assert_eq!(
        e,
        LoadError::Manifest(ManifestError::Api {
            needs: "0.0.1".into(),
            app: "0.1.0".into()
        })
    );
    assert_eq!(e.to_string(), "needs API 0.0.1 (app: 0.1.0)");

    let store = PluginStore::new(tempfile::tempdir().unwrap().keep());
    let e = store.install(dir.path()).unwrap_err();
    assert_eq!(e.to_string(), "needs API 0.0.1 (app: 0.1.0)");
    assert!(store.list().is_empty());
}

#[test]
fn infinite_loop_is_stopped() {
    let (_dir, plugin) = load();
    let mut session = Session::new(&plugin, "a.log", r#"{"mode":"loop"}"#).unwrap();
    let t = Instant::now();
    let out = session.feed(&batch(0, "span\n"), false);
    let took = t.elapsed();
    assert!(out.stopped);
    assert_eq!(diags(&out), said(&[("plugin", "timed out", 0)]));
    assert!(
        took >= Duration::from_millis(900) && took < Duration::from_secs(5),
        "{took:?}"
    );
    assert!(session.stopped());
    // Stopped: later batches give nothing and return at once.
    let later = session.feed(&batch(1, "span\n"), false);
    assert!(later.stopped && later.diags.is_empty());

    // Another file's session reads on.
    let mut other = Session::new(&plugin, "b.log", "{}").unwrap();
    let out = other.feed(
        &batch(0, &format!("span {TRACE} b7ad6b7169203331 x\n")),
        true,
    );
    assert_eq!(out.spans.len(), 1);
}

#[test]
fn memory_past_the_limit_stops_the_session() {
    let (_dir, plugin) = load();
    let mut session = Session::new(&plugin, "a.log", r#"{"mode":"memory"}"#).unwrap();
    let out = session.feed(&batch(0, "span\n"), false);
    assert!(out.stopped);
    let d = diags(&out);
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].0, "plugin");
    assert!(d[0].1.starts_with("out of memory"), "{d:?}");
}

#[test]
fn a_panic_stops_the_session() {
    let (_dir, plugin) = load();
    let mut session = Session::new(&plugin, "a.log", r#"{"mode":"panic"}"#).unwrap();
    let out = session.feed(&batch(3, "span\n"), false);
    assert!(out.stopped);
    let d = diags(&out);
    assert!(d[0].1.starts_with("crashed"), "{d:?}");
    assert_eq!(d[0].2, 3);
}

#[test]
fn wasi_imports_do_not_load() {
    let wasi =
        wat::parse_str(r#"(component (import "wasi:filesystem/types@0.2.6" (instance (export "open" (func)))))"#).unwrap();
    let dir = plugin_dir(MANIFEST, &wasi);
    match LoadedPlugin::load(dir.path(), None) {
        Err(LoadError::Imports(e)) => assert!(e.contains("wasi:filesystem"), "{e}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_core_module_is_not_a_plugin() {
    let dir = plugin_dir(MANIFEST, &fixture().core);
    assert_eq!(
        LoadedPlugin::load(dir.path(), None).unwrap_err(),
        LoadError::NotComponent
    );
}

#[test]
fn lines_out_of_batch_are_dropped() {
    let (_dir, plugin) = load();
    let mut session = Session::new(&plugin, "a.log", r#"{"mode":"bad-lines"}"#).unwrap();
    let text = format!("span {TRACE} b7ad6b7169203331 x\nlog {TRACE} kept\n");
    let out = session.feed(&batch(4096, &text), false);
    assert!(out.spans.is_empty());
    assert_eq!(out.logs.len(), 1);
    assert_eq!(diags(&out), said(&[("plugin", "lines out of batch", 4096)]));
    assert!(!out.stopped);
}

#[test]
fn reread_gives_whole_records() {
    let (_dir, plugin) = load();
    let text = format!("span {TRACE} b7ad6b7169203331 GET /orders\nlog {TRACE} payment done\n");
    let b = batch(40, &text);
    let out = reread(&plugin, &b, "{}").unwrap();
    assert_eq!(out.spans.len(), 1);
    assert_eq!(out.spans[0].light.lines.first, 40);
    assert_eq!(out.string(out.spans[0].light.name), "GET /orders");
    assert_eq!(out.spans[0].attrs.len(), 1);
    assert_eq!(out.logs[0].body, "payment done");
    // No state: the same lines give the same records.
    assert_eq!(reread(&plugin, &b, "{}").unwrap(), out);
}

#[test]
fn compiled_modules_are_cached() {
    let dir = plugin_dir(MANIFEST, &fixture().component);
    let cache = tempfile::tempdir().unwrap();
    LoadedPlugin::load(dir.path(), Some(cache.path())).unwrap();
    let files: Vec<PathBuf> = fs::read_dir(cache.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1);
    assert!(files[0].extension().is_some_and(|e| e == "cwasm"));
    // Loaded from the cache, and it reads.
    let plugin = LoadedPlugin::load(dir.path(), Some(cache.path())).unwrap();
    let out = Session::new(&plugin, "a.log", "{}").unwrap().feed(
        &batch(0, &format!("span {TRACE} b7ad6b7169203331 x\n")),
        true,
    );
    assert_eq!(out.spans.len(), 1);
    // A broken cache file is compiled again.
    fs::write(&files[0], b"not a module").unwrap();
    LoadedPlugin::load(dir.path(), Some(cache.path())).unwrap();
}

#[test]
fn install_update_remove_undo() {
    let root = tempfile::tempdir().unwrap();
    let store = PluginStore::new(root.path().join("plugins"));
    let src = plugin_dir(MANIFEST, &fixture().component);

    let installed = store.install(src.path()).unwrap();
    assert!(!installed.replaced);
    assert_eq!(installed.dir, store.dir("fixture"));
    assert!(LoadedPlugin::load(&installed.dir, None).is_ok());
    let listed = store.list();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].manifest.as_ref().unwrap().version, "0.1.0");

    // Installing again is an update.
    fs::write(
        src.path().join("plugin.toml"),
        MANIFEST.replace("version = \"0.1.0\"", "version = \"0.2.0\""),
    )
    .unwrap();
    assert!(store.install(src.path()).unwrap().replaced);
    assert_eq!(store.list()[0].manifest.as_ref().unwrap().version, "0.2.0");

    let removed = store.remove("fixture").unwrap();
    assert!(store.list().is_empty());
    store.undo_remove(&removed).unwrap();
    assert_eq!(store.list().len(), 1);

    store.remove("fixture").unwrap();
    store.purge_removed();
    assert!(store.list().is_empty());
    assert!(!root.path().join("plugins/.removed").exists());
}

#[test]
fn install_from_a_zip_of_a_folder() {
    use std::io::Write;
    let root = tempfile::tempdir().unwrap();
    let zip_path = root.path().join("fixture.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&zip_path).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("fixture/plugin.toml", opts).unwrap();
    zip.write_all(MANIFEST.as_bytes()).unwrap();
    zip.start_file("fixture/fixture.wasm", opts).unwrap();
    zip.write_all(&fixture().component).unwrap();
    zip.finish().unwrap();

    let store = PluginStore::new(root.path().join("plugins"));
    let installed = store.install(&zip_path).unwrap();
    assert_eq!(installed.manifest.name, "fixture");
    assert!(installed.dir.join("fixture.wasm").is_file());
}

#[test]
fn a_zip_escaping_its_folder_is_refused() {
    use std::io::Write;
    let root = tempfile::tempdir().unwrap();
    let zip_path = root.path().join("evil.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&zip_path).unwrap());
    zip.start_file("../evil.toml", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"x").unwrap();
    zip.finish().unwrap();
    let store = PluginStore::new(root.path().join("plugins"));
    assert!(store.install(&zip_path).is_err());
    assert!(!root.path().join("plugins/evil.toml").exists());
}
