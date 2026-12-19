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
    /// Hidden files and folders (a name starting with a dot) show.
    pub hidden: bool,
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
                Some(("hidden", b)) => v.hidden = b == "true",
                _ => {}
            }
        }
        v
    }

    pub fn to_text(self) -> String {
        format!("sort\t{}\ndesc\t{}\nperm\t{}\nowner\t{}\nhidden\t{}\n", self.key.id(), self.desc, self.perm, self.owner, self.hidden)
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

/// Whether `name` is a hidden file or folder: it starts with a dot.
pub fn is_hidden(name: &str) -> bool {
    name.starts_with('.')
}

/// The entries in the order Files shows them: folders first, then by `v`;
/// the hidden ones only when `v.hidden`.
/// Folders sorted by Size keep their name order (a folder's size means nothing).
pub fn sorted<'a>(entries: &'a [FileEntry], v: FilesView) -> Vec<&'a FileEntry> {
    let by_name = |a: &FileEntry, b: &FileEntry| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.name.cmp(&b.name));
    let mut out: Vec<&FileEntry> = entries.iter().filter(|e| v.hidden || !is_hidden(&e.name)).collect();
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

/// `text` as it shows in a field `cap` characters wide: the whole of it, or
/// "…" and its last `cap - 1` characters, so a long path shows the folder it ends in.
pub fn tail_fit(text: &str, cap: usize) -> String {
    let n = text.chars().count();
    if n <= cap || cap < 2 {
        return text.to_string();
    }
    let tail: String = text.chars().skip(n - (cap - 1)).collect();
    format!("…{tail}")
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

/// The last part of a path of this computer, whether it is written with
/// `\` (Windows) or `/`: the name a file gets on the Device.
pub fn local_name(path: &str) -> String {
    let p = path.trim_end_matches(['/', '\\']);
    p.rsplit(['/', '\\']).next().unwrap_or(p).to_string()
}

/// The path of this computer a `file:` URL of a drop names, its `%xx`
/// decoded. `windows`: `file:///C:/x` is `C:/x`, and `file://host/share/x`
/// (a network folder) is `\\host\share\x`.
pub fn path_of_file_url(url: &str, windows: bool) -> String {
    let s = url.strip_prefix("file://").unwrap_or(url);
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    let p = String::from_utf8_lossy(&out).into_owned();
    if !windows {
        return p.strip_prefix("localhost/").map(|r| format!("/{r}")).unwrap_or(p);
    }
    let p = p.strip_prefix("localhost/").map(|r| format!("/{r}")).unwrap_or(p);
    let d = p.as_bytes();
    if d.len() >= 3 && d[0] == b'/' && d[1].is_ascii_alphabetic() && d[2] == b':' {
        // `/C:/x`: the drive's path.
        return p[1..].to_string();
    }
    if !p.starts_with('/') && !p.is_empty() && !(d.len() >= 2 && d[1] == b':') {
        // `host/share/x`: a network folder.
        return format!("\\\\{}", p.replace('/', "\\"));
    }
    p
}

/// A Device's name as a folder name on any system: what Windows does not
/// take in a name (`\ / : * ? " < > |` and control characters) becomes
/// `-`, and dots and spaces at the end go.
pub fn folder_name(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '-' } else { c }).collect();
    let s = s.trim_end_matches(['.', ' ']).trim_start();
    if s.is_empty() { "device".to_string() } else { s.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_local_name_is_its_last_part_with_either_slash() {
        assert_eq!(local_name("C:\\Users\\me\\logs\\app.log"), "app.log");
        assert_eq!(local_name("/Users/me/app.log"), "app.log");
        assert_eq!(local_name("D:\\build\\conf\\"), "conf");
        assert_eq!(local_name("/Users/me/conf/"), "conf");
        assert_eq!(local_name("app.log"), "app.log");
    }

    #[test]
    fn a_file_url_is_a_path_on_each_system() {
        assert_eq!(path_of_file_url("file:///Users/me/a%20b.log", false), "/Users/me/a b.log");
        assert_eq!(path_of_file_url("file://localhost/Users/me/a.log", false), "/Users/me/a.log");
        assert_eq!(path_of_file_url("file:///C:/Users/me/app.log", true), "C:/Users/me/app.log");
        assert_eq!(path_of_file_url("file:///D:/build/conf", true), "D:/build/conf");
        assert_eq!(path_of_file_url("file://server/share/logs/app.log", true), "\\\\server\\share\\logs\\app.log");
        assert_eq!(path_of_file_url("file://localhost/C:/x.log", true), "C:/x.log");
    }

    #[test]
    fn a_device_name_is_a_folder_name_everywhere() {
        assert_eq!(folder_name("prod-2"), "prod-2");
        assert_eq!(folder_name("10.0.0.5:2222"), "10.0.0.5-2222");
        assert_eq!(folder_name("a/b\\c*?"), "a-b-c--");
        assert_eq!(folder_name("box. "), "box");
        assert_eq!(folder_name("..."), "device");
    }

    fn e(name: &str, is_dir: bool, size: u64, modified: u64) -> FileEntry {
        FileEntry { name: name.into(), is_dir, size, modified: Some(modified), ..FileEntry::default() }
    }

    fn names(v: Vec<&FileEntry>) -> Vec<&str> {
        v.into_iter().map(|e| e.name.as_str()).collect()
    }

    #[test]
    fn a_long_path_shows_its_end() {
        assert_eq!(tail_fit("/var/log/", 20), "/var/log/");
        assert_eq!(tail_fit("/root/trophy/apps/api/", 10), "…apps/api/");
        assert_eq!(tail_fit("/root/trophy/apps/api/", 10).chars().count(), 10);
        assert_eq!(tail_fit("/root/ünï/", 5), "…ünï/", "by characters, not bytes");
        assert_eq!(tail_fit("/a/b", 0), "/a/b", "no width known: all of it");
    }

    #[test]
    fn hidden_names_show_only_when_asked() {
        let list = [e(".env", false, 1, 1), e("app.log", false, 2, 2), e(".cache", true, 0, 3), e("old", true, 0, 4)];
        let v = FilesView::default();
        assert!(!v.hidden, "hidden files start out hidden");
        assert_eq!(names(sorted(&list, v)), ["old", "app.log"]);
        let v = FilesView { hidden: true, ..v };
        assert_eq!(names(sorted(&list, v)), [".cache", "old", ".env", "app.log"]);
        assert_eq!(FilesView::from_text(&v.to_text()), v, "kept across restarts");
        assert!(!FilesView::from_text("sort\tname\n").hidden, "an old file has no hidden line");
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
        let v = FilesView { key: SortKey::Size, desc: true, perm: true, owner: false, hidden: false };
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
