//! The GPUI shell of the model: what turns a `Cx` command on `AppModel` into
//! GPUI. It runs the model's closures (background results, timers), marks the
//! view dirty and performs the `Effect`s the commands emitted (focus an
//! input, write its text, scroll a list, the clipboard, a file chooser, the
//! Focus Window, the Settings dialog ...).
//!
//! A command with a window applies its effects at once (`run_model_in`); one
//! without keeps them until the next frame (`render` calls
//! `apply_pending_effects`).

use super::AppView;
use gpui::{BackgroundExecutor, Context, ScrollStrategy, SharedString, Window};
use log_core::ui_model::settings::Effect as SettingsEffect;
use log_core::ui_model::sources::Effect as SourcesEffect;
use log_core::ui_model::focus::Effect as FocusEffect;
use log_core::ui_model::view::Effect as ViewEffect;
use log_core::ui_model::workspace::Effect as WorkspaceEffect;
use log_core::ui_model::{
    Align, AppModel, Clock, Effect, FieldId, GroupEffect, Inbox, ListId, Runtime,
};
use log_core::ui_model::cx::{Spawner, Timers};
use log_core::ui_model::app::Cx as ModelCx;
use std::sync::Arc;
use std::time::Instant;

/// The clock of GPUI's executor, so a test that advances GPUI's clock moves
/// the model's timers with it.
struct GpuiClock(BackgroundExecutor);

impl Clock for GpuiClock {
    fn now(&self) -> Instant {
        self.0.now()
    }
}

/// Runs the model's background work on GPUI's background executor.
struct GpuiSpawner(BackgroundExecutor);

impl Spawner for GpuiSpawner {
    fn spawn(&self, job: Box<dyn FnOnce() + Send>) {
        self.0.spawn(async move { job() }).detach();
    }
}

/// What the shell keeps to drive the model: its `Cx`, the inbox of closures
/// coming back, and the effects not yet performed.
pub struct ModelRt {
    pub cx: ModelCx,
    inbox: Inbox<AppModel>,
    effects: Vec<Effect>,
    /// The wake-up for the earliest timer waiting, so a later `pump` does not
    /// pile another on top of it.
    timer: Option<gpui::Task<()>>,
    timer_due: Option<Instant>,
}

impl ModelRt {
    pub fn new(executor: BackgroundExecutor) -> (Self, async_channel::Receiver<()>) {
        let inbox = Inbox::new();
        let (wake, woken) = async_channel::bounded::<()>(1);
        inbox.set_waker(move || {
            let _ = wake.try_send(());
        });
        let rt = Runtime {
            clock: Arc::new(GpuiClock(executor.clone())),
            spawner: Arc::new(GpuiSpawner(executor)),
            inbox: inbox.sender(),
            timers: Timers::default(),
        };
        (Self { cx: ModelCx::new(rt), inbox, effects: Vec::new(), timer: None, timer_due: None }, woken)
    }
}

