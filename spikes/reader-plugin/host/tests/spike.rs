//! Spike for the change `reader-plugins` (task group 1).
//!
//! Generates a logcat file of `SPIKE_LINES` lines (default 1 000 000) with
//! spans cut into Chunks, then reads it the ways the design compares:
//! - `regex`: a Log Format-like regex over every line (a stand-in for the
//!   old path's `parse_uncached`, which re-parsed the columns of every line);
//! - `native`: the plugin's own logic compiled natively (no WASM);
//! - `wasm bytes`: the WASM plugin fed one block of bytes per batch (design decision 2);
//! - `wasm lines`: the WASM plugin fed `list<line>` (one string per line).
//!
//! Run: build the plugin first (see ../README.md), then
//! `cargo test --release --test spike -- --nocapture`.

use std::fs::File;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use wasmtime::component::{Component, Linker, ResourceAny};
use wasmtime::{Config, Engine, ResourceLimiter, Store};

wasmtime::component::bindgen!({ path: "../wit", world: "reader-plugin" });

#[path = "../../plugin/src/logic.rs"]
#[allow(dead_code)]
mod logic;

use logapp::telemetry::types::{Batch, BatchOut, Line};

const BATCH_LINES: usize = 4096;
const BATCH_BYTES: usize = 1 << 20;

// ---------- the sample file ----------

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

const NOISE: [&str; 6] = [
    "ActivityManager: Start proc 12345:com.example.app/u0a123 for activity {com.example.app/.MainActivity}",
    "chatty  : uid=10123(com.example.app) RenderThread identical 4 lines",
    "OpenGLRenderer: Davey! duration=742ms; Flags=0, FrameTimelineVsyncId=123456, IntendedVsync=987654321",
    "NetworkMonitor: PROBE_DNS www.google.com 12ms OK 142.250.72.4",
    "WindowManager: Changing focus from Window{a1b2c3 u0 com.example.app} to null",
    "System.out: response body {\"ok\":true,\"items\":[1,2,3,4,5,6,7,8,9,10]}",
];
const NAMES: [&str; 5] = ["GET /orders", "POST /checkout", "db.query", "cache.get", "render frame"];

fn stamp(line: u64) -> String {
    let ms = line % 1000;
    let s = (line / 1000) % 60;
    let m = (line / 60_000) % 60;
    let h = (line / 3_600_000) % 24;
    format!("12-18 {h:02}:{m:02}:{s:02}.{ms:03}")
}

/// Writes the sample; returns its path and each line's length with its line ending (the Line Index).
fn sample(lines: u64) -> (PathBuf, Vec<u32>, u64) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("logcat-{lines}.txt"));
    let mut text = String::with_capacity(lines as usize * 140);
    let mut lens = Vec::with_capacity(lines as usize);
    let mut rng = Lcg(42);
    let mut n = 0u64;
    let mut spans = 0u64;
    let push = |text: &mut String, lens: &mut Vec<u32>, l: String| {
        lens.push(l.len() as u32 + 1);
        text.push_str(&l);
        text.push('\n');
    };
    while n < lines {
        let r = rng.below(100);
        let ts = stamp(n);
        if r < 60 {
            let level = ["D", "I", "W", "V"][rng.below(4) as usize];
            push(&mut text, &mut lens, format!("{ts}  1234  {:>4} {level} {}", 1200 + rng.below(80), NOISE[rng.below(6) as usize]));
            n += 1;
        } else if r < 85 {
            let (sid, tid) = (rng.next() << 20 | rng.next(), (rng.next() << 20 | rng.next(), rng.next() << 20 | rng.next()));
            push(&mut text, &mut lens, format!("{ts}  1234  1250 W OTel    : log {sid:016x} {:016x}{:016x} payment step {} done", tid.0, tid.1, rng.below(1000)));
            n += 1;
        } else {
            let sid = rng.next() << 20 | rng.next() | 1;
            let (t0, t1) = (rng.next() << 20 | rng.next(), rng.next() << 20 | rng.next());
            let attrs: Vec<String> = (0..8 + rng.below(8)).map(|k| format!("\"attr.{k}\":\"value-{}-{}\"", rng.next(), rng.next())).collect();
            let json = format!(
                "{{\"trace\":\"{t0:016x}{t1:016x}\",\"parent\":\"{:016x}\",\"name\":\"{}\",\"service\":\"checkout-android\",\"kind\":\"client\",\"status\":\"{}\",\"start\":{},\"dur\":\"{}ms\",\"attrs\":{{{}}}}}",
                rng.next() << 20 | rng.next() | 1,
                NAMES[rng.below(5) as usize],
                if rng.below(20) == 0 { "error" } else { "ok" },
                1_766_000_000_000 + n,
                rng.below(900) + 1,
                attrs.join(",")
            );
            // Chunks of at most 200 bytes, as a program with a line-length limit writes them.
            let pieces: Vec<&str> = json.as_bytes().chunks(200).map(|c| std::str::from_utf8(c).unwrap()).collect();
            let total = pieces.len();
            for (i, p) in pieces.iter().enumerate() {
                let ts = stamp(n);
                push(&mut text, &mut lens, format!("{ts}  1234  1250 I OTel    : span {sid:016x} [{}/{total}] {p}", i + 1));
                n += 1;
            }
            spans += 1;
        }
    }
    std::fs::write(&path, &text).unwrap();
    (path, lens, spans)
}

