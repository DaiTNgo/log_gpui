//! The app-wide library of Highlight Templates (`highlight_templates.json`
//! in the config folder, next to `log_formats.json`), and how the app hears
//! about changes to it. No nsh in here.
//!
//! [`HighlightTemplateStore`] is plain data with its operations (tested on
//! its own). The free functions at the end ([`with`], [`update`], ...) hold the
//! one copy of the process: read from the file at first use, written
//! atomically after every change, and every change told to the subscribers
//! ([`subscribe`]) and kept to ask for ([`changes_since`]). Rule ids come
//! from one counter ([`next_rule_id`]) so a rule copied between a Log Space
//! and a Template never meets another with its id.

use crate::hl_template::{FormatKey, HlRule, Rev, RuleId, Template, TemplateId};
use crate::picker::config_dir;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Why a Template cannot be named so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameError {
    /// The name is blank.
    Empty,
    /// Another Template of the same format has it (case aside).
    Duplicate,
}

impl std::fmt::Display for NameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NameError::Empty => f.write_str("Type a name for the Highlight Template"),
            NameError::Duplicate => f.write_str("Another Highlight Template of this format has that name"),
        }
    }
}

/// The Templates of one format and which one is ★.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FormatTemplates {
    /// The ★ Template: what a Log Space opened next follows.
    pub default: Option<TemplateId>,
    pub templates: Vec<Template>,
}

/// What happened to a Template.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    /// A new Template.
    Created,
    /// "Lưu vào mẫu" (or its Undo): the rules and `rev` changed.
    Rules,
    /// Renamed.
    Renamed,
    /// ★ set or unset (`id` is the Template set, or the one that lost it).
    Default,
    /// Deleted: Log Spaces that followed it must be told ([`crate::hl_template::SpaceHighlights::on_template_deleted`]).
    Deleted,
    /// Put back by Undo of a deletion.
    Restored,
}

impl ChangeKind {
    /// Whether the paint of a Log Space following the Template changes (rules, deletion, restoring).
    pub fn affects_rules(self) -> bool {
        matches!(self, ChangeKind::Rules | ChangeKind::Deleted | ChangeKind::Restored)
    }
}

/// The "template changed (key, id)" event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateChange {
    pub key: FormatKey,
    pub id: TemplateId,
    pub kind: ChangeKind,
}

/// A deleted Template with where it was, to give back to [`HighlightTemplateStore::restore`] (Undo).
#[derive(Clone, Debug, PartialEq)]
pub struct DeletedTemplate {
    pub key: FormatKey,
    pub template: Template,
    /// Its place among the format's Templates.
    pub index: usize,
    /// It was the ★.
    pub was_default: bool,
}

const LOG_KEPT: usize = 512;

/// The Templates of every format (and Auto-detect), with the counters of ids.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HighlightTemplateStore {
    /// By [`FormatKey::as_str`].
    pub formats: BTreeMap<String, FormatTemplates>,
    next_rule_id: RuleId,
    next_template_id: TemplateId,
    /// The names of deleted Templates, for "‹tên› đã bị xoá".
    deleted: BTreeMap<TemplateId, String>,
    #[serde(skip)]
    seq: u64,
    #[serde(skip)]
    log: VecDeque<(u64, TemplateChange)>,
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

impl HighlightTemplateStore {
    /// The library at `path`; empty when there is none yet or it cannot be read (a damaged file is read as empty).
    pub fn load(path: &Path) -> Self {
        let mut s: Self = log_core::fail::read_json(path, "highlight templates");
        s.fix();
        s
    }

