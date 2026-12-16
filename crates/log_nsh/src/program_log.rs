//! "Follow output of a program…" (change `this-computer`): the words and
//! rules apart from the window. The app runs no command on this computer; it
//! shows the user a command to run in their own terminal that writes the
//! program's output to a file, and follows that file, which may not exist yet.
//!
//! What is here: the file's default path, the sample command per platform,
//! the hint about buffered output, the "Waiting for <path>" words of a tab,
//! and whether the dock's filter finds the This Computer row.

use crate::picker::Platform;
use std::path::{Path, PathBuf};

/// The default file under the Project's folder: `<Project>/logs/program.log`.
const DEFAULT_REL: [&str; 2] = ["logs", "program.log"];

/// What the dialog says about programs that hold their output back (one sentence).
pub const BUFFER_HINT: &str = "A program may keep its output until it has a full block when it writes to a pipe, so lines arrive late (Python needs -u).";

/// The Project's folder: the one that holds `.logviewer/`, at or above the
/// first file's folder of the shown Log Space, else at or above `cwd` (the
/// folder the app was started in). None when neither is in a Project.
pub fn project_root(first_file: Option<&Path>, cwd: Option<&Path>) -> Option<PathBuf> {
    let starts = [first_file.and_then(Path::parent), cwd];
    starts.into_iter().flatten().filter(|d| d.is_absolute()).find_map(|d| d.ancestors().find(|a| a.join(".logviewer").is_dir()).map(Path::to_path_buf))
}

/// The path the dialog starts with: `<Project>/logs/program.log`, or
/// `~/logs/program.log` when there is no Project.
pub fn default_path(project: Option<&Path>) -> String {
    match project {
        Some(root) => root.join(DEFAULT_REL[0]).join(DEFAULT_REL[1]).display().to_string(),
        None => format!("~/{}/{}", DEFAULT_REL[0], DEFAULT_REL[1]),
    }
}

/// Characters a path can have in a shell word without quotes.
fn plain(c: char) -> bool {
    c.is_ascii_alphanumeric() || "/._-+,:@%=".contains(c)
}

/// `path` as one word of sh/bash/zsh: as it is when it needs no quotes,
/// else in single quotes (a leading `~/` stays outside them, so it still
/// means the home folder).
fn sh_word(path: &str) -> String {
    if path == "~" {
        return path.to_string();
    }
    let (tilde, rest) = match path.strip_prefix("~/") {
        Some(rest) => ("~/", rest),
        None => ("", path),
    };
    if rest.chars().all(plain) {
        return path.to_string();
    }
    format!("{tilde}'{}'", rest.replace('\'', "'\\''"))
}

/// `path` as one word of PowerShell: as it is when it needs no quotes,
/// else in single quotes (a `'` is doubled).
fn ps_word(path: &str) -> String {
    if path.chars().all(|c| plain(c) || c == '~' || c == '\\') {
        return path.to_string();
    }
    format!("'{}'", path.replace('\'', "''"))
}

/// The command to run in the user's terminal so the output of
/// `<your command>` (stdout and stderr) goes to `path` and still shows in the
/// terminal. The app never runs it.
///
/// macOS and Linux: `<your command> 2>&1 | tee -a <file>` (`-a` keeps the
/// lines of earlier runs; without it each run starts the file again, which the
/// app shows as a Break "truncated").
///
/// Windows: a PowerShell pipeline that writes UTF-8 (`>` and `Tee-Object` of
/// Windows PowerShell 5.1 write UTF-16, which the app does not read) and
/// still prints each line.
// UNVERIFIED on Windows: written for PowerShell 7 and 5.1 but never run on
// either (task 4.3 of `this-computer` asks for a try on the Windows 11 Cloud
// PC before the words are final). What it relies on, to check there:
//  - `"$_"` turns an error record of `2>&1` into its plain message (5.1 would
//    otherwise write "NativeCommandError" decoration into the file);
//  - `Add-Content -Encoding UTF8` writes UTF-8 in both (5.1 adds a BOM to a
//    new file, which the app drops; 7 writes none);
//  - `-Path` takes `~` and a quoted path with spaces, and the console still
//    shows each line through the first `$_`.
pub fn sample_command(p: Platform, path: &str) -> String {
    let path = path.trim();
    match p {
        Platform::Windows => {
            let file = if path.is_empty() { "<file>".to_string() } else { ps_word(path) };
            format!("<your command> 2>&1 | ForEach-Object {{ \"$_\" }} | ForEach-Object {{ $_; Add-Content -Path {file} -Value $_ -Encoding UTF8 }}")
        }
        Platform::MacOs | Platform::Linux => {
            let file = if path.is_empty() { "<file>".to_string() } else { sh_word(path) };
            format!("<your command> 2>&1 | tee -a {file}")
        }
    }
}

/// What a tab says while its file is not there yet: "Waiting for ~/app/logs/flutter.log".
pub fn waiting_text(path: &str) -> String {
    format!("Waiting for {path}")
}

/// Whether the Devices dock's filter finds the This Computer row (`name`: "This Mac"):
/// every word typed is in its name, ignoring letter case; nothing typed finds it.
pub fn matches_filter(name: &str, q: &str) -> bool {
    let hay = name.to_lowercase();
    q.to_lowercase().split_whitespace().all(|w| hay.contains(w))
}

/// The file to follow from what was typed: `~` is the home folder. None when
/// it is empty or not a full path (the app's own folder is not where the user's
/// terminal is, so a short path would follow another file than the one meant).
pub fn followed_path(typed: &str) -> Option<PathBuf> {
    let t = typed.trim();
    if t.is_empty() {
        return None;
    }
    let p = crate::picker::expand(t);
    p.is_absolute().then_some(p)
}
