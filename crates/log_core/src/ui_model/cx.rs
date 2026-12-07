//! `Cx`: what a command gets instead of GPUI's `Context<Self>`.
//!
//! `fn toggle_follow(&mut self, cx: &mut Cx<M>)`. A command marks the model
//! dirty (`notify`), asks the shell to do something only it can (`emit`),
//! reads the clock (`now`), and starts background work or a timer whose
//! result comes back as a closure through the `Inbox` (`spawn_bg`, `after`).
//!
//! `M` is the model the closures run on (`AppModel`). It is a parameter
//! because `AppModel` still lives in `log_gpui` (its fields name types that
//! have not moved to this crate yet); `log_gpui` aliases `Cx<AppModel>`.
//! When the model moves here, this crate aliases it the same way.

use super::clock::Clock;
use super::scroll::Align;
use super::text_field::{FieldId, GroupField};
use super::{focus, histogram, query, settings, sources, view, workspace};
use crate::text::Text;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Work the model must run on its own thread: a background result, a timer.
pub type Apply<M> = Box<dyn FnOnce(&mut M, &mut Cx<M>) + Send>;

// ---------------------------------------------------------------- Effect

/// A virtualized list the shell scrolls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ListId {
    ParsedRows,
    RawRows,
    FocusPane,
    TabStrip,
    Sidebar,
    Group(GroupList),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GroupList {
    Workspace(workspace::List),
    View(view::List),
    Query(query::List),
    Histogram(histogram::List),
    Focus(focus::List),
    Sources(sources::List),
    Settings(settings::List),
}

/// What a file chooser may pick (`prompt_for_paths`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PickRequest {
    pub files: bool,
    pub directories: bool,
    pub multiple: bool,
    /// Echoed back with the answer so a command knows what it asked for.
    pub tag: Text,
}

/// Fields of the shell's own events a group needs (closed per group).
#[derive(Debug, Clone, PartialEq)]
pub enum GroupEffect {
    Workspace(workspace::Effect),
    View(view::Effect),
    Query(query::Effect),
    Histogram(histogram::Effect),
    Focus(focus::Effect),
    Sources(sources::Effect),
    Settings(settings::Effect),
}

/// Events out: the closed set of things only a shell can do. A group adds
/// variants to its own `Effect` enum (`GroupEffect`), not to this one.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    Focus(FieldId),
    SetText { field: FieldId, text: Text },
    ScrollRows { list: ListId, row: usize, align: Align },
    Clipboard(String),
    PickPaths(PickRequest),
    Reveal(PathBuf),
    OpenFocusWindow,
    CloseFocusWindow,
    Notice(Text),
    Group(GroupEffect),
}

impl Effect {
    /// The field a `Focus` or `SetText` is about.
    pub fn field(&self) -> Option<FieldId> {
        match self {
            Effect::Focus(f) | Effect::SetText { field: f, .. } => Some(*f),
            _ => None,
        }
    }
}

impl From<GroupField> for FieldId {
    fn from(f: GroupField) -> Self {
        FieldId::Group(f)
    }
}

// ----------------------------------------------------------------- Inbox

/// Closures coming back to the model thread. The shell drains it: the GPUI
/// glue is a `cx.spawn` loop, the Native Shell glue is a channel plus a
/// signal writer, tests call `TestApp::settle`.
pub struct Inbox<M> {
    queue: Arc<Mutex<VecDeque<Apply<M>>>>,
    waker: Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>,
}

impl<M> Default for Inbox<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M> Inbox<M> {
    pub fn new() -> Self {
        Self { queue: Default::default(), waker: Default::default() }
    }

    pub fn sender(&self) -> InboxSender<M> {
        InboxSender { queue: self.queue.clone(), waker: self.waker.clone() }
    }

    /// Called (from any thread) whenever something is sent: the shell uses it
    /// to wake its loop.
    pub fn set_waker(&self, waker: impl Fn() + Send + Sync + 'static) {
        *self.waker.lock().unwrap() = Some(Arc::new(waker));
    }

    /// Everything waiting, oldest first.
    pub fn drain(&self) -> Vec<Apply<M>> {
        self.queue.lock().unwrap().drain(..).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.lock().unwrap().is_empty()
    }
}

pub struct InboxSender<M> {
    queue: Arc<Mutex<VecDeque<Apply<M>>>>,
    waker: Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>,
}

impl<M> Clone for InboxSender<M> {
    fn clone(&self) -> Self {
        Self { queue: self.queue.clone(), waker: self.waker.clone() }
    }
}

impl<M> InboxSender<M> {
    pub fn send(&self, apply: Apply<M>) {
        self.queue.lock().unwrap().push_back(apply);
        let waker = self.waker.lock().unwrap().clone();
        if let Some(wake) = waker {
            wake();
        }
    }
}

// ------------------------------------------------------- tasks and timers

