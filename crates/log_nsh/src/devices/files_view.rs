//! What Files shows of a listing, without nsh: the sort order, the quick
//! Filter, the Permissions and Owner columns, and the small rules the panel
//! uses (a mode as `rwx`, a free name for Keep both, a path quoted for the
//! Shell). The sort and the columns are kept in `files_view.tsv`.

use crate::device::FileEntry;
use std::path::{Path, PathBuf};

/// The column Files is sorted by.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SortKey {
    #[default]
    Name,
    Size,
    Modified,
}

impl SortKey {
    fn id(self) -> &'static str {
        match self {
            SortKey::Name => "name",
            SortKey::Size => "size",
            SortKey::Modified => "modified",
        }
    }
    fn of(id: &str) -> Option<Self> {
        [SortKey::Name, SortKey::Size, SortKey::Modified].into_iter().find(|k| k.id() == id)
    }
}

/// How Files shows a listing, the same for every Device, kept across restarts.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FilesView {
    pub key: SortKey,
    pub desc: bool,
    /// The Permissions column shows.
    pub perm: bool,
    /// The Owner column shows.
    pub owner: bool,
}

impl FilesView {
    pub fn file() -> PathBuf {
        crate::config_file::path("files_view.tsv")
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::file()).map(|t| Self::from_text(&t)).unwrap_or_default()
    }

    pub fn from_text(text: &str) -> Self {
        let mut v = FilesView::default();
        for line in text.lines() {
            match line.split_once('\t') {
                Some(("sort", k)) => v.key = SortKey::of(k).unwrap_or_default(),
                Some(("desc", b)) => v.desc = b == "true",
                Some(("perm", b)) => v.perm = b == "true",
                Some(("owner", b)) => v.owner = b == "true",
                _ => {}
            }
        }
        v
    }

    pub fn to_text(self) -> String {
        format!("sort\t{}\ndesc\t{}\nperm\t{}\nowner\t{}\n", self.key.id(), self.desc, self.perm, self.owner)
    }

    pub fn save(self) {
        crate::config_file::write_to(&Self::file(), &self.to_text());
    }

    /// A press on the header `key`: that column ascending, or the other way when it is already the one.
    /// A header pressed: the column it names, the other way when it is the
    /// one used. A column starts as a file manager's does: Name A to Z,
    /// Size largest first, Modified newest first.
    pub fn pressed(self, key: SortKey) -> Self {
        if self.key == key { FilesView { desc: !self.desc, ..self } } else { FilesView { key, desc: key != SortKey::Name, ..self } }
    }
}

/// The entries in the order Files shows them: folders first, then by `v`.
/// Folders sorted by Size keep their name order (a folder's size means nothing).
pub fn sorted<'a>(entries: &'a [FileEntry], v: FilesView) -> Vec<&'a FileEntry> {
    let by_name = |a: &FileEntry, b: &FileEntry| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.name.cmp(&b.name));
    let mut out: Vec<&FileEntry> = entries.iter().collect();
    out.sort_by(|a, b| {
        b.is_dir.cmp(&a.is_dir).then_with(|| {
            let ord = match v.key {
                SortKey::Name => by_name(a, b),
                SortKey::Modified => a.modified.cmp(&b.modified).then_with(|| by_name(a, b)),
                SortKey::Size if a.is_dir => by_name(a, b),
                SortKey::Size => a.size.cmp(&b.size).then_with(|| by_name(a, b)),
            };
            let flip = v.desc && !(a.is_dir && v.key == SortKey::Size);
            if flip { ord.reverse() } else { ord }
        })
    });
    out
}

/// Whether the quick Filter keeps `name`: it holds `filter`, any case; an empty Filter keeps all.
pub fn kept(name: &str, filter: &str) -> bool {
    let f = filter.trim();
    f.is_empty() || name.to_lowercase().contains(&f.to_lowercase())
}

/// `0o640` as `ls -l` writes it (`-rw-r-----`, `drwxr-x---`), set-id and sticky bits included.
pub fn perm_text(mode: u32, is_dir: bool, is_link: bool) -> String {
    let mut s = String::with_capacity(10);
    s.push(if is_link { 'l' } else if is_dir { 'd' } else { '-' });
    for (shift, special, special_ch) in [(6, 0o4000, 's'), (3, 0o2000, 's'), (0, 0o1000, 't')] {
        let bits = (mode >> shift) & 7;
        s.push(if bits & 4 != 0 { 'r' } else { '-' });
        s.push(if bits & 2 != 0 { 'w' } else { '-' });
        let x = bits & 1 != 0;
        s.push(match (mode & special != 0, x) {
            (true, true) => special_ch,
            (true, false) => special_ch.to_ascii_uppercase(),
            (false, true) => 'x',
            (false, false) => '-',
        });
    }
    s
}

/// An octal mode as typed (`640`, `0755`), when it is one.
pub fn parse_octal(text: &str) -> Option<u32> {
    let t = text.trim();
    if t.is_empty() || t.len() > 4 || !t.bytes().all(|b| (b'0'..=b'7').contains(&b)) {
        return None;
    }
    u32::from_str_radix(t, 8).ok()
}

