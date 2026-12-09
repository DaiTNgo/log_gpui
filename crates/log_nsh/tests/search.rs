//! Search in the view bar (headless, `nsh-testing`): `&&` / `||`, the Regex
//! switch, a wrong expression keeping the last Matches, ↑↓ / Enter moving
//! between the Matches, the ruler marking them, and the view painting them.
//! Its own test binary (the open path is one per process). Needs the
//! `[patch]` of `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::io::Write;
use std::time::Duration;

const LOG: &str = "2026-12-08 10:00:01.000 INFO api starting payment service\n\
2026-12-08 10:00:02.000 WARN api payment timeout on gateway\n\
2026-12-08 10:00:03.000 INFO api checkout ok\n\
2026-12-08 10:00:04.000 ERROR billing payment refused\n\
2026-12-08 10:00:05.000 INFO api timeout talking to cache\n\
2026-12-08 10:00:06.000 ERROR billing code 503 from upstream\n";

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn text_of(app: &Headless, _: &str) -> String {
    texts(app).join(" | ")
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn search(app: &mut Headless, q: &str) {
    app.clear("id:search").unwrap();
    app.type_text("id:search", q).unwrap();
    // The scan waits for a 100 ms pause, then runs off the UI thread.
    app.wait(Duration::from_millis(500)).unwrap();
}

fn ruler_marks(app: &Headless) -> usize {
    app.screen().count("id:ruler-match").unwrap()
}

#[test]
fn search_finds_paints_navigates_and_keeps_the_last_good_result() {
    let path = std::env::temp_dir().join(format!("log_nsh_search_{}.log", std::process::id()));
    std::fs::File::create(&path).unwrap().write_all(LOG.as_bytes()).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", std::env::temp_dir().join(format!("log_nsh_cfg_search_{}", std::process::id()))) };
    log_nsh::set_open_path(Some(path.clone()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(860.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    app.wait(Duration::from_millis(1500)).unwrap();
    assert!(has(&app, "6 lines"), "{:?}", texts(&app));

    // One Phrase: lines 1, 2, 4. Search hides no row.
    search(&mut app, "payment");
    assert!(has(&app, "3 matches"), "payment: {}", text_of(&app, "search-count"));
    assert!(has(&app, "6 lines"), "every line still shows: {:?}", texts(&app));
    // The matched word is painted in the view, on its Phrase's color.
    let hit = app.screen().span_style("id:hit-0-0").unwrap();
    assert!(hit.background.is_some(), "a Match has a background: {hit:?}");
    // The ruler marks the Matches.
    let marks = ruler_marks(&app);
    assert!(marks >= 2, "ruler marks: {marks}");

    // && narrows, || widens, parentheses group.
    search(&mut app, "payment && timeout");
    assert!(has(&app, "1 match"), "&&: {}", text_of(&app, ""));
    search(&mut app, "refused || timeout");
    assert!(has(&app, "3 matches"), "||: {}", text_of(&app, ""));
    search(&mut app, "(payment || checkout) && api");
    assert!(has(&app, "3 matches"), "( ): {}", text_of(&app, ""));
    // Two Phrases, two colors, in the view.
    search(&mut app, "payment || timeout");
    assert!(has(&app, "4 matches"), "two phrases: {}", text_of(&app, ""));
    let a = app.screen().span_style("id:hit-1-0").unwrap().background.map(|b| b.color);
    let b = app.screen().span_style("id:hit-1-1").unwrap().background.map(|b| b.color);
    assert!(a.is_some() && b.is_some() && a != b, "each Phrase its color: {a:?} {b:?}");

    // A wrong expression: the field says why, the last Matches stay.
    search(&mut app, "payment || timeout &&");
    assert!(has(&app, "4 matches"), "the last good result stays: {}", text_of(&app, ""));
    let wrong = app.screen().span_style("id:search-wrong").unwrap();
    assert!(wrong.decoration.underline, "a wavy underline under the wrong part");
    assert_eq!(app.screen().span_style("id:hit-1-0").unwrap().background.map(|b| b.color), a, "the view keeps painting the last good Search");

    // ↓ / Enter select the next Match and scroll to it; ↑ / ⇧Enter the previous one.
    search(&mut app, "timeout");
    assert!(has(&app, "2 matches"), "{}", text_of(&app, ""));
    app.press("id:search-next").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert!(has(&app, "1 of 2") && has(&app, "2 of 6"), "first match is line 2: {:?}", texts(&app));
    app.press("id:search-next").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert!(has(&app, "2 of 2") && has(&app, "5 of 6"), "second match is line 5: {:?}", texts(&app));
    app.press("id:search-next").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert!(has(&app, "1 of 2"), "wraps around: {:?}", texts(&app));
    app.press("id:search-prev").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert!(has(&app, "2 of 2"), "previous wraps back: {:?}", texts(&app));
    // The keys, from the field.
    app.type_text("id:search", "").unwrap();
    app.press_key("down").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert!(has(&app, "1 of 2"), "↓: {:?}", texts(&app));
    app.press_key("up").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert!(has(&app, "2 of 2"), "↑: {:?}", texts(&app));
    app.press_key("enter").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert!(has(&app, "1 of 2"), "Enter: {:?}", texts(&app));
    app.press_key("shift+enter").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert!(has(&app, "2 of 2"), "⇧Enter: {:?}", texts(&app));

    // Regex: the whole field is one regex, case-insensitive.
    app.press("id:regex").unwrap();
    search(&mut app, r"5\d\d|REFUSED");
    assert!(has(&app, "2 matches"), "regex: {:?}", texts(&app));
    // && is regex text there: no line has it.
    search(&mut app, "payment && timeout");
    assert!(has(&app, "No matches"), "&& in a regex: {:?}", texts(&app));
    // A regex that does not compile keeps the last Matches.
    // (line 5, still selected, is the second of them)
    search(&mut app, "timeout");
    assert!(has(&app, "2 of 2"), "{:?}", texts(&app));
    search(&mut app, "time(out");
    assert!(has(&app, "2 of 2"), "bad regex keeps the result: {:?}", texts(&app));
    app.screen().span_style("id:search-wrong").unwrap();

    let _ = std::fs::remove_file(&path);
}
