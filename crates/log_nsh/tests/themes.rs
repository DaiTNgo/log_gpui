//! Themes (headless, `nsh-testing`): Settings › Appearance, the theme list
//! with its preview and Esc, the choice kept across a restart, and a theme
//! file of the user's. The tests share this binary's config folder, so they
//! run one at a time. Needs the `[patch]` of `.cargo/config.toml`: run
//! `bench/make-qjs-patch.sh` first.

use log_core::zed_theme::{Catalog, LOG_NSH_LIGHT};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn dir() -> PathBuf {
    std::env::temp_dir().join(format!("log_nsh_themes_{}", std::process::id()))
}

fn app() -> Headless {
    let d = dir();
    std::fs::create_dir_all(d.join("logs")).unwrap();
    let log = d.join("logs/app.log");
    std::fs::write(&log, "2026-12-07 10:05:13.002 ERROR boom\n").unwrap();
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

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

/// The ground of the Settings page, as `0xRRGGBB`.
fn page_bg(app: &Headless) -> u32 {
    let s = app.screen().view_style("id:page").unwrap().expect("the Settings page shows");
    s.background_color.expect("a ground") >> 8
}

fn bg_of(name: &str) -> u32 {
    Catalog::load(None).find(name).unwrap().tokens.BG
}

fn open_appearance(app: &mut Headless) {
    app.press("id:settings").unwrap();
    settle(app, 300);
    app.press("id:set-page-look").unwrap();
    settle(app, 300);
}

#[test]
fn preview_esc_choose_and_keep_across_restart() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let _ = std::fs::remove_dir_all(dir().join("config"));
    let mut app = app();
    open_appearance(&mut app);
    assert!(texts(&app).iter().any(|t| t == "log_nsh Light"), "{:?}", texts(&app));
    assert_eq!(page_bg(&app), LOG_NSH_LIGHT.BG);

    // The list opens on log_nsh Light; moving down previews the next theme, Esc goes back.
    app.press("id:set-theme").unwrap();
    settle(&mut app, 300);
    assert!(app.screen().count("id:theme-picker").unwrap() == 1);
    // The list has room on screen: a row of it is seen whole.
    let picker = app.screen().layout("id:theme-picker").unwrap().unwrap();
    let row = app.screen().layout("id:theme-one-dark").unwrap().expect("One Dark is listed");
    assert!(!row.clipped && row.bounds.size.height.0 > 20.0, "the One Dark row shows: {row:?} in {picker:?}");
    app.press_key("down").unwrap();
    settle(&mut app, 300);
    assert_ne!(page_bg(&app), LOG_NSH_LIGHT.BG, "a preview shows");
    app.press_key("escape").unwrap();
    settle(&mut app, 300);
    assert_eq!(app.screen().count("id:theme-picker").unwrap(), 0);
    assert_eq!(page_bg(&app), LOG_NSH_LIGHT.BG, "Esc puts log_nsh Light back");

    // Filtering then Enter keeps One Dark. The list keeps its size as it
    // filters: the foot and the bottom edge stay put (ticket 21).
    app.press("id:set-theme").unwrap();
    settle(&mut app, 300);
    let before = app.screen().layout("id:theme-picker").unwrap().unwrap().bounds;
    app.type_text("id:theme-input", "one dark").unwrap();
    settle(&mut app, 200);
    let after = app.screen().layout("id:theme-picker").unwrap().unwrap().bounds;
    assert_eq!(before, after, "the theme list keeps one size while typing");
    app.type_text("id:theme-input", " nothing like this").unwrap();
    settle(&mut app, 200);
    assert_eq!(app.screen().count("id:theme-none").unwrap(), 1);
    assert_eq!(app.screen().layout("id:theme-picker").unwrap().unwrap().bounds, before, "and with no theme matching");
    app.clear("id:theme-input").unwrap();
    app.type_text("id:theme-input", "one dark").unwrap();
    settle(&mut app, 200);
    app.submit("id:theme-input").unwrap();
    settle(&mut app, 400);
    assert_eq!(page_bg(&app), bg_of("One Dark"));
    assert!(texts(&app).iter().any(|t| t == "One Dark"), "{:?}", texts(&app));
    let kept = std::fs::read_to_string(dir().join("config/settings.tsv")).unwrap();
    assert!(kept.contains("theme\tOne Dark"), "{kept}");
    // On a dark theme the list's names are in its light text, not black.
    app.press("id:set-theme").unwrap();
    settle(&mut app, 300);
    let fg = Catalog::load(None).find("One Dark").unwrap().tokens.FG;
    let name = app.screen().span_style("id:theme-ayu-dark >> text:Ayu Dark").unwrap();
    assert_eq!(name.color, nsh_core::Color::from(nsh_core::color::rgb(fg)), "the name of a theme reads on a dark theme");
    app.press_key("escape").unwrap();
    settle(&mut app, 300);
    drop(app);

    // A restart opens with One Dark.
    let mut app = self::app();
    open_appearance(&mut app);
    assert_eq!(page_bg(&app), bg_of("One Dark"));
    // ↺ puts log_nsh Light back.
    app.press("id:reset-theme").unwrap();
    settle(&mut app, 400);
    assert_eq!(page_bg(&app), LOG_NSH_LIGHT.BG);
}

#[test]
fn a_user_theme_file_shows_and_a_broken_one_is_reported() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let _ = std::fs::remove_dir_all(dir().join("config"));
    let themes = dir().join("config/themes");
    std::fs::create_dir_all(&themes).unwrap();
    std::fs::write(
        themes.join("mine.json"),
        r##"{"name":"Mine","themes":[{"name":"Mine Night","appearance":"dark","style":{"editor.background":"#101418ff","text":"#e0e0e0ff"}}]}"##,
    )
    .unwrap();
    std::fs::write(themes.join("broken.json"), "{ nope").unwrap();
    // The chosen theme is gone: log_nsh Light shows, and the app says so.
    std::fs::write(dir().join("config/settings.tsv"), "theme\tGone Theme\n").unwrap();
    let mut app = app();
    settle(&mut app, 300);
    assert!(texts(&app).iter().any(|t| t.contains("“Gone Theme” not found")), "{:?}", texts(&app));
    open_appearance(&mut app);
    assert_eq!(app.screen().count("id:theme-gone").unwrap(), 1);
    assert_eq!(page_bg(&app), LOG_NSH_LIGHT.BG);
    assert_eq!(app.screen().count("id:theme-file-error").unwrap(), 1);
    assert!(texts(&app).iter().any(|t| t.starts_with("broken.json could not be read")), "{:?}", texts(&app));

    app.press("id:set-theme").unwrap();
    settle(&mut app, 300);
    assert_eq!(app.screen().count("id:theme-mine-night").unwrap(), 1);
    app.press("id:theme-mine-night").unwrap();
    settle(&mut app, 400);
    assert_eq!(page_bg(&app), 0x101418);
}
