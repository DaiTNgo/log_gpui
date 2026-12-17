//! Telling a Rotated File by its name: `<name>.<N>`, `<name>-<YYYYMMDD>` or
//! `<name>-<YYYY-MM-DD>`, with or without a compression suffix. It is an
//! earlier Generation of the file `<name>`, not a file of its own. The same
//! rule gives the Log Name of a Source File (openspec change `add-swimlane`).

use crate::row_order::RotationNumbering;
use std::collections::HashMap;

const COMPRESSION: [&str; 5] = ["gz", "bz2", "xz", "zst", "Z"];

/// Where a rotation sits in the sequence of its file, by its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RotationKey {
    /// `<name>.<N>`: a bigger number is older.
    Number(u64),
    /// A date as `YYYYMMDDhhmmss` (a date alone has zeros for the time): a
    /// bigger date is newer.
    Date(u64),
}

impl RotationKey {
    /// Ascending is newest first.
    pub(crate) fn newest_first(self) -> i128 {
        match self {
            RotationKey::Number(n) => n as i128,
            RotationKey::Date(d) => -(d as i128),
        }
    }
}

/// The name a Rotated File was rotated from, by its name alone. `None` when
/// the name does not look like a rotation of anything.
pub(crate) fn rotated_base(name: &str) -> Option<&str> {
    rotation(name).map(|(base, _)| base)
}

/// The name a Rotated File was rotated from, and where it sits in the
/// sequence.
pub(crate) fn rotation(name: &str) -> Option<(&str, RotationKey)> {
    let mut stem = name;
    if let Some((rest, ext)) = stem.rsplit_once('.') {
        if COMPRESSION.contains(&ext) {
            stem = rest;
        }
    }
    let (base, key) = strip_rotation_suffix(stem)?;
    (!base.is_empty()).then_some((base, key))
}

fn all_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// `stem` without its `.<N>` or date suffix, and where that puts it in the
/// sequence; `None` when it has none.
pub(crate) fn strip_rotation_suffix(stem: &str) -> Option<(&str, RotationKey)> {
    // `<name>.<N>`
    if let Some((base, n)) = stem.rsplit_once('.') {
        if all_digits(n) {
            return Some((base, RotationKey::Number(n.parse().ok()?)));
        }
    }
    // `<name>-<YYYY-MM-DD>` or `<name>.<YYYY-MM-DD>`
    if stem.len() > 11 {
        let (base, tail) = stem.split_at(stem.len() - 11);
        let date = tail.strip_prefix('-').or_else(|| tail.strip_prefix('.'));
        if let Some(date) = date {
            let parts: Vec<&str> = date.split('-').collect();
            if parts.len() == 3
                && parts[0].len() == 4
                && parts[1].len() == 2
                && parts[2].len() == 2
                && parts.iter().all(|p| all_digits(p))
            {
                let day: u64 = parts.concat().parse().ok()?;
                return Some((base, RotationKey::Date(day * 1_000_000)));
            }
        }
    }
    // `<name>-<YYYYMMDD>` or `<name>-<YYYYMMDDhhmmss>`
    for len in [14usize, 8] {
        if stem.len() > len + 1 {
            let (base, tail) = stem.split_at(stem.len() - len - 1);
            if let Some(date) = tail.strip_prefix('-') {
                if date.len() == len && all_digits(date) {
                    let mut value: u64 = date.parse().ok()?;
                    if len == 8 {
                        value *= 1_000_000;
                    }
                    return Some((base, RotationKey::Date(value)));
                }
            }
        }
    }
    None
}

/// Where the file name starts in `source`: what stands before it (a
/// folder, `<server>:`, `<archive> › `) is not part of it.
fn name_start(source: &str) -> usize {
    [
        source.rfind('/').map(|i| i + 1),
        source.rfind(':').map(|i| i + 1),
        source.rfind(" › ").map(|i| i + " › ".len()),
    ]
    .into_iter()
    .flatten()
    .max()
    .unwrap_or(0)
}

/// The Log Name of a Source File called `source`: its file name without a
/// compression suffix and then a rotation suffix, by the rule above. What
/// stands before the file name (a folder, `<server>:`, `<archive> › `) is
/// kept. A name that is not a rotation stays whole, compression suffix and
/// all.
pub(crate) fn log_name(source: &str) -> &str {
    let name_at = name_start(source);
    match rotated_base(&source[name_at..]) {
        // The base is the start of the file name.
        Some(base) => &source[..name_at + base.len()],
        None => source,
    }
}

