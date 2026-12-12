//! Bookmarks kept for a restart. Log Spaces are not opened again when the
//! app starts, so a Bookmark is kept by the files it was made on and its
//! lines in them (not by rows of a view), in `bookmarks.tsv` in the config
//! folder. When a Static Log Space of the same files opens again (or a space
//! with that one file, for a Bookmark made on a file shown alone), its
//! Bookmarks come back, in their Bookmarks list, with their note. A Live Log
//! Space's lines leave its window, so its Bookmarks are not kept.
//!
//! A Bookmark of a space closed in this run is kept too, and comes back when
//! a space of its files opens again.

use crate::bottom::{esc, unesc};
use crate::marks::Bookmark;
use crate::space::Space;
use crate::state::{SharedSpace, Ws};
use nsh_core::prelude::*;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

/// One Bookmark as kept: the files of the view it was made on, and its lines
/// as (place in `paths`, line in that file).
#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Saved {
    pub list: u32,
    pub note: String,
    pub paths: Vec<PathBuf>,
    pub lines: Vec<(usize, usize)>,
}

#[derive(Default)]
struct State {
    /// Kept in the file, not yet back in an open space.
    waiting: Vec<Saved>,
    /// What each Bookmark (by id) was when its space was last open.
    last: HashMap<u64, Saved>,
    /// The spaces already looked at for Bookmarks to bring back.
    seen: HashSet<u64>,
    /// What was written last.
    written: String,
}

thread_local! {
    static ST: RefCell<State> = RefCell::new(State::default());
}

pub fn file() -> PathBuf {
    crate::picker::config_dir().join("bookmarks.tsv")
}

/// `bookmark<TAB>list<TAB>note`, then a `file<TAB>path` line for each file
/// of its view, then a `line<TAB>file<TAB>line` line for each line.
pub fn to_text(v: &[Saved]) -> String {
    let mut s = String::new();
    for b in v {
        s += &format!("bookmark\t{}\t{}\n", b.list, esc(&b.note));
        for p in &b.paths {
            s += &format!("file\t{}\n", esc(&p.to_string_lossy()));
        }
        for (f, l) in &b.lines {
            s += &format!("line\t{f}\t{l}\n");
        }
    }
    s
}

/// What `to_text` wrote; a Bookmark with no file or no line is left out.
pub fn from_text(text: &str) -> Vec<Saved> {
    let mut out: Vec<Saved> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        match f.as_slice() {
            ["bookmark", list, note] => out.push(Saved { list: list.parse().unwrap_or(1).max(1), note: unesc(note), paths: Vec::new(), lines: Vec::new() }),
            ["file", p] => {
                if let Some(b) = out.last_mut() {
                    b.paths.push(PathBuf::from(unesc(p)));
                }
            }
            ["line", f, l] => {
                if let (Some(b), Ok(f), Ok(l)) = (out.last_mut(), f.parse::<usize>(), l.parse::<usize>()) {
                    if f < b.paths.len() {
                        b.lines.push((f, l));
                    }
                }
            }
            _ => {}
        }
    }
    out.retain(|b| !b.paths.is_empty() && !b.lines.is_empty());
    out
}

/// A space whose Bookmarks are kept: open, not Live, its files on this Mac.
fn kept_space(w: Ws, s: &SharedSpace) -> bool {
    !crate::live::is_live(w, s.id) && s.space.files.iter().all(|f| f.path.is_absolute())
}

/// The view a Bookmark's key names (the merged view, or one file alone), if its space is open and kept.
fn view_of(w: Ws, spaces: &[SharedSpace], key: u64) -> Option<Arc<Space>> {
    let id = key >> 16;
    let part = (key & 0xffff) as usize;
    let s = spaces.iter().find(|s| s.id == id && kept_space(w, s))?;
    if part == 0 { Some(s.space.clone()) } else { s.space.alone(part - 1) }
}

fn saved_of(view: &Space, b: &Bookmark) -> Option<Saved> {
    let lines: Vec<(usize, usize)> = b.rows.iter().filter_map(|&r| view.at(r)).collect();
    (!lines.is_empty()).then(|| Saved { list: b.list, note: b.note.clone(), paths: view.files.iter().map(|f| f.path.clone()).collect(), lines })
}

