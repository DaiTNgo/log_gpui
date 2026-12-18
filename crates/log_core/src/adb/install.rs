//! Installing an APK on a device the way `adb install` does: the file is
//! streamed through the adb server to `package install` (`abb_exec:` or
//! `exec:cmd`), whose answer is `Success` or `Failure [INSTALL_FAILED_…]`.
//! Android 6 and older have neither service: the file is pushed to
//! `/data/local/tmp` and `pm install` runs on it.

use std::future::Future;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::shell;
use super::sync;
use super::wire::AdbServer;
use crate::remote::shell_quote;

/// Bytes of the APK written to the socket at a time (also the progress step).
const CHUNK: usize = 64 * 1024;

/// How often a wait looks at `stop`.
const STOP_POLL: Duration = Duration::from_millis(100);

/// Installs `local` on the device `serial`. `Ok("Installed")` when the device
/// says `Success`; `Err` with the device's reason otherwise (for
/// `Failure [INSTALL_FAILED_X: detail]` the text inside the brackets). A
/// connection that breaks is `Err("adb connection: …")`; `stop` turned on
/// closes the socket and gives `Err("Cancelled")`. `progress(sent, total)`
/// counts the bytes of the file sent.
pub async fn install(
    server: &AdbServer,
    serial: &str,
    features: &[String],
    local: &Path,
    progress: &(dyn Fn(u64, u64) + Sync),
    stop: &AtomicBool,
) -> Result<String, String> {
    let has = |name: &str| features.iter().any(|f| f == name);
    if has("abb_exec") || has("cmd") {
        let size = tokio::fs::metadata(local).await.map_err(|e| unreadable(local, &e))?.len();
        let service = if has("abb_exec") {
            format!("abb_exec:package\0install\0-r\0-S\0{size}")
        } else {
            format!("exec:cmd package install -r -S {size}")
        };
        streamed(server, serial, &service, local, size, progress, stop).await
    } else {
        pushed(server, serial, has("shell_v2"), local, progress, stop).await
    }
}

fn unreadable(local: &Path, e: &std::io::Error) -> String {
    format!("Cannot read {}: {e}", local.display())
}

fn cancelled() -> String {
    "Cancelled".to_string()
}

fn broken(e: impl std::fmt::Display) -> String {
    format!("adb connection: {e}")
}

/// `fut`'s output, or `None` once `stop` is on (looked at every `STOP_POLL`).
async fn unless_stopped<T>(stop: &AtomicBool, fut: impl Future<Output = T>) -> Option<T> {
    if stop.load(Ordering::Relaxed) {
        return None;
    }
    tokio::pin!(fut);
    loop {
        tokio::select! {
            out = &mut fut => return Some(out),
            _ = tokio::time::sleep(STOP_POLL) => {
                if stop.load(Ordering::Relaxed) {
                    return None;
                }
            }
        }
    }
}

/// Streams the file to an `exec:`-style service and reads the answer until
/// the device closes the socket.
async fn streamed(
    server: &AdbServer,
    serial: &str,
    service: &str,
    local: &Path,
    size: u64,
    progress: &(dyn Fn(u64, u64) + Sync),
    stop: &AtomicBool,
) -> Result<String, String> {
    let mut file = tokio::fs::File::open(local).await.map_err(|e| unreadable(local, &e))?;
    let mut conn = unless_stopped(stop, server.transport(serial)).await.ok_or_else(cancelled)?.map_err(|e| e.to_string())?;
    unless_stopped(stop, conn.send(service)).await.ok_or_else(cancelled)?.map_err(|e| e.to_string())?;
    let mut stream = conn.into_stream();

    progress(0, size);
    let mut buf = vec![0u8; CHUNK];
    let mut sent = 0u64;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(cancelled());
        }
        let n = file.read(&mut buf).await.map_err(|e| unreadable(local, &e))?;
        if n == 0 {
            break;
        }
        unless_stopped(stop, stream.write_all(&buf[..n])).await.ok_or_else(cancelled)?.map_err(broken)?;
        sent += n as u64;
        progress(sent, size);
    }

    let mut answer = Vec::new();
    unless_stopped(stop, stream.read_to_end(&mut answer)).await.ok_or_else(cancelled)?.map_err(broken)?;
    if answer.is_empty() {
        return Err(broken("the device closed the connection without an answer"));
    }
    parse_answer(&String::from_utf8_lossy(&answer))
}

/// The fallback: push the file, `pm install -r` it, remove it whatever the
/// outcome. Pushing is the whole progress bar.
async fn pushed(
    server: &AdbServer,
    serial: &str,
    v2: bool,
    local: &Path,
    progress: &(dyn Fn(u64, u64) + Sync),
    stop: &AtomicBool,
) -> Result<String, String> {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let remote = format!("/data/local/tmp/log-nsh-{}-{nanos}.apk", std::process::id());
    let outcome = push_and_install(server, serial, local, &remote, v2, progress, stop).await;
    // Whatever happened, a half-pushed or installed copy is not left behind.
    let _ = shell::run(server, serial, &format!("rm -f {}", shell_quote(&remote)), v2).await;
    outcome
}

