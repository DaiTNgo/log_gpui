//! Headless test harness for the UI model: no window, a fake clock, and
//! `settle()` runs what a shell would (the inbox, the timers that are due).
//! Replaces `crates/log_gpui/tests/common/{mod,fake_live}.rs`, which stay
//! until task 3.9 so the tests not yet migrated still run.
//!
//! Everything the model would write or read from the user's machine is
//! pointed at a temp dir (session, `servers.json`, `known_hosts.json`), and
//! the whole test process gets its own `XDG_CONFIG_HOME`.
//!
//! `TestApp<M>` is generic over the model for now: `AppModel` is still in
//! `log_gpui`. A model plugs in by implementing `TestModel`.

use super::clock::{Clock as _, FakeClock};
use super::cx::{Cx, Effect, Inbox, InlineSpawner, Runtime, Timers};
use crate::live::{SourceEvent, SourceHandle};
use crate::workspace::log_space::{ImportSource, LogSpaceKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// What `TestApp` needs from a model.
pub trait TestModel: Sized + 'static {
    /// A model whose session, servers and known hosts live in `dir`
    /// (`session.json`, `servers.json`, `known_hosts.json`), with in-memory
    /// secrets. Run `cx` commands needed for start-up here.
    fn open(dir: &Path, cx: &mut Cx<Self>) -> Self;

    /// Create a Log Space named `name` of `kind` from files on disk
    /// (`create_log_space`).
    fn create_log_space(&mut self, name: &str, kind: LogSpaceKind, files: &[ImportSource], cx: &mut Cx<Self>);

    /// Set the Warm Tab Budget (MiB): 0 lets a tab left drop its lines at
    /// once (Dormant).
    fn set_warm_tab_budget_mb(&mut self, mb: usize);
}

pub struct TestApp<M: TestModel> {
    pub model: M,
    pub cx: Cx<M>,
    pub clock: Arc<FakeClock>,
    /// Holds config and the log files; removed when the app drops.
    pub dir: tempfile::TempDir,
    inbox: Inbox<M>,
    effects: Vec<Effect>,
    dirty: bool,
}

/// Point the config dir of this test process at a temp dir, once.
pub fn isolate_config_dir() {
    static CONFIG: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    let dir = CONFIG.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        // SAFETY: set once, before any model (or thread of one) reads it.
        unsafe { std::env::set_var("XDG_CONFIG_HOME", dir.path()) };
        dir
    });
    let config = crate::workspace::session::app_data_dir();
    assert!(config.starts_with(dir.path()), "config dir {config:?} is not isolated");
}

pub fn sample_lines(n: usize) -> Vec<String> {
    (1..=n).map(|i| format!("2026-10-19 10:00:{:02} INFO line {i}", i % 60)).collect()
}

impl<M: TestModel> TestApp<M> {
    /// A model in a fresh temp dir.
    pub fn open() -> Self {
        Self::open_in(tempfile::tempdir().unwrap())
    }

    /// A model with `session` (JSON) as its saved session, written to
    /// `session.json` in `dir`.
    pub fn open_with_session(dir: tempfile::TempDir, session: &str) -> Self {
        std::fs::write(dir.path().join("session.json"), session).unwrap();
        Self::open_in(dir)
    }

    /// A model with its session and config in `dir`.
    pub fn open_in(dir: tempfile::TempDir) -> Self {
        isolate_config_dir();
        let clock = Arc::new(FakeClock::new());
        let inbox = Inbox::new();
        let rt = Runtime {
            clock: clock.clone(),
            spawner: Arc::new(InlineSpawner),
            inbox: inbox.sender(),
            timers: Timers::default(),
        };
        let mut cx = Cx::new(rt);
        let model = M::open(dir.path(), &mut cx);
        let mut app = Self { model, cx, clock, dir, inbox, effects: Vec::new(), dirty: false };
        app.settle();
        app
    }

    /// A model on a Static Log Space holding one file of `lines`.
    pub fn open_with_lines(lines: &[String]) -> Self {
        Self::open_with_lines_as(lines, LogSpaceKind::Static)
    }

    /// `open_with_lines` in a Live Log Space: the file is followed.
    pub fn open_with_live_lines(lines: &[String]) -> Self {
        Self::open_with_lines_as(lines, LogSpaceKind::Live)
    }

    fn open_with_lines_as(lines: &[String], kind: LogSpaceKind) -> Self {
        let mut app = Self::open();
        let path = app.dir.path().join("app.log");
        std::fs::write(&path, lines.join("\n")).unwrap();
        let source = ImportSource::Disk(path.to_string_lossy().into_owned());
        app.run(|m, cx| m.create_log_space("Test", kind, &[source], cx));
        app
    }

    pub fn no_warm_tabs(&mut self) {
        self.model.set_warm_tab_budget_mb(0);
    }

