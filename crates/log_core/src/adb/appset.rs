//! The processes of the apps a Logcat follows (openspec `adb-logcat`,
//! decision 15): which lines of the device's whole logcat are the apps'.
//!
//! A line is the apps' when it comes from a uid of theirs, or from a pid
//! that is one of their processes, or when the system (uid 1000) writes about
//! one of their packages or processes (start, death, ANR). The set learns
//! new processes from `ActivityManager`'s `Start proc` line, which is logged
//! before the process can log, and forgets them at `has died` and `Killing`.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use crate::live::splitter::LineSplitter;

/// The uid the system server logs under.
const SYSTEM_UID: u32 = 1000;
/// Uids per Android user.
const PER_USER: u32 = 100_000;
/// First uid of an app inside a user; the ones below are the system's, shared
/// by many packages (a package can run as the system uid).
const FIRST_APP_UID: u32 = 10_000;
/// First uid of an isolated process inside a user.
const FIRST_ISOLATED_UID: u32 = 99_000;

/// The packages followed, and what is known of their processes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppSet {
    packages: Vec<String>,
    uids: HashSet<u32>,
    /// pid → process name (`com.example.maps:remote`).
    pids: HashMap<u32, String>,
}

impl AppSet {
    /// The set of `packages` (blanks and repeats left out), knowing no
    /// process yet.
    pub fn new(packages: Vec<String>) -> Self {
        let mut kept: Vec<String> = Vec::new();
        for p in packages {
            let p = p.trim();
            if !p.is_empty() && !kept.iter().any(|k| k == p) {
                kept.push(p.to_string());
            }
        }
        Self { packages: kept, uids: HashSet::new(), pids: HashMap::new() }
    }

    pub fn packages(&self) -> &[String] {
        &self.packages
    }

    /// Add the uids of the packages (all users). A uid of the system's
    /// (below 10000, shared) is left out: it would keep every line the
    /// system logs; such an app is found by its processes.
    pub fn seed_uids(&mut self, uids: impl IntoIterator<Item = u32>) {
        for uid in uids {
            self.add_uid(uid);
        }
    }

    fn add_uid(&mut self, uid: u32) -> bool {
        if uid % PER_USER < FIRST_APP_UID {
            return false;
        }
        self.uids.insert(uid)
    }

    /// Is `name` a process of one of the packages: the package itself or
    /// `<package>:<suffix>`.
    fn is_ours(&self, name: &str) -> bool {
        self.packages.iter().any(|p| name == p || name.strip_prefix(p.as_str()).is_some_and(|rest| rest.starts_with(':')))
    }

    /// Take the processes of the apps from the output of `ps -A -o
    /// PID,UID,NAME` (or the older `ps`, whose header names the columns): the
    /// pids known are replaced by the ones listed (a snapshot is the truth),
    /// and the uid of each joins the uids, an isolated one too. Whether
    /// anything changed.
    pub fn seed_processes(&mut self, ps_output: &str) -> bool {
        let (mut pid_col, mut uid_col) = (0usize, 1usize);
        let mut found: HashMap<u32, String> = HashMap::new();
        let mut changed = false;
        for line in ps_output.lines() {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 3 {
                continue;
            }
            if cols.iter().any(|c| *c == "PID") && cols[0].parse::<u32>().is_err() {
                pid_col = cols.iter().position(|c| *c == "PID").unwrap_or(0);
                uid_col = cols.iter().position(|c| *c == "UID").or_else(|| cols.iter().position(|c| *c == "USER")).unwrap_or(1);
                continue;
            }
            let Some(name) = cols.last() else { continue };
            let (Some(pid), Some(uid)) = (cols.get(pid_col).and_then(|c| c.parse::<u32>().ok()), cols.get(uid_col).and_then(|c| parse_uid(c)))
            else {
                continue;
            };
            if self.is_ours(name) {
                found.insert(pid, (*name).to_string());
                changed |= self.add_uid(uid);
            }
        }
        if found != self.pids {
            changed = true;
            self.pids = found;
        }
        changed
    }

    /// Does the line of `uid` and `pid`, with `message` (what comes after the
    /// level: tag and text), belong to the apps.
    pub fn keeps(&self, uid: u32, pid: u32, message: &str) -> bool {
        if self.uids.contains(&uid) || self.pids.contains_key(&pid) {
            return true;
        }
        uid == SYSTEM_UID && self.names_us(message)
    }

