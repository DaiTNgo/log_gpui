//! The Bottom View's layout: its columns, the groups in each, their order,
//! open groups and widths, and how `bottom_view.tsv` keeps them (ADR-0034).

use std::path::PathBuf;

/// A part of the Bottom View, and which tab it shows: the Terminal and the
/// Inspector are tabs there too while the layout puts them in a tab.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FpTab {
    Focus,
    Bookmarks,
    Terminal,
    Inspector,
    /// The OpenTelemetry group (its Traces tab, `otel_tab`).
    Otel,
}

/// How many groups there are.
pub const N_GROUPS: usize = 5;

/// The groups, in the order of the tab row.
pub const KINDS: [FpTab; N_GROUPS] = [FpTab::Focus, FpTab::Bookmarks, FpTab::Terminal, FpTab::Inspector, FpTab::Otel];

pub(super) fn idx(k: FpTab) -> usize {
    match k {
        FpTab::Focus => 0,
        FpTab::Bookmarks => 1,
        FpTab::Terminal => 2,
        FpTab::Inspector => 3,
        FpTab::Otel => 4,
    }
}

/// The start of a part's test ids.
pub(super) fn id_of(k: FpTab) -> &'static str {
    match k {
        FpTab::Focus => "fp",
        FpTab::Bookmarks => "bm",
        FpTab::Terminal => "term",
        FpTab::Inspector => "insp",
        FpTab::Otel => "otel",
    }
}

pub(super) fn key_of(k: FpTab) -> &'static str {
    match k {
        FpTab::Focus => "focus",
        FpTab::Bookmarks => "bookmarks",
        FpTab::Terminal => "terminal",
        FpTab::Inspector => "inspector",
        FpTab::Otel => "otel",
    }
}

pub(super) fn name_of(k: FpTab) -> &'static str {
    match k {
        FpTab::Focus => "Focus Tab",
        FpTab::Bookmarks => "Bookmarks",
        FpTab::Terminal => "Terminal",
        FpTab::Inspector => "Inspector",
        FpTab::Otel => "OpenTelemetry",
    }
}

/// Where a group sits: a column of the Bottom View (0 is the leftmost), or
/// a window of its own (ADR-0034).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    Col(u8),
    Window,
}

impl Slot {
    /// Its column, None in a window of its own.
    pub fn col(self) -> Option<usize> {
        match self {
            Slot::Col(c) => Some(usize::from(c)),
            Slot::Window => None,
        }
    }
}

/// At most one column a group.
pub const MAX_COLS: usize = N_GROUPS;

pub const MIN_BOTTOM_H: f32 = 120.0;
pub const MAX_BOTTOM_H: f32 = 800.0;
pub const MIN_SPLIT_W: f32 = 140.0;
pub const MAX_SPLIT_W: f32 = 1600.0;
/// The first width of a new column.
pub const SPLIT_W: f32 = 380.0;

/// The narrowest group `k` gets beside others: room for what it shows
/// (a Focus Tab's Find bar, a Bookmark card's head) without cutting it.
pub fn min_width(k: FpTab) -> f32 {
    match k {
        FpTab::Focus => 360.0,
        FpTab::Bookmarks => 260.0,
        FpTab::Terminal | FpTab::Inspector => 220.0,
        // The trace list and the waterfall side by side.
        FpTab::Otel => 420.0,
    }
}
/// The left and right docks: their first widths and how far a splitter takes them.
pub const LEFT_DOCK_W: f32 = 250.0;
pub const RIGHT_DOCK_W: f32 = 320.0;
pub const MIN_LEFT_DOCK_W: f32 = 180.0;
pub const MAX_LEFT_DOCK_W: f32 = 520.0;
pub const MIN_RIGHT_DOCK_W: f32 = 240.0;
pub const MAX_RIGHT_DOCK_W: f32 = 640.0;

/// A column while the layout is worked on: its groups in order, its open group and its width.
type Col = (Vec<FpTab>, FpTab, f32);