// ---------- batches, as the Line Index gives them ----------

struct Batches<'a> {
    file: &'a File,
    lens: &'a [u32],
    offsets: Vec<u64>,
}

impl<'a> Batches<'a> {
    fn new(file: &'a File, lens: &'a [u32]) -> Self {
        let mut offsets = Vec::with_capacity(lens.len() + 1);
        let mut at = 0u64;
        for &l in lens {
            offsets.push(at);
            at += l as u64;
        }
        offsets.push(at);
        Batches { file, lens, offsets }
    }

    /// Calls `each(first_line, bytes, lens, last)` per batch, reading each with one positioned read into a reused buffer.
    fn run(&self, mut each: impl FnMut(u64, &[u8], &[u32], bool)) {
        let mut buf = Vec::new();
        let mut at = 0usize;
        while at < self.lens.len() {
            let mut end = at;
            let start_off = self.offsets[at];
            while end < self.lens.len() && end - at < BATCH_LINES && (self.offsets[end + 1] - start_off) as usize <= BATCH_BYTES {
                end += 1;
            }
            end = end.max(at + 1);
            let want = (self.offsets[end] - start_off) as usize;
            buf.resize(want, 0);
            read_at(self.file, &mut buf, start_off);
            each(at as u64, &buf, &self.lens[at..end], end == self.lens.len());
            at = end;
        }
    }
}

/// One positioned read of `buf.len()` bytes at `at`.
fn read_at(file: &File, buf: &mut [u8], at: u64) {
    #[cfg(unix)]
    std::os::unix::fs::FileExt::read_exact_at(file, buf, at).unwrap();
    #[cfg(windows)]
    {
        let mut done = 0;
        while done < buf.len() {
            done += std::os::windows::fs::FileExt::seek_read(file, &mut buf[done..], at + done as u64).unwrap();
        }
    }
}

// ---------- totals, to check every way reads the same ----------

#[derive(Debug, Default, PartialEq, Clone, Copy)]
struct Totals {
    spans: u64,
    logs: u64,
    diags: u64,
    span_id_sum: u64,
    lines_sum: u64,
}

impl Totals {
    fn add_native(&mut self, o: &logic::Out) {
        self.spans += o.spans.len() as u64;
        self.logs += o.logs.len() as u64;
        self.diags += o.diags.len() as u64;
        for s in &o.spans {
            self.span_id_sum = self.span_id_sum.wrapping_add(s.span);
            self.lines_sum += s.count as u64;
        }
    }
    fn add_wasm(&mut self, o: &BatchOut) {
        self.spans += o.spans.len() as u64;
        self.logs += o.logs.len() as u64;
        self.diags += o.diags.len() as u64;
        for s in &o.spans {
            self.span_id_sum = self.span_id_sum.wrapping_add(s.span_id);
            self.lines_sum += s.lines.count as u64;
        }
    }
}

// ---------- the WASM side ----------

/// Store data: a limiter that refuses memory past 256 MB and keeps the peak.
struct State {
    peak: usize,
}

impl ResourceLimiter for State {
    fn memory_growing(&mut self, _current: usize, desired: usize, _maximum: Option<usize>) -> wasmtime::Result<bool> {
        self.peak = self.peak.max(desired);
        Ok(desired <= 256 << 20)
    }
    fn table_growing(&mut self, _current: usize, desired: usize, _maximum: Option<usize>) -> wasmtime::Result<bool> {
        Ok(desired <= 100_000)
    }
}

fn engine() -> Engine {
    let mut cfg = Config::new();
    cfg.wasm_component_model(true).epoch_interruption(true);
    Engine::new(&cfg).unwrap()
}

