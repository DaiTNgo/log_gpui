//! Settings and the Log Format editor (headless, `nsh-testing`). The file
//! opened is named `app.log` with Spring Boot lines, so the built-in Spring
//! Boot format reads it. The tests share this binary's config folder and
//! open path, so they run one at a time.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_core::{AccessibilityState, Checked};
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
    std::env::temp_dir().join(format!("log_nsh_settings_{}", std::process::id()))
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

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

fn checked(app: &Headless, sel: &str) -> Option<Checked> {
    let s: AccessibilityState = app.screen().accessibility_state(sel).unwrap();
    s.checked
}

fn retype(app: &mut Headless, sel: &str, text: &str) {
    app.clear(sel).unwrap();
    app.type_text(sel, text).unwrap();
    settle(app, 200);
}

#[test]
fn the_gear_opens_settings_and_search_finds_across_pages() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = app();
    assert!(has(&app, "3 lines"), "{:?}", texts(&app));

    app.press("id:settings").unwrap();
    settle(&mut app, 300);
    let all = texts(&app);
    println!("SETTINGS {all:?}");
    for t in ["Log view", "Live & remote", "Memory", "Agents", "Keymap", "Log Formats", "Terminal commands", "Syntax Color", "Density", "Source Column"] {
        assert!(all.iter().any(|x| x == t), "{t}: {all:?}");
    }
    // Settings has only the dock icons in the status bar.
    assert!(app.press("id:errors").is_err(), "no Log Space status bar on Settings");
    assert!(app.press("id:dock-devices").is_ok());
    // The gear again shows the same tab, not a second one.
    app.press("id:settings").unwrap();
    settle(&mut app, 200);
    assert_eq!(app.screen().count("id:tab-page-settings").unwrap(), 1);

    // "window" finds Live Window, named with its page, from Log view.
    retype(&mut app, "id:settings-search", "window");
    let all = texts(&app);
    println!("WINDOW {all:?}");
    assert!(all.iter().any(|x| x == "Live Window"), "{all:?}");
    assert!(all.iter().any(|x| x == "Live & remote"), "{all:?}");
    assert!(!all.iter().any(|x| x == "Syntax Color"), "only matches: {all:?}");
    assert!(app.screen().input_text("id:set-liveWindow-input").unwrap() == Some("100,000"), "editable right there");
    retype(&mut app, "id:settings-search", "nothing like this");
    assert!(texts(&app).iter().any(|x| x.starts_with("No setting matches “nothing like this”")), "{:?}", texts(&app));
    app.clear("id:settings-search").unwrap();

    // Keymap lists the commands with their shortcuts and source.
    app.press("id:set-page-keys").unwrap();
    settle(&mut app, 300);
    retype(&mut app, "id:keys-search", "settings");
    let all = texts(&app);
    println!("KEYMAP {all:?}");
    assert!(all.iter().any(|x| x == "App: Open Settings"), "{all:?}");
    assert!(all.iter().any(|x| x == "⌘,"), "{all:?}");
    assert!(all.iter().any(|x| x == "Default"), "{all:?}");

    // Log Formats lists the built-ins, Spring Boot used by the open space.
    app.press("id:set-page-formats").unwrap();
    settle(&mut app, 300);
    let all = texts(&app);
    for t in ["Spring Boot", "logcat", "syslog", "nginx access", "JSON lines", "used by app.log", "built-in"] {
        assert!(all.iter().any(|x| x == t), "{t}: {all:?}");
    }
}