    /// Does a line of the system name a package of the set or one of its
    /// processes.
    fn names_us(&self, message: &str) -> bool {
        self.packages.iter().any(|p| names_package(message, p)) || self.pids.keys().any(|pid| names_pid(message, *pid))
    }

    /// The system's `Start proc <pid>:<name>/<uid> for …` (older Androids:
    /// `Start proc <name> for …: pid=<pid> uid=<uid> …`): a process of an app
    /// is added, with its uid. Whether the set changed.
    pub fn seen_start(&mut self, line: &str) -> bool {
        let Some(at) = line.find("Start proc ") else { return false };
        let rest = &line[at + "Start proc ".len()..];
        let Some(token) = rest.split_whitespace().next() else { return false };
        let parsed = parse_start_new(token).or_else(|| parse_start_old(token, rest));
        let Some((pid, name, uid)) = parsed else { return false };
        if !self.is_ours(name) {
            return false;
        }
        let mut changed = uid.is_some_and(|u| self.add_uid(u));
        if self.pids.insert(pid, name.to_string()).as_deref() != Some(name) {
            changed = true;
        }
        changed
    }

    /// The system's `Process <name> (pid N) has died` and `Killing
    /// <pid>:<name>/<uid> …`: the pid goes. Its uid stays, so a later process
    /// of the same uid is still kept. Whether the set changed.
    pub fn seen_death(&mut self, line: &str) -> bool {
        let pid = died_pid(line).or_else(|| killed_pid(line));
        pid.is_some_and(|p| self.pids.remove(&p).is_some())
    }

    /// The processes known, `(pid, name)` sorted by pid.
    pub fn processes(&self) -> Vec<(u32, String)> {
        let mut out: Vec<(u32, String)> = self.pids.iter().map(|(p, n)| (*p, n.clone())).collect();
        out.sort();
        out
    }
}

/// `4190:com.example.maps:remote/u0a234`.
fn parse_start_new(token: &str) -> Option<(u32, &str, Option<u32>)> {
    let (pid, tail) = token.split_once(':')?;
    let pid: u32 = pid.parse().ok()?;
    let (name, uid) = tail.rsplit_once('/')?;
    if name.is_empty() {
        return None;
    }
    Some((pid, name, parse_uid(uid)))
}

/// `com.example for activity …: pid=4127 uid=10123 gids={…}`.
fn parse_start_old<'a>(token: &'a str, rest: &str) -> Option<(u32, &'a str, Option<u32>)> {
    let pid: u32 = value_after(rest, " pid=")?.parse().ok()?;
    let uid = value_after(rest, " uid=").and_then(parse_uid);
    Some((pid, token, uid))
}

/// The word after `key` in `text`.
fn value_after<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let at = text.find(key)?;
    text[at + key.len()..].split(|c: char| c.is_whitespace() || c == ',').next().filter(|v| !v.is_empty())
}

/// `Process com.example:remote (pid 5340) has died: …`.
fn died_pid(line: &str) -> Option<u32> {
    let at = line.find("(pid ")?;
    let rest = &line[at + "(pid ".len()..];
    let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 || !rest[digits..].starts_with(") has died") {
        return None;
    }
    rest[..digits].parse().ok()
}

/// `Killing 4574:com.example/u0a145 (adj 700): …`.
fn killed_pid(line: &str) -> Option<u32> {
    let at = line.find("Killing ")?;
    let rest = &line[at + "Killing ".len()..];
    let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 || !rest[digits..].starts_with(':') {
        return None;
    }
    rest[..digits].parse().ok()
}

/// A uid as logcat's `-v uid`, `ps` and `Start proc` write it: a number,
/// `u0a234` / `u0_a234` (app 10234 of user 0), `u0i3` / `u0_i3` (isolated,
/// 99003), `system` (1000), `root` (0), `shell` (2000). Other users add
/// 100000 each.
pub fn parse_uid(text: &str) -> Option<u32> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    if t.bytes().all(|b| b.is_ascii_digit()) {
        return t.parse().ok();
    }
    match t {
        "root" => return Some(0),
        "system" => return Some(SYSTEM_UID),
        "shell" => return Some(2000),
        _ => {}
    }
    let rest = t.strip_prefix('u')?;
    let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    let user: u32 = rest[..digits].parse().ok()?;
    let rest = &rest[digits..];
    let rest = rest.strip_prefix('_').unwrap_or(rest);
    let (first, number) = match rest.as_bytes().first()? {
        b'a' => (FIRST_APP_UID, &rest[1..]),
        b'i' => (FIRST_ISOLATED_UID, &rest[1..]),
        _ => return None,
    };
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let number: u32 = number.parse().ok()?;
    user.checked_mul(PER_USER)?.checked_add(first)?.checked_add(number)
}

