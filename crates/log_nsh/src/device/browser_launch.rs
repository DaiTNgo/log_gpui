//! "Open a browser" of a Browser Device (openspec browser-console, decision
//! 7): finds Chrome or Edge, starts it with a remote debugging port and a
//! profile of the app's own, apart from the app, and waits until the port
//! answers.
//!
//! The browser runs on after the app quits: it is not in the app's process
//! group (Unix) or Job Object (Windows), and it has none of the app's
//! standard streams. It listens on `127.0.0.1` only. Nothing here sends a CDP
//! command: the connection is `log_core`'s `cdp` module's.
//!
//! Finding the program and building its arguments are pure functions
//! ([`find_browser`], [`candidates`], [`launch_args`], [`profile_dir`]);
//! [`open_browser`] is what does it, and it blocks (the port is waited for),
//! so it runs off the UI thread.

use crate::picker::Platform;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The folder of the browser profiles under the app's data folder; one
/// folder a Device ([`profile_dir`]).
pub const PROFILES_FOLDER: &str = "browser-profiles";

/// How long [`open_browser`] waits for the port to answer, by default.
pub const WAIT: Duration = Duration::from_secs(15);

/// The folders a browser is installed in, as the environment gives them.
#[derive(Clone, Debug, Default)]
pub struct BrowserEnv {
    /// `%ProgramFiles%`
    pub program_files: Option<PathBuf>,
    /// `%ProgramFiles(x86)%`
    pub program_files_x86: Option<PathBuf>,
    /// `%LocalAppData%`
    pub local_app_data: Option<PathBuf>,
}

impl BrowserEnv {
    pub fn read() -> Self {
        let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        BrowserEnv { program_files: var("ProgramFiles"), program_files_x86: var("ProgramFiles(x86)"), local_app_data: var("LocalAppData") }
    }
}

/// The program inside a macOS app bundle: `/Applications/Google Chrome.app`
/// -> `.../Google Chrome.app/Contents/MacOS/Google Chrome` (Chrome, Edge and
/// Brave each name their program as the bundle).
fn bundle_program(app: &Path) -> Option<PathBuf> {
    let name = app.file_stem()?;
    Some(app.join("Contents").join("MacOS").join(name))
}

/// Where Chrome, then Edge, are usually installed on `platform`, in the
/// order they are tried.
pub fn candidates(platform: Platform, env: &BrowserEnv) -> Vec<PathBuf> {
    match platform {
        Platform::MacOs => ["Google Chrome", "Microsoft Edge"]
            .iter()
            .filter_map(|n| bundle_program(&Path::new("/Applications").join(format!("{n}.app"))))
            .collect(),
        Platform::Windows => {
            let bases: Vec<&PathBuf> = [&env.program_files, &env.program_files_x86, &env.local_app_data].into_iter().flatten().collect();
            let chrome = |b: &PathBuf| b.join("Google").join("Chrome").join("Application").join("chrome.exe");
            let edge = |b: &PathBuf| b.join("Microsoft").join("Edge").join("Application").join("msedge.exe");
            bases.iter().map(|b| chrome(*b)).chain(bases.iter().map(|b| edge(*b))).collect()
        }
        Platform::Linux => ["/usr/bin/google-chrome", "/usr/bin/google-chrome-stable", "/usr/bin/microsoft-edge", "/usr/bin/microsoft-edge-stable"].iter().map(PathBuf::from).collect(),
    }
}

/// The browser program to start. `over` is the path in Settings: when it is
/// not empty it wins (a macOS `.app` bundle is taken as its program), and
/// Err says it is not there. Else the first of [`candidates`] that `exists`.
pub fn find_browser(over: Option<&str>, platform: Platform, env: &BrowserEnv, exists: &dyn Fn(&Path) -> bool) -> Result<PathBuf, String> {
    if let Some(o) = over.map(str::trim).filter(|o| !o.is_empty()) {
        let given = Path::new(o);
        let is_bundle = platform == Platform::MacOs && given.extension().is_some_and(|e| e.eq_ignore_ascii_case("app"));
        let program = if is_bundle { bundle_program(given).unwrap_or_else(|| given.to_path_buf()) } else { given.to_path_buf() };
        return if exists(&program) { Ok(program) } else { Err(format!("The browser path in Settings is not there: {o}")) };
    }
    candidates(platform, env).into_iter().find(|p| exists(p)).ok_or_else(|| "No Chrome or Edge found: set the browser path in the Device's Settings".to_string())
}

