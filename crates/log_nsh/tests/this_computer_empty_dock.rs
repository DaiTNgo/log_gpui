//! The Devices dock with no saved Device (headless, `nsh-testing`): This
//! Computer's row is still there, above "No Devices yet", and a filter that
//! does not find it hides it. Its own test binary: the config folder is per process.

use log_nsh::picker::Platform;
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::time::Duration;

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
}

fn top(app: &Headless, id: &str) -> f32 {
    app.screen().layout(&format!("id:{id}")).unwrap().unwrap_or_else(|| panic!("{id} is not shown")).bounds.origin.y.0
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

#[test]
fn the_empty_dock_still_has_this_computer() {
    let root = std::env::temp_dir().join(format!("log_nsh_this_computer_empty_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    std::fs::create_dir_all(root.join("cfg")).unwrap();

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);
    app.press("id:dock-devices").unwrap();
    settle(&mut app, 200);

    let name = match Platform::current() {
        Platform::MacOs => "This Mac",
        Platform::Windows => "This PC",
        Platform::Linux => "This Computer",
    };
    assert!(shows(&app, "id:dev-this-computer") && has(&app, name) && has(&app, "No Devices yet"), "{:?}", texts(&app));
    assert!(top(&app, "dev-this-computer") < top(&app, "dev-add"), "the row is above \"No Devices yet\" and its buttons");
    // It is not a Device: nothing to Connect, no Settings.
    assert!(!shows(&app, "id:dev-settings"));

    app.type_text("id:dev-filter", "zzz").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:dev-this-computer"), "a filter that does not find it hides it: {:?}", texts(&app));
    let _ = std::fs::remove_dir_all(&root);
}
