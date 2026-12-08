//! Recent Find expressions: the Focus Find field remembers what was found,
//! and ↑/↓ in an empty field step through it.
mod common;

use common::Harness;
use gpui::TestAppContext;

fn lines() -> Vec<String> {
    vec![
        "2026-10-19 10:00:01 INFO request ok".into(),
        "2026-10-19 10:00:02 INFO db timeout".into(),
        "2026-10-19 10:00:03 INFO cache miss".into(),
    ]
}

fn search(h: &mut Harness, text: &str) {
    h.view.update(&mut h.cx, |app, cx| app.trigger_search_query(text, cx));
    h.cx.run_until_parked();
}

fn find(h: &mut Harness, text: &str) {
    h.view.update(&mut h.cx, |app, cx| app.on_focus_find_changed(text, cx));
    h.cx.executor().advance_clock(std::time::Duration::from_millis(150));
    h.cx.run_until_parked();
}

fn history(h: &mut Harness) -> Vec<String> {
    h.view.read_with(&h.cx, |app, _| app.find_history())
}

fn query(h: &mut Harness) -> String {
    h.view.read_with(&h.cx, |app, _| app.model.focus.focus.find().query.clone())
}

fn step(h: &mut Harness, older: bool) -> bool {
    let taken = h.view.update(&mut h.cx, |app, cx| app.step_find_history(older, cx));
    h.cx.run_until_parked();
    taken
}

#[gpui::test]
fn a_pause_records_the_find_and_typing_on_replaces_it(cx: &mut TestAppContext) {
    let mut h = common::open_app_with_lines(cx, &lines());
    search(&mut h, "INFO");
    find(&mut h, "db");
    assert_eq!(history(&mut h), ["db"]);
    find(&mut h, "db timeout");
    assert_eq!(history(&mut h), ["db timeout"], "one typing leaves one entry");
    find(&mut h, "");
    find(&mut h, "cache");
    assert_eq!(history(&mut h), ["cache", "db timeout"]);
}

#[gpui::test]
fn up_in_an_empty_field_steps_back_and_down_returns(cx: &mut TestAppContext) {
    let mut h = common::open_app_with_lines(cx, &lines());
    search(&mut h, "INFO");
    find(&mut h, "db");
    find(&mut h, "");
    find(&mut h, "cache");
    find(&mut h, "");

    assert!(step(&mut h, true));
    assert_eq!(query(&mut h), "cache");
    assert!(step(&mut h, true));
    assert_eq!(query(&mut h), "db");
    assert!(step(&mut h, false));
    assert_eq!(query(&mut h), "cache");
    assert!(step(&mut h, false));
    assert_eq!(query(&mut h), "", "back at what was typed");
    assert_eq!(history(&mut h), ["cache", "db"], "stepping records nothing new");
}

#[gpui::test]
fn up_in_a_field_with_text_is_not_taken(cx: &mut TestAppContext) {
    let mut h = common::open_app_with_lines(cx, &lines());
    search(&mut h, "INFO");
    find(&mut h, "db");
    assert!(!step(&mut h, true));
    assert_eq!(query(&mut h), "db");
}

#[gpui::test]
fn forgetting_and_picking(cx: &mut TestAppContext) {
    let mut h = common::open_app_with_lines(cx, &lines());
    search(&mut h, "INFO");
    find(&mut h, "db");
    find(&mut h, "");
    find(&mut h, "cache");
    h.view.update(&mut h.cx, |app, cx| app.remove_find_history("cache", cx));
    assert_eq!(history(&mut h), ["db"]);
    h.view.update(&mut h.cx, |app, cx| app.pick_find_history("db", cx));
    h.cx.run_until_parked();
    assert_eq!(query(&mut h), "db");
    assert_eq!(h.view.read_with(&h.cx, |app, _| app.model.focus.focus.find().label()), "1/1");
}
