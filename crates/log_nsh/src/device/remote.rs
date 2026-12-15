//! What goes over the network: the [`Remote`] trait, its values, and the
//! one the app uses ([`set_remote`], [`remote`]).

use super::*;
use log_core::glob::{self, Glob};
use log_core::live::SourceHandle;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, oneshot};


/// A file or folder on a Device.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    /// Seconds since the epoch.
    pub modified: Option<u64>,
}

/// What happens while a Device connects.
pub enum ConnEvent {
    /// A step done or under way (`Reached 10.20.4.12:22`).
    Step(String),
    /// The Device asks questions (a one-time code, a password); `None` cancels.
    Ask { title: String, prompts: Vec<(String, bool)>, reply: oneshot::Sender<Option<Vec<String>>> },
    /// A host key never seen before: trust it?
    HostKey { fingerprint: String, reply: oneshot::Sender<bool> },
    /// Connected, with the round trip in ms when measured.
    Ready(Option<u64>),
    Failed(String),
}

/// What is sent to a Shell.
pub enum ShellIn {
    Data(Vec<u8>),
    Resize(u32, u32),
    Close,
}

/// An interactive shell on a Device: what it prints, what it is sent, and
/// the process id of the shell (0 until known), to find its folder.
pub struct Shell {
    pub output: mpsc::UnboundedReceiver<Vec<u8>>,
    pub input: mpsc::UnboundedSender<ShellIn>,
    pub pid: Arc<AtomicU32>,
}

/// Everything the Device tab does over the network. The calls other than
/// `connect` block: call them from `blocking`.
pub trait Remote: Send + Sync {
    /// Starts connecting; what happens comes on `events`, ending with `Ready` or `Failed`.
    fn connect(&self, d: &Device, events: mpsc::UnboundedSender<ConnEvent>);
    fn disconnect(&self, d: &Device);
    fn list(&self, d: &Device, dir: &str) -> Result<Vec<FileEntry>, String>;
    fn mkdir(&self, d: &Device, path: &str) -> Result<(), String>;
    fn delete(&self, d: &Device, path: &str, is_dir: bool) -> Result<(), String>;
    /// Renames the file or folder `from` to `to` (full paths on the Device).
    /// A `to` already there is an error: nothing is ever overwritten.
    fn rename(&self, d: &Device, from: &str, to: &str) -> Result<(), String> {
        let _ = (from, to);
        Err(format!("{} cannot rename files", d.name))
    }
    fn upload(&self, d: &Device, local: &Path, remote: &str, progress: &(dyn Fn(u64, u64) + Sync)) -> Result<(), String>;
    /// Reads the file `remote` of the Device into `out`, from its first
    /// byte to its last. An error (the file is not there, the connection
    /// dropped halfway) may leave a part of it written.
    fn read_file(&self, d: &Device, remote: &str, out: &mut dyn std::io::Write, progress: &(dyn Fn(u64, u64) + Sync)) -> Result<(), String>;
    /// Saves the file `remote` of the Device at `local`, whole or not at
    /// all: Download, Open in full and Open a copy. The bytes go to a
    /// temporary `.part` file next to `local`, renamed once every byte is
    /// there; a read that fails leaves `local` as it was (not there, or the
    /// old file) and no `.part` file. The same for every Remote.
    fn download(&self, d: &Device, remote: &str, local: &Path, progress: &(dyn Fn(u64, u64) + Sync)) -> Result<(), String> {
        if let Some(dir) = local.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        // No flush to disk: a copy that can be read again.
        log_core::fs_util::write_whole_with(local, |out| self.read_file(d, remote, out, progress).map_err(std::io::Error::other)).map_err(|e: std::io::Error| e.to_string())
    }
    fn shell(&self, d: &Device, cols: u32, rows: u32) -> Result<Shell, String>;
    /// The folder the shell `pid` is in.
    fn shell_cwd(&self, d: &Device, pid: u32) -> Option<String>;
    /// Runs `command` on the Device (no terminal, its input closed), handing
    /// what it prints to `out` as it comes; then its exit status (`None`
    /// when it was killed or the connection dropped). The Terminal's `!`.
    ///
    /// `stop` turned on (a Stop, its tab closed, the run no longer wanted):
    /// the command is ended on the Device (asked to stop, then its channel
    /// closed) and this returns soon after, with `Ok(None)`. It is looked at
    /// while the command prints nothing too.
    fn exec(&self, d: &Device, command: &str, stop: &AtomicBool, out: &mut dyn FnMut(ExecOut)) -> Result<Option<u32>, String> {
        let _ = (command, stop, out);
        Err(format!("{} cannot run commands", d.name))
    }

    /// Follows a file, or runs a command, on the Device as a Live source:
    /// what it reads comes on the handle. `window` is the Live Window.
    fn follow(&self, _d: &Device, _what: &Follow, _window: usize) -> Result<SourceHandle, String> {
        Err("This Device cannot follow files".into())
    }