/// The browser "Open a browser" starts when the Device's path is empty, on this computer: the
/// first of [`candidates`] that is there, or None.
pub fn found() -> Option<PathBuf> {
    find_browser(None, Platform::current(), &BrowserEnv::read(), &|p| p.is_file()).ok()
}

/// The profile folder of the Device `device_id`: `<data>/browser-profiles/<id>`.
/// Kept between runs (a sign-in is made once). The id is made safe as a
/// folder name (a Device name may have `/` or `:`).
pub fn profile_dir(data: &Path, device_id: &str) -> PathBuf {
    let safe: String = device_id.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ' ') { c } else { '_' }).collect();
    let safe = safe.trim_matches(|c: char| c == '.' || c == ' ');
    data.join(PROFILES_FOLDER).join(if safe.is_empty() { "device" } else { safe })
}

/// What the browser is started with. `--remote-debugging-address` is the
/// loopback address: the port is open to this computer only (Chrome does so
/// by default; this says it). `url`: the page it opens on (the last argument).
pub fn launch_args(port: u16, profile: &Path, url: Option<&str>) -> Vec<OsString> {
    let mut user_data = OsString::from("--user-data-dir=");
    user_data.push(profile);
    let mut args = vec![
        OsString::from(format!("--remote-debugging-port={port}")),
        OsString::from("--remote-debugging-address=127.0.0.1"),
        user_data,
        OsString::from("--no-first-run"),
        OsString::from("--no-default-browser-check"),
    ];
    // The page it opens on: last, as the browser takes it.
    if let Some(url) = url.map(str::trim).filter(|u| !u.is_empty()) {
        args.push(OsString::from(url));
    }
    args
}

/// Windows `CREATE_NEW_PROCESS_GROUP`.
pub const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200; // token-ok: Win32 process creation flag
/// Windows `DETACHED_PROCESS`: no console of the app's.
pub const DETACHED_PROCESS: u32 = 0x0000_0008; // token-ok: Win32 process creation flag
/// Windows `CREATE_BREAKAWAY_FROM_JOB`: out of the app's Job Object. It fails
/// when the Job does not allow breakaway, so [`spawn_detached`] tries without.
pub const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000; // token-ok: Win32 process creation flag

/// The creation flags the browser is started with on Windows: a process
/// group and no console of its own, and out of the app's Job Object when
/// `breakaway`.
pub fn windows_flags(breakaway: bool) -> u32 {
    CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS | if breakaway { CREATE_BREAKAWAY_FROM_JOB } else { 0 }
}

/// Starts `program` with `args`, apart from the app: the app quitting does
/// not close it. Returns its process id. Nothing is read from or written to
/// it.
pub fn spawn_detached(program: &Path, args: &[OsString]) -> std::io::Result<u32> {
    let make = || {
        let mut c = std::process::Command::new(program);
        c.args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        c
    };
    #[cfg(unix)]
    let child = {
        use std::os::unix::process::CommandExt;
        // Its own process group: a signal to the app's group (Ctrl-C in the
        // terminal that ran it) does not reach it.
        make().process_group(0).spawn()?
    };
    #[cfg(windows)]
    let child = {
        use std::os::windows::process::CommandExt;
        // Out of the app's Job Object when the Job lets it; else as it is.
        match make().creation_flags(windows_flags(true)).spawn() {
            Ok(c) => c,
            Err(_) => make().creation_flags(windows_flags(false)).spawn()?,
        }
    };
    #[cfg(not(any(unix, windows)))]
    let child = make().spawn()?;
    let pid = child.id();
    // Wait for it on a thread of its own, so it leaves no zombie behind
    // while the app runs; the thread ends with the app.
    let mut child = child;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(pid)
}

/// Whether `bytes`, the start of an answer, are an HTTP response.
fn is_http_response(bytes: &[u8]) -> bool {
    bytes.starts_with(b"HTTP/1.")
}

/// Whether something on `127.0.0.1:port` answers an HTTP request (a browser's
/// remote debugging port answers `/json/version`), within `timeout`.
pub fn port_answers(port: u16, timeout: Duration) -> bool {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let Ok(mut s) = TcpStream::connect_timeout(&addr, timeout) else { return false };
    let _ = s.set_read_timeout(Some(timeout));
    let _ = s.set_write_timeout(Some(timeout));
    if s.write_all(format!("GET /json/version HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n").as_bytes()).is_err() {
        return false;
    }
    let mut head = [0u8; 16];
    let mut n = 0;
    while n < head.len() {
        match s.read(&mut head[n..]) {
            Ok(0) | Err(_) => break,
            Ok(k) => n += k,
        }
    }
    is_http_response(&head[..n])
}