/// What the files of one Rotation Chain share (`source` up to the end of
/// the log's name, so `web1:/var/log/app.log` and `web2:/var/log/app.log`
/// are two chains), and the rotation the name tells; `None` for the
/// current file `<name>`, with or without a compression suffix.
fn chain_place(source: &str) -> (&str, Option<RotationKey>) {
    let name_at = name_start(source);
    let name = &source[name_at..];
    if let Some((base, key)) = rotation(name) {
        return (&source[..name_at + base.len()], Some(key));
    }
    let bare = match name.rsplit_once('.') {
        Some((rest, ext)) if COMPRESSION.contains(&ext) && !rest.is_empty() => rest,
        _ => name,
    };
    (&source[..name_at + bare.len()], None)
}

/// Every file of a list of Source Files in one lane (indices into `names`):
/// the files of a Rotation Chain together, the oldest first, and any other
/// file alone. The lanes are in the order of their first file in `names`
/// (a lane stands where the first of its files does).
///
/// A Rotation Chain is the files that are rotations of the same log:
/// `<name>`, `<name>.<N>`, `<name>-<YYYYMMDD>`, `<name>-<YYYY-MM-DD>`, each
/// with or without a compression suffix. Its order, oldest first:
/// - by number, the biggest first (`app.log.2`, `app.log.1`, `app.log`: the
///   file with no number is the newest) with [`RotationNumbering::HigherIsOlder`];
///   with `HigherIsNewer` the smallest first (`app.log`, `app.log.1`, ...);
/// - by date, the oldest first (the file with no date is the newest);
/// - files that tie keep their order in `names`.
pub fn rotation_lanes(names: &[&str], numbering: RotationNumbering) -> Vec<Vec<usize>> {
    let mut group_of: HashMap<&str, usize> = HashMap::new();
    let mut groups: Vec<Vec<(usize, Option<RotationKey>)>> = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let (base, key) = chain_place(name);
        let group = *group_of.entry(base).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[group].push((i, key));
    }
    let mut lanes: Vec<(usize, Vec<usize>)> = Vec::new();
    for mut group in groups {
        // Files that were never rotated (`app.log` and `app.log.gz`) are no chain.
        if group.len() < 2 || group.iter().all(|(_, key)| key.is_none()) {
            lanes.extend(group.into_iter().map(|(i, _)| (i, vec![i])));
            continue;
        }
        let dated = group.iter().any(|(_, key)| matches!(key, Some(RotationKey::Date(_))));
        group.sort_by_key(|&(_, key)| oldest_first(key, dated, numbering));
        let first = group.iter().map(|&(i, _)| i).min().unwrap_or(0);
        lanes.push((first, group.into_iter().map(|(i, _)| i).collect()));
    }
    lanes.sort_by_key(|&(first, _)| first);
    lanes.into_iter().map(|(_, lane)| lane).collect()
}

/// The Rotation Chains among `names`, as [`rotation_lanes`] without the
/// files that are not in one: each chain has two files or more, the oldest
/// first, and they are in the order of their first file in `names`.
pub fn rotation_chains(names: &[&str], numbering: RotationNumbering) -> Vec<Vec<usize>> {
    let mut lanes = rotation_lanes(names, numbering);
    lanes.retain(|lane| lane.len() > 1);
    lanes
}