#[test]
fn a_switch_and_a_number_are_kept_for_the_next_start() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    {
        let mut app = app();
        app.press("id:settings").unwrap();
        settle(&mut app, 300);
        assert_eq!(checked(&app, "id:set-syntaxColor"), Some(Checked::True));
        app.press("id:set-syntaxColor").unwrap();
        settle(&mut app, 200);
        assert_eq!(checked(&app, "id:set-syntaxColor"), Some(Checked::False));
        // Source Column off takes effect in the Columns panel at once.
        app.press("id:set-page-live").unwrap();
        settle(&mut app, 300);
        // Not a number: kept out, said in place, the field shows the old value.
        retype(&mut app, "id:set-loadMore-input", "abc");
        app.submit("id:set-loadMore-input").unwrap();
        settle(&mut app, 200);
        assert!(texts(&app).iter().any(|x| x.starts_with("“abc” is not a whole number")), "{:?}", texts(&app));
        assert_eq!(app.screen().input_text("id:set-loadMore-input").unwrap(), Some("10,000"));
        retype(&mut app, "id:set-liveWindow-input", "200000");
        app.submit("id:set-liveWindow-input").unwrap();
        settle(&mut app, 200);
        assert_eq!(app.screen().input_text("id:set-liveWindow-input").unwrap(), Some("200,000"));
    }
    let kept = std::fs::read_to_string(dir().join("config/settings.tsv")).unwrap();
    assert!(kept.contains("syntaxColor\tfalse") && kept.contains("liveWindow\t200000"), "{kept}");

    let mut app = app();
    app.press("id:settings").unwrap();
    settle(&mut app, 300);
    assert_eq!(checked(&app, "id:set-syntaxColor"), Some(Checked::False), "kept across a new app");
    app.press("id:set-page-live").unwrap();
    settle(&mut app, 300);
    assert_eq!(app.screen().input_text("id:set-liveWindow-input").unwrap(), Some("200,000"));
    // ↺ puts the default back, and it is no longer kept.
    app.press("id:reset-liveWindow").unwrap();
    app.press("id:set-page-log").unwrap();
    settle(&mut app, 300);
    app.press("id:reset-syntaxColor").unwrap();
    settle(&mut app, 200);
    assert_eq!(checked(&app, "id:set-syntaxColor"), Some(Checked::True));
    let kept = std::fs::read_to_string(dir().join("config/settings.tsv")).unwrap();
    assert!(kept.is_empty(), "{kept}");
}

#[test]
fn the_data_font_and_its_size_are_kept_and_a_size_out_of_range_is_refused() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    {
        let mut app = app();
        app.press("id:settings").unwrap();
        settle(&mut app, 300);
        app.press("id:set-page-look").unwrap();
        settle(&mut app, 300);
        assert_eq!(app.screen().input_text("id:set-dataFontSize-input").unwrap(), Some("12"));
        // The font is picked from a list that filters as it is typed; a name typed is used as it is.
        app.press("id:set-dataFont").unwrap();
        settle(&mut app, 500);
        assert!(has(&app, "IBM Plex Mono"), "{:?}", texts(&app));
        retype(&mut app, "id:font-input", "JetBrains Mono");
        app.submit("id:font-input").unwrap();
        settle(&mut app, 300);
        assert!(!has(&app, "Select a font"), "the list closes");
        assert!(texts(&app).iter().any(|x| x == "JetBrains Mono"), "{:?}", texts(&app));
        // − and + step the size.
        app.press("id:set-dataFontSize-plus").unwrap();
        app.press("id:set-dataFontSize-plus").unwrap();
        settle(&mut app, 300);
        assert_eq!(app.screen().input_text("id:set-dataFontSize-input").unwrap(), Some("14"));
        app.press("id:set-dataFontSize-minus").unwrap();
        app.press("id:set-dataFontSize-plus").unwrap();
        settle(&mut app, 300);
        // Out of range: said in place, the field shows the size that stays.
        retype(&mut app, "id:set-dataFontSize-input", "99");
        app.submit("id:set-dataFontSize-input").unwrap();
        settle(&mut app, 200);
        assert!(texts(&app).iter().any(|x| x.starts_with("“99” is not a whole number from 8 to 32")), "{:?}", texts(&app));
        assert_eq!(app.screen().input_text("id:set-dataFontSize-input").unwrap(), Some("14"));
    }
    let kept = std::fs::read_to_string(dir().join("config/settings.tsv")).unwrap();
    assert!(kept.contains("dataFont\tJetBrains Mono") && kept.contains("dataFontSize\t14"), "{kept}");

    let mut app = app();
    app.press("id:settings").unwrap();
    settle(&mut app, 300);
    app.press("id:set-page-look").unwrap();
    settle(&mut app, 300);
    assert!(texts(&app).iter().any(|x| x == "JetBrains Mono"), "kept across a new app: {:?}", texts(&app));
    app.press("id:reset-dataFont").unwrap();
    app.press("id:reset-dataFontSize").unwrap();
    settle(&mut app, 200);
    let kept = std::fs::read_to_string(dir().join("config/settings.tsv")).unwrap();
    assert!(kept.is_empty(), "{kept}");
}