/// Waits until `127.0.0.1:port` answers ([`port_answers`]), polling every
/// `poll`, at most `total`. Whether it did.
pub fn wait_for_port(port: u16, total: Duration, poll: Duration) -> bool {
    let end = Instant::now() + total;
    loop {
        if port_answers(port, Duration::from_millis(500)) {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(poll);
    }
}

/// One HTTP request to the browser's debugging port on `127.0.0.1`: the
/// status and the body of the answer. Only what the browser's own HTTP
/// interface offers (`/json/version`, `/json/list`, `/json/new`): no CDP
/// command, nothing is run in a page.
fn http(method: &str, port: u16, path: &str, timeout: Duration) -> Result<(u16, String), String> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut s = TcpStream::connect_timeout(&addr, timeout).map_err(|e| format!("Nothing answers on 127.0.0.1:{port}: {e}"))?;
    let _ = s.set_read_timeout(Some(timeout));
    let _ = s.set_write_timeout(Some(timeout));
    let request = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    s.write_all(request.as_bytes()).map_err(|e| e.to_string())?;
    // The answer is read by its Content-Length, not to the end of the
    // connection: a browser may keep the connection open after it answered.
    let mut raw: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        if let Some(done) = complete_answer(&raw) {
            return done.ok_or_else(|| format!("Not a browser debugging port: 127.0.0.1:{port}"));
        }
        match s.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => raw.extend_from_slice(&chunk[..n]),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                return Err(format!("The browser at 127.0.0.1:{port} did not finish its answer in {} s", timeout.as_secs()));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    // The connection closed: what came is the answer.
    answer_of(&raw).ok_or_else(|| format!("Not a browser debugging port: 127.0.0.1:{port}"))
}

/// The status and body of `raw`, an HTTP answer received whole (or to the end
/// of the connection).
fn answer_of(raw: &[u8]) -> Option<(u16, String)> {
    let text = String::from_utf8_lossy(raw);
    let (head, body) = text.split_once("\r\n\r\n")?;
    let status = head.split_whitespace().nth(1)?.parse().ok()?;
    Some((status, body.to_string()))
}

/// Whether `raw` holds a whole answer already: Some(the answer, or None when
/// it is not HTTP), by the Content-Length of its head. None: more is to come
/// (or its length is not told, and the end of the connection is the end).
fn complete_answer(raw: &[u8]) -> Option<Option<(u16, String)>> {
    let at = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&raw[..at]);
    if !head.starts_with("HTTP/1.") {
        return Some(None);
    }
    let length: usize = head.lines().find_map(|l| l.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case("content-length")).and_then(|(_, v)| v.trim().parse().ok()))?;
    if raw.len() < at + 4 + length {
        return None;
    }
    Some(answer_of(&raw[..at + 4 + length]))
}

/// How long one request to the debugging port may take.
const HTTP_WAIT: Duration = Duration::from_secs(3);

/// The browser at `port`, as `/json/version` names it (`Chrome/131.0.6778.86`).
/// Err: nothing answers, or what answers is not a Chromium browser.
pub fn browser_version(port: u16) -> Result<String, String> {
    let (status, body) = http("GET", port, "/json/version", HTTP_WAIT)?;
    version_of(status, &body).ok_or_else(|| format!("What answers on 127.0.0.1:{port} is not a Chromium browser (Chrome, Edge or Brave): use another port in the Device's Settings"))
}

