//! The parts the Device Terminal ([`crate::terminal`]) and the Log Terminal's
//! panel ([`crate::live::terminal_ui`]) share (openspec `terminal-log-space`,
//! task 4.2a): the one-line field with its look, and the Stop button. Each
//! keeps its own state (what is typed, the history, the chips): the Device
//! Terminal runs lines on a Device, the Log Terminal sends them to a shell on
//! this computer.

use crate::kit::*;
use nsh_core::element::input;
use nsh_core::prelude::*;

/// The prompt row's height, in both terminals.
pub const PROMPT_H: f32 = 34.0;

/// The field a line is typed in: monospace, as wide as the row leaves, Enter
/// submits. The caller adds what is its own (its placeholder, handlers,
/// `element_ref`, test id).
pub(crate) fn line_field(value: Signal<String>) -> nsh_core::element::Input {
    input().flex_1().font_family(mono_family()).text_size(px(font::MD)).value(value).submit_behavior(nsh_core::SubmitBehavior::Submit)
}

/// Stop, while a command runs: no taller than the prompt row. Pressed, it
/// leaves the keyboard focus where it is (⌃C still stops from the field).
pub(crate) fn stop_button(id: &str, press: impl Fn() + 'static) -> View {
    view()
        .flex_none()
        .ml(px(sp::MD))
        .h(px(size::BTN_SM))
        .px(px(sp::MD))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .focusable(false)
        .label("Stop")
        .tooltip(crate::start::tip("Stop what runs · ⌃C"))
        .test_id(id)
        .on_press(press)
        .child(ui("Stop").text_size(px(font::CAP)).font_weight(font::weight::medium()).text_color(rgb(pal::FG2.get())))
}