fn word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Does `message` name `package` as a whole name: not inside a longer package
/// name (`com.example` in `com.example.maps` or `my.com.example`).
fn names_package(message: &str, package: &str) -> bool {
    message.match_indices(package).any(|(at, _)| {
        let before_ok = message[..at].chars().next_back().is_none_or(|c| !word_char(c) && c != '.');
        let mut after = message[at + package.len()..].chars();
        let after_ok = match after.next() {
            None => true,
            Some(c) if word_char(c) => false,
            Some('.') => !after.next().is_some_and(word_char),
            Some(_) => true,
        };
        before_ok && after_ok
    })
}

/// Does `message` name `pid` as a process: the number alone (pid 41 is not
/// in 4127), after `pid`, `Start proc` or `Killing` (`pid 4127`, `(pid
/// 4127)`, `pid=4127`, `PID: 4127`, `Start proc 4127:…`, `Killing 4127:…`).
fn names_pid(message: &str, pid: u32) -> bool {
    let digits = pid.to_string();
    message.match_indices(digits.as_str()).any(|(at, _)| {
        let before = &message[..at];
        let after = &message[at + digits.len()..];
        if before.chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric()) {
            return false;
        }
        if after.chars().next().is_some_and(|c| c.is_ascii_alphanumeric()) {
            return false;
        }
        let head = before.trim_end_matches([' ', '=', ':', '(', '[']).to_ascii_lowercase();
        ["pid", "proc", "killing"].iter().any(|key| {
            head.strip_suffix(key).is_some_and(|rest| !rest.chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric()))
        })
    })
}

// ---------------------------------------------------------------------------
// The filter of a Logcat Run
// ---------------------------------------------------------------------------

/// What the filter needs of a logcat line.
struct Cut<'a> {
    /// `u32::MAX` when the line has no uid column or names no known uid.
    uid: u32,
    pid: u32,
    /// What follows the level: tag and text.
    message: &'a str,
    /// The uid column with the blanks before it, to cut out.
    uid_span: Option<(usize, usize)>,
}

/// The next word of `s` at or after byte `from`: its start and end.
fn word(s: &str, from: usize) -> Option<(usize, usize)> {
    let b = s.as_bytes();
    let mut i = from;
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= b.len() {
        return None;
    }
    let start = i;
    while i < b.len() && !b[i].is_ascii_whitespace() {
        i += 1;
    }
    Some((start, i))
}

/// Cut a line `2026-12-18 00:01:06.205 +0700 10145  5019  5019 I tag: text`
/// (`-v threadtime -v year -v zone -v uid`; the year and the zone are absent
/// on the oldest Androids, the uid column when `uid_column` is false) into
/// what the filter reads. `None` for a line that is not a log line
/// (`--------- beginning of main`).
fn cut(line: &str, uid_column: bool) -> Option<Cut<'_>> {
    let (s, e) = word(line, 0)?;
    let date = &line[s..e];
    let dated = (date.len() == 10 && date.as_bytes()[4] == b'-') || (date.len() == 5 && date.as_bytes()[2] == b'-');
    if !dated {
        return None;
    }
    let (s, mut at) = word(line, e)?;
    if !line[s..at].contains(':') {
        return None;
    }
    // The zone, when the line has one.
    if let Some((s, e)) = word(line, at) {
        if matches!(line.as_bytes()[s], b'+' | b'-') && line[s + 1..e].bytes().all(|b| b.is_ascii_digit()) {
            at = e;
        }
    }
    let header_end = at;
    let (mut uid, mut uid_span) = (u32::MAX, None);
    if uid_column {
        let (s, e) = word(line, at)?;
        uid = parse_uid(&line[s..e]).unwrap_or(u32::MAX);
        uid_span = Some((header_end, e));
        at = e;
    }
    let (s, e) = word(line, at)?;
    let pid: u32 = line[s..e].parse().ok()?;
    let (s, e) = word(line, e)?;
    line[s..e].parse::<u32>().ok()?;
    let (s, e) = word(line, e)?;
    if e - s != 1 || !line.as_bytes()[s].is_ascii_uppercase() {
        return None;
    }
    Some(Cut { uid, pid, message: line[e..].trim_start(), uid_span })
}

