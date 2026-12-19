//! What goes over the network: the [`Remote`] trait, its values, and the
//! one the app uses ([`set_remote`], [`remote`]).

pub use log_core::live::remote::ResumeFrom;
use super::*;
use log_core::glob::{self, Glob};
use log_core::live::SourceHandle;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, oneshot};
use std::future::Future;
use std::pin::Pin;
use log_core::adb::Found;


/// A file or folder on a Device.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct FileEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    /// Seconds since the epoch.
    pub modified: Option<u64>,
    /// The permission bits (`0o7777`), when the Device tells them.
    pub perm: Option<u32>,
    /// The owner's name, or its uid when no name is known.
    pub owner: Option<String>,
    pub group: Option<String>,
    /// Where a symlink points; None: not a link.
    pub link: Option<String>,
    /// A symlink that leads nowhere.
    pub broken: bool,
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

/// A command that keeps reading what it is sent, on a terminal: the
/// Terminal's own shell on a Device ([`Remote::pipe`]). What it prints comes
/// on `output`, as one stream (a pseudo-terminal); the channel closing (the command
/// ended, the connection dropped) ends `output`. `ShellIn::Close` ends it.
pub struct Pipe {
    pub output: mpsc::UnboundedReceiver<ExecOut>,
    pub input: mpsc::UnboundedSender<ShellIn>,
}

/// What `adb pair` came to when it worked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paired {
    /// "Paired with 192.168.1.23".
    pub said: String,
    /// The address and port to connect to, found by mDNS (the server's `host:mdns:services`) once paired;
    /// None: the device did not advertise it in time.
    pub connect: Option<(String, u16)>,
}

/// What pairing came to when it did not work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairError {
    /// The program is not the running server's version: this is the question to put first.
    Ask(String),
    Failed(String),
}

