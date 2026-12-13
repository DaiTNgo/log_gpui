//! The MCP Server's bridge onto the UI thread (openspec add-mcp-server, task
//! 1.1), headless (`nsh-testing`): a tokio thread sends jobs, the UI thread
//! runs them and replies through a `oneshot`. Measures two ways of running
//! them on the UI thread: (a) a `set_interval` polling `try_recv` (Live's
//! pump), (b) a task awaiting `recv()`, woken from the tokio thread; then
//! checks `mcp::bridge` (which is (b)): result, UI thread, signals, panics,
//! timeout, stop. Needs the `[patch]` of `.cargo/config.toml`: run
//! `bench/make-qjs-patch.sh` first.

use log_nsh::mcp::bridge::{self, Bridge, BridgeError, UiHandle};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::cell::RefCell;
use std::sync::Mutex;
use std::thread::ThreadId;
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

/// The UI side's context: a signal (UI-thread only) and the UI thread's id.
#[derive(Clone, Copy)]
struct Cx {
    count: Signal<u32>,
}

type Job = Box<dyn FnOnce(Cx) + Send>;

/// What the component hands the test: senders for (a), (b) and the bridge,
/// and the UI thread's id.
struct Handed {
    poll: async_channel::Sender<Job>,
    wake: async_channel::Sender<Job>,
    bridge: UiHandle<Cx>,
    ui: ThreadId,
}

static HANDED: Mutex<Option<Handed>> = Mutex::new(None);

thread_local! {
    /// The bridge lives on the UI thread; the test drops it to stop it.
    static BRIDGE: RefCell<Option<Bridge<Cx>>> = const { RefCell::new(None) };
}

/// Live's tick (`live::TICK`), the period a poll would use.
const TICK: Duration = Duration::from_millis(150);

#[component]
fn Probe() -> impl IntoElement {
    let cx = Cx { count: signal(0) };
    // (a) polled every TICK, as Live's pump.
    let (poll, poll_rx) = async_channel::unbounded::<Job>();
    set_interval(TICK, move || {
        while let Ok(job) = poll_rx.try_recv() {
            job(cx);
        }
    });
    // (b) awaited, woken from the sending thread.
    let (wake, wake_rx) = async_channel::unbounded::<Job>();
    spawn(async move {
        while let Ok(job) = wake_rx.recv().await {
            job(cx);
        }
    });
    let b = bridge::start_with(cx);
    let handle = b.handle();
    BRIDGE.with(|s| *s.borrow_mut() = Some(b));
    *HANDED.lock().unwrap() =
        Some(Handed { poll, wake, bridge: handle, ui: std::thread::current().id() });
    view().child(text(move || format!("Count: {}", cx.count.get())))
}

