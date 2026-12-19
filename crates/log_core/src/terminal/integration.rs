//! Starting the user's shell with shell integration (openspec change
//! `terminal-log-space`, decision D5).
//!
//! The app adds the OSC 133 and OSC 7 marks itself, without editing a file
//! of the user's: zsh reads its files through `ZDOTDIR`, bash through
//! `--rcfile`, PowerShell through a dot-sourced script. Each script reads
//! the user's own files first, as the shell would have.

use std::io;
use std::path::{Path, PathBuf};

/// The shells the app knows how to mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKind {
    Zsh,
    Bash,
    /// fish 4.0 and later mark the prompt and the output themselves.
    Fish,
    PowerShell,
    /// Any other shell: no marks are added; each line runs on its own when
    /// none arrive.
    Other,
}

impl ShellKind {
    pub fn of(program: &str) -> ShellKind {
        // Either slash: a Windows path is also named on other systems (tests).
        let file = program.rsplit(['/', '\\']).next().unwrap_or(program).to_ascii_lowercase();
        let name = file.strip_suffix(".exe").unwrap_or(&file);
        match name {
            "zsh" => ShellKind::Zsh,
            "bash" => ShellKind::Bash,
            "fish" => ShellKind::Fish,
            "pwsh" | "powershell" => ShellKind::PowerShell,
            _ => ShellKind::Other,
        }
    }
}

/// What to start for a shell: the program, its arguments and the
/// environment to add to the user's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub kind: ShellKind,
}

const ZSHENV: &str = include_str!("shell/zshenv");
const ZPROFILE: &str = include_str!("shell/zprofile");
const ZSHRC: &str = include_str!("shell/zshrc");
const ZLOGIN: &str = include_str!("shell/zlogin");
const BASHRC: &str = include_str!("shell/bashrc");
const PWSH: &str = include_str!("shell/pwsh.ps1");

/// The user's login shell: `$SHELL`, else the user database (Unix); `pwsh`,
/// else Windows PowerShell 5.1 (Windows).
pub fn login_shell() -> String {
    #[cfg(unix)]
    {
        if let Some(shell) = std::env::var_os("SHELL").filter(|s| !s.is_empty()) {
            return shell.to_string_lossy().into_owned();
        }
        if let Some(shell) = passwd_shell() {
            return shell;
        }
        "/bin/sh".to_string()
    }
    #[cfg(windows)]
    {
        if on_path("pwsh.exe") { "pwsh.exe".to_string() } else { "powershell.exe".to_string() }
    }
}

#[cfg(unix)]
fn passwd_shell() -> Option<String> {
    // SAFETY: `getpwuid` returns a pointer into static storage (or null);
    // the string is copied before anything else is called.
    unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if pw.is_null() || (*pw).pw_shell.is_null() {
            return None;
        }
        let shell = std::ffi::CStr::from_ptr((*pw).pw_shell).to_string_lossy().into_owned();
        if shell.is_empty() { None } else { Some(shell) }
    }
}

#[cfg(windows)]
fn on_path(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(name).is_file()))
}

/// The files of the integration, written under `support_dir` (once, and again
/// when they differ), and how to start `shell` with them.
pub fn launch(shell: &str, support_dir: &Path) -> io::Result<Launch> {
    let kind = ShellKind::of(shell);
    let mut launch = Launch { program: shell.to_string(), args: Vec::new(), env: Vec::new(), kind };
    match kind {
        ShellKind::Zsh => {
            let dir = support_dir.join("zsh");
            write_if_changed(&dir.join(".zshenv"), ZSHENV)?;
            write_if_changed(&dir.join(".zprofile"), ZPROFILE)?;
            write_if_changed(&dir.join(".zshrc"), ZSHRC)?;
            write_if_changed(&dir.join(".zlogin"), ZLOGIN)?;
            if let Some(user) = std::env::var_os("ZDOTDIR").filter(|z| !z.is_empty()) {
                launch.env.push(("LOG_USER_ZDOTDIR".into(), user.to_string_lossy().into_owned()));
            }
            launch.env.push(("ZDOTDIR".into(), dir.to_string_lossy().into_owned()));
            launch.args = vec!["-l".into(), "-i".into()];
        }
        ShellKind::Bash => {
            let file = support_dir.join("bash").join("bashrc");
            write_if_changed(&file, BASHRC)?;
            launch.args = vec!["--rcfile".into(), file.to_string_lossy().into_owned(), "-i".into()];
            // macOS's bash 3.2 says it is deprecated at every start.
            launch.env.push(("BASH_SILENCE_DEPRECATION_WARNING".into(), "1".into()));
        }
        ShellKind::Fish => {
            launch.args = vec!["-l".into(), "-i".into()];
        }
        ShellKind::PowerShell => {
            let file = support_dir.join("pwsh").join("integration.ps1");
            write_if_changed(&file, PWSH)?;
            let quoted = file.to_string_lossy().replace('\'', "''");
            launch.args = vec!["-NoLogo".into(), "-NoExit".into(), "-Command".into(), format!(". '{quoted}'")];
        }
        ShellKind::Other => {
            launch.args = vec!["-i".into()];
        }
    }
    launch.env.push(("TERM".into(), "xterm-256color".into()));
    launch.env.push(("LOG_VIEWER_TERMINAL".into(), "1".into()));
    launch.env.extend(no_pager());
    Ok(launch)
}

