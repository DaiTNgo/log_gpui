//! From the bytes of a pty to the lines of a log (openspec change
//! `terminal-log-space`, decision D6).
//!
//! The shell is started with integration that writes OSC 133 marks around the
//! prompt and the command:
//!
//! | mark | meaning |
//! |------|---------|
//! | `A`  | the prompt starts |
//! | `B`  | the command line starts (the prompt ended) |
//! | `C`  | the output starts (the command line ended) |
//! | `D;n`| the command ended with exit code `n` |
//!
//! Only what lies between `C` and `D` is output. The prompt, the typed line
//! the shell echoes and anything printed by an rc file are dropped. Inside
//! the output the escape sequences are removed, a bare `\r` restarts the line
//! (a progress bar keeps only its last form), a Backspace removes a character
//! and a full-screen program (alternate screen) is not logged.
//!
//! The unfinished last line (`Password:`, `(y/n)`) is the *pending line*:
//! the filter keeps it and the panel shows it; it becomes a line when its
//! newline arrives or when the command ends.

use vte::{Params, Parser, Perform};

/// The longest line the filter makes, in bytes: a longer one is cut (as file
/// lines are, by the Line Size Limit).
pub const DEFAULT_LINE_LIMIT: usize = 1 << 20;

/// What the filter found in the bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilterEvent {
    /// OSC 133 `A`: the prompt starts, the shell waits for a line.
    PromptStart,
    /// OSC 133 `B`: the prompt ended.
    CommandLineStart,
    /// OSC 133 `C`: the command starts to run.
    OutputStart,
    /// The command line, as the shell's integration gives it with `C`
    /// (`OSC 133;C;<percent-coded line>`); comes just before `OutputStart`.
    CommandLine(String),
    /// OSC 133 `D`: the command ended; `None` when no code was given.
    CommandEnd(Option<i32>),
    /// OSC 7: the shell's folder, as a path (the `file://host` part removed
    /// and the percent codes decoded).
    Folder(String),
    /// A finished line of output.
    Line(String),
    /// A line printed before the first prompt (an rc file's greeting), shown
    /// once in the panel and not logged.
    Greeting(String),
    /// The alternate screen was turned on (`true`) or off (`false`).
    FullScreen(bool),
}

/// Turns pty bytes into [`FilterEvent`]s. Bytes may be cut anywhere, a
/// character or an escape sequence included.
pub struct StreamFilter {
    parser: Parser,
    state: State,
}

struct State {
    /// Between `C` and `D`.
    in_output: bool,
    /// A prompt was seen: what is printed before the first one is a greeting.
    prompted: bool,
    /// The alternate screen is on.
    full_screen: bool,
    /// The line being made.
    line: String,
    /// A `\r` came and nothing was printed since: the next character starts
    /// the line over.
    restart: bool,
    line_limit: usize,
    /// The line was cut at the limit; the rest of it is dropped.
    cut: bool,
    events: Vec<FilterEvent>,
}

impl Default for StreamFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl StreamFilter {
    pub fn new() -> Self {
        Self::with_line_limit(DEFAULT_LINE_LIMIT)
    }

    pub fn with_line_limit(line_limit: usize) -> Self {
        Self {
            parser: Parser::new(),
            state: State {
                in_output: false,
                prompted: false,
                full_screen: false,
                line: String::new(),
                restart: false,
                line_limit,
                cut: false,
                events: Vec::new(),
            },
        }
    }

    /// Take `bytes` of the stream; the events they complete are appended to
    /// `out`, in order.
    pub fn feed(&mut self, bytes: &[u8], out: &mut Vec<FilterEvent>) {
        self.parser.advance(&mut self.state, bytes);
        out.append(&mut self.state.events);
    }

    /// Treat everything from here as output, as if `C` had come: for a
    /// program run on its own, which has no marks.
    pub fn start_output(&mut self) {
        self.state.prompted = true;
        self.state.in_output = true;
    }

    /// The unfinished last line of the output (empty outside a command).
    pub fn pending(&self) -> &str {
        if self.state.in_output && !self.state.full_screen { &self.state.line } else { "" }
    }

    /// A command is running (between `C` and `D`).
    pub fn in_output(&self) -> bool {
        self.state.in_output
    }

    /// A full-screen program is on the alternate screen.
    pub fn full_screen(&self) -> bool {
        self.state.full_screen
    }
}

