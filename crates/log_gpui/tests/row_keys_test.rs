//! Moving between rows by keyboard, with or without a selected row.
mod common;

use common::Harness;
use gpui::{Focusable as _, TestAppContext};

fn press(h: &mut Harness, keys: &str) {
    h.view.update_in(&mut h.cx, |app, window, cx| {
        let handle = app.focus_handle(cx);
        window.focus(&handle, cx);
    });
    h.cx.simulate_keystrokes(keys);
    h.cx.run_until_parked();
}

fn selected(h: &Harness) -> Option<usize> {
    h.view.read_with(&h.cx, |app, _| app.model.view.selected_row_pos)
}

#[gpui::test]
fn arrow_keys_work_without_a_selected_row(cx: &mut TestAppContext) {
    let mut h = common::open_app_with_lines(cx, &common::sample_lines(50));
    assert_eq!(selected(&h), None);
    press(&mut h, "down");
    let first = selected(&h).expect("down selects a row");
    press(&mut h, "down");
    assert_eq!(selected(&h), Some(first + 1));
    press(&mut h, "up");
    assert_eq!(selected(&h), Some(first));
}

#[gpui::test]
fn home_and_end_go_to_the_first_and_last_row(cx: &mut TestAppContext) {
    let mut h = common::open_app_with_lines(cx, &common::sample_lines(50));
    press(&mut h, "end");
    assert_eq!(selected(&h), Some(49));
    press(&mut h, "home");
    assert_eq!(selected(&h), Some(0));
}

#[gpui::test]
fn end_turns_follow_back_on(cx: &mut TestAppContext) {
    let mut h = common::open_app_with_live_lines(cx, &common::sample_lines(50));
    h.view.update(&mut h.cx, |app, cx| app.set_follow(false, cx));
    press(&mut h, "end");
    assert!(h.view.read_with(&h.cx, |app, _| app.model.sources.live.follow));
}

#[gpui::test]
fn row_keys_do_nothing_while_typing_in_search(cx: &mut TestAppContext) {
    let mut h = common::open_app_with_lines(cx, &common::sample_lines(50));
    h.view.update_in(&mut h.cx, |app, window, cx| app.activate_search(window, cx));
    h.cx.simulate_keystrokes("end");
    h.cx.run_until_parked();
    assert_eq!(selected(&h), None);
}