    /// Writes the library to `path`, atomically (the folder is made when missing).
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        log_core::fs_util::write_atomic(path, serde_json::to_string_pretty(self).map_err(std::io::Error::other)?.as_bytes())
    }

    /// Makes what was read consistent: counters past every id in use, ★ that exists.
    fn fix(&mut self) {
        let mut max_rule = 0;
        let mut max_template = 0;
        for f in self.formats.values_mut() {
            for t in &f.templates {
                max_template = max_template.max(t.id);
                max_rule = max_rule.max(t.rules.iter().map(|r| r.id).max().unwrap_or(0));
            }
            if let Some(d) = f.default {
                if !f.templates.iter().any(|t| t.id == d) {
                    f.default = None;
                }
            }
        }
        max_template = max_template.max(self.deleted.keys().next_back().copied().unwrap_or(0));
        self.next_rule_id = self.next_rule_id.max(max_rule + 1).max(1);
        self.next_template_id = self.next_template_id.max(max_template + 1).max(1);
    }

    // ── reading ──

    /// The Templates of `key`, in order (none for a format without any).
    pub fn templates(&self, key: &FormatKey) -> &[Template] {
        self.formats.get(key.as_str()).map_or(&[][..], |f| f.templates.as_slice())
    }

    /// The ★ Template's id of `key`.
    pub fn default_id(&self, key: &FormatKey) -> Option<TemplateId> {
        self.formats.get(key.as_str()).and_then(|f| f.default)
    }

    /// The ★ Template of `key`.
    pub fn default_template(&self, key: &FormatKey) -> Option<&Template> {
        self.default_id(key).and_then(|id| self.get(id))
    }

    /// Whether Template `id` is the ★ of its format.
    pub fn is_default(&self, id: TemplateId) -> bool {
        self.formats.values().any(|f| f.default == Some(id))
    }

    /// Template `id`, wherever it is.
    pub fn get(&self, id: TemplateId) -> Option<&Template> {
        self.formats.values().flat_map(|f| f.templates.iter()).find(|t| t.id == id)
    }

    /// The format Template `id` is under.
    pub fn key_of(&self, id: TemplateId) -> Option<FormatKey> {
        self.formats.iter().find(|(_, f)| f.templates.iter().any(|t| t.id == id)).map(|(k, _)| FormatKey::from_key(k))
    }

    /// Every format key that has a Template.
    pub fn keys(&self) -> Vec<FormatKey> {
        self.formats.iter().filter(|(_, f)| !f.templates.is_empty()).map(|(k, _)| FormatKey::from_key(k)).collect()
    }

    /// The name a deleted Template had.
    pub fn deleted_name(&self, id: TemplateId) -> Option<&str> {
        self.deleted.get(&id).map(String::as_str)
    }

    /// Whether `name` is free under `key` (`except`: a Template that may keep its own name).
    pub fn name_is_free(&self, key: &FormatKey, name: &str, except: Option<TemplateId>) -> bool {
        !self.templates(key).iter().any(|t| Some(t.id) != except && same_name(&t.name, name))
    }

    /// A name for a Template saved from "`base`" (the box's suggestion): "`base` 2", the first of "`base` 2", "`base` 3", ... that is free (a number already at the end of `base` is replaced).
    pub fn suggest_name(&self, key: &FormatKey, base: &str) -> String {
        let base = base.trim();
        let stem = match base.rsplit_once(' ') {
            Some((head, n)) if !head.is_empty() && n.parse::<u32>().is_ok() => head,
            _ => base,
        };
        (2u32..).map(|n| format!("{stem} {n}")).find(|c| self.name_is_free(key, c, None)).unwrap_or_else(|| stem.to_string())
    }

    // ── changing ──

    fn note(&mut self, key: FormatKey, id: TemplateId, kind: ChangeKind) {
        self.seq += 1;
        self.log.push_back((self.seq, TemplateChange { key, id, kind }));
        while self.log.len() > LOG_KEPT {
            self.log.pop_front();
        }
    }

    /// A new rule id, unused anywhere in the app (not saved on its own: it goes with the next write).
    pub fn next_rule_id(&mut self) -> RuleId {
        self.next_rule_id = self.next_rule_id.max(1);
        let id = self.next_rule_id;
        self.next_rule_id += 1;
        id
    }

    /// Makes sure [`HighlightTemplateStore::next_rule_id`] gives ids above `used` (the biggest id in the Log Spaces read from `spaces.json`).
    pub fn reserve_rule_ids_above(&mut self, used: RuleId) {
        self.next_rule_id = self.next_rule_id.max(used.saturating_add(1)).max(1);
    }

    /// A new Template `name` under `key` with `rules` (`rev` 1); the first of its format becomes ★.
    pub fn create(&mut self, key: &FormatKey, name: &str, rules: Vec<HlRule>) -> Result<TemplateId, NameError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(NameError::Empty);
        }
        if !self.name_is_free(key, name, None) {
            return Err(NameError::Duplicate);
        }
        if let Some(m) = rules.iter().map(|r| r.id).max() {
            self.reserve_rule_ids_above(m);
        }
        self.next_template_id = self.next_template_id.max(1);
        let id = self.next_template_id;
        self.next_template_id += 1;
        let f = self.formats.entry(key.as_str().to_string()).or_default();
        let first = f.templates.is_empty();
        f.templates.push(Template { id, name: name.to_string(), rev: 1, rules });
        // The first Template of a format is its ★ (one that took the ★ off later stays without).
        if first {
            f.default = Some(id);
        }
        self.note(key.clone(), id, ChangeKind::Created);
        Ok(id)
    }

    /// "Lưu vào mẫu": the Template's rules become `rules` and its `rev` goes up by one (also for an Undo, which writes the old rules back). The new `rev`; None when there is no such Template.
    pub fn save_into(&mut self, id: TemplateId, rules: Vec<HlRule>) -> Option<Rev> {
        if let Some(m) = rules.iter().map(|r| r.id).max() {
            self.reserve_rule_ids_above(m);
        }
        let key = self.key_of(id)?;
        let t = self.formats.get_mut(key.as_str())?.templates.iter_mut().find(|t| t.id == id)?;
        t.rules = rules;
        t.rev += 1;
        let rev = t.rev;
        self.note(key, id, ChangeKind::Rules);
        Some(rev)
    }

    /// Renames Template `id` (`rev` does not change). Fails on a blank name, or one another Template of the format has; a Template that does not exist is left alone (`Ok`).
    pub fn rename(&mut self, id: TemplateId, name: &str) -> Result<(), NameError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(NameError::Empty);
        }
        let Some(key) = self.key_of(id) else { return Ok(()) };
        if !self.name_is_free(&key, name, Some(id)) {
            return Err(NameError::Duplicate);
        }
        let changed = match self.formats.get_mut(key.as_str()).and_then(|f| f.templates.iter_mut().find(|t| t.id == id)) {
            Some(t) if t.name != name => {
                t.name = name.to_string();
                true
            }
            _ => false,
        };
        if changed {
            self.note(key, id, ChangeKind::Renamed);
        }
        Ok(())
    }

    /// Makes Template `id` the ★ of its format (the old ★ loses it). False when there is no such Template.
    pub fn set_default(&mut self, id: TemplateId) -> bool {
        let Some(key) = self.key_of(id) else { return false };
        if let Some(f) = self.formats.get_mut(key.as_str()) {
            if f.default != Some(id) {
                f.default = Some(id);
                self.note(key, id, ChangeKind::Default);
            }
        }
        true
    }

    /// Takes the ★ off `key`: Log Spaces opened next start with an empty own list. Whether there was one.
    pub fn clear_default(&mut self, key: &FormatKey) -> bool {
        let old = self.formats.get_mut(key.as_str()).and_then(|f| f.default.take());
        match old {
            Some(id) => {
                self.note(key.clone(), id, ChangeKind::Default);
                true
            }
            None => false,
        }
    }

    /// Deletes Template `id`. What it was, for the caller to turn the Log Spaces that follow it into own lists
    /// ([`crate::hl_template::SpaceHighlights::on_template_deleted`]) and to give back to [`HighlightTemplateStore::restore`] on Undo.
    pub fn delete(&mut self, id: TemplateId) -> Option<DeletedTemplate> {
        let key = self.key_of(id)?;
        let f = self.formats.get_mut(key.as_str())?;
        let index = f.templates.iter().position(|t| t.id == id)?;
        let template = f.templates.remove(index);
        let was_default = f.default == Some(id);
        if was_default {
            f.default = None;
        }
        if f.templates.is_empty() {
            self.formats.remove(key.as_str());
        }
        self.deleted.insert(id, template.name.clone());
        self.note(key.clone(), id, ChangeKind::Deleted);
        Some(DeletedTemplate { key, template, index, was_default })
    }

    /// Undo of [`HighlightTemplateStore::delete`]: the Template back in its place, ★ again if it was and the format has none now. A name taken meanwhile gets a number.
    pub fn restore(&mut self, d: DeletedTemplate) {
        let DeletedTemplate { key, mut template, index, was_default } = d;
        if !self.name_is_free(&key, &template.name, None) {
            template.name = self.suggest_name(&key, &template.name);
        }
        let id = template.id;
        self.deleted.remove(&id);
        let f = self.formats.entry(key.as_str().to_string()).or_default();
        f.templates.insert(index.min(f.templates.len()), template);
        if was_default && f.default.is_none() {
            f.default = Some(id);
        }
        self.note(key, id, ChangeKind::Restored);
    }

    // ── what changed ──

    /// A number that goes up at each change: what [`HighlightTemplateStore::changes_since`] counts from.
    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// The changes made after `seq` (a value of [`HighlightTemplateStore::seq`]), oldest first.
    pub fn changes_since(&self, seq: u64) -> Vec<TemplateChange> {
        self.log.iter().filter(|(s, _)| *s > seq).map(|(_, c)| c.clone()).collect()
    }
}