/// Set by whoever started a task to say its result is no longer wanted.
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// A started task or timer. Dropping it cancels, as dropping a GPUI `Task`
/// does; `detach` lets it run to its end.
#[must_use = "dropping a TaskHandle cancels the task; call detach() to let it run"]
pub struct TaskHandle {
    cancel: Cancel,
    detached: bool,
}

impl TaskHandle {
    fn new(cancel: Cancel) -> Self {
        Self { cancel, detached: false }
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    pub fn detach(mut self) {
        self.detached = true;
    }
}

impl Drop for TaskHandle {
    fn drop(&mut self) {
        if !self.detached {
            self.cancel.cancel();
        }
    }
}

/// Runs background work. Production: a thread each (or a pool); tests: on the
/// calling thread, so the order is fixed.
pub trait Spawner: Send + Sync {
    fn spawn(&self, job: Box<dyn FnOnce() + Send>);
}

#[derive(Debug, Default, Clone, Copy)]
pub struct ThreadSpawner;

impl Spawner for ThreadSpawner {
    fn spawn(&self, job: Box<dyn FnOnce() + Send>) {
        std::thread::spawn(job);
    }
}

/// Runs the job at once, on the caller's thread.
#[derive(Debug, Default, Clone, Copy)]
pub struct InlineSpawner;

impl Spawner for InlineSpawner {
    fn spawn(&self, job: Box<dyn FnOnce() + Send>) {
        job();
    }
}

struct Timer<M> {
    due: Instant,
    cancel: Cancel,
    apply: Apply<M>,
}

/// Pending `Cx::after` timers. The shell asks `next_due` when to wake and
/// calls `take_due` then; `TestApp::advance` does the same with a fake clock.
pub struct Timers<M>(Arc<Mutex<Vec<Timer<M>>>>);

impl<M> Clone for Timers<M> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<M> Default for Timers<M> {
    fn default() -> Self {
        Self(Default::default())
    }
}

impl<M> Timers<M> {
    /// When the earliest live timer is due.
    pub fn next_due(&self) -> Option<Instant> {
        let mut timers = self.0.lock().unwrap();
        timers.retain(|t| !t.cancel.is_cancelled());
        timers.iter().map(|t| t.due).min()
    }

    /// The timers due at `now`, in the order they were due (ties: the order
    /// they were set); cancelled ones are dropped.
    pub fn take_due(&self, now: Instant) -> Vec<Apply<M>> {
        let mut timers = self.0.lock().unwrap();
        timers.retain(|t| !t.cancel.is_cancelled());
        let mut due = Vec::new();
        let mut i = 0;
        while i < timers.len() {
            if timers[i].due <= now {
                due.push(timers.remove(i));
            } else {
                i += 1;
            }
        }
        due.sort_by_key(|t| t.due);
        due.into_iter().map(|t| t.apply).collect()
    }

    pub fn len(&self) -> usize {
        self.0.lock().unwrap().iter().filter(|t| !t.cancel.is_cancelled()).count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

// -------------------------------------------------------------------- Cx

/// What a shell lends the model: clock, spawner, inbox, timers.
pub struct Runtime<M> {
    pub clock: Arc<dyn Clock>,
    pub spawner: Arc<dyn Spawner>,
    pub inbox: InboxSender<M>,
    pub timers: Timers<M>,
}

impl<M> Clone for Runtime<M> {
    fn clone(&self) -> Self {
        Self {
            clock: self.clock.clone(),
            spawner: self.spawner.clone(),
            inbox: self.inbox.clone(),
            timers: self.timers.clone(),
        }
    }
}

pub struct Cx<M> {
    dirty: bool,
    effects: Vec<Effect>,
    rt: Runtime<M>,
}

impl<M: 'static> Cx<M> {
    pub fn new(rt: Runtime<M>) -> Self {
        Self { dirty: false, effects: Vec::new(), rt }
    }

    /// The view must draw again (`cx.notify()`, also `window.refresh()`).
    pub fn notify(&mut self) {
        self.dirty = true;
    }

    /// Ask the shell to do something only it can.
    pub fn emit(&mut self, effect: Effect) {
        self.effects.push(effect);
    }

    pub fn now(&self) -> Instant {
        self.rt.clock.now()
    }

    pub fn runtime(&self) -> &Runtime<M> {
        &self.rt
    }

    /// Background work, then `then` on the model thread with its result.
    /// `work` gets the `Cancel` to poll; once the handle is cancelled or
    /// dropped neither the rest of `work`'s result nor `then` is delivered.
    /// = `cx.spawn` + `background_executor()`.
    pub fn spawn_bg<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(&Cancel) -> T + Send + 'static,
        then: impl FnOnce(&mut M, &mut Cx<M>, T) + Send + 'static,
    ) -> TaskHandle {
        let cancel = Cancel::default();
        let handle = TaskHandle::new(cancel.clone());
        let inbox = self.rt.inbox.clone();
        self.rt.spawner.spawn(Box::new(move || {
            if cancel.is_cancelled() {
                return;
            }
            let value = work(&cancel);
            if cancel.is_cancelled() {
                return;
            }
            inbox.send(Box::new(move |m, cx| {
                if !cancel.is_cancelled() {
                    then(m, cx, value);
                }
            }));
        }));
        handle
    }

