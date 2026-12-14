//! Open Files… (headless, `nsh-testing`), the edges of opening: a glob of
//! many files keeps Open on screen (the Name fields scroll), and a space
//! whose tab is closed while files are being added to it stays closed (in
//! the sidebar, without a tab) and keeps the files added. Its own test
//! binary: it sets the config folder before the engine starts.
//! Needs the `[patch]` of `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size, point};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::io::Write;
use std::time::Duration;

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn shows(app: &Headless, id: &str) -> bool {
    app.screen().layout(id).ok().flatten().is_some_and(|l| !l.hidden)
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

#[test]
fn many_files_keep_open_on_screen_and_a_closed_space_stays_closed() {
    let root = std::env::temp_dir().join(format!("log_nsh_open_into_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let many = root.join("many");
    std::fs::create_dir_all(&many).unwrap();
    for i in 0..40 {
        std::fs::write(many.join(format!("svc{i:02}.log")), format!("2026-12-08 10:00:{:02}.000 INFO svc{i} up\n", i % 60)).unwrap();
    }
    // Big enough that adding it takes a while: the tab is closed meanwhile.
    let big = root.join("big.log");
    let mut f = std::io::BufWriter::new(std::fs::File::create(&big).unwrap());
    for i in 0..400_000u32 {
        writeln!(f, "2026-12-08 11:{:02}:{:02}.{:03} INFO big line {i}", (i / 60_000) % 60, (i / 1000) % 60, i % 1000).unwrap();
    }
    drop(f);
    let small = root.join("small.log");
    std::fs::write(&small, "2026-12-08 09:00:00.000 INFO small one\n").unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(860.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 800);

    // A glob of 40 files: 40 Name fields, and Open still shows, uncut.
    app.press("id:open-files").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pk-input", &format!("{}/*.log", many.display())).unwrap();
    settle(&mut app, 300);
    assert!(has(&app, "all 40 matching files"), "{:?}", texts(&app));
    let open = app.screen().layout("id:pk-open").unwrap().expect("Open shows");
    assert!(!open.hidden && !open.clipped, "Open is cut: {open:?}");
    app.press_at("id:picker-backdrop", point(Points(10.0), Points(10.0))).unwrap(); // a corner: the dialog covers the middle
    settle(&mut app, 200);

    // One small space, then the big file into it; its tab closes while it is read.
    app.press("id:open-files").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pk-input", &small.display().to_string()).unwrap();
    settle(&mut app, 200);
    app.submit("id:pk-input").unwrap();
    settle(&mut app, 1000);
    assert!(has(&app, "small.log"), "{:?}", texts(&app));
    app.press("id:open-files").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pk-input", &big.display().to_string()).unwrap();
    settle(&mut app, 200);
    app.press("id:pk-into").unwrap();
    app.press("id:pk-into-1").unwrap();
    settle(&mut app, 100);
    app.press("id:pk-open").unwrap();
    assert!(has(&app, "Opening 2 files…"), "read under way: {:?}", texts(&app));
    app.press("id:close-tab-1").unwrap();
    settle(&mut app, 200);
    // Closing a tab leaves its Log Space in the sidebar.
    assert!(!shows(&app, "id:tab-1") && shows(&app, "id:space-1"), "closed: {:?}", texts(&app));
    // The read ends: the tab does not come back.
    for _ in 0..120 {
        if !has(&app, "Opening 2 files…") {
            break;
        }
        settle(&mut app, 500);
    }
    settle(&mut app, 300);
    let all = texts(&app);
    assert!(!all.iter().any(|t| t.contains("Opening") || t.contains("Could not open")), "read ended cleanly: {all:?}");
    assert!(!shows(&app, "id:tab-1") && shows(&app, "id:space-1"), "came back: {all:?}");
    // It kept the file added: opened again, it has both.
    app.press("id:space-1").unwrap();
    for _ in 0..120 {
        if texts(&app).iter().any(|t| t.contains("big line 399999")) || has(&app, "Static · 2 files") {
            break;
        }
        settle(&mut app, 500);
    }
    assert!(shows(&app, "id:tab-1") && has(&app, "Static · 2 files"), "both files: {:?}", texts(&app));

    let _ = std::fs::remove_dir_all(&root);
}
