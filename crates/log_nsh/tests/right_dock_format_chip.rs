//! The right dock and the status bar's Log Format chip (headless, `nsh-testing`).

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

const LOG: &str = "2026-12-07 10:05:12.481  INFO 4121 --- [nio-8080-exec-3] c.s.api.CheckoutController : POST /checkout took 182ms\n\
2026-12-07 10:05:12.733  WARN 4121 --- [pool-2-thread-1] c.s.pay.GatewayClient : retry 1/3 for order 88231\n\
2026-12-07 10:05:13.002 ERROR 4121 --- [pool-2-thread-1] c.s.pay.GatewayClient : timeout after 5000ms\n";

fn dir() -> PathBuf {
    std::env::temp_dir().join(format!("log_nsh_dock_format_{}", std::process::id()))
}

fn app() -> Headless {
    let d = dir();
    std::fs::create_dir_all(d.join("logs")).unwrap();
    let log = d.join("logs/app.log");
    std::fs::write(&log, LOG).unwrap();
    // SAFETY: the tests of this binary run one at a time (ONE_AT_A_TIME) and all set the same values.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", d.join("config")) };
    log_nsh::set_open_path(Some(log));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    app.wait(Duration::from_millis(1500)).unwrap();
    app
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
}

#[test]
fn right_dock_closes_on_settings_and_returns_on_the_log_space() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = app();
    settle(&mut app, 300);
    assert!(shows(&app, "id:right-dock"), "dock shows on the Log Space");
    app.press("id:settings").unwrap();
    settle(&mut app, 300);
    assert!(!shows(&app, "id:right-dock"), "no right dock on Settings");
    assert!(!shows(&app, "id:right-dock-footer"), "no dock footer on Settings");
    app.press("id:close-tab-page-settings").unwrap();
    settle(&mut app, 300);
    assert!(shows(&app, "id:right-dock"), "dock is back on the Log Space");
}

#[test]
fn the_format_chip_opens_a_menu_with_the_settings_entry_last() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = app();
    app.press("id:log-format").unwrap();
    settle(&mut app, 200);
    let items: Vec<String> = app.menu().unwrap_or_default().into_iter().map(|e| e.label).filter(|l| !l.is_empty() && !l.starts_with('-')).collect();
    assert_eq!(items.first().map(String::as_str), Some("Auto-detect"), "{items:?}");
    assert_eq!(items.last().map(String::as_str), Some("Log Format settings…"), "{items:?}");
    assert!(!shows(&app, "id:tab-page-settings"), "the chip alone does not open Settings");
    app.choose_menu_item("Log Format settings…").unwrap();
    settle(&mut app, 300);
    assert!(shows(&app, "id:tab-page-format-Spring Boot"), "the editor of the format the Log Space reads with opens");
}