/// Everything the Device tab does over the network. The calls other than
/// `connect` block: call them from `blocking`.
pub trait Remote: Send + Sync {
    /// Starts connecting; what happens comes on `events`, ending with `Ready` or `Failed`.
    fn connect(&self, d: &Device, events: mpsc::UnboundedSender<ConnEvent>);
    fn disconnect(&self, d: &Device);
    /// Test, for a Device as the form holds it (saved or not): reaches it and
    /// signs in (SSH, through its Jump Servers) or reads its state (ADB), runs
    /// nothing and leaves nothing open or saved. Its questions (a host key, a
    /// password or passphrase, never kept) come on `events` as in
    /// [`Remote::connect`], which gets no `Ready` or `Failed` here. Ok: what
    /// it found ("Signed in as pi", "Pixel 7 · device"); Err: the step that
    /// failed ("No answer from 10.0.0.5:22"). Blocks: call it from `blocking`.
    fn probe(&self, d: &Device, events: mpsc::UnboundedSender<ConnEvent>) -> Result<String, String> {
        let _ = events;
        Err(format!("{} cannot be tested", d.name))
    }
    fn list(&self, d: &Device, dir: &str) -> Result<Vec<FileEntry>, String>;
    fn mkdir(&self, d: &Device, path: &str) -> Result<(), String>;
    fn delete(&self, d: &Device, path: &str, is_dir: bool) -> Result<(), String>;
    /// Renames the file or folder `from` to `to` (full paths on the Device).
    /// A `to` already there is an error: nothing is ever overwritten.
    fn rename(&self, d: &Device, from: &str, to: &str) -> Result<(), String> {
        let _ = (from, to);
        Err(format!("{} cannot rename files", d.name))
    }
    /// Writes the file `local` of this computer to `remote` on the Device,
    /// whole or not at all (openspec device-files-transfer, "Upload không
    /// làm hỏng file đang có"): the bytes go to a hidden `.part` file next
    /// to `remote`, which takes the name once every byte is there, so a file
    /// already at `remote` stays as it was until then. It keeps the local
    /// file's time; a new file gets the local file's mode, a file replaced
    /// keeps its own. `stop` turned on (Cancel): it ends soon with
    /// "Cancelled" and only the `.part` file goes. [`Wrote::InPlace`]: no
    /// `.part` file could be made (or the file is another owner's), so the
    /// file was written where it is.
    fn upload(&self, d: &Device, local: &Path, remote: &str, progress: &(dyn Fn(u64, u64) + Sync), stop: &AtomicBool) -> Result<Wrote, String>;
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
    /// Install APK…: installs the app `local` (an `.apk` of this computer)
    /// on the Device, over an app already there (the data stays). The file
    /// is streamed to the Device; `progress` gets the bytes sent and the
    /// total. `stop` turned on (Cancel) ends it soon with "Cancelled".
    /// Ok: the word the Transfer ends with ("Installed"); Err: the
    /// Device's own reason (`INSTALL_FAILED_VERSION_DOWNGRADE: …`).
    fn install(&self, d: &Device, local: &Path, progress: &(dyn Fn(u64, u64) + Sync), stop: &AtomicBool) -> Result<String, String> {
        let _ = (local, progress, stop);
        Err(format!("{} cannot install apps", d.name))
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

    /// Starts `command` on the Device on a pseudo-terminal of its own, as
    /// the Device Shell runs (so what it starts sees a terminal): what is
    /// sent on [`Pipe::input`] it reads (a `\x03` is a ⌃C), what it prints
    /// (stdout, stderr and the terminal's echo, as one) comes on
    /// [`Pipe::output`] as `ExecOut::Stdout` until it ends. The Terminal's
    /// own shell (`term_shell`).
    fn pipe(&self, d: &Device, command: &str) -> Result<Pipe, String> {
        let _ = command;
        Err(format!("{} cannot run commands", d.name))
    }

    /// Follows a file, or runs a command, on the Device as a Live source:
    /// what it reads comes on the handle. `window` is the Live Window.
    fn follow(&self, _d: &Device, _what: &Follow, _window: usize) -> Result<SourceHandle, String> {
        Err("This Device cannot follow files".into())
    }

    /// Like [`Remote::follow`], a Remote File read from its Starting Time
    /// `start` (a span such as `1h`, or a time on the file's clock; None:
    /// its newest lines). A command has none. `resume`: where the lines the
    /// app keeps in its Remote Cache end; the file is read on from there when
    /// it is still the same file, else as a new one below a Break
    /// (live-remote-cache decision 6).
    fn follow_from(&self, d: &Device, what: &Follow, window: usize, start: Option<&str>, resume: Option<ResumeFrom>) -> Result<SourceHandle, String> {
        let _ = (start, resume);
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

    /// The devices adb sees, the whole list again each time it changes (the
    /// Open picker's "Android devices", Settings' found list). None: this
    /// Remote has no ADB.
    fn discover(&self) -> Option<mpsc::UnboundedReceiver<Result<Vec<Found>, String>>> {
        None
    }

    /// Pairs with an Android device by `adb pair` (Wireless debugging's pairing code), then looks
    /// the device up by mDNS for the address and port to connect to. `sure`: the question of
    /// [`PairError::Ask`] was answered yes. Blocks: call it from `blocking`.
    fn pair(&self, addr: &str, code: &str, sure: bool) -> Result<Paired, PairError> {
        let _ = (addr, code, sure);
        Err(PairError::Failed("This cannot pair with a device".into()))
    }

    /// The apps installed on an ADB Device, third-party first.
    fn packages(&self, d: &Device) -> Result<Vec<String>, String> {
        Err(format!("{} has no apps to list", d.name))
    }

    /// The apps installed on an ADB Device as the form holds it (saved or not,
    /// connected or not), third-party first: reads the device adb finds by its
    /// serial or address, once, waiting for nothing, and leaves nothing open
    /// or saved. Err: why the list could not be had ("adb sees no device").
    /// Blocks: call it from `blocking`.
    fn draft_packages(&self, d: &Device) -> Result<Vec<String>, String> {
        Err(format!("{} has no apps to list", d.name))
    }

    /// Resolves when the connection of `d` is lost, for a Device whose
    /// connection is lost on its own (ADB: the device left adb's list).
    /// None: lost is seen another way (SSH: its Shell ends).
    fn lost_signal(&self, d: &Device) -> Option<Pin<Box<dyn Future<Output = ()> + Send>>> {
        let _ = d;
        None
    }

    /// What was read of an ADB Device when it connected.
    fn adb_info(&self, d: &Device) -> Option<AdbInfo> {
        let _ = d;
        None
    }

    /// What tells a Logcat of `d` already followed to read `spec` from now
    /// on, in place (the lines read stay, a Break before the new ones): the
    /// app's uid looked up on the device. Blocks: call it from `blocking`.
    fn logcat_replace(&self, d: &Device, spec: &LogcatSpec, window: usize) -> Result<log_core::live::SourceCommand, String> {
        let _ = (spec, window);
        Err(format!("{} is not an Android device", d.name))
    }

    /// Sets the permission bits (`0o7777`) of the file or folder `path`.
    fn chmod(&self, d: &Device, path: &str, mode: u32) -> Result<(), String> {
        let _ = (path, mode);
        Err(format!("{} cannot change permissions", d.name))
    }

    /// Sets when the file or folder `path` last changed (seconds since the epoch).
    fn set_mtime(&self, d: &Device, path: &str, secs: u64) -> Result<(), String> {
        let _ = (path, secs);
        Err(format!("{} cannot set file times", d.name))
    }

    /// The signed-in user's home folder on the Device (ending in `/`).
    fn home_dir(&self, d: &Device) -> Result<String, String> {
        Err(format!("{} does not say where home is", d.name))
    }

    /// Makes an empty file at `path`; one already there is an error, never emptied.
    fn create_file(&self, d: &Device, path: &str) -> Result<(), String> {
        let _ = path;
        Err(format!("{} cannot make files", d.name))
    }

    /// Whether something (a file, a folder, a link) is at `path`.
    fn exists(&self, d: &Device, path: &str) -> Result<bool, String> {
        let p = path.trim_end_matches('/');
        if p.is_empty() {
            return Ok(true);
        }
        let dir = dir_of(p);
        let name = &p[dir.len().min(p.len())..];
        Ok(self.list(d, &dir)?.iter().any(|e| e.name == name))
    }

    /// Everything under the folder `dir` (ending in `/`), each with its
    /// path relative to `dir` (`sub/a.log`, a folder as `sub/`), a folder
    /// before what it holds. A link to a folder is listed but not gone into.
    fn walk(&self, d: &Device, dir: &str) -> Result<Vec<(String, FileEntry)>, String> {
        let mut out = Vec::new();
        let mut todo = vec![String::new()];
        while let Some(rel) = todo.pop() {
            let entries = self.list(d, &format!("{dir}{rel}"))?;
            let mut sub = Vec::new();
            for e in entries {
                let path = if e.is_dir { format!("{rel}{}/", e.name) } else { format!("{rel}{}", e.name) };
                if e.is_dir && e.link.is_none() {
                    sub.push(path.clone());
                }
                out.push((path, e));
            }
            // Popped from the end: reversed, the first folder is walked first.
            todo.extend(sub.into_iter().rev());
        }
        Ok(out)
    }
}

/// [`Remote::download`] that ends with "Cancelled" soon after `stop` is
/// turned on, leaving `local` as it was (the `.part` file goes).
pub fn download_until(r: &dyn Remote, d: &Device, remote: &str, local: &Path, progress: &(dyn Fn(u64, u64) + Sync), stop: &AtomicBool) -> Result<(), String> {
    struct StopWriter<'a> {
        out: &'a mut dyn std::io::Write,
        stop: &'a AtomicBool,
    }
    impl std::io::Write for StopWriter<'_> {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            if self.stop.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(std::io::Error::other(CANCELLED));
            }
            self.out.write(buf)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            self.out.flush()
        }
    }
    if let Some(dir) = local.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let res = log_core::fs_util::write_whole_with(local, |out| r.read_file(d, remote, &mut StopWriter { out, stop }, progress).map_err(std::io::Error::other)).map_err(|e: std::io::Error| e.to_string());
    if stop.load(std::sync::atomic::Ordering::SeqCst) && res.is_err() {
        return Err(CANCELLED.into());
    }
    res?;
    // The copy keeps the time the file has on the Device.
    if let Ok(v) = r.stat_many(d, &[remote.to_string()]) {
        if let Some(Some((_, Some(secs)))) = v.into_iter().next() {
            set_local_mtime(local, secs);
        }
    }
    Ok(())
}

