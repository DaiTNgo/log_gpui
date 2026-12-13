//! The app's settings: what each one is (its page, label, help and control)
//! and the values the user changed, kept in `settings.tsv` under the config
//! folder (one `key<TAB>value` line per changed setting, so new defaults
//! still reach the settings nobody changed). No nsh in here.

use std::collections::BTreeMap;
use std::path::PathBuf;

/// A page of Settings, in the order of the left list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SetPage {
    Appearance,
    LogView,
    Live,
    Memory,
    Keymap,
    Formats,
    Terminal,
}

impl SetPage {
    pub const ALL: [SetPage; 7] = [SetPage::Appearance, SetPage::LogView, SetPage::Live, SetPage::Memory, SetPage::Keymap, SetPage::Formats, SetPage::Terminal];

    pub fn label(self) -> &'static str {
        match self {
            SetPage::Appearance => "Appearance",
            SetPage::LogView => "Log view",
            SetPage::Live => "Live & remote",
            SetPage::Memory => "Memory",
            SetPage::Keymap => "Keymap",
            SetPage::Formats => "Log Formats",
            SetPage::Terminal => "Terminal commands",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            SetPage::Appearance => "The colors of the whole app. Themes in Zed's format; add your own to the themes folder.",
            SetPage::LogView => "How lines look in the view, the Focus Pane and the Inspector.",
            SetPage::Live => "How much of each remote file the app keeps and reads. One value for the whole app.",
            SetPage::Memory => "What the app keeps in memory for tabs you are not looking at, and on disk for Archives and large files.",
            SetPage::Keymap => "Which shortcut runs which command. Same commands as the Command Palette (⌘K).",
            SetPage::Formats => "Templates that turn a line into columns. Shared by every Project.",
            SetPage::Terminal => "The / commands of the Terminal and their shortcuts.",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            SetPage::Appearance => "look",
            SetPage::LogView => "log",
            SetPage::Live => "live",
            SetPage::Memory => "mem",
            SetPage::Keymap => "keys",
            SetPage::Formats => "formats",
            SetPage::Terminal => "cmds",
        }
    }
}