/// `name` with ` (1)` (or the next number free) before its extension:
/// what Keep both saves as. `taken` says whether a name is already there.
pub fn keep_both_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    // A leading dot is part of the name, not an extension (`.env` -> `.env (1)`).
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    (1..)
        .map(|n| format!("{stem} ({n}){ext}"))
        .find(|c| !taken(c))
        .expect("a free name")
}

/// `path` quoted for a POSIX shell: `'…'`, a `'` inside written `'\''`.
pub fn sh_quote(path: &str) -> String {
    format!("'{}'", path.replace('\'', r"'\''"))
}

/// The command Open in Shell types: `cd` to `dir`, then Enter.
pub fn cd_line(dir: &str) -> String {
    format!("cd {}\r", sh_quote(dir))
}

/// A folder on this computer free to be made in `to`: `name`, else `name (1)`, …
pub fn free_local(to: &Path, name: &str) -> PathBuf {
    if !to.join(name).exists() {
        return to.join(name);
    }
    to.join(keep_both_name(name, |c| to.join(c).exists()))
}

/// The mode Permissions gives what is inside a folder when "Apply to
/// everything inside" is on, as `chmod -R u=…,g=…,o=…X` does: a folder
/// gets `mode`; a file loses the execute bits unless it could already run
/// (`now`, its mode when known).
pub fn deep_mode(mode: u32, is_dir: bool, now: Option<u32>) -> u32 {
    if is_dir || now.is_some_and(|m| m & 0o111 != 0) { mode } else { mode & !0o111 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deep_mode_runs_only_what_ran() {
        assert_eq!(deep_mode(0o755, true, Some(0o700)), 0o755);
        assert_eq!(deep_mode(0o755, false, Some(0o644)), 0o644);
        assert_eq!(deep_mode(0o755, false, Some(0o744)), 0o755);
        assert_eq!(deep_mode(0o775, false, None), 0o664);
    }

    fn e(name: &str, is_dir: bool, size: u64, modified: u64) -> FileEntry {
        FileEntry { name: name.into(), is_dir, size, modified: Some(modified), ..FileEntry::default() }
    }

    fn names(v: Vec<&FileEntry>) -> Vec<&str> {
        v.into_iter().map(|e| e.name.as_str()).collect()
    }

    #[test]
    fn folders_come_first_whatever_the_order() {
        let list = [e("b.log", false, 5, 3), e("z", true, 0, 1), e("A.log", false, 9, 1), e("a", true, 0, 2)];
        let v = FilesView::default();
        assert_eq!(names(sorted(&list, v)), ["a", "z", "A.log", "b.log"]);
        // Modified starts newest first; pressed again, oldest first.
        let v = v.pressed(SortKey::Modified);
        assert!(v.desc && v.key == SortKey::Modified);
        assert_eq!(names(sorted(&list, v)), ["a", "z", "b.log", "A.log"]);
        let v = v.pressed(SortKey::Modified);
        assert!(!v.desc);
        assert_eq!(names(sorted(&list, v)), ["z", "a", "A.log", "b.log"], "folders by their time too");
        // Name starts A to Z.
        assert!(!v.pressed(SortKey::Name).desc);
        let v = FilesView { key: SortKey::Size, desc: true, ..v };
        assert_eq!(names(sorted(&list, v)), ["a", "z", "A.log", "b.log"], "folders keep their name order by size");
    }

    #[test]
    fn the_view_is_kept_as_text() {
        let v = FilesView { key: SortKey::Size, desc: true, perm: true, owner: false };
        assert_eq!(FilesView::from_text(&v.to_text()), v);
        assert_eq!(FilesView::from_text("sort\tnope\n"), FilesView::default());
    }

    #[test]
    fn the_filter_holds_any_case() {
        assert!(kept("Worker.log", "work"));
        assert!(kept("x", "  "));
        assert!(!kept("app.log", "worker"));
    }

    #[test]
    fn modes_read_as_ls_writes_them() {
        assert_eq!(perm_text(0o640, false, false), "-rw-r-----");
        assert_eq!(perm_text(0o755, true, false), "drwxr-xr-x");
        assert_eq!(perm_text(0o4755, false, false), "-rwsr-xr-x");
        assert_eq!(perm_text(0o1777, true, false), "drwxrwxrwt");
        assert_eq!(perm_text(0o777, false, true), "lrwxrwxrwx");
        assert_eq!(parse_octal("0640"), Some(0o640));
        assert_eq!(parse_octal("648"), None);
        assert_eq!(parse_octal(""), None);
    }

    #[test]
    fn keep_both_takes_the_next_free_number() {
        assert_eq!(keep_both_name("config.yaml", |_| false), "config (1).yaml");
        assert_eq!(keep_both_name("config.yaml", |c| c == "config (1).yaml"), "config (2).yaml");
        assert_eq!(keep_both_name(".env", |_| false), ".env (1)");
        assert_eq!(keep_both_name("logs", |_| false), "logs (1)");
    }

    #[test]
    fn paths_are_quoted_for_the_shell() {
        assert_eq!(cd_line("/srv/my app/"), "cd '/srv/my app/'\r");
        assert_eq!(sh_quote("/tmp/it's"), r"'/tmp/it'\''s'");
    }
}