async fn push_and_install(
    server: &AdbServer,
    serial: &str,
    local: &Path,
    remote: &str,
    v2: bool,
    progress: &(dyn Fn(u64, u64) + Sync),
    stop: &AtomicBool,
) -> Result<String, String> {
    sync::push(server, serial, local, remote, progress, stop).await?;
    let command = format!("pm install -r {}", shell_quote(remote));
    let out = unless_stopped(stop, shell::run(server, serial, &command, v2))
        .await
        .ok_or_else(cancelled)?
        .map_err(|e| e.to_string())?;
    let mut text = out.stdout_text();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    match parse_answer(&text) {
        Err(m) if m == NO_ANSWER => match out.status {
            Some(code) if code != 0 => Err(format!("pm install failed (exit {code})")),
            _ => Err(m),
        },
        other => other,
    }
}

const NO_ANSWER: &str = "The device gave no answer";

/// What `package install` printed: `Success` is `Ok("Installed")`; the
/// `Failure [REASON: detail]` line gives `REASON: detail`; any other text is
/// the reason as it is, trimmed.
fn parse_answer(text: &str) -> Result<String, String> {
    if text.lines().any(|l| l.trim() == "Success") {
        return Ok("Installed".to_string());
    }
    if let Some(line) = text.lines().map(str::trim).find(|l| l.starts_with("Failure")) {
        if let (Some(open), Some(close)) = (line.find('['), line.rfind(']')) {
            if open < close {
                return Err(line[open + 1..close].trim().to_string());
            }
        }
        return Err(line.to_string());
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        Err(NO_ANSWER.to_string())
    } else {
        Err(trimmed.to_string())
    }
}

/// The short hint for a reason a setting of the phone or its maker causes,
/// matched on the `INSTALL_FAILED_…` code at the start of `reason`; `None` for
/// the others (nothing is guessed from the model).
pub fn hint(reason: &str) -> Option<&'static str> {
    let code = reason.trim().trim_start_matches('[').split(|c: char| c == ':' || c.is_whitespace() || c == ']').next()?;
    match code {
        "INSTALL_FAILED_USER_RESTRICTED" => Some("On Xiaomi, turn on Developer options \u{203a} Install via USB"),
        "INSTALL_FAILED_VERSION_DOWNGRADE" => Some("A newer version is installed: uninstall it first"),
        "INSTALL_FAILED_UPDATE_INCOMPATIBLE" => Some("Signed with another key: uninstall it first"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn success_is_installed() {
        assert_eq!(parse_answer("Success\n"), Ok("Installed".to_string()));
        // Old `pm` prints the package line first.
        assert_eq!(parse_answer("\tpkg: /data/local/tmp/a.apk\nSuccess\n"), Ok("Installed".to_string()));
    }

    #[test]
    fn failure_gives_the_text_in_brackets() {
        assert_eq!(
            parse_answer("Failure [INSTALL_FAILED_VERSION_DOWNGRADE: Downgrade detected: Update version code 1 is older than current 2]\n"),
            Err("INSTALL_FAILED_VERSION_DOWNGRADE: Downgrade detected: Update version code 1 is older than current 2".to_string())
        );
        assert_eq!(parse_answer("Failure [INSTALL_FAILED_USER_RESTRICTED]\n"), Err("INSTALL_FAILED_USER_RESTRICTED".to_string()));
        // The package line before it does not matter.
        assert_eq!(
            parse_answer("\tpkg: /data/local/tmp/a.apk\nFailure [INSTALL_FAILED_OLDER_SDK]\n"),
            Err("INSTALL_FAILED_OLDER_SDK".to_string())
        );
    }

    #[test]
    fn an_answer_without_brackets_is_given_trimmed() {
        assert_eq!(parse_answer("  Error: Unknown option -S\n"), Err("Error: Unknown option -S".to_string()));
        assert_eq!(parse_answer("Failure without a reason\n"), Err("Failure without a reason".to_string()));
        assert_eq!(parse_answer("\n"), Err(NO_ANSWER.to_string()));
    }

    #[test]
    fn hints_for_what_a_setting_causes() {
        assert_eq!(
            hint("INSTALL_FAILED_USER_RESTRICTED: Install canceled by user"),
            Some("On Xiaomi, turn on Developer options \u{203a} Install via USB")
        );
        assert_eq!(hint("INSTALL_FAILED_VERSION_DOWNGRADE"), Some("A newer version is installed: uninstall it first"));
        assert_eq!(
            hint("INSTALL_FAILED_UPDATE_INCOMPATIBLE: Package x signatures do not match"),
            Some("Signed with another key: uninstall it first")
        );
    }

    #[test]
    fn no_hint_for_other_reasons() {
        assert_eq!(hint("INSTALL_FAILED_OLDER_SDK: Requires newer sdk"), None);
        assert_eq!(hint("Cancelled"), None);
        assert_eq!(hint(""), None);
        // Only the code at the start counts.
        assert_eq!(hint("Error: INSTALL_FAILED_USER_RESTRICTED"), None);
    }
}