/// What `bottom_view.tsv` keeps for the whole app: the column of each
/// group, their order, each column's open group and width, and the sizes.
/// Whether the Bottom View shows is not kept: it lives with each Log Space
/// for the session.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Layout {
    pub slot: [Slot; N_GROUPS],
    /// The groups left to right: by column, then in each column's tab row.
    pub order: [FpTab; N_GROUPS],
    /// Each column's open group (by column).
    pub open: [FpTab; MAX_COLS],
    /// Each column's width (by column); the last column fills the rest.
    pub widths: [f32; MAX_COLS],
    pub bottom_h: f32,
    /// The widths of the left and right docks.
    pub left_w: f32,
    pub right_w: f32,
}

impl Default for Layout {
    fn default() -> Self {
        Layout { slot: [Slot::Col(0); N_GROUPS], order: KINDS, open: [FpTab::Focus; MAX_COLS], widths: [SPLIT_W; MAX_COLS], bottom_h: 300.0, left_w: LEFT_DOCK_W, right_w: RIGHT_DOCK_W }
    }
}

impl Layout {
    pub fn slot(&self, k: FpTab) -> Slot {
        self.slot[idx(k)]
    }

    /// The column of group `k`, None in a window of its own.
    pub fn col(&self, k: FpTab) -> Option<usize> {
        self.slot(k).col()
    }

    /// How many columns there are.
    pub fn n_cols(&self) -> usize {
        self.slot.iter().filter_map(|s| s.col()).max().map_or(0, |c| c + 1)
    }

    /// The groups of column `c`, in its tab row's order.
    pub fn column(&self, c: usize) -> Vec<FpTab> {
        self.order.into_iter().filter(|&k| self.col(k) == Some(c)).collect()
    }

    /// The width of column `c`.
    pub fn width(&self, c: usize) -> f32 {
        self.widths[c.min(MAX_COLS - 1)]
    }

    /// Group `k` is the open one of its column.
    pub fn opened(mut self, k: FpTab) -> Self {
        if let Some(c) = self.col(k) {
            self.open[c] = k;
        }
        self
    }

    fn cols(&self) -> Vec<Col> {
        (0..self.n_cols()).map(|c| (self.column(c), self.open[c], self.widths[c])).collect()
    }

    /// The layout of `cols`, the empty ones gone; groups in none of them
    /// stay in a window of their own. Each column's open group is one of its own.
    fn with_cols(mut self, mut cols: Vec<Col>) -> Self {
        cols.retain(|c| !c.0.is_empty());
        cols.truncate(MAX_COLS);
        let mut order = Vec::with_capacity(N_GROUPS);
        let placed: Vec<FpTab> = cols.iter().flat_map(|c| c.0.iter().copied()).collect();
        for k in KINDS {
            if !placed.contains(&k) {
                self.slot[idx(k)] = Slot::Window;
            }
        }
        for (i, (groups, open, width)) in cols.iter().enumerate() {
            for &k in groups {
                self.slot[idx(k)] = Slot::Col(i as u8);
                order.push(k);
            }
            self.open[i] = if groups.contains(open) { *open } else { groups[0] };
            self.widths[i] = *width;
        }
        // Those in a window keep their turn among themselves, after the columns.
        order.extend(self.order.into_iter().filter(|k| !placed.contains(k)));
        self.order.copy_from_slice(&order);
        self
    }

    /// The columns made right: none empty, numbered from 0, each open group one of its own.
    pub fn normalized(self) -> Self {
        let cols = self.cols();
        self.with_cols(cols)
    }

    /// The columns with group `k` taken out of its own (its place left empty, not yet gone).
    fn cols_without(&self, k: FpTab) -> Vec<Col> {
        let mut cols = self.cols();
        for c in &mut cols {
            c.0.retain(|&o| o != k);
        }
        cols
    }