impl AppView {
    /// Start the loop that applies what the model's background work sends
    /// back. Called once, when the view is made.
    pub(crate) fn start_model_pump(&mut self, woken: async_channel::Receiver<()>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            while woken.recv().await.is_ok() {
                if this.update(cx, |this, cx| this.pump(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Run a command on the model, then bring GPUI up to date. Effects that
    /// need a window wait for the next frame.
    pub fn run_model<R>(&mut self, cx: &mut Context<Self>, command: impl FnOnce(&mut AppModel, &mut ModelCx) -> R) -> R {
        let out = command(&mut self.model, &mut self.mrt.cx);
        self.pump(cx);
        out
    }

    /// `run_model` for a caller that has the window: the effects are
    /// performed now.
    pub fn run_model_in<R>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        command: impl FnOnce(&mut AppModel, &mut ModelCx) -> R,
    ) -> R {
        self.model.focus.window_open = self.focus_window.is_some();
        let out = command(&mut self.model, &mut self.mrt.cx);
        self.pump(cx);
        self.apply_pending_effects(window, cx);
        out
    }

    /// Run what came back from the model's background work and the timers
    /// that are due; collect what the commands asked of the shell.
    pub fn pump(&mut self, cx: &mut Context<Self>) {
        let mut dirty = false;
        loop {
            let mut batch = self.mrt.inbox.drain();
            batch.extend(self.mrt.cx.runtime().timers.take_due(self.mrt.cx.now()));
            for apply in batch {
                apply(&mut self.model, &mut self.mrt.cx);
            }
            let effects = self.mrt.cx.take_effects();
            dirty |= self.mrt.cx.take_dirty() || !effects.is_empty();
            let mut synced = false;
            for effect in effects {
                match effect {
                    // A tab restored: its live sources are read here, then the
                    // restore goes on where it stopped.
                    Effect::Group(GroupEffect::Sources(SourcesEffect::SyncLive)) => {
                        self.sync_live_sources(cx);
                        self.model.restore_session_finish(&mut self.mrt.cx);
                        synced = true;
                    }
                    other => self.mrt.effects.push(other),
                }
            }
            if !synced && self.mrt.inbox.is_empty() && self.mrt.cx.runtime().timers.next_due().is_none_or(|d| d > self.mrt.cx.now()) {
                break;
            }
        }
        if dirty || self.mrt.cx.take_dirty() {
            cx.notify();
        }
        self.wake_for_timers(cx);
    }

    /// Wake `pump` when the earliest timer of the model is due.
    fn wake_for_timers(&mut self, cx: &mut Context<Self>) {
        let rt = &mut self.mrt;
        let Some(due) = rt.cx.runtime().timers.next_due() else {
            rt.timer = None;
            rt.timer_due = None;
            return;
        };
        if rt.timer.is_some() && rt.timer_due.is_some_and(|d| d <= due) {
            return;
        }
        let wait = due.saturating_duration_since(rt.cx.now());
        rt.timer_due = Some(due);
        rt.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |this, cx| {
                this.mrt.timer = None;
                this.mrt.timer_due = None;
                this.pump(cx);
            })
            .ok();
        }));
    }

    /// Perform what the commands on the model asked for since the last frame.
    pub fn apply_pending_effects(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for effect in std::mem::take(&mut self.mrt.effects) {
            self.apply_effect(effect, window, cx);
        }
    }

    fn apply_effect(&mut self, effect: Effect, window: &mut Window, cx: &mut Context<Self>) {
        match effect {
            Effect::Focus(field) => {
                if let Some(input) = self.input_of(field) {
                    input.update(cx, |state, cx| state.focus(window, cx));
                }
            }
            Effect::SetText { field, text } => {
                if let Some(input) = self.input_of(field) {
                    input.update(cx, |state, cx| state.set_value(SharedString::from(text.to_string()), window, cx));
                }
            }
            Effect::ScrollRows { list, row, align } => {
                let strategy = match align {
                    Align::Top => ScrollStrategy::Top,
                    Align::Center => ScrollStrategy::Center,
                    Align::Nearest | Align::Bottom => ScrollStrategy::Nearest,
                };
                match list {
                    ListId::ParsedRows => self.scroll_handle.scroll_to_item(row, strategy),
                    ListId::RawRows => self.raw_gpui.scroll.scroll_to_item(row, strategy),
                    ListId::FocusPane => self.focus_scroll.scroll_to_item(row, strategy),
                    ListId::TabStrip | ListId::Sidebar | ListId::Group(_) => {}
                }
            }
            Effect::Clipboard(text) => cx.write_to_clipboard(gpui::ClipboardItem::new_string(text)),
            Effect::PickPaths(_) => {}
            Effect::Reveal(path) => self.reveal_in_file_manager(&path.to_string_lossy()),
            Effect::OpenFocusWindow => self.move_focus_to_window(window, cx),
            Effect::CloseFocusWindow => self.close_focus_window(cx),
            Effect::Notice(text) => {
                self.model.workspace.notice = Some(text.to_string());
                cx.notify();
            }
            Effect::Group(group) => self.apply_group_effect(group, window, cx),
        }
    }

    fn apply_group_effect(&mut self, effect: GroupEffect, window: &mut Window, cx: &mut Context<Self>) {
        match effect {
            GroupEffect::Settings(SettingsEffect::Run(command)) => self.execute_command(command, window, cx),
            GroupEffect::Settings(SettingsEffect::CloseDialog(dialog)) => self.close_dialog(dialog, cx),
            GroupEffect::Settings(SettingsEffect::OpenSettings) => {
                crate::ui::settings::open_settings_dialog(cx.entity(), window, cx);
            }
            GroupEffect::Settings(SettingsEffect::ColorSelection) => self.open_bar_for_selection(window, cx),
            GroupEffect::Sources(SourcesEffect::ScrollToNewest) => self.scroll_handle.scroll_to_bottom(),
            GroupEffect::Sources(SourcesEffect::ClearFiles(ids)) => self.clear_files_now(&ids, cx),
            GroupEffect::Sources(SourcesEffect::PauseChanged) => {
                self.index_more_soon(cx);
                self.sync_glob_watchers(cx);
            }
            GroupEffect::Sources(SourcesEffect::OpenServersDialog) => self.open_servers_dialog(cx),
            GroupEffect::View(ViewEffect::CollapseRawSelections) => self.clear_raw_selections(cx),
            GroupEffect::Workspace(WorkspaceEffect::ReleaseFreedMemory) => super::live::release_freed_memory(),
            GroupEffect::Focus(FocusEffect::RevealRawLine { section, line }) => self.reveal_raw_line(section, line, cx),
            GroupEffect::Focus(FocusEffect::FlashRawLine { file_id, line }) => self.flash_raw_line(&file_id, line, cx),
            GroupEffect::Focus(FocusEffect::SaveLines { file_name, text, count }) => {
                self.save_lines_to_picked_file(file_name, text, count, cx)
            }
            _ => {}
        }
    }

    /// The GPUI input a field of the model is shown in.
    fn input_of(&self, field: FieldId) -> Option<gpui::Entity<gpui_component::input::InputState>> {
        Some(match field {
            FieldId::Search => self.search_input.clone(),
            FieldId::FocusFind => self.focus_find_input.clone(),
            FieldId::SettingsSearch => self.settings_search.clone(),
            FieldId::ColumnsQuery => self.columns_query.clone(),
            FieldId::RuleSearch => self.rule_search.clone(),
            FieldId::GoTo => self.filter_ui.go_to_input.as_ref()?.0.clone(),
            FieldId::FilterValueSearch => self.filter_ui.search_input.clone(),
            FieldId::TimeFrom => self.filter_ui.from_input.clone(),
            FieldId::TimeTo => self.filter_ui.to_input.clone(),
            FieldId::Rename => self.rename_gui.as_ref()?.input.clone(),
            FieldId::CommandPalette | FieldId::Group(_) => return None,
        })
    }
}

impl AppView {
    /// Write `text` (the lines of the Focus Pane) to a `.log` file the user
    /// picks, then say how it went.
    fn save_lines_to_picked_file(&mut self, file_name: String, text: String, count: usize, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let Some(handle) = rfd::AsyncFileDialog::new().set_file_name(&file_name).save_file().await else { return };
            let result = std::fs::write(handle.path(), text);
            this.update(cx, |this, cx| {
                let saved = result.map(|()| handle.path()).map_err(|e| e.to_string());
                this.model.workspace.notice = Some(log_core::ui_model::focus::pane::saved_notice(count, saved));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
