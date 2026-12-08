//! Spike items 3, 4 and 5 with `nsh-testing` (Rust, headless, no GPU, approximate text engine).
//! `cargo test --release --test headless -- --test-threads=1 --nocapture`
//! Needs `NSH_GRID_FILE` (the 3M-line log). These need the `[patch]` in `.cargo/config.toml`
//! (nsh-engine pulls QuickJS, whose `rsa` pin conflicts with russh's).

use nsh_core::element::Root;
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::{DragOptions, Headless};
use std::time::Duration;

fn app() -> Headless {
    app_on(Os::MacOs)
}

fn app_on(os: Os) -> Headless {
    let mut config = EngineConfig::new(Root::of::<nsh_app_nsh_grid_rust::App>());
    config.environment = Environment { os, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = nsh_core::geometry::Size { width: nsh_core::geometry::Points(1400.0), height: nsh_core::geometry::Points(1000.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    app.wait(Duration::from_millis(3000)).unwrap();
    app
}

fn info(app: &Headless) -> String {
    app.screen().texts().into_iter().find(|t| t.starts_with("lines=")).unwrap_or("").to_string()
}

#[test]
fn async_index_progress_histogram_ssh_probe() {
    let app = app();
    let i = info(&app);
    println!("INFO {i}");
    assert!(i.contains("lines=3000001"), "{i}");
    assert!(i.contains("bins=2000"), "{i}");
    assert!(i.contains("rsa=true"), "{i}");
    assert!(i.contains("SSH-2.0-russh"), "{i}");
}

#[test]
fn shortcuts_and_focus_switching() {
    let mut app = app();
    app.press_key("mod+f").unwrap();
    println!("after cmd+f: {}", info(&app));
    assert!(info(&app).contains("focus: input"), "{}", info(&app));
    // typing goes to the input while a global shortcut still works from inside it
    app.type_text("id:query", "abc").unwrap();
    assert!(info(&app).contains("q=\"abc\""), "{}", info(&app));
    app.press_key("mod+1").unwrap();
    println!("after cmd+1: {}", info(&app));
    assert!(info(&app).contains("focus: grid"), "{}", info(&app));
    // Page Down on the focused grid
    let first = |app: &Headless| {
        app.screen().texts().into_iter().find(|t| t.chars().all(|c| c.is_ascii_digit()) && !t.is_empty()).unwrap_or("").to_string()
    };
    let _ = first;
    // mod+down is an app-wide shortcut that is also a text-editing key: with `When::Always` it
    // fires from inside the focused input. (The scroll it issues shows one step late in this
    // harness, which is why only the handler's effect on `last_key` is asserted; see the notes.)
    app.press_key("mod+f").unwrap();
    app.press_key("mod+down").unwrap();
    println!("input focused, mod+down: {}", info(&app));
    assert!(info(&app).contains("shortcut mod+down offset 0 -> 700"), "{}", info(&app));
    assert!(info(&app).contains("focus: input"), "{}", info(&app));
}

#[test]
fn ime_composition_vietnamese() {
    let mut app = app();
    app.compose("id:query", "tiê").unwrap();
    println!("composing: {}", info(&app));
    assert!(info(&app).contains("composing=\"tiê\""), "{}", info(&app));
    // commit: the platform reports the committed text through on_change, then ends the composition
    app.type_text("id:query", "tiếng việt").unwrap();
    app.compose("id:query", "").unwrap();
    println!("committed: {}", info(&app));
    assert!(info(&app).contains("q=\"tiếng việt\""), "{}", info(&app));
}

#[test]
fn histogram_hover_and_drag_select() {
    let mut app = app();
    app.hover("id:histogram").unwrap();
    let i = info(&app);
    println!("hover: {i}");
    assert!(i.contains("hover=1000") || i.contains("hover=999"), "{i}");
    app.drag("id:histogram", nsh_core::geometry::Point { x: nsh_core::geometry::Points(300.0), y: nsh_core::geometry::Points(0.0) }, DragOptions::default()).unwrap();
    let i = info(&app);
    println!("drag-select: {i}");
    assert!(i.contains("sel=Some("), "{i}");
}

/// The headless harness only routes raw `on_key_down` to a focused view on the Linux idiom
/// (nsh-testing `press_key` docs); the macOS backend does it natively (nsh-platform-macos
/// `keyboard.rs`), checked in a real window by `real_keys.test.tsx`.
#[test]
fn pagedown_reaches_the_focused_grid_linux_idiom() {
    let mut app = app_on(Os::Linux);
    app.press_key("mod+1").unwrap();
    app.press_key("pagedown").unwrap();
    println!("linux idiom: {}", info(&app));
    assert!(info(&app).contains("grid keydown \"PageDown\""), "{}", info(&app));
}