    /// `then` on the model thread after `d`: a debounce or a flash.
    /// = `background_executor().timer(d).await; this.update(..)`.
    pub fn after(
        &mut self,
        d: Duration,
        then: impl FnOnce(&mut M, &mut Cx<M>) + Send + 'static,
    ) -> TaskHandle {
        let cancel = Cancel::default();
        let handle = TaskHandle::new(cancel.clone());
        let due = self.rt.clock.now() + d;
        let guard = cancel.clone();
        let apply: Apply<M> = Box::new(move |m, cx| {
            if !guard.is_cancelled() {
                then(m, cx);
            }
        });
        self.rt.timers.0.lock().unwrap().push(Timer { due, cancel, apply });
        handle
    }

    /// The shell, after a command: `true` if the view must draw again.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// The shell, after a command: what it must do.
    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    pub fn effects(&self) -> &[Effect] {
        &self.effects
    }
}

#[cfg(test)]
mod tests {
    use super::super::clock::FakeClock;
    use super::*;

    #[derive(Default)]
    struct Model {
        log: Vec<String>,
    }

    struct Env {
        clock: Arc<FakeClock>,
        inbox: Inbox<Model>,
        cx: Cx<Model>,
    }

    fn env() -> Env {
        let clock = Arc::new(FakeClock::new());
        let inbox = Inbox::new();
        let rt = Runtime {
            clock: clock.clone(),
            spawner: Arc::new(InlineSpawner),
            inbox: inbox.sender(),
            timers: Timers::default(),
        };
        Env { clock, inbox, cx: Cx::new(rt) }
    }

    fn run_inbox(e: &mut Env, m: &mut Model) {
        for apply in e.inbox.drain() {
            apply(m, &mut e.cx);
        }
    }

    #[test]
    fn notify_and_emit_are_taken_once() {
        let mut e = env();
        e.cx.notify();
        e.cx.emit(Effect::Clipboard("x".into()));
        assert!(e.cx.take_dirty());
        assert!(!e.cx.take_dirty());
        assert_eq!(e.cx.take_effects(), vec![Effect::Clipboard("x".into())]);
        assert!(e.cx.take_effects().is_empty());
    }

    #[test]
    fn spawn_bg_delivers_through_the_inbox() {
        let mut e = env();
        let mut m = Model::default();
        e.cx.spawn_bg(|_| 21 * 2, |m: &mut Model, _, v| m.log.push(format!("got {v}"))).detach();
        assert!(m.log.is_empty(), "nothing applied until the inbox is drained");
        run_inbox(&mut e, &mut m);
        assert_eq!(m.log, ["got 42"]);
    }

    #[test]
    fn a_dropped_handle_cancels_the_result() {
        let mut e = env();
        let mut m = Model::default();
        let handle = e.cx.spawn_bg(|_| 1, |m: &mut Model, _, _| m.log.push("late".into()));
        drop(handle);
        run_inbox(&mut e, &mut m);
        assert!(m.log.is_empty());
    }

    #[test]
    fn after_fires_when_the_clock_reaches_it() {
        let mut e = env();
        let mut m = Model::default();
        e.cx.after(Duration::from_millis(500), |m: &mut Model, _| m.log.push("saved".into())).detach();
        let timers = e.cx.runtime().timers.clone();
        assert_eq!(timers.len(), 1);
        for a in timers.take_due(e.clock.now()) {
            a(&mut m, &mut e.cx);
        }
        assert!(m.log.is_empty());
        e.clock.advance(Duration::from_millis(500));
        for a in timers.take_due(e.clock.now()) {
            a(&mut m, &mut e.cx);
        }
        assert_eq!(m.log, ["saved"]);
        assert!(timers.is_empty());
    }

    #[test]
    fn a_cancelled_debounce_never_fires() {
        let mut e = env();
        let mut m = Model::default();
        let first = e.cx.after(Duration::from_millis(100), |m: &mut Model, _| m.log.push("first".into()));
        first.cancel();
        e.cx.after(Duration::from_millis(100), |m: &mut Model, _| m.log.push("second".into())).detach();
        e.clock.advance(Duration::from_millis(100));
        let timers = e.cx.runtime().timers.clone();
        for a in timers.take_due(e.clock.now()) {
            a(&mut m, &mut e.cx);
        }
        assert_eq!(m.log, ["second"]);
    }

    #[test]
    fn the_waker_runs_on_send() {
        let inbox: Inbox<Model> = Inbox::new();
        let woken = Arc::new(AtomicBool::new(false));
        let w = woken.clone();
        inbox.set_waker(move || w.store(true, Ordering::Relaxed));
        inbox.sender().send(Box::new(|_, _| {}));
        assert!(woken.load(Ordering::Relaxed));
        assert!(!inbox.is_empty());
    }
}