// ─── The library of the process ──────────────────────────────────────────────

/// Where the library is kept: `highlight_templates.json` next to `log_formats.json`.
pub fn store_path() -> PathBuf {
    config_dir().join("highlight_templates.json")
}

type Listener = Arc<dyn Fn(&TemplateChange) + Send + Sync>;

/// The library as last read or written; read again when the config folder changes.
static STORE: Mutex<Option<(PathBuf, HighlightTemplateStore)>> = Mutex::new(None);
static LISTENERS: Mutex<Vec<Listener>> = Mutex::new(Vec::new());

fn slot<'a>(g: &'a mut Option<(PathBuf, HighlightTemplateStore)>) -> &'a mut (PathBuf, HighlightTemplateStore) {
    let path = store_path();
    if g.as_ref().is_none_or(|(p, _)| *p != path) {
        let store = HighlightTemplateStore::load(&path);
        *g = Some((path, store));
    }
    g.as_mut().expect("just filled")
}

/// Reads the library (loaded from the file at first use).
pub fn with<R>(f: impl FnOnce(&HighlightTemplateStore) -> R) -> R {
    let mut g = STORE.lock().unwrap();
    f(&slot(&mut g).1)
}

/// Changes the library with `f`; when it made changes they are written to the file (a failure is logged as a warning) and then told to the subscribers, after the lock is let go (a subscriber may read the library).
pub fn update<R>(f: impl FnOnce(&mut HighlightTemplateStore) -> R) -> R {
    let (out, changes) = {
        let mut g = STORE.lock().unwrap();
        let (path, store) = slot(&mut g);
        let path: &Path = path.as_path();
        let before = store.seq();
        let out = f(store);
        let changes = store.changes_since(before);
        if !changes.is_empty() {
            let _ = store.save_to(path).inspect_err(|e| {
                log::warn!("save highlight templates failed: {} ({}): {}", log_core::fail::file_name(path), path.display(), log_core::fail::describe(e));
            });
        }
        (out, changes)
    };
    if !changes.is_empty() {
        let listeners: Vec<Listener> = LISTENERS.lock().unwrap().clone();
        for c in &changes {
            for l in &listeners {
                l(c);
            }
        }
    }
    out
}