/// No pager: `git log`, `man` and the like print their text, which is the
/// log, instead of opening `less` (a full-screen program the panel cannot
/// draw). `GIT_PAGER` wins over git's `core.pager`; the user's rc file may
/// still set its own.
fn no_pager() -> [(String, String); 3] {
    ["PAGER", "GIT_PAGER", "MANPAGER"].map(|name| (name.to_string(), "cat".to_string()))
}

/// `<shell> -c '<line>'` for a shell that gives no marks: the line runs on
/// its own, in a pty of its own.
pub fn one_line(shell: &str, line: &str) -> Launch {
    let kind = ShellKind::of(shell);
    let args = match kind {
        ShellKind::PowerShell => vec!["-NoLogo".into(), "-Command".into(), line.to_string()],
        _ => vec!["-c".into(), line.to_string()],
    };
    Launch {
        program: shell.to_string(),
        args,
        env: [("TERM".into(), "xterm-256color".into()), ("LOG_VIEWER_TERMINAL".into(), "1".into())].into_iter().chain(no_pager()).collect(),
        kind,
    }
}

fn write_if_changed(path: &PathBuf, text: &str) -> io::Result<()> {
    if std::fs::read_to_string(path).is_ok_and(|have| have == text) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    crate::fs_util::write_atomic(path, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kind_comes_from_the_program_name() {
        assert_eq!(ShellKind::of("/bin/zsh"), ShellKind::Zsh);
        assert_eq!(ShellKind::of("/usr/local/bin/bash"), ShellKind::Bash);
        assert_eq!(ShellKind::of("/opt/homebrew/bin/fish"), ShellKind::Fish);
        assert_eq!(ShellKind::of(r"C:\Program Files\PowerShell\7\pwsh.exe"), ShellKind::PowerShell);
        assert_eq!(ShellKind::of("powershell.exe"), ShellKind::PowerShell);
        assert_eq!(ShellKind::of("/usr/bin/nu"), ShellKind::Other);
    }

    #[test]
    fn a_zsh_launch_writes_its_files_and_points_zdotdir_at_them() {
        let dir = tempfile::tempdir().unwrap();
        let l = launch("/bin/zsh", dir.path()).unwrap();
        let zdotdir = l.env.iter().find(|(k, _)| k == "ZDOTDIR").unwrap().1.clone();
        for f in [".zshenv", ".zprofile", ".zshrc", ".zlogin"] {
            assert!(Path::new(&zdotdir).join(f).is_file(), "{f}");
        }
        assert_eq!(l.args, ["-l", "-i"]);
    }

    #[test]
    fn a_bash_launch_reads_the_rcfile_of_the_app() {
        let dir = tempfile::tempdir().unwrap();
        let l = launch("/bin/bash", dir.path()).unwrap();
        assert_eq!(l.args[0], "--rcfile");
        assert!(Path::new(&l.args[1]).is_file());
    }

    #[test]
    fn the_shell_has_no_pager() {
        let dir = tempfile::tempdir().unwrap();
        for l in [launch("/bin/zsh", dir.path()).unwrap(), launch("/bin/bash", dir.path()).unwrap(), one_line("/bin/sh", "git log")] {
            for name in ["PAGER", "GIT_PAGER", "MANPAGER"] {
                assert!(l.env.iter().any(|(k, v)| k == name && v == "cat"), "{name} in {:?}", l.env);
            }
        }
    }

    #[test]
    fn one_line_runs_through_dash_c() {
        let l = one_line("/bin/sh", "ls -l");
        assert_eq!(l.args, ["-c", "ls -l"]);
    }
}