impl State {
    fn finish_line(&mut self) {
        let line = std::mem::take(&mut self.line);
        self.restart = false;
        self.cut = false;
        if self.in_output && !self.full_screen {
            self.events.push(FilterEvent::Line(line));
        } else if !self.prompted && !self.in_output {
            let line = line.trim_end().to_string();
            if !line.is_empty() {
                self.events.push(FilterEvent::Greeting(line));
            }
        }
    }

    /// The command ended: what is pending becomes a line, if anything is.
    fn flush_pending(&mut self) {
        if self.in_output && !self.full_screen && !self.line.is_empty() {
            let line = std::mem::take(&mut self.line);
            self.events.push(FilterEvent::Line(line));
        }
        self.line.clear();
        self.restart = false;
        self.cut = false;
    }

    fn mark(&mut self, params: &[&[u8]]) {
        let Some(kind) = params.get(1).and_then(|p| p.first()) else { return };
        match kind {
            b'A' => {
                self.flush_pending();
                self.in_output = false;
                self.full_screen = false;
                self.prompted = true;
                self.events.push(FilterEvent::PromptStart);
            }
            b'B' => {
                self.line.clear();
                self.prompted = true;
                self.events.push(FilterEvent::CommandLineStart);
            }
            b'C' => {
                if let Some(text) = params.get(2).and_then(|p| std::str::from_utf8(p).ok()).filter(|t| !t.is_empty()) {
                    self.events.push(FilterEvent::CommandLine(percent_decode(text)));
                }
                self.line.clear();
                self.restart = false;
                self.cut = false;
                self.prompted = true;
                self.in_output = true;
                self.events.push(FilterEvent::OutputStart);
            }
            b'D' => {
                self.flush_pending();
                self.in_output = false;
                if self.full_screen {
                    self.full_screen = false;
                    self.events.push(FilterEvent::FullScreen(false));
                }
                let code = params
                    .get(2)
                    .and_then(|p| std::str::from_utf8(p).ok())
                    .and_then(|p| p.trim().parse::<i32>().ok());
                self.events.push(FilterEvent::CommandEnd(code));
            }
            _ => {}
        }
    }

    fn folder(&mut self, params: &[&[u8]]) {
        // `7;file://host/path`; a `;` in the path is part of the path.
        let mut url = Vec::new();
        for (i, part) in params.iter().skip(1).enumerate() {
            if i > 0 {
                url.push(b';');
            }
            url.extend_from_slice(part);
        }
        let Ok(url) = std::str::from_utf8(&url) else { return };
        let Some(rest) = url.strip_prefix("file://") else { return };
        let path = match rest.find('/') {
            Some(at) => &rest[at..],
            None => return,
        };
        let mut path = percent_decode(path);
        // A Windows path comes as `/C:/Users/me`.
        let b = path.as_bytes();
        if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
            path.remove(0);
        }
        self.events.push(FilterEvent::Folder(path));
    }

    fn push_char(&mut self, c: char) {
        if self.restart {
            self.line.clear();
            self.restart = false;
            self.cut = false;
        }
        if self.cut {
            return;
        }
        if self.line.len() + c.len_utf8() > self.line_limit {
            self.cut = true;
            return;
        }
        self.line.push(c);
    }
}

impl Perform for State {
    fn print(&mut self, c: char) {
        if self.full_screen {
            return;
        }
        if !self.in_output && self.prompted {
            return;
        }
        self.push_char(c);
    }

    fn execute(&mut self, byte: u8) {
        if self.full_screen {
            return;
        }
        let relevant = self.in_output || !self.prompted;
        match byte {
            b'\n' => {
                if relevant {
                    self.finish_line();
                }
            }
            b'\r' => {
                if relevant {
                    self.restart = true;
                }
            }
            0x08 => {
                if relevant && !self.restart {
                    self.line.pop();
                }
            }
            b'\t' => {
                if relevant {
                    self.push_char('\t');
                }
            }
            _ => {}
        }
    }