/// What a transfer stopped by Cancel ends with.
pub const CANCELLED: &str = "Cancelled";

/// How [`Remote::upload`] wrote a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrote {
    /// Through a `.part` file renamed when whole.
    Whole,
    /// Where it is: no `.part` file could be made next to it, or it is
    /// another owner's (a rename would make it the uploader's).
    InPlace,
}

/// `.<name>.<tag>.<ext>` in the folder of `path` (a path on the Device):
/// the hidden file an upload writes first (`part`), or where the file it
/// replaces waits meanwhile (`old`).
pub fn beside(path: &str, tag: &str, ext: &str) -> String {
    let dir = dir_of(path);
    format!("{dir}.{}.{tag}.{ext}", &path[dir.len().min(path.len())..])
}

/// Six random hex digits: the tag of an upload's `.part` file, so two
/// uploads of one file never share it.
pub fn write_tag() -> String {
    let mut b = [0u8; 3];
    if getrandom::fill(&mut b).is_err() {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
        b = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The mode an upload sets: that of the file it replaces, else the local
/// file's (None on Windows: the Device's default then).
pub fn mode_to_set(replaced: Option<u32>, local: Option<u32>) -> Option<u32> {
    replaced.or(local).map(|m| m & 0o7777)
}

/// When the file `path` of this computer last changed (seconds since the
/// epoch), and its mode (macOS, Linux; None on Windows).
pub fn local_meta(path: &Path) -> (Option<u64>, Option<u32>) {
    let Ok(m) = std::fs::metadata(path) else { return (None, None) };
    let mtime = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs());
    #[cfg(unix)]
    let mode = {
        use std::os::unix::fs::PermissionsExt;
        Some(m.permissions().mode() & 0o7777)
    };
    #[cfg(not(unix))]
    let mode = None;
    (mtime, mode)
}

/// Sets when the file or folder `path` of this computer last changed; a
/// failure is only noted in the log (the copy is there all the same).
pub fn set_local_mtime(path: &Path, secs: u64) {
    let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
    // Windows opens a folder only with backup semantics, and needs the right to write attributes.
    #[cfg(windows)]
    let f = {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().access_mode(0x0100).custom_flags(0x0200_0000).open(path)
    };
    #[cfg(not(windows))]
    let f = std::fs::File::open(path);
    let r = f.and_then(|f| f.set_times(std::fs::FileTimes::new().set_modified(t).set_accessed(t)));
    if let Err(e) = r {
        log::debug!("could not set the time of {}: {e}", path.display());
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
    /// The Logcat of an ADB Device: its buffers and app.
    Logcat(LogcatSpec),
    /// The Log Terminal of a Terminal Log Space (openspec terminal-log-space):
    /// a shell on this computer in a pty, whose commands' output is the log.
    /// One per Log Space; only on this computer.
    Terminal,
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
        matches!(self, Follow::Command(_) | Follow::Logcat(_) | Follow::Terminal) || self.is_browser()
    }

    /// What it is followed by: the path, the command, the tab's URL or the
    /// URL Pattern; `logcat` for a Logcat.
    pub fn key(&self) -> &str {
        match self {
            Follow::File(s) | Follow::Command(s) | Follow::Tab(s) | Follow::UrlPattern(s) => s,
            Follow::Logcat(_) => "logcat",
            Follow::Terminal => "terminal",
        }
    }
}

static REMOTE: Mutex<Option<Arc<dyn Remote>>> = Mutex::new(None);

/// Sets what the Device tab connects with (tests give a [`FakeRemote`]).
pub fn set_remote(r: Arc<dyn Remote>) {
    *REMOTE.lock().unwrap() = Some(r);
}

pub fn remote() -> Arc<dyn Remote> {
    REMOTE.lock().unwrap().get_or_insert_with(|| Arc::new(Router::new()) as Arc<dyn Remote>).clone()
}

/// The app's [`Remote`]: each Device to the one of its Connection Type.
/// SSH (and Browser, whose tabs are read through its hub) to [`SshRemote`],
/// ADB to [`AdbRemote`]; Serial and Telnet are not built.
pub struct Router {
    ssh: SshRemote,
    adb: AdbRemote,
    none: NotBuilt,
}

impl Router {
    pub fn new() -> Self {
        Router { ssh: SshRemote::new(), adb: AdbRemote::new(), none: NotBuilt }
    }

    pub fn adb(&self) -> &AdbRemote {
        &self.adb
    }

    fn of(&self, d: &Device) -> &dyn Remote {
        match d.kind {
            Kind::Ssh | Kind::Browser => &self.ssh,
            Kind::Adb => &self.adb,
            Kind::Serial | Kind::Telnet => &self.none,
        }
    }
}

impl Default for Router {
    fn default() -> Self {
        Self::new()
    }
}

/// A Connection Type not built yet (Serial, Telnet): every call says so.
struct NotBuilt;

fn not_built(d: &Device) -> String {
    format!("{} is a {} Device: reading it is not built yet", d.name, d.kind.label())
}

impl Remote for NotBuilt {
    fn connect(&self, d: &Device, events: mpsc::UnboundedSender<ConnEvent>) {
        let _ = events.send(ConnEvent::Failed(not_built(d)));
    }
    fn disconnect(&self, _d: &Device) {}
    fn probe(&self, d: &Device, _events: mpsc::UnboundedSender<ConnEvent>) -> Result<String, String> {
        Err(not_built(d))
    }
    fn list(&self, d: &Device, _dir: &str) -> Result<Vec<FileEntry>, String> {
        Err(not_built(d))
    }
    fn mkdir(&self, d: &Device, _path: &str) -> Result<(), String> {
        Err(not_built(d))
    }
    fn delete(&self, d: &Device, _path: &str, _is_dir: bool) -> Result<(), String> {
        Err(not_built(d))
    }
    fn upload(&self, d: &Device, _local: &Path, _remote: &str, _progress: &(dyn Fn(u64, u64) + Sync), _stop: &AtomicBool) -> Result<Wrote, String> {
        Err(not_built(d))
    }
    fn read_file(&self, d: &Device, _remote: &str, _out: &mut dyn std::io::Write, _progress: &(dyn Fn(u64, u64) + Sync)) -> Result<(), String> {
        Err(not_built(d))
    }
    fn shell(&self, d: &Device, _cols: u32, _rows: u32) -> Result<Shell, String> {
        Err(not_built(d))
    }
    fn shell_cwd(&self, _d: &Device, _pid: u32) -> Option<String> {
        None
    }
}

impl Remote for Router {
    fn connect(&self, d: &Device, events: mpsc::UnboundedSender<ConnEvent>) {
        self.of(d).connect(d, events)
    }
    fn disconnect(&self, d: &Device) {
        self.of(d).disconnect(d)
    }
    fn probe(&self, d: &Device, events: mpsc::UnboundedSender<ConnEvent>) -> Result<String, String> {
        self.of(d).probe(d, events)
    }
    fn list(&self, d: &Device, dir: &str) -> Result<Vec<FileEntry>, String> {
        self.of(d).list(d, dir)
    }
    fn mkdir(&self, d: &Device, path: &str) -> Result<(), String> {
        self.of(d).mkdir(d, path)
    }
    fn delete(&self, d: &Device, path: &str, is_dir: bool) -> Result<(), String> {
        self.of(d).delete(d, path, is_dir)
    }
    fn rename(&self, d: &Device, from: &str, to: &str) -> Result<(), String> {
        self.of(d).rename(d, from, to)
    }
    fn upload(&self, d: &Device, local: &Path, remote: &str, progress: &(dyn Fn(u64, u64) + Sync), stop: &AtomicBool) -> Result<Wrote, String> {
        self.of(d).upload(d, local, remote, progress, stop)
    }
    fn read_file(&self, d: &Device, remote: &str, out: &mut dyn std::io::Write, progress: &(dyn Fn(u64, u64) + Sync)) -> Result<(), String> {
        self.of(d).read_file(d, remote, out, progress)
    }
    fn download(&self, d: &Device, remote: &str, local: &Path, progress: &(dyn Fn(u64, u64) + Sync)) -> Result<(), String> {
        self.of(d).download(d, remote, local, progress)
    }
    fn install(&self, d: &Device, local: &Path, progress: &(dyn Fn(u64, u64) + Sync), stop: &AtomicBool) -> Result<String, String> {
        self.of(d).install(d, local, progress, stop)
    }
    fn shell(&self, d: &Device, cols: u32, rows: u32) -> Result<Shell, String> {
        self.of(d).shell(d, cols, rows)
    }
    fn shell_cwd(&self, d: &Device, pid: u32) -> Option<String> {
        self.of(d).shell_cwd(d, pid)
    }
    fn exec(&self, d: &Device, command: &str, stop: &AtomicBool, out: &mut dyn FnMut(ExecOut)) -> Result<Option<u32>, String> {
        self.of(d).exec(d, command, stop, out)
    }
    fn pipe(&self, d: &Device, command: &str) -> Result<Pipe, String> {
        self.of(d).pipe(d, command)
    }
    fn follow(&self, d: &Device, what: &Follow, window: usize) -> Result<SourceHandle, String> {
        self.of(d).follow(d, what, window)
    }
    fn follow_from(&self, d: &Device, what: &Follow, window: usize, start: Option<&str>, resume: Option<ResumeFrom>) -> Result<SourceHandle, String> {
        self.of(d).follow_from(d, what, window, start, resume)
    }
    fn stat_many(&self, d: &Device, paths: &[String]) -> Result<Vec<Option<FileStat>>, String> {
        self.of(d).stat_many(d, paths)
    }
    fn chmod(&self, d: &Device, path: &str, mode: u32) -> Result<(), String> {
        self.of(d).chmod(d, path, mode)
    }
    fn create_file(&self, d: &Device, path: &str) -> Result<(), String> {
        self.of(d).create_file(d, path)
    }
    fn set_mtime(&self, d: &Device, path: &str, secs: u64) -> Result<(), String> {
        self.of(d).set_mtime(d, path, secs)
    }
    fn exists(&self, d: &Device, path: &str) -> Result<bool, String> {
        self.of(d).exists(d, path)
    }
    fn walk(&self, d: &Device, dir: &str) -> Result<Vec<(String, FileEntry)>, String> {
        self.of(d).walk(d, dir)
    }
    fn discover(&self) -> Option<mpsc::UnboundedReceiver<Result<Vec<Found>, String>>> {
        self.adb.discover()
    }
    fn pair(&self, addr: &str, code: &str, sure: bool) -> Result<Paired, PairError> {
        self.adb.pair(addr, code, sure)
    }
    fn packages(&self, d: &Device) -> Result<Vec<String>, String> {
        self.of(d).packages(d)
    }
    fn draft_packages(&self, d: &Device) -> Result<Vec<String>, String> {
        self.of(d).draft_packages(d)
    }
    fn lost_signal(&self, d: &Device) -> Option<Pin<Box<dyn Future<Output = ()> + Send>>> {
        self.of(d).lost_signal(d)
    }
    fn adb_info(&self, d: &Device) -> Option<AdbInfo> {
        self.of(d).adb_info(d)
    }
    fn logcat_replace(&self, d: &Device, spec: &LogcatSpec, window: usize) -> Result<log_core::live::SourceCommand, String> {
        self.of(d).logcat_replace(d, spec, window)
    }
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
    fn an_upload_writes_a_hidden_part_file_beside_its_target() {
        assert_eq!(beside("/srv/app/config.yaml", "a1b2c3", "part"), "/srv/app/.config.yaml.a1b2c3.part");
        assert_eq!(beside("/srv/app/config.yaml", "a1b2c3", "old"), "/srv/app/.config.yaml.a1b2c3.old");
        assert_eq!(write_tag().len(), 6);
    }

    #[test]
    fn an_upload_keeps_the_mode_of_what_it_replaces() {
        assert_eq!(mode_to_set(Some(0o100600), Some(0o644)), Some(0o600));
        assert_eq!(mode_to_set(None, Some(0o755)), Some(0o755));
        assert_eq!(mode_to_set(None, None), None);
    }

    #[test]
    fn a_glob_reads_its_newest_files_first() {
        let e = |n: &str, m: u64| FileEntry { name: n.into(), is_dir: false, size: 1, modified: Some(m), ..Default::default() };
        let v = vec![e("a.log", 1), e("b.log", 3), e("c.txt", 9), e("d.log", 2)];
        assert_eq!(glob_newest("/var/log/*.log", &v, 2), (vec!["b.log".to_string(), "d.log".to_string()], 1));
        assert_eq!(glob_newest("/var/log/*.log", &v, 50).1, 0);
    }
}