fn app() -> Headless {
    let mut config = EngineConfig::new(Root::of::<Probe>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(400.0), height: Points(300.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    app
}

/// Runs `f` on a tokio runtime in its own thread while the test thread keeps
/// the headless app going; gives `f`'s result.
fn off_ui<R: Send + 'static>(app: &mut Headless, f: impl Future<Output = R> + Send + 'static) -> R {
    let t = std::thread::spawn(move || {
        tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap().block_on(f)
    });
    while !t.is_finished() {
        app.wait(Duration::from_millis(20)).unwrap();
    }
    t.join().unwrap()
}

/// Sends `n` jobs one after another through `tx`; each replies with the
/// thread it ran on. Gives the round trips and the threads.
async fn round_trips(tx: async_channel::Sender<Job>, n: usize) -> (Vec<Duration>, Vec<ThreadId>) {
    let mut times = Vec::new();
    let mut threads = Vec::new();
    for i in 0..n {
        // Not in step with the tick.
        tokio::time::sleep(Duration::from_millis(7 + (i as u64 * 13) % 40)).await;
        let (reply, answer) = oneshot::channel();
        let start = Instant::now();
        tx.send(Box::new(move |cx: Cx| {
            cx.count.update(|c| *c += 1);
            let _ = reply.send(std::thread::current().id());
        }))
        .await
        .unwrap();
        let on = tokio::time::timeout(Duration::from_secs(5), answer).await.expect("no reply in 5 s").unwrap();
        times.push(start.elapsed());
        threads.push(on);
    }
    (times, threads)
}

fn stats(name: &str, mut v: Vec<Duration>) -> (Duration, Duration) {
    v.sort();
    let mean = v.iter().sum::<Duration>() / v.len() as u32;
    let p50 = v[v.len() / 2];
    let p95 = v[v.len() * 95 / 100];
    let max = *v.last().unwrap();
    println!("{name}: n={} mean={mean:?} p50={p50:?} p95={p95:?} max={max:?}", v.len());
    (p50, max)
}

#[test]
fn bridge_onto_the_ui_thread() {
    let mut app = app();
    let (poll, wake, handle, ui) = {
        let h = HANDED.lock().unwrap();
        let h = h.as_ref().expect("the component ran");
        (h.poll.clone(), h.wake.clone(), h.bridge.clone(), h.ui)
    };
    assert_ne!(ui, std::thread::current().id(), "the engine has its own thread");

    // (a) and (b): both run on the UI thread; (b) is woken from tokio's.
    const N: usize = 40;
    let (a, a_on) = off_ui(&mut app, round_trips(poll, N));
    let (b, b_on) = off_ui(&mut app, round_trips(wake.clone(), N));
    assert!(a_on.iter().chain(&b_on).all(|t| *t == ui), "every job ran on the UI thread");
    let (a50, _) = stats("(a) set_interval + try_recv", a);
    let (b50, bmax) = stats("(b) spawn + recv().await", b);
    assert!(b50 < a50, "(b) wakes at once: {b50:?} against {a50:?}");
    assert!(bmax < TICK, "(b) never waits for a tick: {bmax:?}");

    // The bridge (b): results, signals, a panic, a timeout, many at once.
    let h = handle.clone();
    let (times, results) = off_ui(&mut app, async move {
        let mut times = Vec::new();
        for _ in 0..N {
            let start = Instant::now();
            let on = h
                .on_ui(|cx| {
                    cx.count.update(|c| *c += 1);
                    std::thread::current().id()
                })
                .await
                .unwrap();
            times.push(start.elapsed());
            assert_eq!(on, ui);
        }
        let read = h.on_ui(|cx| cx.count.get_untracked()).await;
        let panicked = h.on_ui(|_| -> u32 { panic!("a job's bug") }).await;
        let after = h.on_ui(|cx| cx.count.get_untracked()).await;
        let slow = h.on_ui_within(Duration::from_millis(100), |_| std::thread::sleep(Duration::from_millis(300))).await;
        let many: Vec<_> = (0..20u32).map(|i| h.on_ui(move |_| i * 2)).collect();
        let mut doubled = Vec::new();
        for f in many {
            doubled.push(f.await.unwrap());
        }
        (times, (read, panicked, after, slow, doubled))
    });
    stats("bridge::on_ui", times);
    let (read, panicked, after, slow, doubled) = results;
    assert_eq!(read, Ok(3 * N as u32), "every job's signal write holds");
    assert_eq!(panicked, Err(BridgeError::Panicked));
    assert_eq!(after, Ok(3 * N as u32), "a panicking job does not stop the bridge");
    assert_eq!(slow, Err(BridgeError::Timeout));
    assert_eq!(doubled, (0..20).map(|i| i * 2).collect::<Vec<_>>());

    // Stopped: the UI side drops the bridge (from another task: the server
    // turning off); calls fail at once.
    off_ui(&mut app, async move {
        let (reply, answer) = oneshot::channel();
        let job: Job = Box::new(move |_| {
            BRIDGE.with(|b| b.borrow_mut().take()).map(Bridge::stop);
            let _ = reply.send(());
        });
        wake.send(job).await.unwrap();
        answer.await.unwrap();
    });
    assert!(handle.is_stopped());
    let h = handle.clone();
    let after_stop = off_ui(&mut app, async move { h.on_ui(|cx| cx.count.get_untracked()).await });
    assert_eq!(after_stop, Err(BridgeError::Stopped));
}
