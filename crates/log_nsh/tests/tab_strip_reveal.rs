//! The tab strip keeps the shown tab in sight (headless, `nsh-testing`): a
//! tab opened or shown from the sidebar scrolls the strip to it, while a
//! scroll the user made by hand stays until the shown tab changes. Its own
//! test binary: no file comes from the command line.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size, point};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::time::Duration;

/// A node's horizontal extent: (x, right edge).
fn span(app: &Headless, id: &str) -> (f32, f32) {
    let b = app.screen().layout(&format!("id:{id}")).unwrap().unwrap_or_else(|| panic!("no {id}")).bounds;
    (b.origin.x.0, b.origin.x.0 + b.size.width.0)
}

/// Whether tab `id` lies whole inside the strip.
fn in_strip(app: &Headless, id: &str) -> bool {
    let (left, right) = span(app, "tabbar-scroll");
    let (x, end) = span(app, id);
    x >= left - 0.5 && end <= right + 0.5
}

fn open(app: &mut Headless, path: &std::path::Path) {
    app.press("id:open-files").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    app.type_text("id:pk-input", &path.display().to_string()).unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    app.submit("id:pk-input").unwrap();
    app.wait(Duration::from_millis(1000)).unwrap();
}

#[test]
fn the_shown_tab_scrolls_into_the_strip_and_a_hand_scroll_stays_until_it_changes() {
    let root = std::env::temp_dir().join(format!("log_nsh_strip_reveal_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let files: Vec<_> = (1..=10)
        .map(|n| {
            let p = root.join(format!("service-{n:02}.log"));
            std::fs::write(&p, format!("2026-12-08 10:00:01.000 INFO service {n} ready\n")).unwrap();
            p
        })
        .collect();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1000.0), height: Points(700.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    app.wait(Duration::from_millis(800)).unwrap();

    // Ten Log Spaces: the strip overflows, and the last one opened shows.
    for p in &files {
        open(&mut app, p);
    }
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(in_strip(&app, "tab-10"), "the shown tab is not in the strip: strip {:?} tab {:?} texts {:?}", span(&app, "tabbar-scroll"), span(&app, "tab-10"), app.screen().texts());

    // A hand scroll back to the start hides the last tab, and it stays hidden.
    app.wheel("id:tabbar-scroll", point(Points(-5000.0), Points(0.0))).unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(!in_strip(&app, "tab-10"), "the hand scroll did not move the strip");
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(!in_strip(&app, "tab-10"), "the strip moved again without a change of the shown tab");

    // Shown from the sidebar: the strip scrolls back to it.
    app.press("id:space-10").unwrap();
    app.wait(Duration::from_millis(400)).unwrap();
    assert!(in_strip(&app, "tab-10"), "the tab shown from the sidebar is not in the strip");

    let _ = std::fs::remove_dir_all(&root);
}