/// The control of a setting and its default.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Switch(bool),
    Number { def: u64, unit: &'static str },
    /// One of a few choices: (id, label); the default is the id.
    Choice { def: &'static str, opts: &'static [(&'static str, &'static str)] },
    /// A Theme by name (the list is read at run time: `theme_ui`); the default is "log_nsh Light".
    Theme,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Def {
    pub page: SetPage,
    pub key: &'static str,
    pub label: &'static str,
    /// Where it applies, when that needs saying.
    pub place: &'static str,
    pub help: &'static str,
    pub kind: Kind,
    /// A heading over this row (the first of a group).
    pub group: &'static str,
    /// Whether this build already acts on it; the others are kept for later.
    pub live: bool,
}

const fn def(page: SetPage, key: &'static str, label: &'static str, place: &'static str, help: &'static str, kind: Kind, live: bool) -> Def {
    Def { page, key, label, place, help, kind, group: "", live }
}

pub const DENSITY_OPTS: &[(&str, &str)] = &[("compact", "Compact"), ("comfortable", "Comfortable")];

/// Every setting, page by page.
pub const DEFS: [Def; 18] = [
    def(SetPage::Appearance, "theme", "Theme", "all windows", "The colors of every window, light or dark. Moving through the list shows each one; Esc goes back.", Kind::Theme, true),
    def(SetPage::LogView, "searchHighlight", "Search Highlight", "Focus Pane", "Paint what the Search above finds in the Focus Pane. Off, the pane only lists the lines.", Kind::Switch(true), true),
    def(SetPage::LogView, "syntaxColor", "Syntax Color", "", "Color timestamps, levels, numbers, strings, IDs and stack traces by kind. Text color only, never a background.", Kind::Switch(true), true),
    def(SetPage::LogView, "valueColors", "Value Colors", "", "Give each value of a column its own steady color, such as each module.", Kind::Switch(true), true),
    def(SetPage::LogView, "timeHistogram", "Time histogram", "", "Show how many lines each stretch of time has, above the view.", Kind::Switch(true), false),
    def(SetPage::LogView, "sourceCol", "Source Column", "Log Spaces of several files", "Show which server and file each line came from when a space reads more than one.", Kind::Switch(true), true),
    def(SetPage::LogView, "density", "Density", "view and Focus Pane", "Row height of the view and the Focus Pane.", Kind::Choice { def: "comfortable", opts: DENSITY_OPTS }, true),
    def(SetPage::LogView, "timeGap", "Time Gap", "", "Mark a line that comes this long after the line before it. 0 turns it off.", Kind::Number { def: 5, unit: "s" }, true),
    def(SetPage::LogView, "inspectorPretty", "Pretty", "Inspector", "Show the JSON of a line indented, one key a row. Only how it looks: copying gives the line as stored. Also the Pretty switch in the Inspector's header.", Kind::Switch(false), true),
    Def { group: "Live files", ..def(SetPage::Live, "liveWindow", "Live Window", "per Remote File", "The newest lines each Remote File keeps. Older lines leave the view; Open in full still reads them.", Kind::Number { def: 100_000, unit: "lines" }, true) },
    def(SetPage::Live, "loadMore", "Load More Step", "", "How many older lines one Load more adds to a Remote File.", Kind::Number { def: 10_000, unit: "lines" }, true),
    def(SetPage::Live, "fullRead", "Full Read Limit", "", "The most lines one Open in full reads, every file and generation together. Above it, the app asks first.", Kind::Number { def: 2_000_000, unit: "lines" }, true),
    Def { group: "Live Globs", ..def(SetPage::Live, "globFiles", "Files per Live Glob", "", "The most files one Live Glob reads at once. Past it, the newest-changed files win and the status bar says how many wait.", Kind::Number { def: 50, unit: "files" }, true) },
    def(SetPage::Live, "globScan", "Look for new files every", "", "How often a Live Glob checks its folder for files that start to match.", Kind::Number { def: 5, unit: "s" }, true),
    def(SetPage::Memory, "warmBudget", "Warm Tab Budget", "all tabs", "Memory tabs you left may keep so they come back at once. 0 turns it off: a tab stops holding lines as soon as you leave it.", Kind::Number { def: 512, unit: "MB" }, false),
    Def { group: "Disk", ..def(SetPage::Memory, "archiveCache", "Archive Cache Limit", "all Archives", "The most disk space the files unpacked from Archives may take. Past it, the ones opened longest ago that no open Log Space reads go; they are unpacked again when their Log Space is opened. 0: no limit.", Kind::Number { def: 20, unit: "GB" }, true) },
    def(SetPage::Memory, "indexCache", "Index Cache", "all files", "Keep on disk what reading a large file built, so it opens again at once, even after a restart. Only what was written since is read. Off: every kept index is deleted.", Kind::Switch(true), true),
    def(SetPage::Memory, "indexCacheLimit", "Index Cache Limit", "", "The most disk space the Index Cache may take. Past it, the indexes opened longest ago go, never those of the open tabs.", Kind::Number { def: 1024, unit: "MB" }, true),
];

pub fn def_of(key: &str) -> Option<&'static Def> {
    DEFS.iter().find(|d| d.key == key)
}

/// The settings whose label, help or place has `q` (any case); empty `q`: none.
pub fn search(q: &str) -> Vec<&'static Def> {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    DEFS.iter().filter(|d| format!("{} {} {}", d.label, d.help, d.place).to_lowercase().contains(&q)).collect()
}

