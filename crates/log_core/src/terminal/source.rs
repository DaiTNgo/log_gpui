//! A Log Terminal as a source of a Live Log Space (openspec change
//! `terminal-log-space`, decision D7): each command is a Run and a
//! Generation, with a Break that names it and a Break that says how it ended;
//! each batch of lines carries the Arrival Time of its read.

use super::session::{Control, Terminal, TerminalConfig, TerminalEvent, TerminalState};
use crate::live::source::{Inbox, LineSource, Outbox, SourceCommand, SourceEvent, SourceHandle, SourceStatus, remote_channels};
use async_channel::Sender;
use std::sync::{Arc, Mutex};

/// What the app keeps of a running Log Terminal besides its lines: to type
/// into it and to read its state for the panel.
#[derive(Clone)]
pub struct TerminalLink {
    control: Sender<Control>,
    state: Arc<Mutex<TerminalState>>,
    shutdown: Sender<()>,
    done: async_channel::Receiver<()>,
    display: Arc<Mutex<super::session::DisplayBuf>>,
}

impl TerminalLink {
    pub(super) fn new(
        control: Sender<Control>,
        state: Arc<Mutex<TerminalState>>,
        shutdown: Sender<()>,
        done: async_channel::Receiver<()>,
        display: Arc<Mutex<super::session::DisplayBuf>>,
    ) -> Self {
        Self { control, state, shutdown, done, display }
    }

    /// Where to wait for the screen to change: it gets a message (one at
    /// most is kept) after the shell drew something. A task awaiting it shows
    /// what was typed at once; waiting for the app's tick took ~150 ms per key.
    pub fn display_wake(&self) -> async_channel::Receiver<()> {
        self.display.lock().unwrap().wake()
    }

    /// What the shell drew at its prompt that the reader has not taken yet:
    /// the bytes for a terminal screen (the prompt and the line being edited;
    /// never the output of a command, which is the log). `cursor` is the
    /// reader's place; a reader that is new (or came after the screen was
    /// cleared) gets a clear first and then everything since.
    pub fn read_display(&self, cursor: &mut super::session::DisplayCursor) -> Vec<u8> {
        self.display.lock().unwrap().read(cursor)
    }