/// Where a file sorts in its chain, the oldest first: numbers, then dates.
/// The file with no number counts as number 0 less than any, so it is the
/// newest when a higher number is older and the oldest when it is newer;
/// with dates in the chain it is the newest (it is the log still written).
fn oldest_first(key: Option<RotationKey>, dated: bool, numbering: RotationNumbering) -> (u8, i128) {
    match (key, numbering) {
        (Some(RotationKey::Number(n)), RotationNumbering::HigherIsOlder) => (0, -(n as i128)),
        (Some(RotationKey::Number(n)), RotationNumbering::HigherIsNewer) => (0, n as i128),
        (Some(RotationKey::Date(d)), _) => (1, d as i128),
        (None, _) if dated => (2, 0),
        (None, RotationNumbering::HigherIsOlder) => (0, 1),
        (None, RotationNumbering::HigherIsNewer) => (0, -1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_files_share_a_log_name() {
        for name in ["message", "message.0", "message.1"] {
            assert_eq!(log_name(name), "message");
        }
    }

    #[test]
    fn compression_and_rotation_both_go() {
        for name in ["db.log.1.gz", "db.log.2", "db.log-20261029"] {
            assert_eq!(log_name(name), "db.log");
        }
    }

    #[test]
    fn what_stands_before_the_name_is_kept() {
        assert_eq!(log_name("web1:/var/log/app.log.1"), "web1:/var/log/app.log");
        assert_eq!(log_name("web2:/var/log/app.log"), "web2:/var/log/app.log");
        assert_eq!(log_name("/var/log/app.log-2026-10-19.gz"), "/var/log/app.log");
        assert_eq!(log_name("web1:app.log.3"), "web1:app.log");
    }

    #[test]
    fn names_that_are_not_rotations_stay_whole() {
        assert_eq!(log_name("api.log"), "api.log");
        assert_eq!(log_name("trace.gz"), "trace.gz");
        assert_eq!(log_name("/var/log/"), "/var/log/");
        assert_eq!(log_name(""), "");
    }

    #[test]
    fn archive_entries_split_at_the_last_marker() {
        assert_eq!(log_name("logs-2026.tar.gz › app.log.1"), "logs-2026.tar.gz › app.log");
        assert_eq!(log_name("logs.tar.gz › var/log/db.log.2.gz"), "logs.tar.gz › var/log/db.log");
        assert_eq!(log_name("logs.zip › notes.txt"), "logs.zip › notes.txt");
    }

    fn lanes(names: &[&str], numbering: RotationNumbering) -> Vec<Vec<usize>> {
        rotation_lanes(names, numbering)
    }

    #[test]
    fn a_logrotate_chain_goes_oldest_first() {
        let names = ["app.log", "app.log.1", "app.log.2.gz"];
        assert_eq!(rotation_chains(&names, RotationNumbering::HigherIsOlder), [vec![2, 1, 0]]);
        // The files in any order give the same chain.
        let names = ["app.log.2.gz", "app.log", "app.log.1"];
        assert_eq!(rotation_chains(&names, RotationNumbering::HigherIsOlder), [vec![0, 2, 1]]);
    }

    #[test]
    fn higher_is_newer_reverses_the_numbers_and_the_file_with_none_is_the_oldest() {
        let names = ["app.log", "app.log.1", "app.log.2.gz"];
        assert_eq!(rotation_chains(&names, RotationNumbering::HigherIsNewer), [vec![0, 1, 2]]);
    }

    #[test]
    fn dates_go_oldest_first_whatever_the_numbering() {
        let names = ["db.log-20261029", "db.log", "db.log-2026-10-27.gz", "db.log-20261028"];
        for numbering in [RotationNumbering::HigherIsOlder, RotationNumbering::HigherIsNewer] {
            assert_eq!(rotation_chains(&names, numbering), [vec![2, 3, 0, 1]]);
        }
    }

    #[test]
    fn a_file_with_no_rotated_sibling_is_no_chain() {
        let names = ["api.log", "worker.log", "lonely.log.3"];
        assert!(rotation_chains(&names, RotationNumbering::default()).is_empty());
        assert_eq!(lanes(&names, RotationNumbering::default()), [vec![0], vec![1], vec![2]]);
        // Never rotated: a log and its compressed copy are two lanes.
        assert_eq!(lanes(&["app.log", "app.log.gz"], RotationNumbering::default()), [vec![0], vec![1]]);
    }

    #[test]
    fn a_chain_stands_where_its_first_file_does_and_chains_do_not_mix() {
        let names = ["worker.log", "api.log.1", "web2:/var/log/api.log", "api.log", "worker.log.1", "web1:/var/log/api.log.1", "web1:/var/log/api.log"];
        assert_eq!(
            lanes(&names, RotationNumbering::HigherIsOlder),
            [vec![4, 0], vec![1, 3], vec![2], vec![5, 6]]
        );
        assert_eq!(rotation_chains(&names, RotationNumbering::HigherIsOlder), [vec![4, 0], vec![1, 3], vec![5, 6]]);
    }

    #[test]
    fn archive_entries_chain_inside_their_archive() {
        let names = ["logs.tar.gz › app.log.1", "other.tar.gz › app.log", "logs.tar.gz › app.log"];
        assert_eq!(rotation_chains(&names, RotationNumbering::HigherIsOlder), [vec![0, 2]]);
    }
}