fn plugin_core() -> Vec<u8> {
    let p = std::env::var("SPIKE_PLUGIN").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../plugin/target/wasm32-unknown-unknown/release/logcat_otel.wasm"));
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}: build the plugin first (README.md)", p.display()))
}

struct Loaded {
    store: Store<State>,
    plugin: ReaderPlugin,
}

fn instantiate(engine: &Engine, component: &Component) -> Loaded {
    let linker: Linker<State> = Linker::new(engine);
    let mut store = Store::new(engine, State { peak: 0 });
    store.limiter(|s| s as &mut dyn ResourceLimiter);
    store.set_epoch_deadline(100);
    let plugin = ReaderPlugin::instantiate(&mut store, component, &linker).unwrap();
    Loaded { store, plugin }
}

fn session(l: &mut Loaded) -> ResourceAny {
    l.plugin.logapp_telemetry_reader().session().call_constructor(&mut l.store, "logcat.txt", "tag=OTel").unwrap()
}

fn timed<T>(f: impl FnOnce() -> T) -> (T, Duration) {
    let t = Instant::now();
    let r = f();
    (r, t.elapsed())
}

fn mb(n: u64) -> f64 {
    n as f64 / (1024.0 * 1024.0)
}

#[test]
fn spike() {
    let lines: u64 = std::env::var("SPIKE_LINES").ok().and_then(|s| s.parse().ok()).unwrap_or(1_000_000);
    let ((path, lens, made_spans), gen_t) = timed(|| sample(lines));
    let file = File::open(&path).unwrap();
    let size = file.metadata().unwrap().len();
    let batches = Batches::new(&file, &lens);
    let mut n_batches = 0;
    batches.run(|_, _, _, _| n_batches += 1);
    println!("\n# reader-plugin spike");
    println!("file: {} lines, {:.1} MB, {made_spans} spans written, {n_batches} batches (generated in {gen_t:.2?})", lens.len(), mb(size));

    // 1. Read only: the floor every way pays.
    let (_, read_t) = timed(|| batches.run(|_, b, _, _| { std::hint::black_box(b); }));

    // 2. Regex over every line: a stand-in for the old path re-parsing every line's columns.
    let re = regex::Regex::new(r"^(\d\d-\d\d \d\d:\d\d:\d\d\.\d{3})\s+(\d+)\s+(\d+)\s+([VDIWEF])\s+(.*?)\s*: (.*)$").unwrap();
    let (matched, regex_t) = timed(|| {
        let mut m = 0u64;
        batches.run(|_, b, ls, _| {
            let mut at = 0;
            for &l in ls {
                let line = std::str::from_utf8(&b[at..at + l as usize - 1]).unwrap();
                at += l as usize;
                if let Some(c) = re.captures(line) {
                    // The old path kept the cells as owned text.
                    std::hint::black_box((c[5].to_string(), c[6].to_string()));
                    m += 1;
                }
            }
        });
        m
    });

    // 3. Native plugin logic.
    let (native, native_t) = timed(|| {
        let mut r = logic::Reader::new("tag=OTel", false);
        let mut t = Totals::default();
        batches.run(|first, b, ls, last| t.add_native(&r.feed_bytes(first, b, ls, last)));
        t
    });
    assert_eq!(native.spans, made_spans, "native read every span");

    // 4. WASM: compile, cache, instantiate.
    let core = plugin_core();
    let (component_bytes, componentize_t) =
        timed(|| wit_component::ComponentEncoder::default().module(&core).unwrap().validate(true).encode().unwrap());
    let engine = engine();
    let ticker_stop = Arc::new(AtomicBool::new(false));
    let ticker = {
        let (engine, stop) = (engine.clone(), ticker_stop.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(10));
                engine.increment_epoch();
            }
        })
    };
    let (component, compile_t) = timed(|| Component::new(&engine, &component_bytes).unwrap());
    let serialized = component.serialize().unwrap();
    let (component, deser_t) = timed(|| unsafe { Component::deserialize(&engine, &serialized).unwrap() });
    let (mut loaded, inst_t) = timed(|| instantiate(&engine, &component));

    // 5. WASM fed one block of bytes per batch.
    let (wasm_bytes, wasm_bytes_t) = timed(|| {
        let s = session(&mut loaded);
        let mut t = Totals::default();
        batches.run(|first, b, ls, last| {
            loaded.store.set_epoch_deadline(100); // 1 s per batch
            let batch = Batch { first_line: first, bytes: b.to_vec(), lens: ls.to_vec() };
            let out = loaded.plugin.logapp_telemetry_reader().session().call_feed(&mut loaded.store, s, &batch, last).unwrap();
            t.add_wasm(&out);
        });
        t
    });
    assert_eq!(wasm_bytes, native, "WASM (bytes) reads as the native code");

    // 6. WASM fed list<line>: one string per line, made by the host.
    let mut loaded2 = instantiate(&engine, &component);
    let (wasm_lines, wasm_lines_t) = timed(|| {
        let s = session(&mut loaded2);
        let mut t = Totals::default();
        batches.run(|first, b, ls, last| {
            loaded2.store.set_epoch_deadline(100);
            let mut at = 0;
            let lines: Vec<Line> = ls
                .iter()
                .enumerate()
                .map(|(i, &l)| {
                    let text = String::from_utf8_lossy(&b[at..at + l as usize - 1]).into_owned();
                    at += l as usize;
                    Line { line: first + i as u64, text }
                })
                .collect();
            let out = loaded2.plugin.logapp_telemetry_reader().session().call_feed_lines(&mut loaded2.store, s, &lines, last).unwrap();
            t.add_wasm(&out);
        });
        t
    });
    assert_eq!(wasm_lines, native, "WASM (lines) reads as the native code");

    // 7. Reading one span again whole (choosing it): average over spans of the first batches.
    let mut picks = Vec::new();
    {
        let mut r = logic::Reader::new("tag=OTel", false);
        batches.run(|first, b, ls, last| {
            if picks.len() < 1000 {
                for s in r.feed_bytes(first, b, ls, last).spans {
                    picks.push((s.first, s.count));
                }
            }
        });
    }
    picks.truncate(1000);
    let offsets = &batches.offsets;
    let (attrs, reread_t) = timed(|| {
        let mut attrs = 0usize;
        for &(first, count) in &picks {
            let (a, b) = (first as usize, first as usize + count as usize);
            let mut buf = vec![0u8; (offsets[b] - offsets[a]) as usize];
            read_at(&file, &mut buf, offsets[a]);
            let batch = Batch { first_line: first, bytes: buf, lens: lens[a..b].to_vec() };
            let out = loaded.plugin.logapp_telemetry_reader().call_reread(&mut loaded.store, &batch, "tag=OTel").unwrap();
            attrs += out.spans.iter().map(|s| s.attrs.len()).sum::<usize>();
        }
        attrs
    });
    assert!(attrs > 0, "reading again gives attributes");

    ticker_stop.store(true, Ordering::Relaxed);
    ticker.join().unwrap();

    let mem = format!("{:.1} MB (bytes), {:.1} MB (lines)", mb(loaded.store.data().peak as u64), mb(loaded2.store.data().peak as u64));
    let per_m = |d: Duration| d.as_secs_f64() * 1e6 / lens.len() as f64 * 1000.0;
    println!("\n| way | time | ns/line | MB/s |");
    println!("|---|---|---|---|");
    for (name, d) in [
        ("read only (pread per batch)", read_t),
        ("regex over every line (old path stand-in)", regex_t),
        ("native plugin logic", native_t),
        ("WASM, one block of bytes per batch", wasm_bytes_t),
        ("WASM, list<line> (one string per line)", wasm_lines_t),
    ] {
        println!("| {name} | {d:.2?} | {:.0} | {:.0} |", per_m(d), mb(size) / d.as_secs_f64());
    }
    println!("\nregex matched {matched} lines; spans {}, logs {}, diags {}, span lines {}", native.spans, native.logs, native.diags, native.lines_sum);
    println!("\n| step | value |");
    println!("|---|---|");
    println!("| plugin core module | {:.0} KB |", core.len() as f64 / 1024.0);
    println!("| plugin component | {:.0} KB (componentize {componentize_t:.2?}) |", component_bytes.len() as f64 / 1024.0);
    println!("| Cranelift compile (first time) | {compile_t:.2?} |");
    println!("| compiled module, serialized | {:.0} KB |", serialized.len() as f64 / 1024.0);
    println!("| load from cache (deserialize) | {deser_t:.2?} |");
    println!("| instantiate | {inst_t:.2?} |");
    println!("| read one span again whole (avg of {}) | {:.1} µs, {} attributes in all |", picks.len(), reread_t.as_secs_f64() * 1e6 / picks.len() as f64, attrs);
    println!("| plugin linear memory after reading the file | {mem} |");
}