/// `100000` -> `100,000`, as Settings writes numbers.
pub fn grouped(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A typed number: digits, maybe with `,`, `.`, `_` or spaces between groups.
pub fn parse_number(text: &str) -> Option<u64> {
    let digits: String = text.trim().chars().filter(|c| !matches!(c, ',' | '.' | '_' | ' ')).collect();
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The values the user changed; every other setting has its default.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Prefs {
    changed: BTreeMap<String, String>,
}

pub fn prefs_file() -> PathBuf {
    crate::config_file::path("settings.tsv")
}

impl Prefs {
    pub fn load() -> Self {
        let mut changed = BTreeMap::new();
        if let Ok(text) = std::fs::read_to_string(prefs_file()) {
            for line in text.lines() {
                if let Some((k, v)) = line.split_once('\t') {
                    if def_of(k).is_some() {
                        changed.insert(k.to_string(), v.to_string());
                    }
                }
            }
        }
        Prefs { changed }
    }

    pub fn save(&self) {
        let text: String = self.changed.iter().map(|(k, v)| format!("{k}\t{v}\n")).collect();
        crate::config_file::write_to(&prefs_file(), &text);
    }

    pub fn is_changed(&self, key: &str) -> bool {
        self.changed.contains_key(key)
    }

    pub fn page_changed(&self, page: SetPage) -> bool {
        DEFS.iter().any(|d| d.page == page && self.is_changed(d.key))
    }

    /// Sets `key` to `value`; back at the default, it is no longer kept.
    pub fn set(&mut self, key: &str, value: String) {
        let Some(d) = def_of(key) else { return };
        let default = match d.kind {
            Kind::Switch(b) => b.to_string(),
            Kind::Number { def, .. } => def.to_string(),
            Kind::Choice { def, .. } => def.to_string(),
            Kind::Theme => log_core::zed_theme::DEFAULT_THEME.to_string(),
        };
        if value == default {
            self.changed.remove(key);
        } else {
            self.changed.insert(key.to_string(), value);
        }
    }

    pub fn reset(&mut self, key: &str) {
        self.changed.remove(key);
    }

    pub fn switch(&self, key: &str) -> bool {
        let d = def_of(key).map(|d| d.kind);
        match (self.changed.get(key), d) {
            (Some(v), _) => v == "true",
            (None, Some(Kind::Switch(b))) => b,
            _ => false,
        }
    }

    pub fn number(&self, key: &str) -> u64 {
        match (self.changed.get(key).and_then(|v| v.parse().ok()), def_of(key).map(|d| d.kind)) {
            (Some(n), _) => n,
            (None, Some(Kind::Number { def, .. })) => def,
            _ => 0,
        }
    }

    pub fn choice(&self, key: &str) -> String {
        match (self.changed.get(key), def_of(key).map(|d| d.kind)) {
            (Some(v), _) => v.clone(),
            (None, Some(Kind::Choice { def, .. })) => def.to_string(),
            (None, Some(Kind::Theme)) => log_core::zed_theme::DEFAULT_THEME.to_string(),
            _ => String::new(),
        }
    }

    /// The row height of the Parsed View at this Density.
    pub fn row_h(&self) -> f32 {
        if self.choice("density") == "compact" { ROW_H_COMPACT } else { crate::grid::ROW_H }
    }
}

/// A row of the Parsed View at Density Compact (Comfortable is `grid::ROW_H`).
pub const ROW_H_COMPACT: f32 = 18.0;

/// What a reset puts back, as the ↺ tooltip says it.
pub fn default_text(d: &Def) -> String {
    match d.kind {
        Kind::Switch(b) => format!("Reset to {}", if b { "on" } else { "off" }),
        Kind::Number { def, unit } => format!("Reset to {} {unit}", grouped(def)),
        Kind::Choice { def, opts } => format!("Reset to {}", opts.iter().find(|o| o.0 == def).map_or(def, |o| o.1)),
        Kind::Theme => format!("Reset to {}", log_core::zed_theme::DEFAULT_THEME),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_back_at_its_default_is_not_kept() {
        let mut p = Prefs::default();
        p.set("syntaxColor", "false".into());
        assert!(p.is_changed("syntaxColor") && !p.switch("syntaxColor"));
        p.set("syntaxColor", "true".into());
        assert!(!p.is_changed("syntaxColor"));
    }

    #[test]
    fn search_finds_window_on_its_page() {
        let hits: Vec<&str> = search("WINDOW").iter().map(|d| d.key).collect();
        assert!(hits.contains(&"liveWindow"), "{hits:?}");
        assert!(search("nothing like this").is_empty());
    }

    #[test]
    fn the_archive_cache_has_a_limit_with_a_default() {
        let d = def_of(crate::archives::LIMIT_KEY).expect("the setting");
        assert_eq!((d.page, d.kind), (SetPage::Memory, Kind::Number { def: 20, unit: "GB" }));
        assert_eq!(Prefs::default().number(crate::archives::LIMIT_KEY), 20);
        assert!(search("archive").iter().any(|x| x.key == d.key));
    }

    #[test]
    fn theme_is_first_and_defaults_to_log_nsh_light() {
        assert_eq!(SetPage::ALL[0], SetPage::Appearance);
        let mut p = Prefs::default();
        assert_eq!(p.choice("theme"), "log_nsh Light");
        p.set("theme", "One Dark".into());
        assert!(p.is_changed("theme") && p.page_changed(SetPage::Appearance));
        p.set("theme", "log_nsh Light".into());
        assert!(!p.is_changed("theme"));
        assert_eq!(search("theme").first().map(|d| d.key), Some("theme"));
    }

    #[test]
    fn numbers_read_with_group_marks() {
        assert_eq!(parse_number("200,000"), Some(200_000));
        assert_eq!(parse_number("abc"), None);
        assert_eq!(grouped(2_000_000), "2,000,000");
    }
}