    /// Run a command as the shell would: `then` the pending work settles and
    /// the effects it emitted are kept for `take_effects`.
    pub fn run<R>(&mut self, command: impl FnOnce(&mut M, &mut Cx<M>) -> R) -> R {
        let out = command(&mut self.model, &mut self.cx);
        self.settle();
        out
    }

    /// Run everything a shell would run: the closures in the inbox and the
    /// timers that are due, until nothing is left. Returns how many ran.
    pub fn settle(&mut self) -> usize {
        let mut ran = 0;
        loop {
            let mut batch = self.inbox.drain();
            batch.extend(self.cx.runtime().timers.take_due(self.clock.now()));
            if batch.is_empty() {
                break;
            }
            for apply in batch {
                apply(&mut self.model, &mut self.cx);
                ran += 1;
            }
        }
        self.collect();
        ran
    }

    /// Move the fake clock on by `by`, then settle: debounces that came due
    /// run.
    pub fn advance(&mut self, by: Duration) -> usize {
        self.clock.advance(by);
        self.settle()
    }

    fn collect(&mut self) {
        self.dirty |= self.cx.take_dirty();
        self.effects.extend(self.cx.take_effects());
    }

    /// Whether the view would have drawn again since the last call.
    pub fn take_dirty(&mut self) -> bool {
        self.collect();
        std::mem::take(&mut self.dirty)
    }

    /// The effects the shell would have performed since the last call.
    pub fn take_effects(&mut self) -> Vec<Effect> {
        self.collect();
        std::mem::take(&mut self.effects)
    }

    /// Timers waiting (a debounce that has not come due).
    pub fn pending_timers(&self) -> usize {
        self.cx.runtime().timers.len()
    }
}

// ---------------------------------------------------------------- FakeLive

/// Line `i` of file `name`: a second apart, `offset` seconds apart between
/// files so two files interleave. Every eighth is followed by a Continuation
/// Line.
pub fn live_lines(name: &str, range: std::ops::Range<usize>, offset: usize) -> Vec<String> {
    let levels = ["INFO", "ERROR", "WARN", "INFO", "DEBUG"];
    let mut out = Vec::new();
    if name.starts_with("plain") {
        // A file with no times at all, like the output of a command.
        return range.map(|i| format!("plain output {name} number {i} user={}", i % 7)).collect();
    }
    for i in range {
        let t = i * 2 + offset;
        let long = if i % 11 == 0 {
            " and a long message to move the longest row".repeat(1 + i % 4)
        } else {
            String::new()
        };
        out.push(format!(
            "2026-10-19 10:{:02}:{:02}.{:03} {} {name} request {i} user={}{long}",
            (t / 60) % 60,
            t % 60,
            i % 1000,
            levels[i % 5],
            i % 7
        ));
        if i % 8 == 0 {
            out.push(format!("    at com.example.{name}.run(Handler.java:{i})"));
        }
    }
    out
}

/// One fake live source over a local file: lines sent are written to the file
/// first, as a program writing its log does (the file is read through its
/// Line Index), then announced on the source's channel.
pub struct FakeSource {
    pub name: String,
    pub path: PathBuf,
    tx: async_channel::Sender<SourceEvent>,
    /// The handle the model's live runtime holds for this source.
    pub handle: Option<SourceHandle>,
}

impl FakeSource {
    pub fn handle(&mut self) -> SourceHandle {
        self.handle.take().expect("the handle was already taken")
    }

    /// Write `lines` to the end of the file, then tell the source.
    pub fn send(&self, lines: Vec<String>) {
        use std::io::Write as _;
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        std::fs::OpenOptions::new().append(true).open(&self.path).unwrap().write_all(text.as_bytes()).unwrap();
        let bytes = lines.iter().map(|l| l.len() as u32 + 1).collect();
        self.tx.try_send(SourceEvent::Append { lines, bytes, streams: None }).unwrap();
    }
}

/// Fake live sources, one local file each in `dir`. Putting each source's
/// `handle()` into the model's live runtime is the model's side (task 3.7:
/// `LiveModel::attach_source`), as is making the Log Space of the files.
pub struct FakeLive {
    pub sources: Vec<FakeSource>,
}

impl FakeLive {
    /// A file per `(name, offset)` holding `count` lines (see `live_lines`).
    pub fn files(dir: &Path, names: &[(&str, usize)], count: usize) -> Self {
        let sources = names
            .iter()
            .map(|(name, offset)| {
                let path = dir.join(format!("{name}.log"));
                let mut text = live_lines(name, 0..count, *offset);
                text.push(String::new());
                std::fs::write(&path, text.join("\n")).unwrap();
                let (tx, events) = async_channel::unbounded();
                let (commands, _rx) = async_channel::unbounded();
                FakeSource {
                    name: name.to_string(),
                    path,
                    tx,
                    handle: Some(SourceHandle { events, commands }),
                }
            })
            .collect();
        Self { sources }
    }