#[test]
fn a_bad_template_says_why_and_closing_with_changes_asks() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = app();
    // The status bar names the format of the space and opens it.
    assert!(has(&app, "Spring Boot"), "{:?}", texts(&app));
    app.press("id:log-format").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Log Format settings…").unwrap();
    settle(&mut app, 400);
    let all = texts(&app);
    println!("EDITOR {all:?}");
    assert!(all.iter().any(|x| x == "Saved · used by 1 open file"), "{all:?}");
    assert!(all.iter().any(|x| x == "3 of 3 lines match (100%)"), "{all:?}");
    assert!(all.iter().any(|x| x == "TIMESTAMP (fixed column)") && all.iter().any(|x| x == "New column “thread”"), "{all:?}");

    // A token that does not exist: red, with the reason; the preview keeps the last good one.
    let good = app.screen().input_text("id:format-template").unwrap().unwrap().to_string();
    retype(&mut app, "id:format-template", &good.replace("TIMESTAMP", "TIMESTMP"));
    let all = texts(&app);
    println!("BAD {all:?}");
    assert!(all.iter().any(|x| x.starts_with("TIMESTMP is not a Format Token")), "{all:?}");
    assert!(all.iter().any(|x| x == "Fix the template to save"), "{all:?}");
    assert!(all.iter().any(|x| x.starts_with("Showing last valid pattern")), "{all:?}");

    // A good change not saved; closing the tab asks. Cancel keeps it open.
    // A change adds a field (a row of Fields: the Preview moves for its content, not its state).
    let changed = good.replace(" : %{GREEDY:message}", " : %{WORD:verb} %{GREEDY:message}");
    retype(&mut app, "id:format-template", &changed);
    assert!(has(&app, "Save · re-reads 1 file"), "{:?}", texts(&app));
    app.press("id:close-tab-page-format-Spring Boot").unwrap();
    settle(&mut app, 300);
    assert!(texts(&app).iter().any(|x| x.starts_with("Spring Boot has changes that are not saved.")), "{:?}", texts(&app));
    app.press("id:ask-cancel").unwrap();
    settle(&mut app, 200);
    assert!(app.press("id:ask-cancel").is_err(), "the question went away");
    assert_eq!(app.screen().input_text("id:format-template").unwrap(), Some(changed.as_str()), "still editing");

    // Close again and Save: kept in log_formats.json, the tab closes, the space is read again.
    app.press("id:close-tab-page-format-Spring Boot").unwrap();
    settle(&mut app, 300);
    app.press("id:ask-save").unwrap();
    settle(&mut app, 800);
    assert!(app.press("id:tab-page-format-Spring Boot").is_err(), "tab closed");
    let kept = std::fs::read_to_string(dir().join("config/log_formats.json")).unwrap();
    assert!(kept.contains("%{WORD:verb}"), "{kept}");
    assert!(texts(&app).iter().any(|x| x == "Saved Spring Boot · reading 1 file again"), "{:?}", texts(&app));
    assert!(has(&app, "3 lines"), "the space is back: {:?}", texts(&app));

    // Discard drops the change.
    app.press("id:log-format").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Log Format settings…").unwrap();
    settle(&mut app, 300);
    retype(&mut app, "id:format-template", &good);
    app.press("id:close-tab-page-format-Spring Boot").unwrap();
    settle(&mut app, 300);
    app.press("id:ask-discard").unwrap();
    settle(&mut app, 300);
    assert!(app.press("id:tab-page-format-Spring Boot").is_err(), "tab closed");
    let kept = std::fs::read_to_string(dir().join("config/log_formats.json")).unwrap();
    assert!(kept.contains("%{WORD:verb}"), "discarded, the saved one stays: {kept}");
}

