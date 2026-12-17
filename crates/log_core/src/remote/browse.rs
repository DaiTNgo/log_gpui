//! Looking at a Server's files: listing a folder, and turning what the user
//! typed (a path or a glob) into the files to add.

use russh_sftp::client::SftpSession;
use russh_sftp::client::error::Error as SftpError;
use russh_sftp::protocol::StatusCode;

#[cfg(test)]
use super::picker_state::{SortKey, SortOrder};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    /// Seconds since the epoch.
    pub modified: Option<u64>,
    /// The permission bits (`0o7777`), when the Server tells them.
    pub perm: Option<u32>,
    pub uid: Option<u32>,
    pub gid: Option<u32>,
    /// Where a symlink points (what the Server says, as it says it).
    pub link: Option<String>,
    /// A symlink that leads nowhere.
    pub broken: bool,
}

#[cfg(test)]
use crate::glob::is_glob;

/// The folder part of an absolute path (`/` for a file at the root).
pub(crate) fn dirname(path: &str) -> String {
    match path.trim_end_matches('/').rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(i) => path[..i].to_string(),
    }
}

/// The path `name` inside `dir`.
pub(crate) fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('/') { format!("{dir}{name}") } else { format!("{dir}/{name}") }
}

fn describe(e: &SftpError) -> String {
    match e {
        SftpError::Status(s) if s.status_code == StatusCode::NoSuchFile => "does not exist".into(),
        SftpError::Status(s) if s.status_code == StatusCode::PermissionDenied => "Permission denied".into(),
        other => other.to_string(),
    }
}

/// The entries of a folder: folders first, then files, each by name.
pub async fn list_dir(sftp: &SftpSession, dir: &str) -> Result<Vec<DirEntry>, String> {
    let entries = sftp
        .read_dir(dir.to_string())
        .await
        .map_err(|e| format!("{dir}: {}", describe(&e)))?;
    let mut out = Vec::new();
    for entry in entries {
        let name = entry.file_name();
        if name == "." || name == ".." {
            continue;
        }
        let mut meta = entry.metadata();
        let mut is_dir = entry.file_type().is_dir();
        let (mut link, mut broken) = (None, false);
        // A link shows what it points at, and says where that is.
        if entry.file_type().is_symlink() {
            let path = join(dir, &name);
            link = Some(sftp.read_link(path.clone()).await.unwrap_or_default());
            match sftp.metadata(path).await {
                Ok(target) => {
                    is_dir = target.is_dir();
                    // The link's own owner and bits stay: they are what `ls -l` shows of it.
                    let (perm, uid, gid) = (meta.permissions, meta.uid, meta.gid);
                    meta = target;
                    meta.permissions = perm.or(meta.permissions);
                    meta.uid = uid.or(meta.uid);
                    meta.gid = gid.or(meta.gid);
                }
                Err(_) => broken = true,
            }
        }
        out.push(DirEntry {
            name,
            is_dir,
            size: meta.len(),
            modified: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs()),
            perm: meta.permissions.map(|p| p & 0o7777),
            uid: meta.uid,
            gid: meta.gid,
            link,
            broken,
        });
    }
    out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
    Ok(out)
}

/// Narrow a listing to what the filter field holds: names containing the
/// text (case-insensitive), or matching it when it has glob characters. An
/// empty filter keeps everything.
#[cfg(test)]
fn filter_entries<'a>(entries: &'a [DirEntry], filter: &str) -> Vec<&'a DirEntry> {
    let filter = filter.trim();
    if filter.is_empty() {
        return entries.iter().collect();
    }
    if is_glob(filter) {
        let glob = crate::glob::Glob::new(filter);
        return entries.iter().filter(|e| glob.is_match(&e.name)).collect();
    }
    let needle = filter.to_lowercase();
    entries.iter().filter(|e| e.name.to_lowercase().contains(&needle)).collect()
}

/// Sort a listing: folders first, then by `order`. Folders are sorted by name
/// when sorting by size (the size SFTP gives for a folder means nothing).
#[cfg(test)]
fn sort_entries(entries: &mut [&DirEntry], order: SortOrder) {
    let by_name = |a: &DirEntry, b: &DirEntry| {
        a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.name.cmp(&b.name))
    };
    entries.sort_by(|a, b| {
        b.is_dir.cmp(&a.is_dir).then_with(|| {
            let ord = match order.key {
                SortKey::Name => by_name(a, b),
                SortKey::Modified => a.modified.cmp(&b.modified).then_with(|| by_name(a, b)),
                SortKey::Size if a.is_dir => by_name(a, b),
                SortKey::Size => a.size.cmp(&b.size).then_with(|| by_name(a, b)),
            };
            // Folders sorted by size keep their name order whatever the direction.
            let flip = order.descending && !(a.is_dir && order.key == SortKey::Size);
            if flip { ord.reverse() } else { ord }
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, is_dir: bool, size: u64, modified: u64) -> DirEntry {
        DirEntry { name: name.into(), is_dir, size, modified: Some(modified), ..Default::default() }
    }

    fn names(entries: &[&DirEntry]) -> Vec<String> {
        entries.iter().map(|e| e.name.clone()).collect()
    }

    fn sample() -> Vec<DirEntry> {
        vec![
            entry("syslog", false, 500, 30),
            entry("auth.log", false, 900, 10),
            entry("nginx", true, 4096, 20),
            entry("Apps", true, 64, 5),
            entry("kern.log", false, 100, 40),
        ]
    }

    #[test]
    fn filter_by_substring_ignores_case() {
        let entries = sample();
        assert_eq!(names(&filter_entries(&entries, "LOG")), ["syslog", "auth.log", "kern.log"]);
        assert_eq!(filter_entries(&entries, "").len(), 5);
        assert_eq!(filter_entries(&entries, "  ").len(), 5);
    }

    #[test]
    fn filter_by_glob() {
        let entries = sample();
        assert_eq!(names(&filter_entries(&entries, "*.log")), ["auth.log", "kern.log"]);
        assert_eq!(names(&filter_entries(&entries, "s?slog")), ["syslog"]);
    }

    #[test]
    fn sort_by_name_puts_folders_first() {
        let entries = sample();
        let mut view: Vec<&DirEntry> = entries.iter().collect();
        sort_entries(&mut view, SortOrder::default());
        assert_eq!(names(&view), ["Apps", "nginx", "auth.log", "kern.log", "syslog"]);
        sort_entries(&mut view, SortOrder { key: SortKey::Name, descending: true });
        assert_eq!(names(&view), ["nginx", "Apps", "syslog", "kern.log", "auth.log"]);
    }

    #[test]
    fn sort_by_modified() {
        let entries = sample();
        let mut view: Vec<&DirEntry> = entries.iter().collect();
        sort_entries(&mut view, SortOrder { key: SortKey::Modified, descending: true });
        assert_eq!(names(&view), ["nginx", "Apps", "kern.log", "syslog", "auth.log"]);
    }

    #[test]
    fn sort_by_size_orders_folders_by_name() {
        let entries = sample();
        let mut view: Vec<&DirEntry> = entries.iter().collect();
        sort_entries(&mut view, SortOrder { key: SortKey::Size, descending: false });
        assert_eq!(names(&view), ["Apps", "nginx", "kern.log", "syslog", "auth.log"]);
        sort_entries(&mut view, SortOrder { key: SortKey::Size, descending: true });
        assert_eq!(names(&view), ["Apps", "nginx", "auth.log", "syslog", "kern.log"]);
    }
}