/// The browser's name in the answer of `/json/version`.
fn version_of(status: u16, body: &str) -> Option<String> {
    if status != 200 {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    v.get("Browser")?.as_str().map(str::to_string).filter(|b| !b.is_empty())
}

/// The URLs of the open tabs (pages), as `/json/list` has them.
pub fn tab_urls(port: u16) -> Result<Vec<String>, String> {
    let (status, body) = http("GET", port, "/json/list", HTTP_WAIT)?;
    urls_of(status, &body).ok_or_else(|| format!("127.0.0.1:{port} did not list its tabs"))
}

fn urls_of(status: u16, body: &str) -> Option<Vec<String>> {
    if status != 200 {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    Some(v.as_array()?.iter().filter(|t| t.get("type").and_then(|k| k.as_str()) == Some("page")).filter_map(|t| t.get("url")?.as_str().map(str::to_string)).collect())
}

/// The path that asks the browser for a new tab at `url`: the URL goes
/// after the `?` as it is, a space and the characters an HTTP line cannot
/// hold written as `%XX`.
pub fn new_tab_path(url: &str) -> String {
    let mut out = String::from("/json/new?");
    for b in url.trim().bytes() {
        if b.is_ascii_graphic() {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Opens `url` in a new tab of the browser at `port` (`PUT /json/new`).
pub fn open_tab(port: u16, url: &str) -> Result<(), String> {
    let (status, body) = http("PUT", port, &new_tab_path(url), HTTP_WAIT)?;
    if status == 200 { Ok(()) } else { Err(format!("The browser did not open {url}: {}", body.lines().next().unwrap_or("no answer"))) }
}

/// What "Follow a browser…" does to the browser before the Live Log Space
/// reads it: makes sure a Chromium browser answers at `port`, then that a tab
/// at `url` is open. A browser that answers is used as it is: when no tab
/// matches `is_open` (the URL Pattern) `url` opens in a new tab, else nothing
/// opens (doing it again does not add tabs). When none answers, Chrome or
/// Edge starts with the Device's profile and `url` (as [`open_browser`]).
/// Err: what to tell the user. Blocking.
pub fn open_for_follow(over: Option<&str>, port: u16, data: &Path, device_id: &str, url: &str, is_open: &dyn Fn(&str) -> bool, wait: Duration) -> Result<Opened, String> {
    if !port_answers(port, Duration::from_millis(500)) {
        return open_browser(over, port, data, device_id, Some(url), wait);
    }
    browser_version(port)?;
    if !tab_urls(port)?.iter().any(|u| is_open(u)) {
        open_tab(port, url)?;
    }
    Ok(Opened::AlreadyRunning)
}

/// What [`open_browser`] did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Opened {
    /// A browser already answered at the port: nothing was started (the
    /// next Connect uses it).
    AlreadyRunning,
    /// The browser `program` was started (process id `pid`) and the port answers.
    Started { program: PathBuf, pid: u32 },
}

/// "Open a browser": starts Chrome or Edge (`over`: the path in Settings
/// wins) with remote debugging on `127.0.0.1:port` and the profile of the
/// Device `device_id` under `data`, apart from the app, and waits up to
/// `wait` for the port to answer. A browser that answers there already is
/// used as it is. `url`: the page a browser started here opens on. Err: what
/// to tell the user. Blocking.
pub fn open_browser(over: Option<&str>, port: u16, data: &Path, device_id: &str, url: Option<&str>, wait: Duration) -> Result<Opened, String> {
    if port_answers(port, Duration::from_millis(500)) {
        return Ok(Opened::AlreadyRunning);
    }
    let program = find_browser(over, Platform::current(), &BrowserEnv::read(), &|p| p.is_file())?;
    let profile = profile_dir(data, device_id);
    std::fs::create_dir_all(&profile).map_err(|e| format!("Could not make the browser profile folder {}: {e}", profile.display()))?;
    let pid = spawn_detached(&program, &launch_args(port, &profile, url)).map_err(|e| format!("Could not start {}: {e}", program.display()))?;
    log::info!("started browser {} (pid {pid}) on port {port}, profile {}", program.display(), profile.display());
    if wait_for_port(port, wait, Duration::from_millis(250)) {
        Ok(Opened::Started { program, pid })
    } else {
        Err(format!(
            "{} started, but nothing answers on 127.0.0.1:{port} after {} s: a browser already open with this profile ignores the port, so close it and try again",
            program.display(),
            wait.as_secs()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn windows_env() -> BrowserEnv {
        BrowserEnv {
            program_files: Some(PathBuf::from("PF")),
            program_files_x86: Some(PathBuf::from("PF86")),
            local_app_data: Some(PathBuf::from("LAD")),
        }
    }

    fn chrome_at(base: &str) -> PathBuf {
        Path::new(base).join("Google").join("Chrome").join("Application").join("chrome.exe")
    }

    fn edge_at(base: &str) -> PathBuf {
        Path::new(base).join("Microsoft").join("Edge").join("Application").join("msedge.exe")
    }

    #[test]
    fn on_macos_chrome_comes_before_edge_and_each_is_the_program_in_its_bundle() {
        let c = candidates(Platform::MacOs, &BrowserEnv::default());
        assert_eq!(
            c,
            vec![
                PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
                PathBuf::from("/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge"),
            ]
        );
    }

    #[test]
    fn on_windows_chrome_in_every_folder_comes_before_edge() {
        let c = candidates(Platform::Windows, &windows_env());
        assert_eq!(c, vec![chrome_at("PF"), chrome_at("PF86"), chrome_at("LAD"), edge_at("PF"), edge_at("PF86"), edge_at("LAD")]);
        // A folder the environment does not have is not tried.
        let only_local = BrowserEnv { local_app_data: Some(PathBuf::from("LAD")), ..BrowserEnv::default() };
        assert_eq!(candidates(Platform::Windows, &only_local), vec![chrome_at("LAD"), edge_at("LAD")]);
        assert!(candidates(Platform::Windows, &BrowserEnv::default()).is_empty());
    }

    #[test]
    fn the_first_browser_that_is_there_is_found() {
        let there: HashSet<PathBuf> = [edge_at("PF"), edge_at("LAD")].into();
        let exists = |p: &Path| there.contains(p);
        assert_eq!(find_browser(None, Platform::Windows, &windows_env(), &exists), Ok(edge_at("PF")));
        let there: HashSet<PathBuf> = [edge_at("PF"), chrome_at("LAD")].into();
        let exists = |p: &Path| there.contains(p);
        assert_eq!(find_browser(None, Platform::Windows, &windows_env(), &exists), Ok(chrome_at("LAD")), "Chrome wins over Edge wherever it is");
        // Empty or blank Settings text is no override.
        assert_eq!(find_browser(Some("  "), Platform::Windows, &windows_env(), &exists), Ok(chrome_at("LAD")));
    }

    #[test]
    fn none_found_says_where_to_set_it() {
        let err = find_browser(None, Platform::MacOs, &BrowserEnv::default(), &|_| false).unwrap_err();
        assert!(err.contains("No Chrome or Edge") && err.contains("Settings"), "{err}");
    }

    #[test]
    fn the_path_in_settings_wins_and_must_be_there() {
        let custom = PathBuf::from("/opt/brave/brave");
        let there: HashSet<PathBuf> = [custom.clone(), PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")].into();
        let exists = |p: &Path| there.contains(p);
        assert_eq!(find_browser(Some("/opt/brave/brave"), Platform::MacOs, &BrowserEnv::default(), &exists), Ok(custom));
        let err = find_browser(Some("/opt/gone/browser"), Platform::MacOs, &BrowserEnv::default(), &exists).unwrap_err();
        assert!(err.contains("/opt/gone/browser"), "no fallback to Chrome: {err}");
    }

    #[test]
    fn a_macos_bundle_in_settings_is_taken_as_its_program() {
        let program = PathBuf::from("/Applications/Brave Browser.app/Contents/MacOS/Brave Browser");
        let there: HashSet<PathBuf> = [program.clone()].into();
        let exists = |p: &Path| there.contains(p);
        assert_eq!(find_browser(Some("/Applications/Brave Browser.app"), Platform::MacOs, &BrowserEnv::default(), &exists), Ok(program));
        // Not on another platform, where `.app` means nothing.
        assert!(find_browser(Some("/Applications/Brave Browser.app"), Platform::Linux, &BrowserEnv::default(), &exists).is_err());
    }

    #[test]
    fn the_profile_is_a_folder_of_the_device_under_the_data_folder() {
        assert_eq!(profile_dir(Path::new("/data"), "chrome-dev"), Path::new("/data").join("browser-profiles").join("chrome-dev"));
        // One folder a Device, whatever the name has.
        let p = profile_dir(Path::new("/data"), "a/b:c\\d");
        assert_eq!(p, Path::new("/data").join("browser-profiles").join("a_b_c_d"));
        assert_eq!(profile_dir(Path::new("/data"), "..").file_name().unwrap(), "device");
        assert_eq!(profile_dir(Path::new("/data"), "").file_name().unwrap(), "device");
        assert_eq!(profile_dir(Path::new("/data"), "Edge local").file_name().unwrap(), "Edge local");
    }

    #[test]
    fn the_arguments_open_a_loopback_port_and_a_profile_of_the_apps_own() {
        let args = launch_args(9222, Path::new("/data/browser-profiles/chrome-dev"), None);
        let args: Vec<String> = args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(
            args,
            vec![
                "--remote-debugging-port=9222",
                "--remote-debugging-address=127.0.0.1",
                "--user-data-dir=/data/browser-profiles/chrome-dev",
                "--no-first-run",
                "--no-default-browser-check",
            ]
        );
        // A path with a space stays one argument.
        let args = launch_args(9333, Path::new("/Users/me/Library/Application Support/log_nsh/browser-profiles/x"), None);
        assert_eq!(args[2], OsString::from("--user-data-dir=/Users/me/Library/Application Support/log_nsh/browser-profiles/x"));
        assert_eq!(args[0], OsString::from("--remote-debugging-port=9333"));
    }

    #[test]
    fn the_page_to_open_is_the_last_argument() {
        let profile = Path::new("/data/browser-profiles/chrome-dev");
        let args: Vec<String> = launch_args(9222, profile, Some(" http://localhost:3000 ")).iter().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(args.len(), 6);
        assert_eq!(args[5], "http://localhost:3000");
        // Nothing typed: the arguments are as before.
        assert_eq!(launch_args(9222, profile, Some("  ")).len(), 5);
        assert_eq!(launch_args(9222, profile, None).len(), 5);
    }

    #[test]
    fn the_answers_of_the_browser_are_read() {
        assert_eq!(version_of(200, r#"{"Browser":"Chrome/131.0.6778.86","Protocol-Version":"1.3"}"#).as_deref(), Some("Chrome/131.0.6778.86"));
        assert_eq!(version_of(200, "{}"), None);
        assert_eq!(version_of(404, r#"{"Browser":"x"}"#), None);
        assert_eq!(version_of(200, "<html>"), None);
        let list = r#"[{"type":"page","url":"http://localhost:3000/cart","id":"1"},{"type":"service_worker","url":"http://localhost:3000/sw.js","id":"2"},{"type":"page","url":"about:blank","id":"3"}]"#;
        assert_eq!(urls_of(200, list), Some(vec!["http://localhost:3000/cart".to_string(), "about:blank".to_string()]));
        assert_eq!(urls_of(500, list), None);
    }

    #[test]
    fn a_new_tab_is_asked_for_with_the_url_after_the_question_mark() {
        assert_eq!(new_tab_path("http://localhost:3000/a?b=1"), "/json/new?http://localhost:3000/a?b=1");
        assert_eq!(new_tab_path(" http://localhost:3000/a b "), "/json/new?http://localhost:3000/a%20b");
        assert_eq!(new_tab_path("http://x/é"), "/json/new?http://x/%C3%A9");
    }

    /// A server on a free loopback port that answers the requests it gets with `replies`, in order.
    fn serve_many(replies: Vec<String>) -> (u16, std::sync::mpsc::Receiver<String>) {
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for reply in replies {
                let Ok((mut s, _)) = listener.accept() else { return };
                let mut buf = [0u8; 1024];
                let n = s.read(&mut buf).unwrap_or(0);
                let _ = tx.send(String::from_utf8_lossy(&buf[..n]).lines().next().unwrap_or("").to_string());
                let _ = s.write_all(reply.as_bytes());
            }
        });
        (port, rx)
    }

    fn ok(body: &str) -> String {
        format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
    }

    /// A server that answers one request and keeps the connection open, as the browser's does.
    fn serve_and_hold(reply: String) -> u16 {
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf);
                let _ = s.write_all(reply.as_bytes());
                std::thread::sleep(Duration::from_secs(10));
            }
        });
        port
    }

    #[test]
    fn an_answer_is_read_by_its_length_when_the_browser_keeps_the_connection_open() {
        let port = serve_and_hold(ok(r#"{"Browser":"Chrome/131.0.0.0"}"#));
        let started = Instant::now();
        assert_eq!(browser_version(port).as_deref(), Ok("Chrome/131.0.0.0"));
        assert!(started.elapsed() < Duration::from_secs(2), "it did not wait for the connection to close");
        // A tab opened: the answer of /json/new.
        let port = serve_and_hold(ok(r#"{"type":"page"}"#));
        assert_eq!(open_tab(port, "http://localhost:5713"), Ok(()));
    }

    #[test]
    fn an_answer_that_never_comes_whole_is_told_not_as_an_os_error() {
        let port = serve_and_hold("HTTP/1.1 200 OK\r\nContent-Length: 50\r\n\r\n{".to_string());
        let err = http("GET", port, "/json/version", Duration::from_millis(300)).unwrap_err();
        assert!(err.contains("did not finish its answer"), "{err}");
    }

    #[test]
    fn complete_answers_are_told_from_those_to_come() {
        assert_eq!(complete_answer(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}"), Some(Some((200, "{}".to_string()))));
        assert_eq!(complete_answer(b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\n\r\n{}"), None);
        assert_eq!(complete_answer(b"HTTP/1.1 200 OK\r\nContent-Len"), None);
        assert_eq!(complete_answer(b"SSH-2.0-OpenSSH\r\n\r\n"), Some(None));
        // No length told: the end of the connection ends it.
        assert_eq!(complete_answer(b"HTTP/1.1 200 OK\r\n\r\nbody"), None);
        assert_eq!(answer_of(b"HTTP/1.1 200 OK\r\n\r\nbody"), Some((200, "body".to_string())));
    }

    #[test]
    fn a_browser_that_answers_is_used_and_opens_the_page_only_when_no_tab_matches() {
        let version = ok(r#"{"Browser":"Chrome/131.0.0.0"}"#);
        let tabs = ok(r#"[{"type":"page","url":"http://localhost:3000/cart"}]"#);
        let data = Path::new("/nonexistent");
        // port_answers, version, list: a tab matches, so nothing is opened.
        let (port, seen) = serve_many(vec![ok("{}"), version.clone(), tabs.clone()]);
        let r = open_for_follow(None, port, data, "d", "localhost:3000", &|u| u.contains("localhost:3000"), Duration::from_millis(100));
        assert_eq!(r, Ok(Opened::AlreadyRunning));
        let lines: Vec<String> = seen.try_iter().collect();
        assert!(lines.iter().all(|l| !l.contains("/json/new")), "{lines:?}");
        // No tab matches: the page opens in a new tab.
        let (port, seen) = serve_many(vec![ok("{}"), version, tabs, ok("{}")]);
        let r = open_for_follow(None, port, data, "d", "http://localhost:4000", &|u| u.contains("4000"), Duration::from_millis(100));
        assert_eq!(r, Ok(Opened::AlreadyRunning));
        let lines: Vec<String> = seen.try_iter().collect();
        assert!(lines.last().is_some_and(|l| l.starts_with("PUT /json/new?http://localhost:4000 ")), "{lines:?}");
    }

    #[test]
    fn what_answers_that_is_not_chromium_is_told_and_opens_nothing() {
        let (port, seen) = serve_many(vec![ok("{}"), ok("<html>not a browser</html>")]);
        let r = open_for_follow(None, port, Path::new("/nonexistent"), "d", "localhost:3000", &|_| false, Duration::from_millis(100));
        assert!(r.unwrap_err().contains("not a Chromium browser"));
        assert!(seen.try_iter().all(|l| !l.contains("/json/new")));
    }

    #[test]
    fn on_windows_the_browser_gets_its_own_group_no_console_and_leaves_the_job() {
        assert_eq!(windows_flags(true), 0x0000_0200 | 0x0000_0008 | 0x0100_0000);
        assert_eq!(windows_flags(false), 0x0000_0200 | 0x0000_0008);
    }

    #[test]
    fn only_an_http_answer_counts() {
        assert!(is_http_response(b"HTTP/1.1 200 OK"));
        assert!(is_http_response(b"HTTP/1.0 404"));
        assert!(!is_http_response(b""));
        assert!(!is_http_response(b"SSH-2.0-OpenSSH"));
    }

    /// A server on a free loopback port that answers one request with `reply`.
    fn serve_once(reply: &'static [u8]) -> u16 {
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                let mut buf = [0u8; 256];
                let _ = s.read(&mut buf);
                let _ = s.write_all(reply);
            }
        });
        port
    }

    #[test]
    fn a_port_that_answers_http_is_found_and_one_that_does_not_is_not() {
        let port = serve_once(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}");
        assert!(wait_for_port(port, Duration::from_secs(5), Duration::from_millis(50)));
        // Something else on a port is not a browser.
        let port = serve_once(b"SSH-2.0-OpenSSH_9.0\r\n");
        assert!(!port_answers(port, Duration::from_millis(500)));
        // A port nobody listens on: bind and drop to get a free one.
        let free = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
        assert!(!wait_for_port(free, Duration::from_millis(200), Duration::from_millis(50)));
    }
}
