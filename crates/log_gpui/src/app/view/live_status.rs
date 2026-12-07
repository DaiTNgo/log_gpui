//! UI: the live part of the status bar: connection state, read progress,
//! Follow and Pause.

use super::AppView;
use gpui::Context;
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::status_bar::StatusBar;
use gpui_component::Sizable as _;

impl AppView {
    /// The live state of the open Log Space as one label: the worst status of
    /// its files with how many have it, and the list of every file.
    pub(super) fn live_status_label(&self) -> Option<(String, String)> {
        if let Some(server) = self.server_waiting_for_agent() {
            let text = format!("Waiting for agent approval: {server}");
            return Some((text.clone(), text));
        }
        let (worst, count, total) = self.worst_live_status()?;
        let label =
            crate::live::connection_label(&worst, count, total, self.slowest_server_latency());
        let list = self
            .live_file_statuses()
            .into_iter()
            .map(|(name, status)| format!("{name}: {}", status.label()))
            .collect::<Vec<_>>()
            .join("\n");
        Some((label, list))
    }

    /// The Remote Copy of the open Log Space being read: its file and the
    /// progress text for the status bar.
    pub(super) fn copy_read_progress(&self) -> Option<(String, String)> {
        let space = self.active_space()?;
        space.files.iter().find_map(|f| {
            let read = self.model.sources.live.copy_reads.get(&f.file_id)?;
            let mut text = read.progress_text(&f.display_name);
            if read.numbers_unavailable {
                text.push_str(" — line numbers unavailable");
            }
            Some((f.file_id.clone(), text))
        })
    }

    /// "Reading app.log.2.gz 45% (17 / 38 MB)" for a long read of a file of
    /// the open Log Space.
    pub(super) fn read_progress_text(&self) -> Option<String> {
        let space = self.active_space()?;
        let progress = space.files.iter().find_map(|f| self.model.sources.live.progress.get(&f.file_id))?;
        let size = crate::live::buffer::size_text;
        Some(match progress.total.filter(|t| *t > 0) {
            Some(total) => format!(
                "Reading {} {}% ({} / {})",
                progress.what,
                (progress.done.min(total) * 100 / total),
                size(progress.done),
                size(total)
            ),
            None => format!("Reading {} ({})", progress.what, size(progress.done)),
        })
    }

    /// Clear of the only file of the open Log Space, which has no file row
    /// to hold it, and how many lines it holds.
    pub(super) fn single_file_live_buttons(&self, mut bar: StatusBar, cx: &mut Context<Self>) -> StatusBar {
        let Some(file) = self.active_space().and_then(|s| s.single_file()) else { return bar };
        let file_id = file.file_id.clone();
        let Some(info) = self.hold_info(&file_id) else { return bar };
        bar = bar.left(Button::new("status-file-name").ghost().xsmall().label(file.display_name.clone()).tooltip(info.tooltip()));
        let id = file_id;
        bar.right(
            Button::new("status-clear")
                .ghost()
                .xsmall()
                .label("Clear")
                .on_click(cx.listener(move |this, _, _window, cx| this.request_clear_file(&id, cx))),
        )
    }

    /// The words on the Follow and Pause controls: "Following" or "Follow",
    /// "Resume" while paused or "Pause".
    pub fn live_control_labels(&self) -> (String, String) {
        let follow = if self.model.sources.live.follow { "Following" } else { "Follow" };
        let pause = if self.active_space_paused() { "Resume" } else { "Pause" };
        (follow.into(), pause.into())
    }
}
