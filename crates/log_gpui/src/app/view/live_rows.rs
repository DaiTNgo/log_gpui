//! UI: the live rows of the Raw View: file actions, Break strips and the
//! reading tail.

use super::AppView;
use crate::app::raw::RawSection;
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    Styled, div, px,
};
use gpui_component::{ActiveTheme as _, h_flex, v_flex};

impl AppView {
    /// What a Remote File holds and what the user can do about it: Clear.
    /// A file that holds no line says it waits for new ones.
    pub(super) fn live_actions_row(&self, section: &RawSection, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        use gpui_component::button::{Button, ButtonVariants as _};
        use gpui_component::Sizable as _;
        let info = self.hold_info(&section.file_id)?;
        let (warning, muted) = (cx.theme().warning, cx.theme().muted_foreground);
        let cleared = self
            .model.sources.live
            .cached
            .get(&section.file_id)
            .and_then(|c| c.clear_mark.as_ref())
            .filter(|_| section.lines.is_empty())
            .map(|mark| format!("{} cleared {}", section.display_name, mark.time));
        let id = |name: &str| SharedString::from(format!("raw-{name}-{}", section.file_id));
        let clear_file = section.file_id.clone();
        let row = h_flex()
            .px_2()
            .gap_2()
            .items_center()
            .text_size(px(10.0))
            .child(div().text_color(muted).child(info.tooltip()))
            .child(
                Button::new(id("clear"))
                    .ghost()
                    .xsmall()
                    .label("Clear")
                    .on_click(cx.listener(move |this, _, _, cx| this.request_clear_file(&clear_file, cx))),
            );
        let waiting = if info.command { "Waiting for output" } else { "Waiting for new lines" };
        Some(self.live_row_with_waiting(row, cleared, waiting, warning, muted))
    }

    /// The actions row, and under it the "cleared" line of a file that holds
    /// no line yet.
    pub(super) fn live_row_with_waiting(
        &self,
        row: gpui::Div,
        cleared: Option<String>,
        waiting: &'static str,
        warning: gpui::Hsla,
        muted: gpui::Hsla,
    ) -> gpui::AnyElement {
        let mut block = v_flex().w_full().child(row);
        if let Some(text) = cleared {
            block = block.child(
                h_flex()
                    .px_2()
                    .gap_2()
                    .text_size(px(10.0))
                    .text_color(warning)
                    .child("⏤")
                    .child(text)
                    .child(div().text_color(muted).child(waiting)),
            );
        }
        block.into_any_element()
    }

    /// The Breaks of a live file, listed above its text: the editor holds
    /// only the lines, so a Break cannot sit between two of them, and it is
    /// never part of what is copied.
    pub(super) fn break_strip(&self, section: &RawSection, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let live = self.live_actions_row(section, cx);
        if section.breaks.is_empty() && live.is_none() {
            return None;
        }
        let warning = cx.theme().warning;
        let border = cx.theme().border;
        let mut strip = v_flex().w_full().border_b_1().border_color(border).py_0p5().children(live);
        for (line, mark) in section.breaks.iter() {
            strip = strip.child(
                h_flex()
                    .px_2()
                    .gap_2()
                    .text_size(px(10.0))
                    .text_color(warning)
                    .child("⏤")
                    .child(mark.label.clone())
                    .child(format!("(above line {})", line + 1)),
            );
        }
        Some(strip.into_any_element())
    }

    /// A Live Log Space whose files are indexed: their last lines, newest at
    /// the bottom, with no line numbers until Indexing gets there (L3).
    pub(super) fn render_reading_tail(
        &self,
        files: &[(String, u8)],
        tail: Vec<crate::model::LogEntry>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let theme = cx.theme();
        let percent = files.iter().map(|(_, p)| *p).min().unwrap_or(0);
        let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
        let mut lines = v_flex().w_full().justify_end().font_family(theme.mono_font_family.clone()).text_xs();
        for entry in &tail {
            let text = match &entry.source {
                Some(source) => format!("{source}  {}", entry.raw_line),
                None => entry.raw_line.to_string(),
            };
            lines = lines.child(div().px_2().whitespace_nowrap().overflow_hidden().child(text));
        }
        v_flex()
            .flex_1()
            .h_full()
            .min_h(px(0.0))
            .child(
                div()
                    .id("reading-tail")
                    .debug_selector(|| "reading-tail".into())
                    .w_full()
                    .px_3()
                    .py_1()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .border_b_1()
                    .border_color(theme.border)
                    .child(format!(
                        "Reading {} ({percent}%): the last lines show; line numbers come once it is read.",
                        names.join(", ")
                    )),
            )
            .child(v_flex().flex_1().min_h(px(0.0)).overflow_hidden().justify_end().child(lines))
            .into_any_element()
    }
}