#[test]
fn an_old_archive_cache_setting_in_the_file_is_ignored_and_not_listed() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    // A settings file from before ADR-0028: the Archive Cache Limit, and a setting that stays.
    let file = dir().join("config/settings.tsv");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "archiveCache\t5\nindexCacheLimit\t2048\n").unwrap();
    let mut app = app();

    app.press("id:settings").unwrap();
    settle(&mut app, 300);
    app.press("id:set-page-mem").unwrap();
    settle(&mut app, 500);
    let all = texts(&app);
    assert!(all.iter().any(|x| x == "Warm Tab Budget") && all.iter().any(|x| x == "Index Cache Limit"), "Memory still shows: {all:?}");
    assert_eq!(app.screen().input_text("id:set-indexCacheLimit-input").unwrap(), Some("2,048"), "the other key is read");
    assert!(!all.iter().any(|x| x == "Archive Cache Limit" || x.contains("archive cache")), "no Archive Cache Limit, no size line: {all:?}");
    let _ = std::fs::remove_file(&file);
    assert!(matches!(app.screen().input_text("id:set-archiveCache-input"), Err(_) | Ok(None)), "no field for it");
    assert!(app.press("id:reset-archiveCache").is_err(), "nothing to reset");
}

#[test]
fn the_index_cache_is_on_with_a_limit_and_switched_off_it_is_deleted() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = app();
    // Written after the start (its sweep is over): a kept index.
    let held = dir().join("config/index-cache/00000000000000ab/index.bin");
    std::fs::create_dir_all(held.parent().unwrap()).unwrap();
    std::fs::write(&held, b"x").unwrap();

    app.press("id:settings").unwrap();
    settle(&mut app, 300);
    app.press("id:set-page-mem").unwrap();
    settle(&mut app, 500);
    let all = texts(&app);
    assert!(all.iter().any(|x| x == "Index Cache") && all.iter().any(|x| x == "Index Cache Limit"), "{all:?}");
    assert_eq!(checked(&app, "id:set-indexCache"), Some(Checked::True), "on by default");
    assert_eq!(app.screen().input_text("id:set-indexCacheLimit-input").unwrap(), Some("1,024"), "the default, in MB");

    app.press("id:set-indexCache").unwrap();
    settle(&mut app, 500);
    assert_eq!(checked(&app, "id:set-indexCache"), Some(Checked::False));
    let kept = std::fs::read_to_string(dir().join("config/settings.tsv")).unwrap();
    assert!(kept.contains("indexCache\tfalse"), "{kept}");
    assert!(!dir().join("config/index-cache").exists(), "switched off, every kept index goes");
    app.press("id:reset-indexCache").unwrap();
    settle(&mut app, 300);
    assert_eq!(checked(&app, "id:set-indexCache"), Some(Checked::True));
}

#[test]
fn the_agents_page_has_the_mcp_server_off_on_port_47821() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = app();
    app.press("id:settings").unwrap();
    settle(&mut app, 300);
    app.press("id:set-page-agents").unwrap();
    settle(&mut app, 300);
    let all = texts(&app);
    for t in ["MCP Server", "Allow control", "Port"] {
        assert!(all.iter().any(|x| x == t), "{t}: {all:?}");
    }
    assert_eq!(checked(&app, "id:set-mcpServer"), Some(Checked::False), "off by default");
    assert_eq!(checked(&app, "id:set-mcpControl"), Some(Checked::False), "off by default");
    assert_eq!(app.screen().input_text("id:set-mcpPort-input").unwrap(), Some("47821"), "a port, not grouped");
    // Not a port: kept out, said in place.
    retype(&mut app, "id:set-mcpPort-input", "80");
    app.submit("id:set-mcpPort-input").unwrap();
    settle(&mut app, 200);
    assert!(texts(&app).iter().any(|x| x.starts_with("“80” is not a whole number from 1024 to 65535")), "{:?}", texts(&app));
    assert_eq!(app.screen().input_text("id:set-mcpPort-input").unwrap(), Some("47821"));
    retype(&mut app, "id:set-mcpPort-input", "50100");
    app.submit("id:set-mcpPort-input").unwrap();
    settle(&mut app, 200);
    let kept = std::fs::read_to_string(dir().join("config/settings.tsv")).unwrap();
    assert!(kept.contains("mcpPort\t50100"), "{kept}");
    app.press("id:reset-mcpPort").unwrap();
    settle(&mut app, 200);
    assert_eq!(app.screen().input_text("id:set-mcpPort-input").unwrap(), Some("47821"));
}

