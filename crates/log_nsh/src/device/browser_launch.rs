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
/// by default; this says it).
pub fn launch_args(port: u16, profile: &Path) -> Vec<OsString> {
    let mut user_data = OsString::from("--user-data-dir=");
    user_data.push(profile);
    vec![
        OsString::from(format!("--remote-debugging-port={port}")),
        OsString::from("--remote-debugging-address=127.0.0.1"),
        user_data,
        OsString::from("--no-first-run"),
        OsString::from("--no-default-browser-check"),
    ]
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
/// used as it is. Err: what to tell the user. Blocking.
pub fn open_browser(over: Option<&str>, port: u16, data: &Path, device_id: &str, wait: Duration) -> Result<Opened, String> {
    if port_answers(port, Duration::from_millis(500)) {
        return Ok(Opened::AlreadyRunning);
    }
    let program = find_browser(over, Platform::current(), &BrowserEnv::read(), &|p| p.is_file())?;
    let profile = profile_dir(data, device_id);
    std::fs::create_dir_all(&profile).map_err(|e| format!("Could not make the browser profile folder {}: {e}", profile.display()))?;
    let pid = spawn_detached(&program, &launch_args(port, &profile)).map_err(|e| format!("Could not start {}: {e}", program.display()))?;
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
        let args = launch_args(9222, Path::new("/data/browser-profiles/chrome-dev"));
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
        let args = launch_args(9333, Path::new("/Users/me/Library/Application Support/log_nsh/browser-profiles/x"));
        assert_eq!(args[2], OsString::from("--user-data-dir=/Users/me/Library/Application Support/log_nsh/browser-profiles/x"));
        assert_eq!(args[0], OsString::from("--remote-debugging-port=9333"));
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