    fn osc_dispatch(&mut self, params: &[&[u8]], _bell_terminated: bool) {
        match params.first().copied() {
            Some(b"133") => self.mark(params),
            Some(b"7") => self.folder(params),
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], _ignore: bool, action: char) {
        // The alternate screen: `CSI ? 1049 h`, `? 1047 h`, `? 47 h`, and `l`.
        if intermediates == [b'?'] && (action == 'h' || action == 'l') {
            let on = action == 'h';
            let alt = params.iter().any(|p| p.first().is_some_and(|n| matches!(n, 1049 | 1047 | 47)));
            if alt && self.in_output && self.full_screen != on {
                self.full_screen = on;
                if on {
                    self.line.clear();
                    self.restart = false;
                }
                self.events.push(FilterEvent::FullScreen(on));
            }
            return;
        }
        // Erase in line, whole line (`CSI 2 K`), as a progress bar does
        // before it draws again.
        if intermediates.is_empty() && action == 'K' && !self.full_screen {
            let mode = params.iter().next().and_then(|p| p.first()).copied().unwrap_or(0);
            if mode == 2 && self.in_output {
                self.line.clear();
                self.restart = false;
            }
        }
    }
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(h << 4 | l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(chunks: &[&[u8]]) -> (Vec<FilterEvent>, StreamFilter) {
        let mut f = StreamFilter::new();
        let mut out = Vec::new();
        for c in chunks {
            f.feed(c, &mut out);
        }
        (out, f)
    }

    fn lines(events: &[FilterEvent]) -> Vec<&str> {
        events
            .iter()
            .filter_map(|e| match e {
                FilterEvent::Line(l) => Some(l.as_str()),
                _ => None,
            })
            .collect()
    }

    const C: &[u8] = b"\x1b]133;C\x07";
    const D0: &[u8] = b"\x1b]133;D;0\x07";

    #[test]
    fn only_what_is_between_c_and_d_is_a_line() {
        let stream =
            [&b"\x1b]133;A\x07user@host % \x1b]133;B\x07echo hi\r\n"[..], C, b"hi\r\n", D0, b"\x1b]133;A\x07user@host % "].concat();
        let (events, _) = run(&[&stream]);
        assert_eq!(lines(&events), ["hi"]);
        assert!(events.contains(&FilterEvent::CommandEnd(Some(0))));
        assert!(events.contains(&FilterEvent::OutputStart));
    }

    #[test]
    fn a_progress_bar_keeps_its_last_form() {
        let stream = [C, b"10%\r50%\r100%\r\n", D0].concat();
        let (events, _) = run(&[&stream]);
        assert_eq!(lines(&events), ["100%"]);
    }

    #[test]
    fn a_shorter_rewrite_leaves_nothing_of_the_old_line() {
        let stream = [C, b"Downloading 100%\rDone\r\n", D0].concat();
        let (events, _) = run(&[&stream]);
        assert_eq!(lines(&events), ["Done"]);
    }

    #[test]
    fn erase_line_then_redraw() {
        let stream = [C, b"spin /\r\x1b[2Kspin -\r\x1b[2Kfinished\r\n", D0].concat();
        let (events, _) = run(&[&stream]);
        assert_eq!(lines(&events), ["finished"]);
    }

    #[test]
    fn colours_and_other_escapes_are_removed() {
        let stream = [C, b"\x1b[31mERROR\x1b[0m db timeout\r\n\x1b]0;title\x07ok\x1b[1;32m!\x1b[m\r\n", D0].concat();
        let (events, _) = run(&[&stream]);
        assert_eq!(lines(&events), ["ERROR db timeout", "ok!"]);
    }

    #[test]
    fn the_c_mark_may_carry_the_command_line_percent_coded() {
        let stream = [b"\x1b]133;C;echo%20a%3Bb%20%C3%A9\x07".as_slice(), b"out\r\n", D0].concat();
        let (events, _) = run(&[&stream]);
        let at = |f: fn(&FilterEvent) -> bool| events.iter().position(f).unwrap();
        assert!(events.contains(&FilterEvent::CommandLine("echo a;b é".into())), "{events:?}");
        assert!(at(|e| matches!(e, FilterEvent::CommandLine(_))) < at(|e| *e == FilterEvent::OutputStart), "the line comes before the start");
        // A C mark without it (an older integration) gives none.
        let (events, _) = run(&[&[C, b"x\r\n", D0].concat()]);
        assert!(!events.iter().any(|e| matches!(e, FilterEvent::CommandLine(_))));
    }

    #[test]
    fn backspace_removes_a_character() {
        let stream = [C, b"abc\x08\x08xy\r\n", D0].concat();
        let (events, _) = run(&[&stream]);
        assert_eq!(lines(&events), ["axy"]);
    }

    #[test]
    fn tabs_stay() {
        let stream = [C, b"a\tb\r\n", D0].concat();
        let (events, _) = run(&[&stream]);
        assert_eq!(lines(&events), ["a\tb"]);
    }

    #[test]
    fn the_pending_line_is_not_a_line_until_its_newline_or_the_end() {
        let (events, f) = run(&[C, b"Password:"]);
        assert!(lines(&events).is_empty());
        assert_eq!(f.pending(), "Password:");

        let mut f = f;
        let mut out = Vec::new();
        f.feed(b" \r\n", &mut out);
        assert_eq!(lines(&out), ["Password: "]);
        assert_eq!(f.pending(), "");

        // A line that is never ended is flushed by the end of the command.
        let (events, _) = run(&[C, b"Continue? (y/n)", D0]);
        assert_eq!(lines(&events), ["Continue? (y/n)"]);
    }

    #[test]
    fn marks_and_characters_cut_anywhere() {
        let stream = [&b"\x1b]133;A\x07$ "[..], C, "héllo wörld\r\n".as_bytes(), D0].concat();
        let whole = run(&[&stream]).0;
        for cut in 1..stream.len() {
            let (a, b) = stream.split_at(cut);
            let (events, _) = run(&[a, b]);
            assert_eq!(events, whole, "cut at {cut}");
        }
        assert_eq!(lines(&whole), ["héllo wörld"]);
    }

    #[test]
    fn invalid_utf8_is_replaced() {
        let stream = [C, b"a\xffb\r\n", D0].concat();
        let (events, _) = run(&[&stream]);
        assert_eq!(lines(&events), ["a\u{fffd}b"]);
    }

    #[test]
    fn the_exit_code_is_read() {
        let (events, _) = run(&[C, b"\x1b]133;D;130\x07"]);
        assert_eq!(events.last(), Some(&FilterEvent::CommandEnd(Some(130))));
        let (events, _) = run(&[C, b"\x1b]133;D\x07"]);
        assert_eq!(events.last(), Some(&FilterEvent::CommandEnd(None)));
    }

    #[test]
    fn the_folder_comes_from_osc_7() {
        let (events, _) = run(&[b"\x1b]7;file://host/Users/me/my%20app\x07"]);
        assert_eq!(events, [FilterEvent::Folder("/Users/me/my app".into())]);
        let (events, _) = run(&[b"\x1b]7;file:///tmp\x1b\\"]);
        assert_eq!(events, [FilterEvent::Folder("/tmp".into())]);
    }

    #[test]
    fn the_alternate_screen_is_not_logged() {
        let stream = [C, b"before\r\n\x1b[?1049h\x1b[H htop screen\r\nmore\r\n\x1b[?1049lafter\r\n", D0].concat();
        let (events, _) = run(&[&stream]);
        assert_eq!(lines(&events), ["before", "after"]);
        assert!(events.contains(&FilterEvent::FullScreen(true)));
        assert!(events.contains(&FilterEvent::FullScreen(false)));
    }

    #[test]
    fn other_alternate_screen_codes_count_and_the_end_of_the_command_leaves_it() {
        for on in ["\x1b[?1047h", "\x1b[?47h"] {
            let stream = [C, on.as_bytes(), b"drawn\r\n"].concat();
            let (events, f) = run(&[&stream]);
            assert!(lines(&events).is_empty(), "{on}");
            assert!(f.full_screen());
        }
        let (events, f) = run(&[C, b"\x1b[?1049hdrawn", D0]);
        assert!(!f.full_screen());
        assert!(events.contains(&FilterEvent::FullScreen(false)));
        assert!(lines(&events).is_empty());
    }

    #[test]
    fn text_before_the_first_prompt_is_a_greeting_not_a_line() {
        let (events, _) = run(&[b"Last login: today\r\n\x1b]133;A\x07$ "]);
        assert_eq!(events[0], FilterEvent::Greeting("Last login: today".into()));
        assert!(lines(&events).is_empty());
        // After a prompt, text outside a command is dropped.
        let (events, _) = run(&[b"\x1b]133;A\x07$ ls\r\nstray\r\n"]);
        assert!(!events.iter().any(|e| matches!(e, FilterEvent::Greeting(_) | FilterEvent::Line(_))));
    }

    #[test]
    fn a_line_over_the_limit_is_cut() {
        let mut f = StreamFilter::with_line_limit(8);
        let mut out = Vec::new();
        f.feed(&[C, b"0123456789abcdef\r\nnext\r\n", D0].concat(), &mut out);
        assert_eq!(lines(&out), ["01234567", "next"]);
    }

    #[test]
    fn an_empty_line_is_a_line() {
        let (events, _) = run(&[&[C, b"a\r\n\r\nb\r\n", D0].concat()]);
        assert_eq!(lines(&events), ["a", "", "b"]);
    }
}