/// Keeps the lines of the apps out of a whole-device logcat of one Run, and
/// learns their processes as it reads. Lines go in as bytes as the device
/// writes them; what comes out is the kept lines, each with its line end,
/// with the uid column cut out so that they have the `-v threadtime` shape
/// the rest of the app reads.
pub(crate) struct LogcatFilter {
    apps: AppSet,
    /// The stream has the `-v uid` column (not on Android 6 and older, which
    /// keeps lines by pid only).
    uid_column: bool,
    /// The processes changed since they were last taken.
    changed: bool,
    splitter: LineSplitter,
}

impl LogcatFilter {
    pub(crate) fn new(apps: AppSet, uid_column: bool) -> Self {
        // The first `take_processes` gives the set as seeded.
        Self { apps, uid_column, changed: true, splitter: LineSplitter::new() }
    }

    /// The line to store for `line` (`None`: not the apps'). The system's
    /// `Start proc` and death lines are learned from before the line is asked
    /// about, so the line of a new process is the first one kept.
    pub(crate) fn line<'a>(&mut self, line: &'a str) -> Option<Cow<'a, str>> {
        // Not a log line: written as it is.
        let Some(cut) = cut(line, self.uid_column) else { return Some(Cow::Borrowed(line)) };
        // Only the system's lines say who starts and dies: an app cannot make
        // itself another one's process by logging the same words.
        if self.uid_column && cut.uid == SYSTEM_UID {
            if cut.message.contains("Start proc ") {
                self.changed |= self.apps.seen_start(cut.message);
            } else if cut.message.contains("has died") || cut.message.contains("Killing ") {
                self.changed |= self.apps.seen_death(cut.message);
            }
        }
        if !self.apps.keeps(cut.uid, cut.pid, cut.message) {
            return None;
        }
        Some(match cut.uid_span {
            Some((from, to)) => Cow::Owned(format!("{}{}", &line[..from], &line[to..])),
            None => Cow::Borrowed(line),
        })
    }

    /// Bytes of the stream in, the kept lines out.
    pub(crate) fn feed(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for line in self.splitter.push(bytes) {
            self.write(&line, &mut out);
        }
        out
    }

    /// The stream ended: what was written without a line end is a line now.
    pub(crate) fn finish(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        if let Some(last) = self.splitter.finish() {
            self.write(&last, &mut out);
        }
        out
    }

    fn write(&mut self, line: &str, out: &mut Vec<u8>) {
        if let Some(kept) = self.line(line) {
            out.extend_from_slice(kept.as_bytes());
            out.push(b'\n');
        }
    }

    /// A new `ps` of the device (every 2 s on Android 6 and older).
    pub(crate) fn seed_processes(&mut self, ps_output: &str) {
        self.changed |= self.apps.seed_processes(ps_output);
    }

    /// The processes, when they changed since last taken (and the first time).
    pub(crate) fn take_processes(&mut self) -> Option<Vec<(u32, String)>> {
        std::mem::take(&mut self.changed).then(|| self.apps.processes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PS: &str = "  PID   UID NAME\n\
        1     0 init\n\
        629  1000 system_server\n\
        4127 10145 com.example.maps\n\
        4190 10145 com.example.maps:remote\n\
        4300 99003 com.example.maps:render\n\
        4400 10200 com.example.mapsfake\n\
        4500 10201 com.other.app\n\
        5000 0 [kworker/R-rcu_g]\n";

    fn maps() -> AppSet {
        let mut a = AppSet::new(vec!["com.example.maps".into()]);
        a.seed_uids([10145]);
        a.seed_processes(PS);
        a
    }

    #[test]
    fn uid_forms() {
        assert_eq!(parse_uid("10145"), Some(10145));
        assert_eq!(parse_uid("u0a234"), Some(10234));
        assert_eq!(parse_uid("u0_a234"), Some(10234));
        assert_eq!(parse_uid("u0i3"), Some(99003));
        assert_eq!(parse_uid("u0_i3"), Some(99003));
        assert_eq!(parse_uid("u10a5"), Some(1_010_005));
        assert_eq!(parse_uid("u10_i1"), Some(1_099_001));
        assert_eq!(parse_uid("system"), Some(1000));
        assert_eq!(parse_uid("root"), Some(0));
        assert_eq!(parse_uid("shell"), Some(2000));
        assert_eq!(parse_uid("radio"), None);
        assert_eq!(parse_uid("u0x3"), None);
        assert_eq!(parse_uid("u0a"), None);
        assert_eq!(parse_uid(""), None);
    }

    #[test]
    fn ps_gives_the_processes_and_their_uids() {
        let a = maps();
        assert_eq!(
            a.processes(),
            vec![
                (4127, "com.example.maps".to_string()),
                (4190, "com.example.maps:remote".to_string()),
                (4300, "com.example.maps:render".to_string()),
            ]
        );
        // `com.example.mapsfake` and `com.other.app` are other apps.
        assert!(!a.keeps(10200, 4400, "x"));
        assert!(!a.keeps(10201, 4500, "x"));
    }

    #[test]
    fn ps_alone_is_enough_to_know_the_uids_even_an_isolated_one() {
        let mut a = AppSet::new(vec!["com.example.maps".into()]);
        assert!(a.seed_processes(PS));
        assert!(a.keeps(10145, 9999, "any message"));
        // The isolated process has its own uid, found from its name.
        assert!(a.keeps(99003, 9998, "any message"));
        // The same snapshot again changes nothing.
        assert!(!a.seed_processes(PS));
    }

    #[test]
    fn a_snapshot_replaces_the_pids() {
        let mut a = maps();
        let later = "PID UID NAME\n4127 10145 com.example.maps\n";
        assert!(a.seed_processes(later));
        assert_eq!(a.processes(), vec![(4127, "com.example.maps".to_string())]);
    }

    #[test]
    fn an_older_ps_names_its_columns() {
        let ps = "USER PID PPID VSIZE RSS WCHAN PC NAME\n\
            root 1 0 1000 100 ffffffff 00000000 S /init\n\
            u0_a145 4127 1 9000 900 ffffffff 00000000 S com.example.maps\n";
        let mut a = AppSet::new(vec!["com.example.maps".into()]);
        a.seed_processes(ps);
        assert_eq!(a.processes(), vec![(4127, "com.example.maps".to_string())]);
        assert!(a.keeps(10145, 1, "x"));
    }

    #[test]
    fn same_uid_is_kept_whatever_the_pid_and_others_are_dropped() {
        let a = maps();
        assert!(a.keeps(10145, 12345, "a new process of the app, not known yet"));
        assert!(!a.keeps(10146, 12345, "another app"));
        assert!(!a.keeps(10146, 4300 + 1, "another app, another pid"));
    }

    #[test]
    fn a_known_pid_is_kept_with_any_uid() {
        let a = maps();
        assert!(a.keeps(10999, 4190, "x"));
    }

    #[test]
    fn a_system_line_naming_the_package_is_kept() {
        let a = maps();
        assert!(a.keeps(1000, 629, "ActivityManager: ANR in com.example.maps (com.example.maps/.Main)"));
        assert!(a.keeps(1000, 629, "ActivityManager: Start proc 9000:com.example.maps/u0a145 for service {x}"));
        assert!(a.keeps(1000, 629, "ActivityManager: Process com.example.maps:remote (pid 4190) has died: prcp"));
        // A longer package name is another app's.
        assert!(!a.keeps(1000, 629, "ActivityManager: ANR in com.example.maps.beta (x)"));
        assert!(!a.keeps(1000, 629, "ActivityManager: Start proc 1:org.com.example.maps/u0a9 for x"));
        assert!(!a.keeps(1000, 629, "ActivityManager: ANR in com.other.app (com.other.app/.Main)"));
        // Only the system's lines are read for names: an app cannot pull in its neighbours.
        assert!(!a.keeps(10300, 7777, "I am com.example.maps"));
    }

    #[test]
    fn a_system_line_naming_a_pid_is_kept_and_a_prefix_of_it_is_not() {
        let a = maps();
        assert!(a.keeps(1000, 629, "ActivityManager: Killing 4127:com.nothing/u0a1 (adj 0)"));
        assert!(a.keeps(1000, 629, "ActivityManager: something (pid 4127) happened"));
        assert!(a.keeps(1000, 629, "ActivityManager: pid=4190 gone"));
        assert!(a.keeps(1000, 629, "DEBUG: pid: 4300, tid: 4300, name: x"));
        assert!(a.keeps(1000, 629, "ActivityManager: Start proc 4127:whatever/u0a2 for x"));
        // Pid 41 is not in 4127, and 4127 is not in 14127 or 41270.
        let mut b = AppSet::new(vec!["com.example.maps".into()]);
        b.seed_processes("PID UID NAME\n41 10145 com.example.maps\n");
        assert!(!b.keeps(1000, 629, "ActivityManager: Process x (pid 4127) has died"));
        assert!(!b.keeps(1000, 629, "ActivityManager: pid 410 and pid 141 and pid 41270"));
        assert!(b.keeps(1000, 629, "ActivityManager: Process x (pid 41) has died"));
        // A bare number that is no pid is no mention.
        assert!(!a.keeps(1000, 629, "ActivityManager: took 4127 ms"));
    }

    #[test]
    fn a_new_process_is_kept_from_its_start_proc_line_on() {
        let mut a = AppSet::new(vec!["com.example.maps".into()]);
        a.seed_uids([10145]);
        // Another uid (a second user or an isolated process): not known yet.
        assert!(!a.keeps(1010145, 5019, "first line"));
        let line = "ActivityManager: Start proc 5019:com.example.maps:remote/u10a145 for service {com.example.maps/.Sync}";
        assert!(a.seen_start(line));
        assert!(a.keeps(1010145, 5019, "first line"));
        // Its uid is known too: a sibling process of that uid is kept.
        assert!(a.keeps(1010145, 5020, "sibling"));
        assert_eq!(a.processes(), vec![(5019, "com.example.maps:remote".to_string())]);
        // The same line again says nothing new.
        assert!(!a.seen_start(line));
    }

    #[test]
    fn start_proc_of_another_app_is_ignored() {
        let mut a = maps();
        assert!(!a.seen_start("ActivityManager: Start proc 6000:com.other.app/u0a201 for activity {x}"));
        assert!(!a.seen_start("ActivityManager: Start proc 6001:com.example.mapsfake/u0a202 for activity {x}"));
        assert!(!a.keeps(10202, 6001, "x"));
        assert!(!a.seen_start("ActivityManager: nothing to see"));
    }

    #[test]
    fn start_proc_of_an_isolated_process_gives_its_uid() {
        let mut a = AppSet::new(vec!["com.example.maps".into()]);
        assert!(a.seen_start("ActivityManager: Start proc 7000:com.example.maps:render/u0i3 for service {x}"));
        assert!(a.keeps(99003, 1, "line of the isolated process"));
    }

    #[test]
    fn older_start_proc_wording() {
        let mut a = AppSet::new(vec!["com.example.maps".into()]);
        assert!(a.seen_start("ActivityManager: Start proc com.example.maps for activity com.example.maps/.Main: pid=4127 uid=10123 gids={50123, 3003}"));
        assert_eq!(a.processes(), vec![(4127, "com.example.maps".to_string())]);
        assert!(a.keeps(10123, 1, "x"));
    }

    #[test]
    fn death_removes_the_pid_and_keeps_the_uid() {
        let mut a = maps();
        assert!(a.seen_death("ActivityManager: Process com.example.maps:remote (pid 4190) has died: prcp BFGS"));
        assert!(!a.processes().iter().any(|(p, _)| *p == 4190));
        // The same uid still keeps a later process.
        assert!(a.keeps(10145, 4190, "late line of the process, or the next one"));
        // A process that is not known: nothing changes.
        assert!(!a.seen_death("ActivityManager: Process com.other (pid 99) has died: x"));
        assert!(!a.seen_death("ActivityManager: Process com.example.maps (pid 4127) is fine"));
        // Killing too.
        assert!(a.seen_death("ActivityManager: Killing 4127:com.example.maps/u0a145 (adj 700): stop com.example.maps due to from pid 5013"));
        assert!(!a.seen_death("ActivityManager: Killing 4127:com.example.maps/u0a145 (adj 700): again"));
    }

    #[test]
    fn a_package_that_runs_as_the_system_uid_is_found_by_its_pids_only() {
        let mut a = AppSet::new(vec!["com.android.settings".into()]);
        a.seed_uids([1000]);
        a.seed_processes("PID UID NAME\n629 1000 system_server\n1073 1000 com.android.settings\n");
        assert_eq!(a.processes(), vec![(1073, "com.android.settings".to_string())]);
        // The system's uid does not keep all the system's lines.
        assert!(!a.keeps(1000, 629, "ActivityManager: something about nothing"));
        // The app's own process is kept, and a system line that names it.
        assert!(a.keeps(1000, 1073, "Settings: hello"));
        assert!(a.keeps(1000, 629, "ActivityManager: Displayed com.android.settings/.Settings"));
        // A process started later joins by its Start proc line.
        assert!(a.seen_start("ActivityManager: Start proc 2000:com.android.settings:remote/1000 for service {x}"));
        assert!(a.keeps(1000, 2000, "x"));
        assert!(!a.keeps(1000, 629, "ActivityManager: unrelated"));
    }

    #[test]
    fn several_packages_and_blanks() {
        let mut a = AppSet::new(vec![" com.a ".into(), String::new(), "com.b".into(), "com.a".into()]);
        assert_eq!(a.packages(), ["com.a", "com.b"]);
        a.seed_uids([10001, 10002]);
        assert!(a.keeps(10001, 1, "x"));
        assert!(a.keeps(10002, 1, "x"));
        assert!(!a.keeps(10003, 1, "x"));
    }
}

#[cfg(test)]
mod filter_tests {
    use super::*;

    const PS: &str = "PID UID NAME\n4127 10145 com.example.maps\n4190 10145 com.example.maps:remote\n4300 99003 com.example.maps:render\n";

    fn filter() -> LogcatFilter {
        let mut apps = AppSet::new(vec!["com.example.maps".into()]);
        apps.seed_uids([10145]);
        let mut f = LogcatFilter::new(apps, true);
        f.seed_processes(PS);
        f
    }

    fn run(f: &mut LogcatFilter, text: &str) -> String {
        String::from_utf8(f.feed(text.as_bytes())).unwrap()
    }

    #[test]
    fn a_line_is_cut_into_its_parts() {
        let l = "2026-12-18 00:01:06.205 +0700 10145  5019  5019 I .apps.messaging: Using GC.";
        let c = cut(l, true).unwrap();
        assert_eq!((c.uid, c.pid, c.message), (10145, 5019, ".apps.messaging: Using GC."));
        assert!(cut("2026-12-18 00:01:06.205 +0700  1000   629   658 I ActivityManager: x", true).is_some_and(|c| c.uid == 1000));
        assert!(cut("2026-12-18 00:01:06.205 +0700 u0_a145  5019  5019 I t: x", true).is_some_and(|c| c.uid == 10145));
        assert!(cut("--------- beginning of main", true).is_none());
        // No uid column: the line is read as threadtime.
        assert!(cut("2026-12-18 00:01:06.205 +0700  5019  5019 I t: x", false).is_some_and(|c| c.pid == 5019));
        // Asked for a uid column, a line without one is no log line.
        assert!(cut("2026-12-18 00:01:06.205 +0700  5019  5019 I t: x", true).is_none());
        // No year, no zone: the oldest Androids.
        assert!(cut("12-18 00:01:06.205  5019  5019 I t: x", false).is_some_and(|c| c.pid == 5019));
    }

    #[test]
    fn the_apps_lines_are_kept_with_the_uid_cut_out_and_the_rest_dropped() {
        let mut f = filter();
        let input = "--------- beginning of main\n\
            2026-12-18 00:01:06.205 +0700 10145  4127  4127 I maps: main process\n\
            2026-12-18 00:01:06.206 +0700 10146  4500  4500 I other: not ours\n\
            2026-12-18 00:01:06.207 +0700 99003  4300  4300 I render: isolated\n\
            2026-12-18 00:01:06.208 +0700  1000   629   658 W ActivityManager: ANR in com.example.maps (com.example.maps/.Main)\n\
            2026-12-18 00:01:06.209 +0700  1000   629   658 W ActivityManager: ANR in com.other (com.other/.Main)\n";
        let out = run(&mut f, input);
        assert_eq!(
            out,
            "--------- beginning of main\n\
            2026-12-18 00:01:06.205 +0700  4127  4127 I maps: main process\n\
            2026-12-18 00:01:06.207 +0700  4300  4300 I render: isolated\n\
            2026-12-18 00:01:06.208 +0700   629   658 W ActivityManager: ANR in com.example.maps (com.example.maps/.Main)\n"
        );
    }

    #[test]
    fn a_new_process_is_kept_from_its_start_line_and_its_death_is_learned() {
        let mut f = filter();
        assert_eq!(f.take_processes().unwrap().len(), 3);
        assert!(f.take_processes().is_none());
        let start = "2026-12-18 00:01:07.000 +0700  1000   629   658 I ActivityManager: Start proc 5019:com.example.maps:sync/u10a145 for service {x}\n";
        let first = "2026-12-18 00:01:07.001 +0700 1010145  5019  5019 I sync: hello\n";
        let out = run(&mut f, &format!("{start}{first}"));
        // Both kept: the start line names the package, the first line of the
        // process has a uid the start line taught.
        assert_eq!(out.lines().count(), 2, "{out}");
        assert_eq!(f.take_processes().unwrap().len(), 4);
        let died = "2026-12-18 00:01:08.000 +0700  1000   629  1746 I ActivityManager: Process com.example.maps:sync (pid 5019) has died: prcp\n";
        assert_eq!(run(&mut f, died).lines().count(), 1);
        let processes = f.take_processes().unwrap();
        assert!(!processes.iter().any(|(p, _)| *p == 5019));
        // The uid stays: a process of it that follows is still kept.
        assert_eq!(run(&mut f, "2026-12-18 00:01:09.000 +0700 1010145  5030  5030 I sync: again\n").lines().count(), 1);
    }

    #[test]
    fn an_app_cannot_start_a_process_by_saying_so() {
        let mut f = filter();
        let fake = "2026-12-18 00:01:07.000 +0700 10200  7000  7000 I evil: Start proc 7001:com.example.maps/u0a299 for x\n";
        assert_eq!(run(&mut f, fake), "");
        let later = "2026-12-18 00:01:07.001 +0700 10299  7001  7001 I evil: hi\n";
        assert_eq!(run(&mut f, later), "");
    }

    #[test]
    fn bytes_cut_anywhere_give_the_same_lines() {
        let mut f = filter();
        let input = "2026-12-18 00:01:06.205 +0700 10145  4127  4127 I maps: one\n2026-12-18 00:01:06.206 +0700 10146  4500  4500 I other: x\n2026-12-18 00:01:06.207 +0700 10145  4127  4127 I maps: two";
        let mut out = Vec::new();
        for chunk in input.as_bytes().chunks(7) {
            out.extend(f.feed(chunk));
        }
        out.extend(f.finish());
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "2026-12-18 00:01:06.205 +0700  4127  4127 I maps: one\n2026-12-18 00:01:06.207 +0700  4127  4127 I maps: two\n"
        );
    }

    #[test]
    fn without_a_uid_column_lines_are_kept_by_pid() {
        let mut f = LogcatFilter::new(AppSet::new(vec!["com.example.maps".into()]), false);
        f.seed_processes(PS);
        let out = run(
            &mut f,
            "2026-12-18 00:01:06.205 +0700  4127  4127 I maps: ours\n2026-12-18 00:01:06.206 +0700  4500  4500 I other: not\n",
        );
        assert_eq!(out, "2026-12-18 00:01:06.205 +0700  4127  4127 I maps: ours\n");
        // A new ps: the process died, another started.
        f.seed_processes("PID UID NAME\n4600 10145 com.example.maps\n");
        let out = run(&mut f, "2026-12-18 00:01:08.000 +0700  4127  4127 I maps: gone\n2026-12-18 00:01:08.001 +0700  4600  4600 I maps: new\n");
        assert_eq!(out, "2026-12-18 00:01:08.001 +0700  4600  4600 I maps: new\n");
        assert_eq!(f.take_processes().unwrap(), vec![(4600, "com.example.maps".to_string())]);
    }

    #[test]
    fn the_recorded_sample_with_uids_keeps_one_apps_lines() {
        let sample = include_str!("testdata/logcat_uid_app_lines.txt");
        let mut apps = AppSet::new(vec!["com.google.android.apps.messaging".into()]);
        apps.seed_uids([10145]);
        let mut f = LogcatFilter::new(apps, true);
        let out = run(&mut f, sample);
        // Every kept log line is the messaging app's or a system line about it, uid cut.
        for l in out.lines().filter(|l| !l.starts_with("---------")) {
            assert!(cut(l, false).is_some(), "{l}");
        }
        assert!(out.contains("Using CollectorTypeCMC GC."));
        assert!(out.contains("Start proc 5019:com.google.android.apps.messaging/u0a145"));
    }
}