    /// Group `k` joins column `c`, just before `before` (a group of that
    /// column), or at its end.
    pub fn join(self, k: FpTab, c: usize, before: Option<FpTab>) -> Self {
        let mut cols = self.cols_without(k);
        if c >= cols.len() {
            cols.push((Vec::new(), k, SPLIT_W));
        }
        let c = c.min(cols.len() - 1);
        let at = before.and_then(|o| cols[c].0.iter().position(|&x| x == o)).unwrap_or(cols[c].0.len());
        cols[c].0.insert(at, k);
        self.with_cols(cols)
    }

    /// Group `k` alone in a new column just left of column `c` (right of it when `right`).
    pub fn split(self, k: FpTab, c: usize, right: bool) -> Self {
        let mut cols = self.cols_without(k);
        let at = (c + usize::from(right)).min(cols.len());
        cols.insert(at, (vec![k], k, SPLIT_W));
        self.with_cols(cols)
    }

    /// Group `k` in a window of its own.
    pub fn to_window(self, k: FpTab) -> Self {
        let cols = self.cols_without(k);
        self.with_cols(cols)
    }

    /// Group `k` back at the end of the first column.
    pub fn back(self, k: FpTab) -> Self {
        self.join(k, 0, None)
    }

    /// Moves `k` in `self.order` to just before `o` (or after `o` when `after`
    /// is true), in the same column: a reorder of a tab row.
    pub fn move_in_order(mut self, k: FpTab, o: FpTab, after: bool) -> Self {
        if k == o {
            return self;
        }
        let mut v: Vec<FpTab> = self.order.into_iter().filter(|&x| x != k).collect();
        let at = v.iter().position(|&x| x == o).map_or(v.len(), |i| i + usize::from(after));
        v.insert(at, k);
        self.order.copy_from_slice(&v);
        self
    }

    /// Every column gets an equal share of `total`, the width of the Bottom
    /// View; a column not below the least width of the groups in it.
    pub fn shared(mut self, total: f32, present: [bool; N_GROUPS]) -> Self {
        let n = self.n_cols();
        if n == 0 || total <= 0.0 {
            return self;
        }
        let each = total / n as f32;
        for c in 0..n {
            self.widths[c] = each.max(self.min_col_width(c, present)).clamp(MIN_SPLIT_W, MAX_SPLIT_W);
        }
        self
    }

    /// The least width of column `c`: the widest least width of the groups shown in it.
    pub fn min_col_width(&self, c: usize, present: [bool; N_GROUPS]) -> f32 {
        self.column(c).into_iter().filter(|&k| present[idx(k)]).map(min_width).fold(MIN_SPLIT_W, f32::max)
    }

    /// One `key<TAB>value` line each.
    pub fn to_text(&self) -> String {
        let mut s = String::new();
        for k in KINDS {
            let v = self.col(k).map_or_else(|| "window".to_string(), |c| c.to_string());
            s += &format!("col.{}\t{}\n", key_of(k), v);
        }
        let order: Vec<&str> = self.order.into_iter().map(key_of).collect();
        s += &format!("order\t{}\n", order.join(" "));
        for c in 0..self.n_cols() {
            s += &format!("open.{c}\t{}\nwidth.{c}\t{}\n", key_of(self.open[c]), self.widths[c]);
        }
        s += &format!("bottom_h\t{}\nleft_w\t{}\nright_w\t{}\n", self.bottom_h, self.left_w, self.right_w);
        s
    }