/// Where `s` goes in space `sp` (id `id`): the key of its view and its rows there.
fn place_in(id: u64, sp: &Space, s: &Saved) -> Option<(u64, Vec<usize>)> {
    let mine: Vec<&PathBuf> = sp.files.iter().map(|f| &f.path).collect();
    let (key, view) = if s.paths.iter().collect::<Vec<_>>() == mine {
        (id << 16, None)
    } else if s.paths.len() == 1 && mine.len() > 1 {
        let p = mine.iter().position(|m| **m == s.paths[0])?;
        (id << 16 | (p as u64 + 1), Some(sp.alone(p)?))
    } else {
        return None;
    };
    let view: &Space = view.as_deref().unwrap_or(sp);
    let mut rows: Vec<usize> = s.lines.iter().filter_map(|&(f, l)| view.row_of(f, l)).collect();
    rows.sort_unstable();
    rows.dedup();
    (!rows.is_empty()).then_some((key, rows))
}

/// Brings back into space `s` the Bookmarks kept for its files: those from
/// the file, and those of a space of the same files closed in this run.
fn bring_back(w: Ws, spaces: &[SharedSpace], s: &SharedSpace) {
    let open: HashSet<u64> = spaces.iter().map(|s| s.id).collect();
    let mut kept = w.marks.kept.get_untracked();
    let mut changed = false;
    let mut lists: Vec<u32> = Vec::new();
    ST.with(|st| {
        let mut st = st.borrow_mut();
        // Of a space closed in this run: the same Bookmark, moved here.
        for b in kept.bookmarks.iter_mut().filter(|b| !open.contains(&(b.space >> 16))) {
            if let Some((key, rows)) = st.last.get(&b.id).and_then(|saved| place_in(s.id, &s.space, saved)) {
                b.space = key;
                b.rows = rows;
                changed = true;
            }
        }
        // From the file.
        let waiting = std::mem::take(&mut st.waiting);
        for saved in waiting {
            match place_in(s.id, &s.space, &saved) {
                Some((key, rows)) => {
                    let id = kept.next_id;
                    kept.next_id += 1;
                    lists.push(saved.list);
                    kept.bookmarks.push(Bookmark { id, space: key, rows, note: saved.note.clone(), list: saved.list });
                    st.last.insert(id, saved);
                    changed = true;
                }
                None => st.waiting.push(saved),
            }
        }
    });
    if !changed {
        return;
    }
    // A list they were in that is not there now comes back too.
    let mut have = w.bottom.lists.get_untracked();
    let before = have.len();
    for n in lists {
        if !have.contains(&n) {
            have.push(n);
        }
    }
    if have.len() != before {
        have.sort_unstable();
        w.bottom.lists.set(have);
    }
    w.marks.kept.set(kept);
}

/// Writes what is kept now: the Bookmarks in order (as they are in an open
/// space, else as they were last), then those still waiting.
fn write(w: Ws, spaces: &[SharedSpace]) {
    let kept = w.marks.kept.get_untracked();
    let text = ST.with(|st| {
        let mut st = st.borrow_mut();
        let mut out = Vec::new();
        for b in &kept.bookmarks {
            if let Some(saved) = view_of(w, spaces, b.space).and_then(|v| saved_of(&v, b)) {
                st.last.insert(b.id, saved.clone());
                out.push(saved);
            } else if let Some(saved) = st.last.get(&b.id) {
                out.push(Saved { list: b.list, note: b.note.clone(), ..saved.clone() });
            }
        }
        out.extend(st.waiting.iter().cloned());
        let text = to_text(&out);
        if text == st.written {
            return None;
        }
        st.written = text.clone();
        Some(text)
    });
    if let Some(text) = text {
        let _ = std::fs::create_dir_all(crate::picker::config_dir());
        let _ = std::fs::write(file(), text);
    }
}

/// Reads `bookmarks.tsv`; brings Bookmarks back as spaces open, and keeps
/// them whenever they change.
pub fn install(w: Ws) {
    let text = std::fs::read_to_string(file()).unwrap_or_default();
    ST.with(|st| {
        let mut st = st.borrow_mut();
        st.waiting = from_text(&text);
        st.written = text;
    });
    effect(move || {
        let spaces = w.loaded();
        w.marks.kept.with(|_| ());
        untracked(|| {
            let fresh: Vec<SharedSpace> = spaces.iter().filter(|s| kept_space(w, s) && ST.with(|st| st.borrow_mut().seen.insert(s.id))).cloned().collect();
            for s in &fresh {
                bring_back(w, &spaces, s);
            }
            write(w, &spaces);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_round_trip() {
        let v = vec![
            Saved { list: 2, note: "a\tnote\nhere".into(), paths: vec!["/x/api.log".into(), "/x/db.log".into()], lines: vec![(0, 3), (1, 4)] },
            Saved { list: 1, note: String::new(), paths: vec!["/y/one.log".into()], lines: vec![(0, 0)] },
        ];
        assert_eq!(from_text(&to_text(&v)), v);
        // No line, or a line of a file not listed: left out.
        assert_eq!(from_text("bookmark\t1\tn\nfile\t/a\nline\t1\t2\n"), vec![]);
    }
}
