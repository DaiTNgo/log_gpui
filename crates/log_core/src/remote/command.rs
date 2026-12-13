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