    pub fn import_sources(&self) -> Vec<ImportSource> {
        self.sources.iter().map(|s| ImportSource::Disk(s.path.to_string_lossy().into_owned())).collect()
    }

    pub fn send(&self, name: &str, lines: Vec<String>) {
        self.sources.iter().find(|s| s.name == name).expect("no such source").send(lines);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A model that records what the harness did to it.
    #[derive(Default)]
    struct Toy {
        spaces: Vec<(String, LogSpaceKind, usize)>,
        warm: Option<usize>,
        log: Vec<String>,
    }

    impl TestModel for Toy {
        fn open(dir: &Path, cx: &mut Cx<Self>) -> Self {
            assert!(dir.exists());
            cx.notify();
            Toy::default()
        }

        fn create_log_space(&mut self, name: &str, kind: LogSpaceKind, files: &[ImportSource], cx: &mut Cx<Self>) {
            self.spaces.push((name.to_string(), kind, files.len()));
            cx.emit(Effect::Notice("created".into()));
            cx.spawn_bg(|_| 7, |m: &mut Toy, cx, v| {
                m.log.push(format!("read {v}"));
                cx.notify();
            })
            .detach();
        }

        fn set_warm_tab_budget_mb(&mut self, mb: usize) {
            self.warm = Some(mb);
        }
    }

    #[test]
    fn open_with_lines_writes_the_file_and_settles_the_background_work() {
        let mut app = TestApp::<Toy>::open_with_lines(&sample_lines(3));
        assert_eq!(app.model.spaces, [("Test".to_string(), LogSpaceKind::Static, 1)]);
        assert_eq!(app.model.log, ["read 7"], "settle drained the inbox");
        assert_eq!(std::fs::read_to_string(app.dir.path().join("app.log")).unwrap().lines().count(), 3);
        assert!(app.take_dirty());
        assert!(!app.take_dirty());
        assert_eq!(app.take_effects(), vec![Effect::Notice("created".into())]);
    }

    #[test]
    fn live_variant_creates_a_live_space() {
        let app = TestApp::<Toy>::open_with_live_lines(&sample_lines(1));
        assert_eq!(app.model.spaces[0].1, LogSpaceKind::Live);
    }

    #[test]
    fn session_is_written_before_the_model_opens() {
        let dir = tempfile::tempdir().unwrap();
        let app = TestApp::<Toy>::open_with_session(dir, "{}");
        assert_eq!(std::fs::read_to_string(app.dir.path().join("session.json")).unwrap(), "{}");
    }

    #[test]
    fn advance_fires_a_debounce_only_when_due() {
        let mut app = TestApp::<Toy>::open();
        app.run(|_, cx| {
            cx.after(Duration::from_millis(500), |m: &mut Toy, _| m.log.push("saved".into())).detach();
        });
        assert_eq!(app.pending_timers(), 1);
        assert_eq!(app.advance(Duration::from_millis(499)), 0);
        assert!(app.model.log.is_empty());
        assert_eq!(app.advance(Duration::from_millis(1)), 1);
        assert_eq!(app.model.log, ["saved"]);
        assert_eq!(app.pending_timers(), 0);
    }

    #[test]
    fn warm_tab_budget_goes_to_the_model() {
        let mut app = TestApp::<Toy>::open();
        app.no_warm_tabs();
        assert_eq!(app.model.warm, Some(0));
    }

    #[test]
    fn fake_live_writes_before_it_announces() {
        let dir = tempfile::tempdir().unwrap();
        let mut live = FakeLive::files(dir.path(), &[("a", 0), ("b", 1)], 3);
        assert_eq!(live.import_sources().len(), 2);
        let before = std::fs::read_to_string(&live.sources[0].path).unwrap().lines().count();
        let handle = live.sources[0].handle();
        live.send("a", vec!["x".into(), "y".into()]);
        let after = std::fs::read_to_string(&live.sources[0].path).unwrap().lines().count();
        assert_eq!(after, before + 2);
        match handle.events.try_recv().unwrap() {
            SourceEvent::Append { lines, bytes, .. } => {
                assert_eq!(lines, ["x", "y"]);
                assert_eq!(bytes, [2, 2]);
            }
            other => panic!("unexpected event {other:?}"),
        }
    }

    #[test]
    fn live_lines_has_continuation_lines_and_plain_files_have_no_times() {
        let lines = live_lines("a", 0..9, 0);
        assert!(lines.iter().any(|l| l.starts_with("    at ")));
        assert!(live_lines("plain1", 0..2, 0)[0].starts_with("plain output"));
    }
}
