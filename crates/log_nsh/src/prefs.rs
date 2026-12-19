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
    Agents,
    Keymap,
    Formats,
    Plugins,
    Terminal,
}

impl SetPage {
    pub const ALL: [SetPage; 9] = [SetPage::Appearance, SetPage::LogView, SetPage::Live, SetPage::Memory, SetPage::Agents, SetPage::Keymap, SetPage::Formats, SetPage::Plugins, SetPage::Terminal];

    pub fn label(self) -> &'static str {
        match self {
            SetPage::Appearance => "Appearance",
            SetPage::LogView => "Log view",
            SetPage::Live => "Live & remote",
            SetPage::Memory => "Memory",
            SetPage::Agents => "Agents",
            SetPage::Keymap => "Keymap",
            SetPage::Formats => "Log Formats",
            SetPage::Plugins => "Plugins",
            SetPage::Terminal => "Terminal commands",
        }
    }

    pub fn about(self) -> String {
        let text = match self {
            SetPage::Appearance => "The colors and the font of the whole app. Themes in Zed's format; add your own to the themes folder.",
            SetPage::LogView => "How lines look in the view, the Focus Pane and the Inspector.",
            SetPage::Live => "How much of each remote file the app keeps and reads. One value for the whole app.",
            SetPage::Memory => "What the app keeps in memory for tabs you are not looking at, and on disk for large files.",
            SetPage::Agents => "Let an AI agent (Claude Code or another MCP client) see and read what this app has open, on this computer only. Off unless you turn it on.",
            SetPage::Keymap => return format!("Which shortcut runs which command. Same commands as the Command Palette ({}).", crate::palette_ui::key_label("mod+k")),
            SetPage::Formats => "Templates that turn a line into columns, and the Highlight Templates kept under each format. Shared by every Project.",
            SetPage::Plugins => "Reader Plugins read a Log Format's lines as OpenTelemetry. You write or get them and install them here; a Log Format chooses which one reads it.",
            SetPage::Terminal => "The / commands of the Terminal and their shortcuts.",
        };
        text.to_string()
    }

    pub fn id(self) -> &'static str {
        match self {
            SetPage::Appearance => "look",
            SetPage::LogView => "log",
            SetPage::Live => "live",
            SetPage::Memory => "mem",
            SetPage::Agents => "agents",
            SetPage::Keymap => "keys",
            SetPage::Formats => "formats",
            SetPage::Plugins => "plugins",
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
    /// Text typed and kept as it is (a font family); empty: `default` as said.
    Text { default: &'static str },
    /// A folder of this computer, picked with the system's dialog; empty: `default` as said.
    Folder { default: &'static str },
    /// A program of this computer, picked with the system's dialog; empty:
    /// `default` as said. Only the user sets it: the app runs it.
    Path { default: &'static str },
    /// A command typed (`code`, `open -a TextEdit`): the app runs it with a file's path after it,
    /// not through a shell; empty: `default` as said. Only the user sets it: the app runs it.
    Command { default: &'static str },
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

pub const PERF_MONITOR_OPTS: &[(&str, &str)] = &[("off", "Off"), ("fps", "Frame rate"), ("panel", "Panel")];

pub const DENSITY_OPTS: &[(&str, &str)] = &[("compact", "Compact"), ("comfortable", "Comfortable")];

/// Every setting, page by page.
pub const DEFS: [Def; 29] = [
    def(SetPage::Appearance, "theme", "Theme", "all windows", "The colors of every window, light or dark. Moving through the list shows each one; Esc goes back.", Kind::Theme, true),
    def(SetPage::Appearance, DATA_FONT, "Data Font", "log rows and code", "The font of the log lines and of all monospace text, by its family name as installed on this computer (JetBrains Mono, Consolas, Menlo). Empty, or a name this computer does not have: IBM Plex Mono, built into the app. A list of names works too (Fira Code, Menlo).", Kind::Text { default: "IBM Plex Mono" }, true),
    def(SetPage::Appearance, DATA_FONT_SIZE, "Data Font Size", "log rows", "The size of the text of the log lines, from 8 to 32 pt. Rows and columns grow with it.", Kind::Number { def: 12, unit: "pt" }, true),
    def(SetPage::Appearance, "perfMonitor", "Performance Monitor", "all windows", "Measure how fast the app draws, to find what is slow. Frame rate: a small pill with the frames a second. Panel: the readings and the frame-cost trace. While on, the app's log gets one nsh::fps line a second. Off measures nothing. Starting with NSH_FPS set shows it whatever this says.", Kind::Choice { def: "off", opts: PERF_MONITOR_OPTS }, true),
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
    Def { group: "Devices", ..def(SetPage::Live, DOWNLOAD_DIR, "Download folder", "Device Files", "Where Download saves the files and folders of a Device. Download to… still asks each time.", Kind::Folder { default: "~/Downloads" }, true) },
    def(SetPage::Live, FILES_FOLLOW, "Follow from Files", "Device Files", "Where Follow in Device Files puts the files: always a new Live Log Space, or the Live Log Space with an open tab that already follows that Device (the newest), a new one when there is none.", Kind::Choice { def: "new", opts: FILES_FOLLOW_OPTS }, true),
    def(SetPage::Live, XFER_AT_ONCE, "Files copied at once", "per Device", "How many files Upload and Download copy at the same time on one Device, from 1 to 8; the others wait. Every copy shares the Device's connection with its Shell and its live files: more makes them slower.", Kind::Number { def: 4, unit: "files" }, true),
    def(SetPage::Live, EDITOR, "Editor", "Device Files", "What Edit… opens a file of a Device with: a command such as code, subl or notepad++, given the file's path as its last argument. Empty: the default app of this computer for that kind of file. Each save is uploaded to the Device as you save.", Kind::Command { default: "the default app of this computer" }, true),
    Def { group: "ADB", ..def(SetPage::Live, ADB_PROGRAM, "ADB program", "ADB Devices", "The adb program that starts the adb server when none runs. Empty: the one of the Android SDK (ANDROID_HOME, the usual SDK folder) or on the PATH. A server already running is used as it is.", Kind::Path { default: "found on its own" }, true) },
    def(SetPage::Memory, "warmBudget", "Warm Tab Budget", "all tabs", "Memory tabs you left may keep so they come back at once. 0 turns it off: a tab stops holding lines as soon as you leave it.", Kind::Number { def: 512, unit: "MB" }, false),
    Def { group: "Disk", ..def(SetPage::Memory, "indexCache", "Index Cache", "all files", "Keep on disk what reading a large file built, so it opens again at once, even after a restart. Only what was written since is read. Off: every kept index is deleted.", Kind::Switch(true), true) },
    def(SetPage::Memory, "indexCacheLimit", "Index Cache Limit", "", "The most disk space the Index Cache may take. Past it, the indexes opened longest ago go, never those of the open tabs.", Kind::Number { def: 1024, unit: "MB" }, true),
    def(SetPage::Agents, MCP_SERVER, "MCP Server", "this computer only", "Let an agent connect to this app over MCP: see the Log Spaces and tabs, read and search their lines, list the commands and read the app's own log. It listens on 127.0.0.1 only and every request needs this app's token.", Kind::Switch(false), true),
    def(SetPage::Agents, MCP_CONTROL, "Allow control", "MCP Server", "Also let the agent run commands of the Command Palette, as if you picked them. What reaches a Device also needs Allow devices.", Kind::Switch(false), true),
    def(SetPage::Agents, MCP_DEVICES, "Allow devices", "MCP Server", "Also let the agent connect Devices, run Transfer and Terminal Commands on them: only on the Devices whose \"Agents may use this Device\" box is ticked. Needs Allow control; turns off with it.", Kind::Switch(false), true),
    def(SetPage::Agents, MCP_PORT, "Port", "MCP Server", "The port on 127.0.0.1 the MCP Server listens on, from 1024 to 65535. Change it when another program uses it; the agent's config must use the same one.", Kind::Number { def: 47821, unit: "" }, true),
];

/// Where Device Files downloads to (Settings › Live & remote); empty: `~/Downloads`.
pub const DOWNLOAD_DIR: &str = "downloadDir";

/// Where Follow in Device Files puts the files (Settings › Live & remote ›
/// Devices): `new`, or `open` (the Device's open Live Log Space).
pub const FILES_FOLLOW: &str = "filesFollow";
pub const FILES_FOLLOW_OPTS: &[(&str, &str)] = &[("new", "A new Live Log Space"), ("open", "The open Live Log Space of the Device")];

/// How many files copy at once on one Device (Settings › Live & remote ›
/// Devices), 1 to 8.
pub const XFER_AT_ONCE: &str = "xferAtOnce";

/// The command Edit… opens a Device's file with (Settings › Live & remote ›
/// Devices); empty: the default app of this computer.
pub const EDITOR: &str = "editor";

/// The adb program that starts an adb server (Settings › Live & remote ›
/// ADB); empty: found on its own (`log_core::adb::program`).
pub const ADB_PROGRAM: &str = "adbProgram";

/// The MCP Server is on (Settings › Agents).
pub const MCP_SERVER: &str = "mcpServer";
/// The agent may run commands, not only read (Settings › Agents).
pub const MCP_CONTROL: &str = "mcpControl";
/// The agent may also use the Devices marked for agents: connect, Transfer,
/// Terminal Commands (Settings › Agents). Only on while `MCP_CONTROL` is.
pub const MCP_DEVICES: &str = "mcpDevices";
/// The port the MCP Server listens on (Settings › Agents).
pub const MCP_PORT: &str = "mcpPort";
/// The family of monospace text and the size of the log rows (Appearance).
pub const DATA_FONT: &str = "dataFont";
pub const DATA_FONT_SIZE: &str = "dataFontSize";
/// The sizes the Data Font Size takes, in pt.
pub const DATA_FONT_SIZE_MIN: u64 = 8;
pub const DATA_FONT_SIZE_MAX: u64 = 32;

/// The values a number setting takes, when not every whole number fits.
pub fn range(key: &str) -> Option<std::ops::RangeInclusive<u64>> {
    match key {
        MCP_PORT => Some(1024..=65535),
        DATA_FONT_SIZE => Some(DATA_FONT_SIZE_MIN..=DATA_FONT_SIZE_MAX),
        _ => None,
    }
}

/// How far one press of a number's − / + button, or one notch of the wheel over it, moves it; none: no such controls.
pub fn step(key: &str) -> Option<u64> {
    (key == DATA_FONT_SIZE).then_some(1)
}

/// A number as Settings writes it: grouped (`100,000`), but a port as it is typed.
pub fn shown(key: &str, n: u64) -> String {
    if key == MCP_PORT { n.to_string() } else { grouped(n) }
}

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
        std::fs::read_to_string(prefs_file()).map(|text| Self::from_text(&text)).unwrap_or_default()
    }

    /// The settings file's text: a key that is no setting (one a past version
    /// wrote, such as `archiveCache`) is ignored.
    pub fn from_text(text: &str) -> Self {
        let mut changed = BTreeMap::new();
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('\t') {
                if def_of(k).is_some() {
                    changed.insert(k.to_string(), v.to_string());
                }
            }
        }
        Prefs { changed }
    }

    pub fn save(&self) {
        let text: String = self.changed.iter().map(|(k, v)| format!("{k}\t{v}\n")).collect();
        crate::config_file::write_to(&prefs_file(), &text);
    }

    /// Every changed setting as `(key, value)`, by key.
    pub fn changed(&self) -> Vec<(String, String)> {
        self.changed.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    }

    pub fn is_changed(&self, key: &str) -> bool {
        self.changed.contains_key(key)
    }

    pub fn page_changed(&self, page: SetPage) -> bool {
        DEFS.iter().any(|d| d.page == page && self.is_changed(d.key))
    }

    /// Sets `key` to `value`; back at the default, it is no longer kept.
    /// Allow devices only turns on while Allow control is on, and turns off
    /// with it.
    pub fn set(&mut self, key: &str, value: String) {
        let Some(d) = def_of(key) else { return };
        if key == MCP_DEVICES && value == "true" && !self.switch(MCP_CONTROL) {
            return;
        }
        if key == MCP_CONTROL && value != "true" {
            self.changed.remove(MCP_DEVICES);
        }
        let default = match d.kind {
            Kind::Switch(b) => b.to_string(),
            Kind::Number { def, .. } => def.to_string(),
            Kind::Choice { def, .. } => def.to_string(),
            Kind::Theme => log_core::zed_theme::DEFAULT_THEME.to_string(),
            Kind::Text { default } => default.to_string(),
            Kind::Folder { .. } | Kind::Path { .. } | Kind::Command { .. } => String::new(),
        };
        if value == default {
            self.changed.remove(key);
        } else {
            self.changed.insert(key.to_string(), value);
        }
    }

    pub fn reset(&mut self, key: &str) {
        self.changed.remove(key);
        // Allow control is off by default: Allow devices goes with it.
        if key == MCP_CONTROL && !self.switch(MCP_CONTROL) {
            self.changed.remove(MCP_DEVICES);
        }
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
            (None, Some(Kind::Text { default })) => default.to_string(),
            (None, Some(Kind::Folder { .. } | Kind::Path { .. } | Kind::Command { .. })) => String::new(),
            _ => String::new(),
        }
    }

    /// The port of the MCP Server: the setting, or its default when the
    /// kept value is not a port (a hand-edited `settings.tsv`).
    pub fn mcp_port(&self) -> u16 {
        let n = self.number(MCP_PORT);
        if range(MCP_PORT).is_some_and(|r| r.contains(&n)) { n as u16 } else { 47821 }
    }

    /// The family of the Data Font: the name typed, trimmed (the built-in one when none).
    pub fn data_font(&self) -> String {
        self.choice(DATA_FONT).trim().to_string()
    }

    /// The size of the Data Font in pt: the setting, or its default when the
    /// kept value is out of range (a hand-edited `settings.tsv`).
    pub fn data_font_size(&self) -> f32 {
        let n = self.number(DATA_FONT_SIZE);
        if (DATA_FONT_SIZE_MIN..=DATA_FONT_SIZE_MAX).contains(&n) { n as f32 } else { crate::kit::data_font::DEFAULT_SIZE }
    }

    /// The row height of the Parsed View at this Density, grown with the
    /// Data Font Size above its default so a larger font keeps its room.
    pub fn row_h(&self) -> f32 {
        let base = if self.choice("density") == "compact" { ROW_H_COMPACT } else { crate::grid::ROW_H };
        (base * crate::kit::data_font::row_scale(self.data_font_size())).round()
    }
}

/// A row of the Parsed View at Density Compact (Comfortable is `grid::ROW_H`).
pub const ROW_H_COMPACT: f32 = 18.0;

/// What a reset puts back, as the ↺ tooltip says it.
pub fn default_text(d: &Def) -> String {
    match d.kind {
        Kind::Switch(b) => format!("Reset to {}", if b { "on" } else { "off" }),
        Kind::Number { def, unit } => format!("Reset to {} {unit}", shown(d.key, def)).trim_end().to_string(),
        Kind::Choice { def, opts } => format!("Reset to {}", opts.iter().find(|o| o.0 == def).map_or(def, |o| o.1)),
        Kind::Theme => format!("Reset to {}", log_core::zed_theme::DEFAULT_THEME),
        Kind::Text { default } | Kind::Folder { default } | Kind::Path { default } | Kind::Command { default } => format!("Reset to {default}"),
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
    fn an_old_archive_cache_key_in_the_file_is_ignored() {
        // The Archive Cache Limit is gone (ADR-0028): its key is no setting, and
        // a settings file that still has it loads, with the other keys kept.
        assert!(def_of("archiveCache").is_none());
        assert!(search("archive cache").is_empty());
        let p = Prefs::from_text("archiveCache\t5\nsyntaxColor\tfalse\n");
        assert!(!p.is_changed("archiveCache"));
        assert!(p.is_changed("syntaxColor") && !p.switch("syntaxColor"));
        assert_eq!(p.changed(), vec![("syntaxColor".to_string(), "false".to_string())]);
    }

    #[test]
    fn the_data_font_is_a_name_and_a_size_that_stay_in_range() {
        let mut p = Prefs::default();
        assert_eq!(p.choice(DATA_FONT), "IBM Plex Mono");
        assert_eq!(p.data_font(), "IBM Plex Mono");
        assert_eq!(p.data_font_size(), 12.0);
        assert_eq!(p.row_h(), crate::grid::ROW_H);
        p.set(DATA_FONT, "  JetBrains Mono ".into());
        assert!(p.is_changed(DATA_FONT) && p.page_changed(SetPage::Appearance));
        assert_eq!(p.data_font(), "JetBrains Mono");
        p.set(DATA_FONT_SIZE, "24".into());
        assert_eq!(p.data_font_size(), 24.0);
        // A larger font keeps its room: the row grows with it, Density still counts.
        assert_eq!(p.row_h(), crate::grid::ROW_H * 2.0);
        p.set("density", "compact".into());
        assert_eq!(p.row_h(), ROW_H_COMPACT * 2.0);
        // Back at the defaults, nothing is kept.
        p.set(DATA_FONT, "IBM Plex Mono".into());
        p.set(DATA_FONT_SIZE, "12".into());
        p.set("density", "comfortable".into());
        assert!(p.changed().is_empty());
        // A size out of range in a hand-edited file is the default one.
        let p = Prefs::from_text("dataFontSize\t500\n");
        assert_eq!(p.data_font_size(), 12.0);
        assert!(range(DATA_FONT_SIZE).is_some_and(|r| r.contains(&8) && r.contains(&32) && !r.contains(&33)));
        assert_eq!(search("monospace").first().map(|d| d.key), Some(DATA_FONT));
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
    fn plugins_follows_log_formats_before_terminal_commands() {
        let at = |p| SetPage::ALL.iter().position(|x| *x == p).unwrap();
        assert_eq!(at(SetPage::Plugins), at(SetPage::Formats) + 1);
        assert_eq!(at(SetPage::Terminal), at(SetPage::Plugins) + 1);
        assert_eq!((SetPage::Plugins.label(), SetPage::Plugins.id()), ("Plugins", "plugins"));
        assert!(!Prefs::default().page_changed(SetPage::Plugins));
    }

    #[test]
    fn agents_follows_memory_and_starts_off() {
        let at = |p| SetPage::ALL.iter().position(|x| *x == p).unwrap();
        assert_eq!(at(SetPage::Agents), at(SetPage::Memory) + 1);
        let p = Prefs::default();
        assert!(!p.switch(MCP_SERVER) && !p.switch(MCP_CONTROL) && !p.switch(MCP_DEVICES));
        assert_eq!((p.number(MCP_PORT), p.mcp_port()), (47821, 47821));
        assert!(!p.page_changed(SetPage::Agents));
        let agents: Vec<&str> = DEFS.iter().filter(|d| d.page == SetPage::Agents).map(|d| d.key).collect();
        assert_eq!(agents, [MCP_SERVER, MCP_CONTROL, MCP_DEVICES, MCP_PORT]);
        for k in [MCP_SERVER, MCP_CONTROL, MCP_DEVICES, MCP_PORT] {
            assert_eq!(def_of(k).map(|d| d.page), Some(SetPage::Agents));
        }
        assert!(search("mcp").iter().any(|d| d.key == MCP_SERVER));
        assert_eq!(shown(MCP_PORT, 47821), "47821");
        assert_eq!(default_text(def_of(MCP_PORT).unwrap()), "Reset to 47821");
    }

    #[test]
    fn allow_devices_needs_allow_control_and_goes_off_with_it() {
        let mut p = Prefs::default();
        p.set(MCP_DEVICES, "true".into());
        assert!(!p.switch(MCP_DEVICES), "Allow control is off: Allow devices stays off");
        p.set(MCP_CONTROL, "true".into());
        p.set(MCP_DEVICES, "true".into());
        assert!(p.switch(MCP_DEVICES));
        p.set(MCP_CONTROL, "false".into());
        assert!(!p.switch(MCP_CONTROL) && !p.switch(MCP_DEVICES));
        p.set(MCP_CONTROL, "true".into());
        assert!(!p.switch(MCP_DEVICES), "Allow control back on does not bring Allow devices back");
        p.set(MCP_DEVICES, "true".into());
        p.reset(MCP_CONTROL);
        assert!(!p.switch(MCP_DEVICES), "a reset of Allow control turns it off too");
    }

    #[test]
    fn a_port_out_of_range_falls_back_to_the_default() {
        let mut p = Prefs::default();
        p.set(MCP_PORT, "50100".into());
        assert_eq!(p.mcp_port(), 50100);
        p.set(MCP_PORT, "80".into());
        assert_eq!(p.mcp_port(), 47821);
        assert!(!range(MCP_PORT).unwrap().contains(&80) && range("liveWindow").is_none());
    }

    #[test]
    fn numbers_read_with_group_marks() {
        assert_eq!(parse_number("200,000"), Some(200_000));
        assert_eq!(parse_number("abc"), None);
        assert_eq!(grouped(2_000_000), "2,000,000");
    }
}