    /// Like [`Remote::follow`], a Remote File read from its Starting Time
    /// `start` (a span such as `1h`, or a time on the file's clock; None:
    /// its newest lines). A command has none.
    fn follow_from(&self, d: &Device, what: &Follow, window: usize, start: Option<&str>) -> Result<SourceHandle, String> {
        let _ = start;
        self.follow(d, what, window)
    }

    /// The size of each file of `paths` on the Device and when it last
    /// changed (seconds since the epoch, when known), in the order of
    /// `paths`; None for one that is not there. Nothing is read: one batch
    /// over the connection the Device already has, for the New Lines Sign
    /// (`live::new_lines`). Err: the Device could not be asked (each file
    /// then counts as not known, not as gone).
    fn stat_many(&self, d: &Device, paths: &[String]) -> Result<Vec<Option<FileStat>>, String> {
        let _ = paths;
        Err(format!("{} cannot tell the sizes of its files", d.name))
    }
}

/// A file's size in bytes and when it last changed (seconds since the
/// epoch, when known): [`Remote::stat_many`].
pub type FileStat = (u64, Option<u64>);

/// A piece of what a command run with [`Remote::exec`] prints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExecOut {
    Stdout(Vec<u8>),
    Stderr(Vec<u8>),
}

/// What a Live Log Space follows on a Device.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Follow {
    /// A file, by its path on the Device.
    File(String),
    /// A Remote Command (`kubectl logs -f worker`): its output is the log.
    Command(String),
    /// A tab of a Device Browser (openspec browser-console), by its URL when
    /// it was followed (`SourceSpec::BrowserTab::url`): its Browser Console is
    /// the log. Read through the Device's browser hub (`devices::browser`),
    /// never through [`Remote`].
    Tab(String),
    /// A URL Pattern on the tabs of a Device Browser (as written, without a
    /// scheme): the Browser Console of every tab that matches is the log.
    UrlPattern(String),
}

impl Follow {
    /// Whether it is a Browser Console source (a tab or a URL Pattern).
    pub fn is_browser(&self) -> bool {
        matches!(self, Follow::Tab(_) | Follow::UrlPattern(_))
    }

    /// Whether it has no file to read again: a Remote Command or a Browser
    /// Console source. It reads while a tab of its Log Space is open, keeps
    /// no older lines to Load more, and has no file to Download.
    pub fn is_stream(&self) -> bool {
        matches!(self, Follow::Command(_)) || self.is_browser()
    }

    /// What it is followed by: the path, the command, the tab's URL or the
    /// URL Pattern.
    pub fn key(&self) -> &str {
        match self {
            Follow::File(s) | Follow::Command(s) | Follow::Tab(s) | Follow::UrlPattern(s) => s,
        }
    }
}

static REMOTE: Mutex<Option<Arc<dyn Remote>>> = Mutex::new(None);

/// Sets what the Device tab connects with (tests give a [`FakeRemote`]).
pub fn set_remote(r: Arc<dyn Remote>) {
    *REMOTE.lock().unwrap() = Some(r);
}

pub fn remote() -> Arc<dyn Remote> {
    REMOTE.lock().unwrap().get_or_insert_with(|| Arc::new(SshRemote::new()) as Arc<dyn Remote>).clone()
}

/// The files of `dir` that a glob (the last part of `path`) picks.
pub fn glob_picks(path: &str, entries: &[FileEntry]) -> Vec<String> {
    let pat = Glob::new(&path[dir_of(path).len()..]);
    entries.iter().filter(|e| !e.is_dir && pat.is_match(&e.name)).map(|e| e.name.clone()).collect()
}

/// A Live Glob's files when at most `cap` are read at once: the newest-changed
/// win (then by name); also how many more match and wait.
pub fn glob_newest(path: &str, entries: &[FileEntry], cap: usize) -> (Vec<String>, usize) {
    let pat = Glob::new(&path[dir_of(path).len()..]);
    let mut v: Vec<&FileEntry> = entries.iter().filter(|e| !e.is_dir && pat.is_match(&e.name)).collect();
    v.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.name.cmp(&b.name)));
    let waiting = v.len().saturating_sub(cap);
    (v.into_iter().take(cap).map(|e| e.name.clone()).collect(), waiting)
}

pub fn is_glob(path: &str) -> bool {
    glob::is_glob(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glob_reads_its_newest_files_first() {
        let e = |n: &str, m: u64| FileEntry { name: n.into(), is_dir: false, size: 1, modified: Some(m) };
        let v = vec![e("a.log", 1), e("b.log", 3), e("c.txt", 9), e("d.log", 2)];
        assert_eq!(glob_newest("/var/log/*.log", &v, 2), (vec!["b.log".to_string(), "d.log".to_string()], 1));
        assert_eq!(glob_newest("/var/log/*.log", &v, 50).1, 0);
    }
}