fn bounds(app: &Headless, id: &str) -> nsh_core::geometry::Bounds<Points> {
    app.screen().layout(&format!("id:{id}")).unwrap().unwrap_or_else(|| panic!("{id} is not shown")).bounds
}

fn top(app: &Headless, id: &str) -> f32 {
    bounds(app, id).origin.y.0
}

#[test]
fn settings_and_the_log_format_editor_keep_their_layout_as_state_changes() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = app();
    // The Log Format editor: a bad template, a change, the question on closing, the custom token form.
    app.press("id:log-format").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Log Format settings…").unwrap();
    settle(&mut app, 400);
    let good = app.screen().input_text("id:format-template").unwrap().unwrap().to_string();
    let (fields, preview, revert, name) = (top(&app, "format-fields-cap"), top(&app, "format-preview"), bounds(&app, "format-revert"), bounds(&app, "format-name"));
    // Typed at the end, so the last good template (the Preview's) stays the saved one.
    app.type_text("id:format-template", " %{").unwrap();
    settle(&mut app, 200);
    assert!(app.screen().count("id:format-error").unwrap() > 0 && app.screen().count("id:format-stale").unwrap() > 0, "{:?}", texts(&app));
    assert_eq!(top(&app, "format-fields-cap"), fields, "Fields stay under a bad template");
    assert_eq!(top(&app, "format-preview"), preview, "the Preview stays under a bad template");
    // A good change (another test of this binary may have saved the template already).
    let changed = good.replacen("%{TIMESTAMP:timestamp}", "%{TIMESTAMP:timestamp} ", 1);
    retype(&mut app, "id:format-template", &changed);
    assert!(has(&app, "Save · re-reads 1 file"), "{:?}", texts(&app));
    assert_eq!(bounds(&app, "format-revert"), revert, "Revert stays as Saved becomes Save · re-reads 1 file");

    app.press("id:close-tab-page-format-Spring Boot").unwrap();
    settle(&mut app, 300);
    assert!(app.screen().count("id:format-ask").unwrap() > 0, "{:?}", texts(&app));
    assert_eq!(bounds(&app, "format-name"), name, "the question lies over the editor");
    app.press("id:ask-cancel").unwrap();
    settle(&mut app, 200);

    let link = top(&app, "custom-token");
    app.press("id:custom-token").unwrap();
    settle(&mut app, 200);
    assert!(app.screen().count("id:custom-token-name").unwrap() > 0);
    assert_eq!(top(&app, "custom-token"), link, "the form opens above the link");

    app.press("id:settings").unwrap();
    settle(&mut app, 300);

    // A number that is not one is said in place of the help: its row and the next do not move.
    app.press("id:set-page-live").unwrap();
    settle(&mut app, 300);
    let (field, next) = (bounds(&app, "set-loadMore-input"), top(&app, "row-fullRead"));
    retype(&mut app, "id:set-loadMore-input", "abc");
    app.submit("id:set-loadMore-input").unwrap();
    settle(&mut app, 200);
    assert!(app.screen().count("id:set-loadMore-error").unwrap() > 0, "{:?}", texts(&app));
    assert_eq!(bounds(&app, "set-loadMore-input"), field, "the field stays");
    assert_eq!(top(&app, "row-fullRead"), next, "the row below stays");

    // Keymap: the note of a recorded key keeps its line, so the table does not move.
    app.press("id:set-page-keys").unwrap();
    settle(&mut app, 300);
    let head = top(&app, "keys-head");
    app.press("id:key-app.settings").unwrap();
    settle(&mut app, 300);
    assert_eq!(top(&app, "keys-head"), head, "recording");
    // The headless agent's key presses go to the app's shortcuts, not the
    // recorder, so the note itself is not shown here: its line keeps a
    // text line's room while empty.
    let line = bounds(&app, "keys-note-line").size.height.0;
    assert!(line > 12.0, "the empty note line keeps its room: {line}");
    app.press("id:key-app.settings").unwrap();
    settle(&mut app, 200);
}