    /// What `to_text` wrote; a line it cannot read keeps its default. A
    /// group the file does not name (OpenTelemetry, in a file written before
    /// it was there) comes last in `order`, in the first column. A file
    /// of an older version (`place.*`: Tab, Left, Right, Window) is read as
    /// columns: each Left part a column, then one column of the Tab parts,
    /// then each Right part a column.
    pub fn from_text(text: &str) -> Self {
        let mut l = Layout::default();
        let kind = |s: &str| KINDS.into_iter().find(|&k| key_of(k) == s);
        let width = |v: &str| v.parse::<f32>().ok().map(|w| w.clamp(MIN_SPLIT_W, MAX_SPLIT_W));
        let col_no = |s: &str| s.parse::<usize>().ok().filter(|&c| c < MAX_COLS);
        let mut old_place: [Option<&str>; N_GROUPS] = [None; N_GROUPS];
        let mut old_w: [Option<f32>; N_GROUPS] = [None; N_GROUPS];
        let mut old_open: Option<FpTab> = None;
        let mut new_format = false;
        for line in text.lines() {
            let Some((key, v)) = line.split_once('\t') else { continue };
            if let Some(k) = key.strip_prefix("col.").and_then(kind) {
                new_format = true;
                if v == "window" {
                    l.slot[idx(k)] = Slot::Window;
                } else if let Some(c) = col_no(v) {
                    l.slot[idx(k)] = Slot::Col(c as u8);
                }
            } else if let Some(c) = key.strip_prefix("open.").and_then(col_no) {
                l.open[c] = kind(v).unwrap_or(l.open[c]);
            } else if let Some(c) = key.strip_prefix("width.").and_then(col_no) {
                l.widths[c] = width(v).unwrap_or(l.widths[c]);
            } else if let Some(k) = key.strip_prefix("place.").and_then(kind) {
                old_place[idx(k)] = Some(match v {
                    "split" => "right",
                    "float" => "tab",
                    "tab" | "left" | "right" | "window" => v,
                    _ => "tab",
                });
            } else if let Some(k) = key.strip_prefix("split_w.").and_then(kind) {
                old_w[idx(k)] = width(v);
            } else {
                match key {
                    "open" => old_open = kind(v),
                    "split_w" => old_w = [width(v); N_GROUPS],
                    "bottom_h" => l.bottom_h = v.parse::<f32>().map_or(l.bottom_h, |h| h.clamp(MIN_BOTTOM_H, MAX_BOTTOM_H)),
                    "left_w" => l.left_w = v.parse::<f32>().map_or(l.left_w, |x| x.clamp(MIN_LEFT_DOCK_W, MAX_LEFT_DOCK_W)),
                    "right_w" => l.right_w = v.parse::<f32>().map_or(l.right_w, |x| x.clamp(MIN_RIGHT_DOCK_W, MAX_RIGHT_DOCK_W)),
                    "order" => {
                        let named: Vec<FpTab> = v.split(' ').filter_map(kind).collect();
                        let mut order: Vec<FpTab> = Vec::with_capacity(N_GROUPS);
                        for &k in &named {
                            if !order.contains(&k) {
                                order.push(k);
                            }
                        }
                        // Every group named once (all but OpenTelemetry, in an
                        // older file); one it does not name comes last.
                        if order.len() == named.len() && order.len() >= N_GROUPS - 1 {
                            let rest: Vec<FpTab> = KINDS.into_iter().filter(|k| !order.contains(k)).collect();
                            order.extend(rest);
                            l.order.copy_from_slice(&order);
                        }
                    }
                    _ => {}
                }
            }
        }
        if new_format || old_place.iter().all(Option::is_none) {
            return l.normalized();
        }
        // An older file: Left parts, then the Tab parts together, then Right parts.
        let place = |k: FpTab| old_place[idx(k)].unwrap_or("tab");
        let w = |k: FpTab| old_w[idx(k)].unwrap_or(SPLIT_W);
        let mut cols: Vec<Col> = Vec::new();
        for k in l.order.into_iter().filter(|&k| place(k) == "left") {
            cols.push((vec![k], k, w(k)));
        }
        let tabs: Vec<FpTab> = l.order.into_iter().filter(|&k| place(k) == "tab").collect();
        if !tabs.is_empty() {
            let open = old_open.filter(|o| tabs.contains(o)).unwrap_or(tabs[0]);
            cols.push((tabs, open, SPLIT_W));
        }
        for k in l.order.into_iter().filter(|&k| place(k) == "right") {
            cols.push((vec![k], k, w(k)));
        }
        l.with_cols(cols)
    }
}

pub fn layout_file() -> PathBuf {
    crate::config_file::path("bottom_view.tsv")
}

