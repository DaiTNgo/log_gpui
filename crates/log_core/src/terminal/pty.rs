//! A process in a pty on this computer (`portable-pty`: a Unix pty, ConPTY on
//! Windows), with the means to stop the whole of what it started: the
//! foreground process group on Unix, a Job Object on Windows.

use super::integration::Launch;
use anyhow::Result;
use async_channel::Receiver;
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::path::Path;

/// How many reads the reader thread may have ahead of the app: a program
/// that prints faster waits (the pty fills) instead of piling up memory.
const READ_AHEAD: usize = 64;

pub struct PtyProcess {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
    output: Receiver<Vec<u8>>,
    #[cfg(windows)]
    job: Option<job::Job>,
}

impl PtyProcess {
    /// Start `launch` in `folder`, in a pty of `cols` × `rows`.
    pub fn spawn(launch: &Launch, folder: &Path, cols: u16, rows: u16) -> Result<Self> {
        let pair = native_pty_system().openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })?;
        let mut cmd = CommandBuilder::new(&launch.program);
        cmd.args(&launch.args);
        for (key, value) in &launch.env {
            cmd.env(key, value);
        }
        cmd.cwd(folder);
        let child = pair.slave.spawn_command(cmd)?;
        // The child holds the slave end now; ours must go, or the reader
        // never sees the end of the stream.
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader()?;
        let writer = pair.master.take_writer()?;
        let (tx, output) = async_channel::bounded(READ_AHEAD);
        std::thread::Builder::new().name("log-terminal-pty-reader".into()).spawn(move || {
            let mut buf = vec![0u8; 16 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if tx.send_blocking(buf[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                }
            }
        })?;
        #[cfg(windows)]
        let job = job::Job::with(child.as_raw_handle());
        Ok(Self {
            master: pair.master,
            writer,
            child,
            output,
            #[cfg(windows)]
            job,
        })
    }

    /// What the process wrote, in reads; it ends when the process is gone and
    /// the pty has been read to its end.
    pub fn output(&self) -> &Receiver<Vec<u8>> {
        &self.output
    }

    pub fn process_id(&self) -> Option<u32> {
        self.child.process_id()
    }

    pub fn write(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.writer.write_all(bytes)?;
        self.writer.flush()
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        let _ = self.master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
    }

    /// The exit code of the process once it has ended (`1` when a signal
    /// ended it); `None` while it runs.
    pub fn exited(&mut self) -> Option<u32> {
        match self.child.try_wait() {
            Ok(Some(status)) => Some(status.exit_code()),
            _ => None,
        }
    }

    /// ⌃C as a terminal sends it: the line discipline (Unix) or ConPTY
    /// (Windows) turns it into an interrupt of the foreground program.
    pub fn interrupt(&mut self) -> std::io::Result<()> {
        self.write(&[0x03])
    }

    /// Kill what the shell is running in the foreground, leaving the shell
    /// (Unix); on Windows, everything in the Job Object. Returns whether
    /// there was anything to kill.
    pub fn kill_foreground(&mut self) -> bool {
        #[cfg(unix)]
        {
            let shell = self.child.process_id().map(|p| p as libc::pid_t);
            match (self.master.process_group_leader(), shell) {
                (Some(fg), Some(shell)) if fg > 0 && fg != shell => {
                    // SAFETY: plain signal to a process group.
                    unsafe { libc::killpg(fg, libc::SIGKILL) == 0 }
                }
                _ => false,
            }
        }
        #[cfg(windows)]
        {
            self.kill();
            true
        }
    }

    /// Kill the shell and everything it started.
    pub fn kill(&mut self) {
        #[cfg(unix)]
        {
            let shell = self.child.process_id().map(|p| p as libc::pid_t);
            if let Some(fg) = self.master.process_group_leader() {
                if fg > 0 && Some(fg) != shell {
                    // SAFETY: plain signal to a process group.
                    unsafe { libc::killpg(fg, libc::SIGKILL) };
                }
            }
            if let Some(shell) = shell {
                // The shell leads a group of its own (it is a session leader).
                // SAFETY: as above.
                unsafe { libc::killpg(shell, libc::SIGKILL) };
            }
        }
        #[cfg(windows)]
        {
            if let Some(job) = &self.job {
                job.terminate();
            }
        }
        let _ = self.child.kill();
    }
}

impl Drop for PtyProcess {
    fn drop(&mut self) {
        self.kill();
    }
}

/// Whether process `pid` is still there (a process of another run of the app,
/// for the note a crash leaves).
pub fn process_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        // SAFETY: signal 0 only asks whether the process can be signalled.
        unsafe { libc::kill(pid as libc::pid_t, 0) == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM) }
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
        /// What `GetExitCodeProcess` answers for a process that has not ended.
        const STILL_ACTIVE_CODE: u32 = 259;
        // SAFETY: the calls are made with the arguments their documentation
        // names; the handle is closed before returning.
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return false;
            }
            let mut code = 0u32;
            let ok = GetExitCodeProcess(handle, &mut code);
            CloseHandle(handle);
            ok != 0 && code == STILL_ACTIVE_CODE
        }
    }
}

/// A Job Object: everything the shell starts is in it, and closing it (the
/// app quitting or crashing) kills it all.
#[cfg(windows)]
mod job {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
    };

    pub(super) struct Job(HANDLE);

    // SAFETY: a Job Object handle may be used from any thread.
    unsafe impl Send for Job {}

    impl Job {
        pub(super) fn with(process: Option<*mut c_void>) -> Option<Job> {
            let process = process?;
            // SAFETY: the calls are made with the arguments their documentation
            // names; the structure is plain data, zeroed before use.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if job.is_null() {
                    return None;
                }
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let set = SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const c_void,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if set == 0 || AssignProcessToJobObject(job, process as HANDLE) == 0 {
                    CloseHandle(job);
                    return None;
                }
                Some(Job(job))
            }
        }

        pub(super) fn terminate(&self) {
            // SAFETY: the handle is ours and open until `drop`.
            unsafe { TerminateJobObject(self.0, 1) };
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: the handle is ours; closing it kills what is left
            // (KILL_ON_JOB_CLOSE).
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::process_alive;

    #[test]
    fn a_process_is_alive_until_it_ends() {
        assert!(process_alive(std::process::id()));
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let id = child.id();
        child.wait().unwrap();
        assert!(!process_alive(id));
    }
}