// ----- Settings › Agents: the MCP Server line (task 6.2) -----------------------
// The running and failing cases use the pretend server of
// `log_nsh::mcp::status::testing` (set_fake), which follows the MCP Server
// switch and Port like the real one.

use log_nsh::mcp::status::testing::{set_fake, Fake};

fn there(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap() > 0
}

fn agents(app: &mut Headless) {
    app.press("id:settings").unwrap();
    settle(app, 300);
    app.press("id:set-page-agents").unwrap();
    settle(app, 300);
}

/// Back to the defaults, for the next test (they share the config folder).
fn mcp_defaults(app: &mut Headless) {
    set_fake(None);
    for k in ["mcpServer", "mcpPort"] {
        app.press(&format!("id:reset-{k}")).unwrap();
        settle(app, 200);
    }
}

#[test]
fn searching_mcp_finds_the_agents_settings() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = app();
    app.press("id:settings").unwrap();
    settle(&mut app, 300);
    app.type_text("id:settings-search", "MCP").unwrap();
    settle(&mut app, 300);
    for k in ["mcpServer", "mcpControl", "mcpDevices", "mcpPort"] {
        assert!(there(&app, &format!("id:row-{k}")), "{k}: {:?}", texts(&app));
    }
    assert!(texts(&app).iter().filter(|x| *x == "Agents").count() >= 2, "each found row names its page: {:?}", texts(&app));
}

#[test]
fn the_mcp_server_off_shows_a_hint_and_no_copy() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    set_fake(None);
    let mut app = app();
    agents(&mut app);
    assert!(there(&app, "id:mcp-server-off"), "{:?}", texts(&app));
    assert!(!there(&app, "id:mcp-server-url"));
    assert!(!there(&app, "id:mcp-copy-config"), "no copy while off");
    // Allow control and Port still change while off.
    app.press("id:set-mcpControl").unwrap();
    settle(&mut app, 200);
    assert_eq!(checked(&app, "id:set-mcpControl"), Some(Checked::True));
    app.press("id:reset-mcpControl").unwrap();
    settle(&mut app, 200);
}

#[test]
fn allow_devices_needs_allow_control_and_says_how_many_devices() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    set_fake(None);
    let mut app = app();
    agents(&mut app);
    // Third, after MCP Server and Allow control; off, and cannot be turned on yet.
    let all = texts(&app);
    let at = |t: &str| all.iter().position(|x| x == t).unwrap_or_else(|| panic!("{t}: {all:?}"));
    assert!(at("MCP Server") < at("Allow control") && at("Allow control") < at("Allow devices"), "{all:?}");
    assert_eq!(checked(&app, "id:set-mcpDevices"), Some(Checked::False), "off by default");
    assert!(app.screen().accessibility_state("id:set-mcpDevices").unwrap().disabled, "needs Allow control");
    // A press (if the disabled switch takes one at all) changes nothing.
    let _ = app.press("id:set-mcpDevices");
    settle(&mut app, 200);
    assert_eq!(checked(&app, "id:set-mcpDevices"), Some(Checked::False), "still off");
    // No Device marked: 0, and where the box is.
    assert!(texts(&app).iter().any(|x| x.starts_with("0 Devices marked for agents") && x.contains("each Device's Settings")), "{:?}", texts(&app));
    // With Allow control on, it turns on; Allow control off takes it off.
    app.press("id:set-mcpControl").unwrap();
    settle(&mut app, 200);
    app.press("id:set-mcpDevices").unwrap();
    settle(&mut app, 200);
    assert_eq!(checked(&app, "id:set-mcpDevices"), Some(Checked::True));
    app.press("id:set-mcpControl").unwrap();
    settle(&mut app, 200);
    assert_eq!(checked(&app, "id:set-mcpControl"), Some(Checked::False));
    assert_eq!(checked(&app, "id:set-mcpDevices"), Some(Checked::False), "off with Allow control");
}