pub(super) fn load() -> Layout {
    std::fs::read_to_string(layout_file()).map_or_else(|_| Layout::default(), |t| Layout::from_text(&t))
}

#[cfg(test)]
mod tests {
    use super::*;
    use FpTab::*;

    const ALL: [bool; N_GROUPS] = [true; N_GROUPS];

    fn cols(l: &Layout) -> Vec<Vec<FpTab>> {
        (0..l.n_cols()).map(|c| l.column(c)).collect()
    }

    #[test]
    fn by_default_one_column_holds_every_group() {
        let l = Layout::default();
        assert_eq!(cols(&l), vec![vec![Focus, Bookmarks, Terminal, Inspector, Otel]]);
        assert_eq!(l.open[0], Focus);
    }

    #[test]
    fn a_split_makes_a_column_beside_and_an_empty_one_goes() {
        let l = Layout::default().split(Inspector, 0, true);
        assert_eq!(cols(&l), vec![vec![Focus, Bookmarks, Terminal, Otel], vec![Inspector]]);
        assert_eq!(l.open[1], Inspector);
        let l = l.split(Bookmarks, 0, false);
        assert_eq!(cols(&l), vec![vec![Bookmarks], vec![Focus, Terminal, Otel], vec![Inspector]]);
        // Inspector joins the first column: its own goes away.
        let l = l.join(Inspector, 0, None);
        assert_eq!(cols(&l), vec![vec![Bookmarks, Inspector], vec![Focus, Terminal, Otel]]);
    }

    #[test]
    fn a_split_of_a_group_alone_beside_its_own_column_changes_nothing() {
        let l = Layout::default().split(Inspector, 0, true);
        assert_eq!(l.split(Inspector, 1, false), l);
        assert_eq!(l.split(Inspector, 1, true), l);
    }

    #[test]
    fn join_puts_the_group_before_the_one_named_or_at_the_end() {
        let l = Layout::default().split(Inspector, 0, true).split(Bookmarks, 1, true);
        assert_eq!(cols(&l), vec![vec![Focus, Terminal, Otel], vec![Inspector], vec![Bookmarks]]);
        let l = l.join(Bookmarks, 1, Some(Inspector));
        assert_eq!(cols(&l), vec![vec![Focus, Terminal, Otel], vec![Bookmarks, Inspector]]);
        let l = l.join(Focus, 1, None);
        assert_eq!(cols(&l), vec![vec![Terminal, Otel], vec![Bookmarks, Inspector, Focus]]);
    }

    #[test]
    fn a_column_keeps_its_open_group_or_takes_its_first() {
        let l = Layout::default().opened(Inspector);
        assert_eq!(l.open[0], Inspector);
        let l = l.split(Inspector, 0, true);
        assert_eq!((l.open[0], l.open[1]), (Focus, Inspector));
        let l = Layout::default().opened(Bookmarks).split(Focus, 0, false);
        assert_eq!((l.open[0], l.open[1]), (Focus, Bookmarks));
    }

    #[test]
    fn a_window_and_back() {
        let l = Layout::default().split(Inspector, 0, true).to_window(Inspector);
        assert_eq!(l.slot(Inspector), Slot::Window);
        assert_eq!(cols(&l), vec![vec![Focus, Bookmarks, Terminal, Otel]]);
        let l = l.back(Inspector);
        assert_eq!(cols(&l), vec![vec![Focus, Bookmarks, Terminal, Otel, Inspector]]);
    }

    #[test]
    fn columns_share_the_width_but_not_below_their_least() {
        let l = Layout::default().split(Focus, 0, false).split(Inspector, 1, true).shared(900.0, ALL);
        assert_eq!(cols(&l).len(), 3);
        assert_eq!((l.widths[0], l.widths[1], l.widths[2]), (360.0, 420.0, 300.0));
    }

