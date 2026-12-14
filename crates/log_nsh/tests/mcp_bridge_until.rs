//! `bridge::on_ui_until` (openspec agent-group-mcp, task 7.3, design decision
//! 7), headless (`nsh-testing`): a job starts work on the UI thread, an effect
//! answers once a signal says it is done. Checks: the answer comes when the
//! signal changes, at once when already done, a failure answers too, past the
//! caller's timeout it is "still running" and the work goes on while the
//! effect goes, a panic in `done`. Needs the `[patch]` of
//! `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use log_nsh::mcp::bridge::{self, Bridge, BridgeError, UiHandle};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::cell::RefCell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// The UI side's context: the work's progress, and how many times a `done`
/// ran (to see the effect go).
#[derive(Clone, Copy)]
struct Cx {
    progress: Signal<u32>,
}

/// A job run on the UI thread outside the bridge (to drop it).
type Job = Box<dyn FnOnce() + Send>;

/// The bridge's handle, and a way onto the UI thread that is not the bridge.
static HANDED: Mutex<Option<(UiHandle<Cx>, async_channel::Sender<Job>)>> = Mutex::new(None);

thread_local! {
    static BRIDGE: RefCell<Option<Bridge<Cx>>> = const { RefCell::new(None) };
}

#[component]
fn Probe() -> impl IntoElement {
    let cx = Cx { progress: signal(0) };
    let (wake, wake_rx) = async_channel::unbounded::<Job>();
    spawn(async move {
        while let Ok(job) = wake_rx.recv().await {
            job();
        }
    });
    let b = bridge::start_with(cx);
    *HANDED.lock().unwrap() = Some((b.handle(), wake));
    BRIDGE.with(|s| *s.borrow_mut() = Some(b));
    view().child(text(move || format!("Progress: {}", cx.progress.get())))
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

/// Sets the progress from the UI thread after `after` (the work moving on).
fn progress_later(h: &UiHandle<Cx>, after: Duration, to: u32) -> tokio::task::JoinHandle<()> {
    let h = h.clone();
    tokio::spawn(async move {
        tokio::time::sleep(after).await;
        h.on_ui(move |cx| cx.progress.set(to)).await.unwrap();
    })
}

#[test]
fn waits_until_the_work_is_done() {
    let mut app = app();
    let (h, wake) = HANDED.lock().unwrap().clone().expect("the component ran");

    let (later, at_once, failed, slow, ran_after, still, panicked) = off_ui(&mut app, async move {
        // Done once the progress reaches 3: the answer waits for it, past
        // the job's own time.
        let moving = progress_later(&h, Duration::from_millis(300), 3);
        let later = h
            .on_ui_until(
                |cx| cx.progress.get_untracked() + 3,
                |cx, target: &u32| (cx.progress.get() >= *target).then(|| Ok::<u32, String>(cx.progress.get_untracked())),
                Duration::from_secs(5),
            )
            .await;
        moving.await.unwrap();

        // Already done: answers at once.
        let at_once = h.on_ui_until(|_| (), |cx, _| (cx.progress.get() >= 3).then_some(Ok::<u32, String>(1)), Duration::from_millis(50)).await;

        // `start` refused: a failure is an answer too.
        let failed = h
            .on_ui_until(|_| Err::<(), String>("no such file".into()), |_, s| s.clone().err().map(Err::<u32, String>), Duration::from_secs(5))
            .await;

        // Not done in time: still running; the work goes on, the effect goes
        // (its `done` no longer runs when the progress moves).
        static RUNS: AtomicUsize = AtomicUsize::new(0);
        let slow = h
            .on_ui_until(
                |_| (),
                |cx, _| {
                    RUNS.fetch_add(1, Ordering::SeqCst);
                    (cx.progress.get() >= 100).then_some(())
                },
                Duration::from_millis(100),
            )
            .await;
        let runs = RUNS.load(Ordering::SeqCst);
        progress_later(&h, Duration::ZERO, 4).await.unwrap();
        // A job after the move: the effect had its chance to run.
        h.on_ui(|_| ()).await.unwrap();
        let ran_after = RUNS.load(Ordering::SeqCst) - runs;
        let still = h.on_ui(|cx| cx.progress.get_untracked()).await.unwrap();

        // A panic in `done`.
        let panicked = h.on_ui_until(|_| (), |_, _| -> Option<()> { panic!("a done's bug") }, Duration::from_secs(5)).await;

        (later, at_once, failed, slow, ran_after, still, panicked)
    });

    assert_eq!(later, Ok(Ok(3)), "the answer came once the work was done");
    assert_eq!(at_once, Ok(Ok(1)));
    assert_eq!(failed, Ok(Err("no such file".to_string())));
    assert_eq!(slow, Err(BridgeError::StillRunning));
    assert_eq!(ran_after, 0, "past its timeout the effect is gone");
    assert_eq!(still, 4, "the work was not cancelled");
    assert_eq!(panicked, Err(BridgeError::Panicked));

    // The bridge stops while one waits (the server turning off): Stopped at
    // once, not past the caller's timeout.
    let h = HANDED.lock().unwrap().clone().unwrap().0;
    let (stopped, took) = off_ui(&mut app, async move {
        let started = std::time::Instant::now();
        let waiting = tokio::spawn(async move { h.on_ui_until(|_| (), |_, _| None::<()>, Duration::from_secs(5)).await });
        tokio::time::sleep(Duration::from_millis(100)).await;
        let (reply, answer) = tokio::sync::oneshot::channel();
        let job: Job = Box::new(move || {
            BRIDGE.with(|b| b.borrow_mut().take()).map(Bridge::stop);
            let _ = reply.send(());
        });
        wake.send(job).await.unwrap();
        answer.await.unwrap();
        (waiting.await.unwrap(), started.elapsed())
    });
    assert_eq!(stopped, Err(BridgeError::Stopped));
    assert!(took < Duration::from_secs(2), "the wait ended with the bridge: {took:?}");
}