/// Calls `f` for every change of the library from now on, on the thread that made it (the UI's: the app changes Templates only there). `f` must not call [`subscribe`].
pub fn subscribe(f: impl Fn(&TemplateChange) + Send + Sync + 'static) {
    LISTENERS.lock().unwrap().push(Arc::new(f));
}

/// The library's change counter ([`HighlightTemplateStore::seq`]): to poll with, or to keep in a signal.
pub fn seq() -> u64 {
    with(|s| s.seq())
}

/// The changes since `seq` (see [`HighlightTemplateStore::changes_since`]).
pub fn changes_since(seq: u64) -> Vec<TemplateChange> {
    with(|s| s.changes_since(seq))
}

/// A new rule id, unused anywhere in the app (for a rule typed or pasted in a Log Space).
pub fn next_rule_id() -> RuleId {
    let mut g = STORE.lock().unwrap();
    slot(&mut g).1.next_rule_id()
}

/// Makes [`next_rule_id`] give ids above `used`: called with the biggest rule id of the Log Spaces read from `spaces.json`.
pub fn reserve_rule_ids_above(used: RuleId) {
    let mut g = STORE.lock().unwrap();
    slot(&mut g).1.reserve_rule_ids_above(used);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hl_template::TemplateColor;
    use crate::filter_hl::RuleKind;

    fn rule(id: RuleId, text: &str) -> HlRule {
        HlRule { id, kind: RuleKind::Expr(text.to_string()), text: text.to_string(), color: TemplateColor::Swatch(0) }
    }

    fn logcat() -> FormatKey {
        FormatKey::Format("builtin-logcat".to_string())
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("log_nsh_hl_templates_{}_{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("highlight_templates.json")
    }

    #[test]
    fn the_first_template_of_a_format_is_the_star_and_later_ones_are_not() {
        let mut s = HighlightTemplateStore::default();
        let a = s.create(&logcat(), "Default", vec![rule(1, "E")]).unwrap();
        let b = s.create(&logcat(), "Crash", vec![]).unwrap();
        assert_eq!(s.default_id(&logcat()), Some(a));
        assert!(s.is_default(a) && !s.is_default(b));
        // Another format starts on its own; so does Auto-detect.
        let n = s.create(&FormatKey::Format("nginx".into()), "5xx", vec![]).unwrap();
        assert_eq!(s.default_id(&FormatKey::Format("nginx".into())), Some(n));
        let j = s.create(&FormatKey::AutoDetect, "JSON errors", vec![]).unwrap();
        assert_eq!(s.default_template(&FormatKey::AutoDetect).map(|t| t.id), Some(j));
        assert_eq!(s.templates(&logcat()).iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Default", "Crash"]);
        assert_eq!(s.templates(&FormatKey::Format("syslog".into())).len(), 0);
        assert_eq!(s.key_of(b), Some(logcat()));
        // The star moves, is kept by the old Template no more, and can be taken off.
        assert!(s.set_default(b));
        assert_eq!(s.default_id(&logcat()), Some(b));
        assert!(!s.is_default(a));
        assert!(s.clear_default(&logcat()));
        assert!(!s.clear_default(&logcat()));
        assert_eq!(s.default_id(&logcat()), None);
        assert!(!s.set_default(777));
    }

    #[test]
    fn a_name_is_not_blank_and_not_taken_in_the_format_but_may_be_in_another() {
        let mut s = HighlightTemplateStore::default();
        let a = s.create(&logcat(), "Crash", vec![]).unwrap();
        assert_eq!(s.create(&logcat(), "  ", vec![]), Err(NameError::Empty));
        assert_eq!(s.create(&logcat(), "crash ", vec![]), Err(NameError::Duplicate));
        assert!(s.create(&FormatKey::Format("nginx".into()), "Crash", vec![]).is_ok());
        let b = s.create(&logcat(), "Network", vec![]).unwrap();
        assert_eq!(s.rename(b, "Crash"), Err(NameError::Duplicate));
        assert_eq!(s.rename(b, ""), Err(NameError::Empty));
        // Keeping its own name, or changing only the case, is fine.
        assert_eq!(s.rename(a, "CRASH"), Ok(()));
        assert_eq!(s.rename(b, "Net"), Ok(()));
        assert_eq!(s.get(b).unwrap().name, "Net");
        assert_eq!(s.get(a).unwrap().rev, 1, "rename does not change rev");
        assert_eq!(s.suggest_name(&logcat(), "Net"), "Net 2");
        assert_eq!(s.suggest_name(&logcat(), "Fresh"), "Fresh 2");
        s.create(&logcat(), "Net 2", vec![]).unwrap();
        assert_eq!(s.suggest_name(&logcat(), "Net"), "Net 3");
        assert_eq!(s.suggest_name(&logcat(), "Net 2"), "Net 3");
    }

    #[test]
    fn saving_into_a_template_raises_rev_and_only_that_does() {
        let mut s = HighlightTemplateStore::default();
        let a = s.create(&logcat(), "Crash", vec![rule(1, "x")]).unwrap();
        assert_eq!(s.get(a).unwrap().rev, 1);
        assert_eq!(s.save_into(a, vec![rule(1, "x"), rule(2, "y")]), Some(2));
        assert_eq!(s.get(a).unwrap().rules.len(), 2);
        s.rename(a, "Crash 2").unwrap();
        s.set_default(a);
        assert_eq!(s.get(a).unwrap().rev, 2);
        // An Undo writes the old rules back under a newer rev.
        assert_eq!(s.save_into(a, vec![rule(1, "x")]), Some(3));
        assert_eq!(s.save_into(999, vec![]), None);
    }

    #[test]
    fn rule_ids_come_from_one_counter_that_stays_above_every_id_seen() {
        let mut s = HighlightTemplateStore::default();
        assert_eq!(s.next_rule_id(), 1);
        assert_eq!(s.next_rule_id(), 2);
        s.create(&logcat(), "Crash", vec![rule(40, "x")]).unwrap();
        assert_eq!(s.next_rule_id(), 41);
        s.reserve_rule_ids_above(100);
        assert_eq!(s.next_rule_id(), 101);
        s.reserve_rule_ids_above(5);
        assert_eq!(s.next_rule_id(), 102);
    }

    #[test]
    fn deleting_gives_the_template_back_and_undo_restores_place_star_and_name() {
        let mut s = HighlightTemplateStore::default();
        let a = s.create(&logcat(), "A", vec![rule(1, "x")]).unwrap();
        let b = s.create(&logcat(), "B", vec![]).unwrap();
        let c = s.create(&logcat(), "C", vec![]).unwrap();
        let d = s.delete(a).unwrap();
        assert_eq!((d.index, d.was_default, d.template.name.as_str()), (0, true, "A"));
        assert_eq!(d.key, logcat());
        assert!(s.get(a).is_none());
        assert_eq!(s.default_id(&logcat()), None);
        assert_eq!(s.deleted_name(a), Some("A"));
        assert!(s.delete(a).is_none());
        // A name taken while it was gone: the Template comes back with a number.
        s.create(&logcat(), "A", vec![]).unwrap();
        s.restore(d.clone());
        assert_eq!(s.get(a).unwrap().name, "A 2");
        assert_eq!(s.deleted_name(a), None);
        assert_eq!(s.templates(&logcat())[0].id, a);
        assert_eq!(s.default_id(&logcat()), Some(a));
        // Deleting the last one of a format leaves the format out; ids are not reused.
        let mut t = HighlightTemplateStore::default();
        let only = t.create(&FormatKey::AutoDetect, "Only", vec![]).unwrap();
        t.delete(only).unwrap();
        assert!(t.formats.is_empty());
        assert!(t.create(&FormatKey::AutoDetect, "Again", vec![]).unwrap() > only);
        let _ = (b, c);
    }

    #[test]
    fn changes_are_logged_with_their_kind_and_asked_for_by_seq() {
        let mut s = HighlightTemplateStore::default();
        let start = s.seq();
        let a = s.create(&logcat(), "Crash", vec![]).unwrap();
        let mid = s.seq();
        s.save_into(a, vec![rule(1, "x")]);
        s.rename(a, "Crash!").unwrap();
        s.rename(a, "Crash!").unwrap();
        let d = s.delete(a).unwrap();
        s.restore(d);
        let kinds: Vec<ChangeKind> = s.changes_since(start).iter().map(|c| c.kind).collect();
        assert_eq!(kinds, [ChangeKind::Created, ChangeKind::Rules, ChangeKind::Renamed, ChangeKind::Deleted, ChangeKind::Restored]);
        let later = s.changes_since(mid);
        assert_eq!(later.len(), 4);
        assert!(later.iter().all(|c| c.id == a && c.key == logcat()));
        assert!(ChangeKind::Rules.affects_rules() && ChangeKind::Deleted.affects_rules());
        assert!(!ChangeKind::Renamed.affects_rules() && !ChangeKind::Default.affects_rules() && !ChangeKind::Created.affects_rules());
        assert!(s.changes_since(s.seq()).is_empty());
    }

    #[test]
    fn the_library_is_written_and_read_back_with_its_counters() {
        let path = temp("roundtrip");
        let mut s = HighlightTemplateStore::default();
        let a = s.create(&logcat(), "Crash", vec![rule(7, "FATAL")]).unwrap();
        s.create(&FormatKey::AutoDetect, "Project", vec![rule(9, "x")]).unwrap();
        s.save_to(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("builtin-logcat") && text.contains("auto-detect"), "{text}");
        let mut back = HighlightTemplateStore::load(&path);
        assert_eq!(back.get(a), s.get(a));
        assert_eq!(back.default_id(&logcat()), Some(a));
        assert!(back.next_rule_id() > 9);
        // The next Template does not reuse an id.
        let n = back.create(&logcat(), "More", vec![]).unwrap();
        assert!(n > a && n > 2);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_missing_or_damaged_file_is_an_empty_library() {
        let path = temp("damaged");
        assert_eq!(HighlightTemplateStore::load(&path).formats.len(), 0);
        std::fs::write(&path, "{ this is not json").unwrap();
        let mut s = HighlightTemplateStore::load(&path);
        assert!(s.formats.is_empty());
        assert!(s.create(&logcat(), "Crash", vec![]).is_ok());
        // A star that points at nothing is dropped on reading.
        std::fs::write(&path, r#"{"formats":{"builtin-logcat":{"default":5,"templates":[]}}}"#).unwrap();
        assert_eq!(HighlightTemplateStore::load(&path).default_id(&logcat()), None);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
