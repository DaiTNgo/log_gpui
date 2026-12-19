//! What the app needs to know about a Log Terminal that is not a screen
//! (openspec change `terminal-log-space`): the `ssh` hint (D13), the name a
//! command gives its Log Space (D18) and when the program waits for input
//! (the blinking button). Keys are not here: the screen's terminal sends them.

use std::time::Duration;

/// How long a pending line may stand with no output after it before the
/// program is taken to wait for input.
pub const WAIT_QUIET: Duration = Duration::from_secs(1);

/// Where an `ssh` line goes: `ssh deploy@prod-2 tail -F …`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SshTarget {
    pub host: String,
    pub user: Option<String>,
    pub port: Option<u16>,
}

/// The host an `ssh` command line names, with the user and port it gives
/// (`-p`, `-l`, `user@host`, `ssh://`); `None` when the line is no `ssh`.
pub fn ssh_target(line: &str) -> Option<SshTarget> {
    let words: Vec<&str> = line.split_whitespace().collect();
    if words.first().map(|w| w.rsplit('/').next().unwrap_or(w)) != Some("ssh") {
        return None;
    }
    let mut target = SshTarget::default();
    let mut i = 1;
    while i < words.len() {
        let w = words[i];
        // Options that take a value.
        let takes = |flag: &str| w == flag;
        if takes("-p") {
            target.port = words.get(i + 1).and_then(|p| p.parse().ok());
            i += 2;
        } else if takes("-l") {
            target.user = words.get(i + 1).map(|u| u.to_string());
            i += 2;
        } else if let Some(p) = w.strip_prefix("-p").filter(|p| p.parse::<u16>().is_ok()) {
            target.port = p.parse().ok();
            i += 1;
        } else if ["-i", "-o", "-F", "-J", "-L", "-R", "-D", "-b", "-c", "-E", "-e", "-I", "-m", "-O", "-Q", "-S", "-W", "-w"].contains(&w) {
            i += 2;
        } else if w.starts_with('-') {
            i += 1;
        } else {
            let host = w.strip_prefix("ssh://").unwrap_or(w);
            let host = host.split('/').next().unwrap_or(host);
            let (user, host) = match host.rsplit_once('@') {
                Some((u, h)) => (Some(u.to_string()), h),
                None => (None, host),
            };
            let (host, port) = match host.rsplit_once(':') {
                Some((h, p)) if p.parse::<u16>().is_ok() && !h.contains(':') => (h, p.parse().ok()),
                _ => (host, None),
            };
            if host.is_empty() {
                return None;
            }
            target.host = host.to_string();
            if user.is_some() {
                target.user = user;
            }
            if port.is_some() {
                target.port = port;
            }
            return Some(target);
        }
    }
    None
}

/// The name a command gives its Terminal Log Space: the line as typed, its
/// words squeezed to one space.
pub fn space_name(command: &str) -> String {
    let name = command.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() { "Terminal".to_string() } else { name }
}

/// The program waits for input: it printed an unfinished line and nothing
/// since for [`WAIT_QUIET`]. `quiet`: how long the pending line has stood.
pub fn waits_for_input(pending: &str, running: bool, quiet: Duration) -> bool {
    running && !pending.trim().is_empty() && quiet >= WAIT_QUIET
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ssh_line_names_its_host_user_and_port() {
        let t = ssh_target("ssh deploy@prod-2 tail -F /var/log/api/app.log").unwrap();
        assert_eq!(t, SshTarget { host: "prod-2".into(), user: Some("deploy".into()), port: None });
        let t = ssh_target("ssh -p 2222 -i ~/.ssh/key -l root web1 ls").unwrap();
        assert_eq!(t, SshTarget { host: "web1".into(), user: Some("root".into()), port: Some(2222) });
        let t = ssh_target("ssh -o StrictHostKeyChecking=no ops@10.0.0.4:2200").unwrap();
        assert_eq!(t, SshTarget { host: "10.0.0.4".into(), user: Some("ops".into()), port: Some(2200) });
        assert_eq!(ssh_target("/usr/bin/ssh prod-2").unwrap().host, "prod-2");
    }

    #[test]
    fn a_line_that_is_not_ssh_has_no_target() {
        assert_eq!(ssh_target("echo ssh prod-2"), None);
        assert_eq!(ssh_target("ssh"), None);
        assert_eq!(ssh_target("ssh -v"), None);
        assert_eq!(ssh_target("sshd prod-2"), None);
    }

    #[test]
    fn a_command_names_its_space_as_typed() {
        assert_eq!(space_name("docker  logs -f   api"), "docker logs -f api");
        assert_eq!(space_name("   "), "Terminal");
    }

    #[test]
    fn the_program_waits_after_a_pending_line_stood_a_second() {
        assert!(waits_for_input("Password:", true, Duration::from_millis(1000)));
        assert!(!waits_for_input("Password:", true, Duration::from_millis(900)));
        assert!(!waits_for_input("", true, Duration::from_secs(5)));
        assert!(!waits_for_input("Password:", false, Duration::from_secs(5)));
    }
}