#[test]
fn the_mcp_server_running_shows_its_address_and_copies_the_config() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    set_fake(Some(Fake::Run));
    let mut app = app();
    agents(&mut app);
    app.press("id:set-mcpServer").unwrap();
    settle(&mut app, 300);
    assert!(has(&app, "http://127.0.0.1:47821/mcp"), "{:?}", texts(&app));
    assert!(!there(&app, "id:mcp-server-off"));
    app.press("id:mcp-copy-config").unwrap();
    settle(&mut app, 300);
    let clip = app.screen().clipboard().unwrap_or_default().to_string();
    assert!(clip.contains("http://127.0.0.1:47821/mcp") && clip.contains("Authorization") && clip.contains("Bearer "), "{clip}");
    let token = clip.split("Bearer ").nth(1).unwrap().split('"').next().unwrap().to_string();
    assert!(!token.is_empty());
    assert!(texts(&app).iter().all(|x| !x.contains(&token)), "the token is never on the page: {:?}", texts(&app));
    assert!(texts(&app).iter().any(|x| x.starts_with("Copied the MCP connection config")), "said in the status bar: {:?}", texts(&app));

    // A new Port: the address follows.
    retype(&mut app, "id:set-mcpPort-input", "50100");
    app.submit("id:set-mcpPort-input").unwrap();
    settle(&mut app, 300);
    assert!(has(&app, "http://127.0.0.1:50100/mcp"), "{:?}", texts(&app));
    assert!(!has(&app, "http://127.0.0.1:47821/mcp"));
    app.press("id:mcp-copy-config").unwrap();
    settle(&mut app, 300);
    assert!(app.screen().clipboard().unwrap_or_default().contains("http://127.0.0.1:50100/mcp"));

    // Off again: no address, no copy.
    app.press("id:set-mcpServer").unwrap();
    settle(&mut app, 300);
    assert!(there(&app, "id:mcp-server-off"));
    assert!(!there(&app, "id:mcp-copy-config"));
    mcp_defaults(&mut app);
}

#[test]
fn the_mcp_server_that_cannot_start_says_why() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    set_fake(Some(Fake::Fail("port 47821 is in use by another program.".into())));
    let mut app = app();
    agents(&mut app);
    app.press("id:set-mcpServer").unwrap();
    settle(&mut app, 300);
    assert!(has(&app, "The MCP Server is not running: port 47821 is in use by another program."), "{:?}", texts(&app));
    assert!(there(&app, "id:mcp-server-failed"));
    assert!(!there(&app, "id:mcp-server-url"));
    assert!(!there(&app, "id:mcp-copy-config"), "no copy when it cannot start");
    mcp_defaults(&mut app);
}

#[test]
fn the_performance_monitor_is_off_and_its_choice_is_kept() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = app();
    app.press("id:settings").unwrap();
    settle(&mut app, 300);
    app.press("id:set-page-look").unwrap();
    settle(&mut app, 300);
    assert!(has(&app, "Performance Monitor"), "{:?}", texts(&app));
    for id in ["off", "fps", "panel"] {
        assert!(app.screen().matches(&format!("id:set-perfMonitor-{id}")).unwrap(), "{id}");
    }
    let kept = || std::fs::read_to_string(dir().join("config/settings.tsv")).unwrap_or_default();
    assert!(!kept().contains("perfMonitor"), "Off is the default: {}", kept());
    app.press("id:set-perfMonitor-panel").unwrap();
    settle(&mut app, 300);
    assert!(kept().contains("perfMonitor\tpanel"), "{}", kept());
    app.press("id:set-perfMonitor-fps").unwrap();
    settle(&mut app, 300);
    assert!(kept().contains("perfMonitor\tfps"), "{}", kept());
    app.press("id:set-perfMonitor-off").unwrap();
    settle(&mut app, 300);
    assert!(!kept().contains("perfMonitor"), "{}", kept());
}