    /// End the shell and what it runs, now, and wait (at most `wait`) until
    /// they are gone: what quitting the app does, which cannot wait for the
    /// source's thread to be told. Whether they are gone.
    pub fn stop_now(&self, wait: std::time::Duration) -> bool {
        let _ = self.shutdown.try_send(());
        let until = std::time::Instant::now() + wait;
        loop {
            // The actor's thread dropped its end: it is done.
            if matches!(self.done.try_recv(), Err(async_channel::TryRecvError::Closed)) {
                return true;
            }
            if std::time::Instant::now() >= until {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    pub fn send(&self, control: Control) {
        let _ = self.control.try_send(control);
    }

    pub fn state(&self) -> TerminalState {
        self.state.lock().unwrap().clone()
    }
}

pub struct TerminalSource {
    terminal: Terminal,
}

impl TerminalSource {
    pub fn new(config: TerminalConfig) -> (TerminalSource, TerminalLink) {
        let terminal = Terminal::start(config);
        let link = terminal.link();
        (TerminalSource { terminal }, link)
    }
}

impl LineSource for TerminalSource {
    fn spawn(self) -> SourceHandle {
        let (outbox, inbox, handle) = remote_channels();
        std::thread::Builder::new()
            .name("log-terminal-source".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().expect("terminal source runtime");
                rt.block_on(self.run(outbox, inbox));
            })
            .expect("spawn log terminal source");
        handle
    }
}

impl TerminalSource {
    async fn run(mut self, out: Outbox, inbox: Inbox) {
        out.send(SourceEvent::Status(SourceStatus::Live)).await;
        let events = self.terminal.events.clone();
        loop {
            tokio::select! {
                biased;
                command = inbox.recv() => match command {
                    Ok(SourceCommand::Close) | Err(_) => break,
                    // The lines of a Log Terminal are never held back, and
                    // what the app dropped it does not read again.
                    Ok(_) => {}
                },
                event = events.recv() => match event {
                    Ok(event) => {
                        for e in to_source_events(event) {
                            out.send(e).await;
                        }
                        if out.is_closed() {
                            break;
                        }
                    }
                    Err(_) => break,
                },
            }
        }
        self.terminal.shut_down();
    }
}

/// The words of the Break above a Run: `▶ npm run dev · ~/app`.
pub fn run_break(command: &str, folder: &str) -> String {
    format!("▶ {command} · {}", tilde(folder))
}

/// The words of the Break that ends a Run: `exit 0`, `exit 1`,
/// `stopped · exit 130`.
pub fn exit_break(code: Option<i32>, stopped: bool) -> String {
    let exit = match code {
        Some(c) => format!("exit {c}"),
        None => "ended".to_string(),
    };
    if stopped { format!("stopped · {exit}") } else { exit }
}

/// The folder with the user's home as `~`.
pub fn tilde(folder: &str) -> String {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(|h| h.to_string_lossy().into_owned());
    if let Some(home) = home.filter(|h| !h.is_empty() && h != "/") {
        if folder == home {
            return "~".into();
        }
        if let Some(rest) = folder.strip_prefix(&home) {
            if rest.starts_with(['/', '\\']) {
                return format!("~{rest}");
            }
        }
    }
    folder.to_string()
}

fn to_source_events(event: TerminalEvent) -> Vec<SourceEvent> {
    match event {
        TerminalEvent::RunStarted { command, folder } => vec![
            SourceEvent::Marker { text: run_break(&command, &folder), starts_generation: true },
            SourceEvent::Run { command },
            SourceEvent::TerminalChanged,
        ],
        TerminalEvent::Lines { lines, at_ms } => {
            vec![SourceEvent::Append { lines, bytes: Vec::new(), streams: None, arrival_ms: Some(at_ms) }]
        }
        TerminalEvent::RunEnded { code, stopped } => {
            vec![SourceEvent::Marker { text: exit_break(code, stopped), starts_generation: false }, SourceEvent::TerminalChanged]
        }
        TerminalEvent::Failed(message) => vec![SourceEvent::Problem(message), SourceEvent::TerminalChanged],
        // Everything else only changes what the panel shows.
        TerminalEvent::ShellStarted
        | TerminalEvent::Greeting(_)
        | TerminalEvent::Folder(_)
        | TerminalEvent::Ready
        | TerminalEvent::Pending(_)
        | TerminalEvent::Display
        | TerminalEvent::FullScreen(_)
        | TerminalEvent::NoMarks
        | TerminalEvent::Note(_)
        | TerminalEvent::ShellExited(_) => vec![SourceEvent::TerminalChanged],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_breaks_of_a_run_read_as_the_spec_says() {
        assert_eq!(exit_break(Some(0), false), "exit 0");
        assert_eq!(exit_break(Some(1), false), "exit 1");
        assert_eq!(exit_break(Some(130), true), "stopped · exit 130");
        assert_eq!(exit_break(None, false), "ended");
    }

    #[test]
    fn a_run_starts_a_generation_with_its_command_and_folder() {
        let events = to_source_events(TerminalEvent::RunStarted { command: "docker logs -f api".into(), folder: "/srv/app".into() });
        assert_eq!(events[0], SourceEvent::Marker { text: "▶ docker logs -f api · /srv/app".into(), starts_generation: true });
    }

    #[test]
    fn lines_carry_the_arrival_of_their_read() {
        let events = to_source_events(TerminalEvent::Lines { lines: vec!["a".into()], at_ms: 5 });
        assert_eq!(events, [SourceEvent::Append { lines: vec!["a".into()], bytes: vec![], streams: None, arrival_ms: Some(5) }]);
    }

    #[test]
    fn the_home_folder_is_a_tilde() {
        // SAFETY: tests of this module read HOME only through `tilde`, here.
        unsafe { std::env::set_var("HOME", "/Users/me") };
        assert_eq!(tilde("/Users/me"), "~");
        assert_eq!(tilde("/Users/me/app"), "~/app");
        assert_eq!(tilde("/Users/meme"), "/Users/meme");
        assert_eq!(tilde("/srv"), "/srv");
    }
}
