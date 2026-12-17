//! Remote Command: the text of a command run on a Server, the check that it
//! does not elevate, and the Command Presets that write the text for the
//! common log commands (journalctl, Docker, Kubernetes).

use serde::{Deserialize, Serialize};

/// `'text'` with every quote inside made safe for a shell.
pub(crate) fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

// ---------------------------------------------------------------------------
// No elevation (L9)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Command Presets
// ---------------------------------------------------------------------------

/// The fields of a Command Preset. An empty text means the field is not set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PresetFields {
    Journal { unit: String, lines: u32 },
    Docker { container: String, lines: u32 },
    Kube { pod: String, namespace: String, container: String, context: String, lines: u32 },
    /// An Android device's Logcat: the buffers (`main,system,crash`) and how
    /// many lines the first Run takes from the buffers (the Live Window).
    /// It reads the whole device with `-v uid`: which lines are an app's is
    /// worked out by the source (`adb::appset`), which also cuts the uid
    /// column out, so what is stored is the `-v threadtime` shape.
    Logcat { buffers: String, lines: u32 },
}

/// Where a Command Preset's output starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Start {
    /// From a time, in the notation of the tool (`@1760842923` for
    /// journalctl, the output's own `2026-10-19T03:02:03.123456789Z` for
    /// Docker and kubectl).
    Since(String),
}

impl PresetFields {
    /// The command that starts at `start`.
    pub(crate) fn render(&self, start: &Start) -> String {
        render(self, start)
    }

    /// The command of the first Run of a Logcat: the newest `lines` the
    /// buffers hold, then new lines. `None` for the other presets.
    pub fn first_command(&self) -> Option<String> {
        match self {
            PresetFields::Logcat { buffers, lines } => Some(logcat(buffers, &(*lines).max(1).to_string())),
            _ => None,
        }
    }
}

/// `logcat` with the year, zone and uid in each line, reading `buffers` from
/// `since` (`-T`: a count of lines, or `seconds.millis`).
fn logcat(buffers: &str, since: &str) -> String {
    let mut command = "logcat -v threadtime -v year -v zone -v uid".to_string();
    let buffers: String = buffers.chars().filter(|c| c.is_ascii_lowercase() || *c == ',').collect();
    let buffers = buffers.trim_matches(',');
    if !buffers.is_empty() {
        command.push_str(&format!(" -b {buffers}"));
    }
    command.push_str(&format!(" -T {}", since_value(since)));
    command
}

/// The command a Command Preset writes.
pub(crate) fn render(fields: &PresetFields, start: &Start) -> String {
    let mut command = String::new();
    match fields {
        PresetFields::Journal { unit, .. } => {
            command.push_str("journalctl --no-pager -o short-iso-precise -f");
            match start {
                Start::Since(ts) => command.push_str(&format!(" --since {}", since_value(ts))),
            }
            if !unit.is_empty() {
                command.push_str(&format!(" -u {}", shell_quote(unit)));
            }
        }
        PresetFields::Docker { container, .. } => {
            command.push_str("docker logs -f --timestamps");
            match start {
                Start::Since(ts) => command.push_str(&format!(" --since {}", since_value(ts))),
            }
            command.push(' ');
            command.push_str(&shell_quote(container));
        }
        PresetFields::Kube { pod, namespace, container, context, .. } => {
            command.push_str("kubectl logs -f --timestamps");
            match start {
                Start::Since(ts) => command.push_str(&format!(" --since-time={}", since_value(ts))),
            }
            if !context.is_empty() {
                command.push_str(&format!(" --context {}", shell_quote(context)));
            }
            if !namespace.is_empty() {
                command.push_str(&format!(" -n {}", shell_quote(namespace)));
            }
            if !container.is_empty() {
                command.push_str(&format!(" -c {}", shell_quote(container)));
            }
            command.push(' ');
            command.push_str(&shell_quote(pod));
        }
        PresetFields::Logcat { buffers, .. } => {
            let Start::Since(ts) = start;
            command = logcat(buffers, ts);
        }
    }
    command
}

/// A time as the flag takes it: as is when it is made of safe characters
/// (always, for what comes from output), quoted otherwise.
fn since_value(ts: &str) -> String {
    let safe = !ts.is_empty()
        && ts.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '.' | '+' | '-' | '@' | '_'));
    if safe { ts.to_string() } else { shell_quote(ts) }
}

#[cfg(test)]
mod logcat_tests {
    use super::*;

    #[test]
    fn logcat_commands() {
        let p = PresetFields::Logcat { buffers: "main,system,crash".into(), lines: 5000 };
        assert_eq!(
            p.first_command().unwrap(),
            "logcat -v threadtime -v year -v zone -v uid -b main,system,crash -T 5000"
        );
        assert_eq!(
            p.render(&Start::Since("1797471367.198".into())),
            "logcat -v threadtime -v year -v zone -v uid -b main,system,crash -T 1797471367.198"
        );
        // Nothing but buffer names gets into the command.
        let odd = PresetFields::Logcat { buffers: "main;rm -rf /,events".into(), lines: 0 };
        assert_eq!(odd.first_command().unwrap(), "logcat -v threadtime -v year -v zone -v uid -b mainrmrf,events -T 1");
        assert_eq!(PresetFields::Journal { unit: String::new(), lines: 1 }.first_command(), None);
    }
}
