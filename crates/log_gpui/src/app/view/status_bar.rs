//! UI: status bar built from the gpui-kit `StatusBar`.

use super::AppView;
use crate::app::format_count;
use crate::keymap::Command;
use crate::live::StatusTone;
use gpui::prelude::FluentBuilder as _;
use gpui::{Context, IntoElement, Styled as _};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::popover::Popover;
use gpui_component::status_bar::StatusBar;
use gpui_component::{ActiveTheme as _, IconName, Selectable as _, Sizable as _};

impl AppView {

    /// The plain labels on the left of the status bar, in order: the
    /// current line (named by its file in a Log Space of several files) when
    /// there is one, the line count, and how many lines the open Focus Tab
    /// lists while the Focus Pane shows them.
    pub fn status_bar_labels(&self) -> Vec<String> {
        let mut labels = Vec::new();
        if let Some(line) = self.current_line() {
            let number = format!("Ln {}", format_count(line.line));
            let file = self
                .active_space()
                .filter(|s| s.files.len() > 1)
                .and_then(|s| s.files.iter().find(|f| *f.file_id == *line.file_id))
                .map(|f| f.display_name.clone());
            labels.push(match file {
                Some(name) => format!("{name} · {number}"),
                None => number,
            });
        }
        labels.push(format!("{} lines", format_count(self.model.workspace.view.len())));
        // A Static file deleted from disk: its lines stay until it is back.
        if let Some(space) = self.active_space() {
            for file in space.files.iter().filter(|f| self.model.sources.live.static_gone.contains(&f.file_id)) {
                labels.push(if space.files.len() > 1 { format!("{} deleted", file.display_name) } else { "File deleted".to_string() });
            }
        }
        if self.focus_pane_shows_lines() {
            let n = self.model.focus.focus_rows.len();
            labels.push(format!("{} {} in Focus", format_count(n), if n == 1 { "line" } else { "lines" }));
        }
        if self.model.workspace.dropped_archives_reading > 0 {
            labels.push("Reading archive…".to_string());
        }
        labels
    }

    /// `text`, with the first Shortcut of `command` when it has one.
    fn with_shortcut(&self, text: &str, command: Command) -> String {
        match self.model.settings.keymap.shortcuts(command).first() {
            Some(shortcut) => format!("{text} ({})", crate::app::shortcuts::shortcut_label(shortcut)),
            None => text.to_string(),
        }
    }

    /// Status bar: line number, event counts, filter ratio, focus tag, and the
    /// live state (Follow, Pause and the connection) of the open Log Space.
    pub(super) fn render_status_bar(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let mut bar = StatusBar::new();
        for label in self.status_bar_labels() {
            bar = bar.left(label);
        }

        if !self.active_space_is_live() {
            return bar.into_any_element();
        }

        if let Some((label, list)) = self.live_status_label() {
            let worst = self.worst_live_status().map(|(status, ..)| status.tone());
            let theme = cx.theme();
            let (icon, color) = match worst {
                Some(StatusTone::Good) => (IconName::CircleCheck, theme.success),
                Some(StatusTone::Warning) => (IconName::RefreshCw, theme.warning),
                Some(StatusTone::Bad) => (IconName::CircleX, theme.danger),
                Some(StatusTone::Busy) | None => (IconName::LoaderCircle, theme.muted_foreground),
            };
            let trigger = Button::new("status-live").ghost().xsmall().icon(icon).label(label).text_color(color);
            bar = match self.connection_snapshot() {
                // Connection Details opens from here (L7).
                Some(snapshot) => {
                    let view = cx.entity();
                    bar.right(Popover::new("connection-details").trigger(trigger).content(
                        move |_, _, cx| {
                            super::connection_view::connection_details(&snapshot, &view, cx)
                        },
                    ))
                }
                None => bar.right(trigger.tooltip(list)),
            };
        }
        let pending = self.glob_pending_notes();
        if !pending.is_empty() {
            bar = bar.right(
                Button::new("status-glob-pending")
                    .ghost()
                    .xsmall()
                    .label(pending[0].clone())
                    .tooltip(pending.join("\n")),
            );
        }
        if let Some((file_id, text)) = self.copy_read_progress() {
            bar = bar
                .right(Button::new("status-read-progress").ghost().xsmall().label(text))
                .right(
                    Button::new("status-read-cancel")
                        .ghost()
                        .xsmall()
                        .label("Cancel")
                        .on_click(cx.listener(move |this, _, _window, cx| {
                            this.cancel_copy_read(&file_id);
                            cx.notify();
                        })),
                );
        } else if let Some(text) = self.read_progress_text() {
            bar = bar.right(Button::new("status-read-progress").ghost().xsmall().label(text));
        }
        if let Some((label, action)) = self.connect_button() {
            bar = bar.right(
                Button::new("status-connect")
                    .ghost()
                    .xsmall()
                    .label(label)
                    .on_click(cx.listener(move |this, _, _window, cx| {
                        this.press_connect(action.clone(), cx)
                    })),
            );
        }
        if !self.model.sources.live.follow && self.model.sources.live.unseen > 0 {
            bar = bar.right(
                Button::new("status-unseen")
                    .ghost()
                    .xsmall()
                    .label(format!("+{} new", self.model.sources.live.unseen))
                    .on_click(cx.listener(|this, _, _window, cx| this.set_follow(true, cx))),
            );
        }
        bar = self.single_file_live_buttons(bar, cx);
        let (follow, pause) = self.live_control_labels();
        let paused = self.active_space_paused();
        let pause_tip = self.with_shortcut(
            if paused { "Take in the lines written while paused" } else { "Stop taking in new lines" },
            Command::TogglePause,
        );
        let follow_tip = self.with_shortcut(
            if self.model.sources.live.follow { "Keeping the newest line in sight" } else { "Scroll to each new line as it arrives" },
            Command::ToggleFollow,
        );
        let warning = cx.theme().warning;
        bar.right(
            Button::new("status-pause")
                .ghost()
                .xsmall()
                .selected(paused)
                .icon(if paused { IconName::Play } else { IconName::Pause })
                .label(pause)
                .when(paused, |b| b.text_color(warning))
                .tooltip(pause_tip)
                .on_click(cx.listener(|this, _, _window, cx| this.toggle_pause(cx))),
        )
        .right(
            Button::new("status-follow")
                .ghost()
                .xsmall()
                .selected(self.model.sources.live.follow)
                .icon(IconName::ArrowDown)
                .label(follow)
                .tooltip(follow_tip)
                .on_click(cx.listener(|this, _, _window, cx| this.toggle_follow(cx))),
        )
        .into_any_element()
    }
}