    #[test]
    fn the_layout_reads_back_what_it_wrote() {
        let mut l = Layout::default().split(Inspector, 0, true).opened(Bookmarks).to_window(Terminal);
        l.widths[0] = 512.0;
        l.bottom_h = 333.0;
        let t = l.to_text();
        assert!(t.contains("col.inspector\t1") && t.contains("col.terminal\twindow") && t.contains("open.0\tbookmarks") && !t.contains("place."), "{t}");
        assert_eq!(Layout::from_text(&t), l);
    }

    #[test]
    fn an_older_file_reads_left_then_tabs_then_right() {
        let old = "place.focus\ttab\nplace.bookmarks\tleft\nplace.terminal\tright\nplace.inspector\ttab\nopen\tinspector\nsplit_w.bookmarks\t300\norder\tfocus bookmarks terminal inspector\nbottom_h\t250\n";
        let l = Layout::from_text(old);
        assert_eq!(cols(&l), vec![vec![Bookmarks], vec![Focus, Inspector, Otel], vec![Terminal]]);
        assert_eq!((l.open[1], l.widths[0], l.bottom_h), (Inspector, 300.0, 250.0));
    }

    #[test]
    fn an_even_older_file_reads_split_as_right_and_float_as_a_tab() {
        let l = Layout::from_text("place.focus\ttab\nplace.bookmarks\twindow\nplace.terminal\tsplit\nplace.inspector\tfloat\nopen\tfocus\nshown\ttrue\nbottom_h\t250\nsplit_w\t400\nfloat.inspector\t1 2 300 200\n");
        assert_eq!(cols(&l), vec![vec![Focus, Inspector, Otel], vec![Terminal]]);
        assert_eq!((l.slot(Bookmarks), l.widths[1]), (Slot::Window, 400.0));
        let t = l.to_text();
        assert!(!t.contains("place.") && !t.contains("shown") && !t.contains("float"), "{t}");
    }

    #[test]
    fn a_bad_line_keeps_its_default() {
        let l = Layout::from_text("col.inspector\tsideways\nbottom_h\t5\nwidth.0\tx\nopen.0\tnope\norder\tfocus focus inspector terminal\n");
        let d = Layout::default();
        assert_eq!((l.slot, l.order, l.open[0], l.widths[0]), (d.slot, d.order, d.open[0], d.widths[0]));
        assert_eq!(l.bottom_h, MIN_BOTTOM_H);
        // A gap in the columns written closes up.
        let l = Layout::from_text("col.focus\t2\ncol.bookmarks\t2\ncol.terminal\t2\ncol.inspector\t0\n");
        assert_eq!(cols(&l), vec![vec![Inspector, Otel], vec![Focus, Bookmarks, Terminal]]);
    }

    #[test]
    fn move_in_order_reorders_a_tab_row() {
        let l = Layout::default().move_in_order(Inspector, Focus, false);
        assert_eq!(cols(&l), vec![vec![Inspector, Focus, Bookmarks, Terminal, Otel]]);
    }

    #[test]
    fn a_file_of_columns_written_before_opentelemetry_puts_it_last_in_the_first_column() {
        let t = "col.focus\t1\ncol.bookmarks\t1\ncol.terminal\t1\ncol.inspector\t0\norder\tinspector focus bookmarks terminal\nopen.0\tinspector\nopen.1\tbookmarks\n";
        let l = Layout::from_text(t);
        assert_eq!(cols(&l), vec![vec![Inspector, Otel], vec![Focus, Bookmarks, Terminal]]);
        assert_eq!((l.open[0], l.open[1]), (Inspector, Bookmarks));
        assert!(l.to_text().contains("col.otel\t0"), "{}", l.to_text());
    }

    #[test]
    fn an_order_naming_a_group_twice_keeps_the_default() {
        let l = Layout::from_text("order\tfocus focus bookmarks terminal inspector\n");
        assert_eq!(l.order, Layout::default().order);
        let l = Layout::from_text("order\totel inspector terminal bookmarks focus\n");
        assert_eq!(cols(&l), vec![vec![Otel, Inspector, Terminal, Bookmarks, Focus]]);
    }
}
