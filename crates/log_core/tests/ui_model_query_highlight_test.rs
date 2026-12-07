//! Highlight on the view-model (task 3.4). Replaces `highlight_scan_test`
//! (both tests): a rule that needs the text of the rows' values paints the
//! rows around the top row at once and the rest by a Scan.
#![cfg(feature = "testing")]

mod ui_model_query_common;

use log_core::highlight::{HighlightRule, paint_rows};
use log_core::palette::next_rule_color;
use log_core::ui_model::testing::TestApp;
use ui_model_query_common::Rig;

fn lines() -> Vec<String> {
    (0..30_000)
        .map(|i| {
            let what = if i % 7 == 0 { "request timeout" } else { "request done" };
            let level = if i % 10 == 0 { "ERROR" } else { "INFO" };
            format!("2026-09-05 10:00:{:02} [{level}] [API] {what} {i}", i % 60)
        })
        .collect()
}

fn rules() -> Vec<HighlightRule> {
    vec![
        HighlightRule::new(1, "message", &[], &["timeout".to_string()], next_rule_color(0)).unwrap(),
        HighlightRule::new(2, "level", &["error".to_string()], &[], next_rule_color(1)).unwrap(),
    ]
}

fn rig() -> TestApp<Rig> {
    let mut app = TestApp::<Rig>::open();
    let path = Rig::write_file(app.dir.path(), &lines());
    app.run(|m, cx| m.load(&path, true, cx));
    app
}

#[test]
fn a_rule_on_the_message_paints_the_top_rows_at_once_and_the_rest_by_a_scan() {
    let mut app = rig();
    app.model.rules = rules();
    app.model.rules_changed(&mut app.cx);
    assert!(app.model.q.paint_is_scanning());
    let paints = app.model.q.highlight_paints.clone();
    assert_eq!(paints.get(7).map(|p| p.rule), Some(0), "a row on screen is painted at once");
    assert!(paints.get(20_010).is_none(), "an ERROR row far down waits: the rule on the message comes first");
    assert!(paints.get(21_000).is_none(), "a timeout row far down waits for the Scan");

    app.settle();
    assert!(!app.model.q.paint_is_scanning());
    let expected = paint_rows(&rules(), &app.model.view.bind(&app.model.parsed));
    let have: Vec<Option<usize>> = app.model.q.highlight_paints.iter().map(|p| p.map(|p| p.rule)).collect();
    let want: Vec<Option<usize>> = expected.iter().map(|p| p.map(|p| p.rule)).collect();
    assert_eq!(have, want, "every row painted as reading every row would");
    assert_eq!(app.model.q.rule_counts[&1], 30_000_usize.div_ceil(7));
    assert_eq!(app.model.q.rule_counts[&2], 3000);
}

#[test]
fn a_rule_told_by_value_ids_before_it_paints_at_once() {
    let mut app = rig();
    app.model.rules = rules();
    app.model.rules_changed(&mut app.cx);
    app.settle();
    // The level rule first: its rows need no text.
    let rule = app.model.rules.remove(1);
    app.model.rules.insert(0, rule);
    app.model.rules_changed(&mut app.cx);
    assert_eq!(app.model.q.highlight_paints.get(20_010).map(|p| p.rule), Some(0));
    assert!(app.model.q.highlight_paints.get(21_007).is_none());
    app.settle();
    assert_eq!(app.model.q.highlight_paints.get(21_007).map(|p| p.rule), Some(1));
}
